---
title: "Sidecar loopback-HTTP dial — SECURITY RE-REVIEW (the build re-gate)"
type: analysis
created: 2026-06-25
phase: 12-sidecar-dial
re-reviews: .paul/phases/12-sidecar-dial/12-01-PLAN.md (the REVISED plan, frontmatter claims "ADDRESSED IN THIS REVISION")
supersedes-verdict-of: .paul/analysis/sidecar-dial-security-review.md (original gate: design-needs-changes-then-build / NO-GO)
gate-for: .paul/analysis/sidecar-dial-threat-model.md §6/§7 BLOCKER checklist
method: adversarial re-audit of the REVISED plan text + re-grounded read-only code audit of the BUILT primitive and the SHIPPED validators/listener
audited-rev: HEAD bd4afe2 on branch docs/unblock-security-artifacts (every file:line below RE-VERIFIED against THIS rev — the gate doc's 7c78184 line numbers have ALL moved; see §0)
status: GATE — design-sound-build-can-proceed
---

# Sidecar loopback-HTTP dial — Security RE-REVIEW

**This document is the build re-gate.** The original review (`.paul/analysis/sidecar-dial-security-review.md`) rendered **`design-needs-changes-then-build` / NO-GO**, with **5 required changes** that had to be written into the PLAN (and reflected as ACs + the two new tests AC-9 / AC-10) before any gated code could be authored. This re-review audits the **REVISED** plan (`12-01-PLAN.md`) — not just its frontmatter claim of "ADDRESSED IN THIS REVISION", but the actual `<security_review_resolution>`, `<architecture>`, `<acceptance_criteria>`, and `<tasks>` text — and re-renders GO/NO-GO.

**Verdict: `design-sound-build-can-proceed`.** All 5 required changes are **CLOSED** in the plan text. AC-9 (dynamic-squat) and AC-10 (no-Bearer-mutation-still-401) exist as concrete, correctly-scoped acceptance criteria. The HMAC-key SSOT is pinned to one representation and is **already built and known-answer-tested** in `core/mcp`, with a representation-trap KAT that would fail if either side keyed off the wrong bytes. The gated H1/H2 listener/dial surface remains correctly **unbuilt**. The operator may type **`security-approved`** to unblock the gated Tasks 2-4 build (subject to the unchanged readiness caveat: the post-build §7 three-lens review still runs against real code, and the Phase 08/09 runtime-verify sequencing gate is independent of this design gate).

---

## 0. Re-grounding — the gate doc's line numbers ALL moved; every ref below is re-verified

The original gate doc grounded build base `7c78184`; the revised PLAN's `<grounding>` still cites those `7c78184` numbers (e.g. `serve_http_request:2595`, `constant_time_eq:603`, `read_registry:215`). **Those line numbers are now STALE** — this branch is `bd4afe2` and the functions have moved by thousands of lines (the app crate grew). Per the grounding discipline, I re-verified each function at its CURRENT location. The PLAN's R6 "readiness drift" risk and AC-8's "update line refs if handlers moved" requirement explicitly anticipate this, so the staleness is a *documented* drift, not a fabrication — but the build phase MUST re-ground before coding (AC-8). Current verified locations:

| Symbol | Gate-doc said (7c78184) | CURRENT (bd4afe2), VERIFIED | Behavior at current rev |
|--------|--------------------------|------------------------------|--------------------------|
| `http_host_allowed` | core/mcp `:517` | `core/mcp/src/lib.rs:736` | exact `127.0.0.1:<port>`, `pub`. Confirmed. |
| `http_origin_allowed` | core/mcp `:534` | `core/mcp/src/lib.rs:753` | loopback host EQUALITY, `pub`. Confirmed. |
| `bearer_token_matches` | core/mcp `:581` | `core/mcp/src/lib.rs:800` | empty-expected ⇒ false (`:802`); first-space split; const-time. Confirmed. |
| `constant_time_eq` | core/mcp `:603` (PRIVATE) | `core/mcp/src/lib.rs:827` — **now `pub fn`** | XOR-accumulate, length short-circuit. **Exposed** (`:827` + doc `:823-826`). Confirmed. |
| `read_registry` | core/mcp `:215` | `core/mcp/src/lib.rs:218` | parse-only; verifies NEITHER `app_pid` NOR `updated_at` (`:218-222`). Confirmed (H3 basis intact). |
| `serve_http_request` gate order | app `:2604-2647` | `app/src-tauri/src/lib.rs:12630` | POST(`:12639`)→Host(`:12655`)→Origin(`:12658`)→Bearer(`:12665-12671`)→**body read ONLY after Bearer** (`:12673-12676`). Confirmed UNCHANGED. |
| `write_token_file_0600` | app `:2499` | `app/src-tauri/src/lib.rs:12534` | 0600 at-rest. Confirmed. |
| `spawn_http_listener` | app `:2675` | `app/src-tauri/src/lib.rs:12710` | binds `127.0.0.1` only; stale-port-file removal on disabled path (`:12717-12719`). Confirmed. |
| `HTTP_MAX_BODY_BYTES` | (64 KiB) | `app/src-tauri/src/lib.rs:12527` = `64 * 1024` | Confirmed. |

The **BUILT** HMAC SSOT primitive (the non-gated Task 1) is real and at:
- `derive_hmac_key` — `core/mcp/src/lib.rs:881`
- `decode_challenge_nonce` — `:895`
- `compute_challenge_mac` — `:912`
- `verify_challenge_mac` — `:935`
- `CHALLENGE_NONCE_BYTES` / `CHALLENGE_HEX_LEN` — `:865` / `:867`
- deps `hmac`/`sha2`/`hex` — `core/mcp/Cargo.toml:31-33`

**Critical invariant confirmed still intact:** at the current rev, `serve_http_request` reads the body ONLY after the Bearer gate passes (`app/src-tauri/src/lib.rs:12673` comment "(d) ONLY NOW read the body", read at `:12676`). The H2 body-buffer refactor is **NOT yet present** — the gated app-side handler is correctly unwritten. This matches the PLAN's task-status discipline (Task 2 = "GATED — NOT built until re-review").

I ran the core test suite at this rev: **48 tests passed, 0 failed** (`cargo test -p agent-teams-core --lib`), including the three KATs/strict-verify tests cited below.

---

## 1. The 5 required changes — CLOSED / PARTIAL / OPEN

### Required change 1 — [H1 BLOCKER] Single-connection mandate (+ AC-9 dynamic-squat test) → **CLOSED**

The original BLOCKER: the challenge (request 1) and the Bearer mutation (request 2) were only required to share "same Host/Origin," which proves nothing about peer continuity → a squatter binding the freed port in the inter-request window receives the Bearer (A1 / T1 / T6).

The revised plan states the mandate in **three** mutually-reinforcing places:

- `<security_review_resolution>` H1 (`12-01-PLAN.md:81-92`): *"The `identity_challenge` (request 1) and the Bearer mutation (request 2) MUST ride **one kept-alive TCP connection**, pinned to a single `TcpStream`. If that connection drops between request 1 and request 2, the dial **ABORTS** — it MUST NEVER reconnect-and-send-Bearer. The HTTP client MUST NOT pool connections such that request 2 could land on a different socket … (no `ureq`-style pool reuse across the pair …)."* — and names the failure class: *"on connectionless-identity loopback TCP a squatter that binds the freed port in the inter-request window receives the Bearer despite a perfect challenge round-trip … Single-connection collapses the squat window to 'the connection the app already proved itself on.'"*
- `<architecture>` "H1 spine" (`:254-257`): *"steps 2 and 5 MUST share ONE kept-alive `TcpStream`, opened ONCE at step 2 and reused for step 5. The client MUST NOT pool/reconnect across the challenge→Bearer pair. If the stream drops between step 2's response and step 5, the dial ABORTS (never reconnect-and-send-Bearer)."* Step 5 repeats it (`:292-294`): *"Send request 2 on the step-2 `TcpStream` (H1). If that stream is no longer alive ⇒ ABORT (do NOT reconnect-and-Bearer)."*
- Task 3 action (`:507-518`) carries the same mandate into the build instruction, including the client constraint *"pin one TcpStream or hand-roll two-requests-on-one-stream"* and *"MUST NOT pull a TLS stack."*

**AC-9 exists** (`:410-421`) and is correctly scoped as the dynamic-squat sibling of AC-2 — see §2 below. Task 4's AC-9 block (`:532-535`; `:528-531` is the AC-2 static-squat block) operationalizes it against a real listener + squatter, killing the genuine listener *after* the challenge answer and *before* request 2.

The R5 client-choice risk (`:636-640`) is now subordinated to H1 ("CONSTRAINED by H1 … rules out a naive `ureq` pool reuse"). **CLOSED.** The mandate is normative, repeated at the spine, and is testable by AC-9. *(Note: it is a design/spec mandate; the actual single-TcpStream code is in the gated, unbuilt Task 3 — correct, since the §7 post-build review verifies the code. The design-gate bar is "in text + AC exists," which is met.)*

### Required change 2 — [H2 BLOCKER-to-prove] Body-buffer-once, non-bypass (+ AC-10) → **CLOSED**

The original BLOCKER: inserting a body-reading challenge branch *before* the Bearer gate breaks the "auth before body" invariant; if the non-challenge fall-through re-uses the already-read body and reaches `handle_socket_request` without re-imposing Bearer, that is an auth bypass — a mutation with NO Bearer.

The revised plan resolves it as a 4-point proof obligation in `<security_review_resolution>` H2 (`:94-111`) and again in `<architecture>` step 3 (`:274-285`) and Task 2 action (`:475-492`):
1. **Cap-enforce the body BEFORE classifying** at `HTTP_MAX_BODY_BYTES` so an over-cap pre-auth body cannot OOM/DoS the pre-Bearer path (`:98-99`, `:276-277`, `:480-481`).
2. **Buffer once** — `as_reader()` is one-shot; the post-Bearer mutation path consumes the SAME buffer (`:100-101`, `:277-278`, `:482-483`).
3. **Only an exact `identity_challenge` with a valid 64-hex nonce** takes the pre-Bearer MAC path; *"EVERYTHING else — a body that fails to parse, OR parses as ANY `SocketRequest` mutation variant, OR is an `identity_challenge` with a malformed nonce — MUST fall through to the Bearer gate before `handle_socket_request` runs"* (`:102-105`, `:282-285`, `:486-489`).
4. **The fall-through MUST re-impose the Bearer check on the already-buffered body** — the plan explicitly notes the existing ordering "cannot simply be 're-run' because the body is already consumed … the refactor must explicitly gate the buffered-body mutation path on Bearer" (`:106-108`, `:489`).

**AC-10 exists** (`:423-435`) and asserts the load-bearing case: a well-formed mutation `SocketRequest` (`SendInput` / `Orchestrate{dispatch:true}`) with NO Authorization ⇒ **401 and executes NOTHING** (`handle_socket_request` never runs); over-cap challenge ⇒ rejected pre-classify; malformed-nonce challenge ⇒ neither a MAC nor a Bearer bypass. Task 2 `<verify>` (`:494`) and Task 4 (`:536-538`) both carry the AC-10 assertions. The boundaries (`:585-587`) keep the rule explicit ("the challenge is the ONE no-secret exception … nothing else reads the body early"). **CLOSED.**

### Required change 3 — [H4 MED] Strict MAC-field acceptance (200 && ok && 64-hex mac && constant_time_eq) → **CLOSED, and already BUILT + tested**

The original required: ABORT unless `status==200 && ok==true && mac present && mac exactly 64 hex chars && constant_time_eq(expected, decoded)==true` — the MAC match is the decision, never `ok:true`.

The revised plan states this verbatim in `<security_review_resolution>` "MAC-field strictness" (`:124-132`), `<architecture>` step 4 (`:286-291`), and **AC-5** (`:368-379`). Critically, it is **not just spec — it is already implemented and unit-tested in the BUILT primitive**, which I re-verified against current source:

- `verify_challenge_mac` (`core/mcp/src/lib.rs:935-953`): rejects on `response_mac.len() != CHALLENGE_HEX_LEN` (the 64-hex shape check, `:938`) BEFORE any decode/compare; rejects non-hex (`:941-943`); rejects an underivable key / invalid nonce (`:944-946`); and only then does the **`constant_time_eq`** compare (`:952`) — never `==` on MAC bytes, reusing the exposed `pub fn constant_time_eq`.
- `IdentityProof.mac` is mandated a **non-optional `String`** (`12-01-PLAN.md:311-315`) so an absent `mac` hits the strict 64-hex reject rather than defaulting to a bypass. *(The wire type itself is part of the gated half and not yet added — the plan correctly notes this at `:312-315`; but the strict rule lives in the BUILT `verify_challenge_mac`, so even the wire-type decode lands on the strict path.)*
- Test `verify_challenge_mac_is_strict_and_constant_time` (`:1877-1909`): asserts the correct MAC verifies, and that empty / 62-hex-short / 66-hex-long / non-hex-64 / altered / bad-token all **reject**. Re-verified passing in the 48-test run.

The plan correctly keeps the decision pinned to the MAC match, NOT the `ok:true` flag: AC-5 (`12-01-PLAN.md:372-373`) and `<architecture>` step 4 (`:286-291`) both state the decision is `constant_time_eq(expected, decoded)`, never an `ok:true` flag, while the `status==200 && ok==true` envelope checks live in the (gated) client wrapper (step 4, `:288`). The pure `verify_challenge_mac` primitive never even sees the `ok:true` flag — its own strict test says so verbatim: *"the MAC match is the decision, never an `ok:true` flag (which this primitive never even sees)"* (`core/mcp/src/lib.rs:1885-1887`). **CLOSED.** The most safety-critical of the field-strictness checks (the 64-hex + constant-time core) is not merely promised — it ships and is tested today.

### Required change 4 — [H3 MED] Registry-liveness honesty (tighten kill(pid,0)/freshness OR mark S2/S4 advisory) → **CLOSED (by the downgrade option)**

The original required *one of*: tighten S2 to verify `kill(app_pid,0)` liveness / `updated_at` freshness, OR explicitly downgrade S2/S4 to "advisory, non-load-bearing" and state that S5 + H1 are the only load-bearing stale-port defenses — and stop documenting S2/S4 as protections they don't deliver.

The plan picks the **downgrade** option, explicitly and consistently:
- `<security_review_resolution>` H3 (`:113-122`): *"S2 and S4 are reclassified as ADVISORY, non-load-bearing hints. The ONLY load-bearing stale-port defenses are S5 (the MAC challenge) + the H1 single-connection mandate."* — and offers the `kill(app_pid, 0)` / freshness tightening as **optional, named, NOT-required-for-GO** hardening ("even if added, S5 + H1 remain the load-bearing pair").
- **AC-7** rewritten (`:390-400`): S1 + S5 + H1 are LOAD-BEARING; *"S2 (registry present) / S4 (registry freshness) are ADVISORY hints only — they do NOT catch a crashed-app registry (`read_registry` verifies neither `app_pid` liveness nor `updated_at`), so the PLAN does NOT rely on them as stale-port protections (H3)."*
- `<architecture>` step 1 (`:264-266`) and Task 3 (`:503`) both carry "S2/S4 advisory."
- R3 (`:626-629`) restates it.

I re-verified the H3 factual basis at current source: `read_registry` (`core/mcp/src/lib.rs:218-222`) is `read_to_string(...).ok()? → serde_json::from_str(...).ok()` — **parse-only**, no liveness/freshness check; `LiveRegistry` carries `app_pid: Option<u32>` (`:190`) and `updated_at: Option<u64>` (`:193`), both ignored. So the downgrade is honest about the real behavior. **CLOSED.** The plan no longer over-claims S2/S4.

### Required change 5 — [correctness, SSOT] HMAC-key representation (hex-string vs decoded-bytes + known-answer test) → **CLOSED, PINNED, and KAT'd two ways**

The original required: pin ONE representation (the token is read off disk as a 64-char hex string, but the threat model says key = hex-decoded bytes) in a core/mcp SSOT helper, with a known-answer test both crates share — a mismatch fails CLOSED but silently breaks every dial.

The plan **pins the 32 hex-DECODED bytes** for BOTH key and nonce-message (`<security_review_resolution>` "HMAC-key representation SSOT" `:134-147`: *"the HMAC key is the 32 HEX-DECODED bytes of the token, and the MAC message is the 32 HEX-DECODED bytes of the nonce … pinned in ONE core/mcp SSOT helper … that BOTH the app server and the sidecar client MUST call"*). Re-verified against the BUILT code and its comment block (`core/mcp/src/lib.rs:849-860`), which states the representation in prose at the function site. The SSOT is real:
- `derive_hmac_key(token) -> Option<[u8;32]>` (`:881-888`): `hex::decode(token)` → `try_into()` 32 bytes; fail-closed on empty/non-hex/wrong-length. **The ONE place the token→key representation is defined.**
- `compute_challenge_mac` (`:912-922`): `HMAC-SHA256(derive_hmac_key(token), decode_challenge_nonce(nonce))` → lowercase hex. The single MAC path both sides call.

The **shared known-answer tests** exist and pin it two ways, exactly as required:
- `hmac_sha256_matches_rfc4231_published_vectors` (`:1758-1772`): published RFC 4231 Test Case 1 (`0x0b`×20 / "Hi There") and Test Case 2 ("Jefe" / "what do ya want for nothing?") — pins the HMAC **math**.
- `challenge_mac_pins_hex_decoded_byte_representation` (`:1779-1815`): pins the **representation** with an independently-computed expected MAC over the decoded bytes, AND **two `assert_ne!` representation-traps** proving the test would FAIL if either side keyed off the 64 ASCII-hex chars or messaged the 64 ASCII-hex nonce. This is the genuine catch the review demanded — it does not merely prove self-consistency.

**CLOSED.** The representation is pinned in one helper, fails closed on mismatch, and the derivation KAT actively rejects the two wrong representations.

The dep-add (`hmac`+`sha2`+`hex`, `Cargo.toml:31-33`) is flagged **PROVISIONAL pending the dep-lean ruling** (`:149-158`, R2 `:616-624`) with a named fallback (cached `sha2` + ~15-line hand-rolled HMAC wrapper, KAT-validated identically). This is a *correctly-disclosed open question*, not a security hole — it fails closed and does not affect the gate. No constant-time dep was added by us (`subtle` arrives only transitively under `hmac`); the compare reuses the crate's own `constant_time_eq`.

---

## 2. AC-9 and AC-10 — explicit existence + scope check

### AC-9 (dynamic-squat) — **PRESENT and correctly scoped**

`12-01-PLAN.md:410-421`. The Gherkin asserts: the genuine listener answers the challenge correctly (it holds the token) AND the challenge + Bearer ride ONE kept-alive `TcpStream`; the genuine listener is **KILLED after answering the challenge but before request 2**; a squatter binds the now-freed port; **the kept-alive stream is broken, the dial DETECTS the drop and ABORTS, and the squatter NEVER receives an `Authorization: Bearer` header** (its capture shows zero Authorization); the dial NEVER reconnects-and-sends-Bearer to the freed port. The AC self-documents it as "the dynamic-squat sibling of AC-2 … REQUIRES the gated listener/dial half — NOT provable by the BUILT pure primitive alone." This is exactly the A1 inter-request-window Bearer-exfil path the original BLOCKER named. Task 4's AC-9 block (`:532-535`) operationalizes it against a real listener + squatter. **Confirmed present, concrete, and aimed at the right hole.**

### AC-10 (no-Bearer mutation still 401) — **PRESENT and correctly scoped**

`12-01-PLAN.md:423-435`. The Gherkin asserts the three sub-cases: (1) a well-formed mutation `SocketRequest` (`SendInput` / `Orchestrate{dispatch:true}`) with Host+Origin valid but NO Authorization ⇒ **401 and executes NOTHING** (no pane write, `handle_socket_request` never runs); (2) an over-cap challenge body ⇒ rejected BEFORE classification (no pre-auth OOM); (3) a malformed (non-64-hex) nonce ⇒ NEITHER a MAC NOR a Bearer bypass (falls through to the Bearer gate). It self-documents "REQUIRES the gated app-side handler — NOT provable by the BUILT pure primitive alone." This is precisely the A2 auth-bypass the original BLOCKER named. **Confirmed present, concrete, and aimed at the right hole.**

Both ACs are honest about being verifiable only after the gated code lands — which is the correct posture: the *design gate* requires the AC to EXIST in text; the *post-build §7 review* requires the test to PASS against real code. The plan's checkpoint task (`:558-577`) sequences this correctly (re-review on text first → gated build → §7 three-lens on code).

---

## 3. HMAC-key SSOT — one representation pinned + shared KAT (verification)

Confirmed in §1 change 5 above. Summary of the live, re-verified facts:
- **One representation**: 32 hex-DECODED bytes for key AND nonce-message, defined once in `derive_hmac_key` (`core/mcp/src/lib.rs:881`) + `decode_challenge_nonce` (`:895`), consumed by the single `compute_challenge_mac` (`:912`) that both the (gated) app handler and the (gated) client will call.
- **Shared KAT**: RFC-4231 math KAT (`:1758`) + representation/derivation KAT with two wrong-representation traps (`:1779`). Both crates share the helper, so the KAT in `core/mcp` pins the behavior for both sides.
- **Fails closed**: empty/non-hex/wrong-length token ⇒ `None` ⇒ no MAC ⇒ dial aborts. Verified by `derive_hmac_key_fails_closed_on_bad_tokens` (`:1845-1858`).

No drift is possible because there is no second copy — the boundaries forbid it (`:590-591` "Do NOT duplicate the validators or the constant-time compare — import the core SSOT").

---

## 4. Residual risks (carried, accepted — unchanged from the original, correctly restated)

The plan keeps all three accepted residuals stated out loud (`12-01-PLAN.md:160-172`):
- **R-A — Malicious same-user process (T5 / D47 ceiling):** the HMAC key and the Bearer are the SAME 0600 token; a same-user attacker reads it off disk and forges any MAC (or reads the Bearer directly). The challenge does NOT defend against this **by construction** — 0600 + D47 is the boundary, euid is gone on TCP. Accepted, explicit ceiling. Correct.
- **R-B — TOCTOU residual even with single-connection (LOW):** H1 collapses the window to the already-proven connection — the strongest achievable on connectionless-identity loopback TCP; UDS-preferred stays the stronger path (AC-6). Correct.
- **R-D — Stale port file on crash (LOW, mitigated):** no port-file removal on a crash while `http_enabled` stayed true (I re-verified removal is only on the disabled path, `app/src-tauri/src/lib.rs:12717-12719`); mitigated by S5 + H1; `{port,pid,boot_id}` enrichment is post-MVP. Correct.

These do not move the verdict — they are the documented ceiling of the same-user model, exactly as the original review accepted them.

---

## 5. Nothing new opened by the revision

I re-walked the revision for newly-introduced holes:
- The body-buffer refactor (H2) is still GATED/unwritten — the live `serve_http_request` is byte-for-byte the shipped POST→Host→Origin→Bearer→body order (`:12639-12676`), so no auth-ordering regression exists yet, and the AC-10 obligation guards the one to come.
- The pure primitive added to `core/mcp` is I/O-free, listener-free, and only adds the three crypto deps (provisional, disclosed). It cannot weaken any runtime path because nothing calls it yet (it is the SSOT both *gated* sides will call).
- `constant_time_eq` going `pub` (`:827`) does not change its behavior (`bearer_token_matches` still calls the same function at `:815`); it only widens visibility for reuse — verified the body is identical XOR-accumulate with length short-circuit.
- The UDS path is untouched (boundaries `:588-589`; AC-6 `:381-388`).

No new BLOCKER, no new MED. The revision is additive and conservative.

---

## 6. GO/NO-GO against threat-model §6 + original §7

Per the threat model §6, GO requires: identity challenge implemented both sides with tests; squatter mock NEVER receives the Bearer; stale-port S1/S2/S5 covered; UDS unchanged; core validators green. Mapped to the design-gate bar (text + ACs + the non-gated primitive):

- **Squatter NEVER receives the Bearer** — static (AC-2 `:341-348`) AND dynamic (AC-9 `:410-421`) both specified; H1 single-connection mandate in text closes the inter-request window the original NO-GO'd on. **Design-cleared** (code proof owed at §7 post-build).
- **Identity challenge both sides + read-body refactor non-bypass** — H2 4-point proof in text + AC-10. **Design-cleared.**
- **MAC-field strictness** — in text (AC-5) AND already built + tested (`verify_challenge_mac` + its strict test). **Cleared, ships today.**
- **Registry-liveness honesty** — S2/S4 downgraded to advisory; S5+H1 load-bearing (AC-7). **Cleared.**
- **HMAC-key SSOT** — pinned to 32 decoded bytes; RFC-4231 + derivation KATs pass. **Cleared, ships today.**
- **UDS unchanged + preferred** (AC-6) — preserved. **Cleared.**
- **Core validators green / `constant_time_eq` exposed** — `pub` at `:827`; 48 core tests pass. **Cleared.**

Every condition the original NO-GO listed is now satisfied **in the PLAN text**, with the two most safety-critical primitives (strict MAC verify, key-SSOT) additionally proven by passing tests today. The remaining proof — the H1/H2 *code* and the AC-9/AC-10 *tests passing against real code* — is correctly deferred to the gated build + the post-build §7 three-lens review, which is the right place for it.

### To-close list: **EMPTY.**

There are no PARTIAL or OPEN items. The single non-blocking open question (the `hmac`/`sha2`/`hex` dep-lean ruling) is correctly disclosed as PROVISIONAL with a fails-closed fallback and does not gate the design (a hand-rolled-HMAC fallback is KAT-equivalent).

---

## GATE VERDICT

**`design-sound-build-can-proceed` — GO.** All 5 required changes from the original gate (H1 single-connection mandate, H2 body-buffer non-bypass, H4 strict MAC-field acceptance, H3 registry-liveness honesty-by-downgrade, HMAC-key SSOT) are CLOSED in the revised `12-01-PLAN.md` text; AC-9 (dynamic-squat) and AC-10 (no-Bearer-mutation-still-401) exist as concrete, correctly-scoped acceptance criteria; the HMAC-key SSOT is pinned to 32 hex-decoded bytes in one core/mcp helper and is RFC-4231-KAT'd + representation-trap-KAT'd (both passing today). The gated H1/H2 listener/dial surface remains correctly unbuilt. **The operator may type `security-approved`** to unblock the gated Tasks 2-4 build — with the standing condition that the post-build threat-model §7 three-lens review must still sign off on the actual H1/H2 code (AC-9/AC-10 passing against real listener+squatter, no HIGH/CRITICAL), and the independent Phase 08/09 runtime-verify sequencing caveat is unaffected by this design gate.

*Re-review complete — this document is the build re-gate. Verdict: design-sound-build-can-proceed.*
