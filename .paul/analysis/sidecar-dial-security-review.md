---
title: "Sidecar loopback-HTTP dial — SECURITY REVIEW (the build gate)"
type: analysis
created: 2026-06-05
phase: 12-sidecar-dial
reviews: .paul/phases/12-sidecar-dial/12-01-PLAN.md (D51)
gate-for: .paul/analysis/sidecar-dial-threat-model.md §7 BLOCKER checklist
method: adversarial design review + read-only code audit of the SHIPPED v0.4.1 listener/validators
audited-rev: build base origin/main @ 7c78184 (listener+validators shipped); PLAN @ .paul/phases/12-sidecar-dial/12-01-PLAN.md; threat model @ git 443ebb7 (ancestor of 7c78184)
status: GATE — design-needs-changes-then-build
---

# Sidecar loopback-HTTP dial — Security Review

**This document IS the build gate.** The Phase-12 PLAN (`.paul/phases/12-sidecar-dial/12-01-PLAN.md`, D51) is DESIGN-ONLY and self-gated on a security review (`autonomous: false`, `task type="checkpoint:security-review" gate="blocking"`). This review adversarially attacks the verify-before-send HTTP-dial design and renders the GO / NO-GO.

**Verdict: `design-needs-changes-then-build`.** The core pattern — an HMAC-SHA256 identity challenge keyed by the shared 0600 token, *verify-before-send*, UDS-preferred, fail-closed on every step — is **sound and well-grounded** against the shipped code. It is **not** "unsound-rework." But two genuine pre-build gaps must be closed in the PLAN text (and proven by tests) before any code is authored: **(H1) the challenge and the Bearer-mutation must ride the SAME TCP connection**, and **(H2) the read-body-before-Bearer refactor must be proven non-bypassing**. Plus three smaller required changes (MAC-field strictness, HMAC-key representation SSOT, registry-liveness). Details below.

---

## 0. Grounding — what is actually shipped (verified file:line on build base 7c78184)

The design's claims about the existing code check out. Verified directly:

- **Gate order is exactly POST → Host → Origin → Bearer → body** — `app/src-tauri/src/lib.rs:2604` (POST/405), `:2620` (`http_host_allowed` → 403), `:2623` (`http_origin_allowed` → 403), `:2630-2636` (`read_http_token` fail-closed 401 + `bearer_token_matches` → 401), `:2638-2647` (body read capped at `HTTP_MAX_BODY_BYTES` 64 KiB, serde parse → 400). **The body is read ONLY after Bearer passes** (`:2638`). The threat model's §3 premise ("a no-Bearer JSON probe never reaches a handler today") is confirmed at `:2627-2636`.
- **`http_host_allowed`** (`core/mcp/src/lib.rs:517`) is exact `host == format!("127.0.0.1:{bound_port}")`, `None ⇒ false`. No `localhost`, no prefix. Confirmed.
- **`http_origin_allowed`** (`:534`) strips scheme, cuts authority at `/?#`, **rejects `@`-userinfo** (`:554`), drops `:port`, then requires host EQUALITY to `127.0.0.1`/`localhost`. Not a `starts_with`. `None ⇒ true` (non-browser). Confirmed — blocks `127.0.0.1.evil.com` and `127.0.0.1@evil.com`.
- **`bearer_token_matches`** (`:581`) → **`constant_time_eq`** (`:603`, currently **private `fn`**, no `pub`). Empty-expected ⇒ `false` (`:583`); no trim; case-insensitive scheme. XOR-accumulate, length short-circuit. Confirmed — the PLAN's "expose `constant_time_eq`" is real and necessary.
- **Token at rest 0600** — `write_token_file_0600` (`:2499`) unlink-then-create-with-`mode(0o600)` atomically + belt-and-suspenders `set_permissions` (`:2517`); `ensure_http_token` repairs looser perms on read (`:2558-2560`); `read_http_token` (`:2584`) is a pure fail-closed read, `.trim()`-ed. Token never logged. Confirmed.
- **`spawn_http_listener`** (`:2675`) binds `127.0.0.1:0` ONLY (`:2696`), publishes the ephemeral port to AppState (`:2719`) + a sibling **port file** (`:2722`), removes a stale port file on the disabled path (`:2682-2684`). Confirmed.
- **`read_registry`** (`core/mcp/src/lib.rs:215`) reads+parses `agent-teams-live.json`; `None` on absent/unreadable/malformed. `LiveRegistry` (`:180`) carries `app_pid: Option<u32>` and `updated_at: Option<u64>` — **but `read_registry` verifies NEITHER** (parse-success only). Relevant to S2/S4 below.

The design is faithful to the shipped surface. The attacks below are against the *protocol*, not against mis-citation.

---

## 1. Attacks attempted (adversarial walk)

### A1 — Same-connection TOCTOU: challenge on conn A, Bearer on conn B  ⟶  **HOLE (H1, BLOCKER)**

This is the attack the design does **not** close, and it defeats the central security property.

The protocol is two HTTP requests: (1) the no-Bearer `identity_challenge` POST, then (2) the `Authorization: Bearer` mutation POST. The PLAN (step 5, `12-01-PLAN.md:157-160`) and threat model (§3.3, `:170-171`) require only **"Same Host / Origin as challenge."** Host and Origin are *values the sidecar writes into the request* — they are **not** proof that request 2 reaches the same peer that answered request 1. Neither document mandates that both requests share **one TCP connection**.

Exact defeating sequence (same-user / same-machine model, the whole point of this gate):

1. Real app bound `127.0.0.1:P`, wrote `P` to the port file, is live.
2. Sidecar opens connection A → `127.0.0.1:P`, sends the challenge (no Bearer).
3. Real app answers `200 {ok,mac}` on connection A. Sidecar verifies the MAC — it matches (real app holds the token). **Verify-before-send "passed."**
4. **Window opens.** The real app dies (crash / `kill -9` / operator quit) after answering but before the sidecar's request 2. The port file still says `P`.
5. A squatter binds `127.0.0.1:P` (ephemeral reuse, TIME_WAIT/`SO_REUSEADDR` race, or simply grabs the freed port).
6. Sidecar opens connection B → `127.0.0.1:P` and sends request 2 **with `Authorization: Bearer <token>`** — to the squatter.

**Result: the Bearer is exfiltrated to the squatter** despite a perfect challenge round-trip. The MAC proof on connection A says nothing about who owns connection B. This is exactly T1/T6 — the failure class the gate exists to block — re-entered through the seam *between* the two requests.

The MAC challenge (S5) is "load-bearing," but it is bearing the wrong load: it proves the *challenge* peer holds the token, not the *Bearer* peer. The necessary-and-sufficient fix is to make those provably the same peer: **the challenge and the Bearer-mutation request MUST be sent on a single, kept-alive TCP connection**, with the Bearer never sent if that connection dropped between request 1 and request 2 (a dropped connection ⇒ ABORT, never reconnect-and-Bearer).

This also constrains the "minimal HTTP client" choice flagged in PLAN R5 / open-questions: a pooling client (e.g. `ureq`'s connection pool) may hand request 2 a *different* socket from request 1 even to the same `host:port`, silently re-opening the very window above. **The client must pin one connection for the challenge+Bearer pair** (explicit keep-alive on one `TcpStream`, or a hand-rolled two-requests-one-stream dial). Servers: `tiny_http` must not be configured to force-close after request 1 (HTTP/1.1 keep-alive default is fine; confirm at build).

Note this is *narrower but still real* even without a crash: TCP to an ephemeral loopback port has no peer-identity continuity across connections; the design leans on "same port = same peer," which the threat model itself (T2/T3) says is false. Single-connection collapses the window to "the connection the app already proved itself on."

**Severity: BLOCKER.** Without it, "verify-before-send" is "verify-then-maybe-send-to-someone-else." This alone moves the verdict off `sound-proceed`.

### A2 — Read-body-before-Bearer refactor as a bypass, not just a deviation  ⟶  **HOLE (H2, BLOCKER-to-prove)**

The design (PLAN Task 2 `:278-287`, threat model §3.2 `:146-151`) inserts a branch in `serve_http_request` **after Host+Origin, before Bearer** that *reads the body* to classify `identity_challenge`. The shipped invariant (`:2593` "NOTHING touches the body before the Bearer check passes", `:2638` body read only post-Bearer) is being deliberately broken for the challenge.

`tiny_http`'s `req.as_reader()` is a **one-shot** stream (`:2641`). The refactor therefore must buffer the capped body **once**, classify it, and route. The bypass hazard: if the classification logic is "parse body; if it's a challenge → answer MAC; **else** fall through," an attacker can submit a **valid mutation `SocketRequest` with NO `Authorization` header**. If the fall-through path re-uses the already-read body and proceeds to `handle_socket_request` without re-imposing the Bearer gate, that is an **auth bypass** — a mutation executed with no Bearer at all.

The design *says* "all non-challenge requests fall through to the EXISTING Bearer gate unchanged" (PLAN `:283`), which is the correct intent — but the intent is not yet a proof, and the body has already been consumed, so the existing `:2630-2636` ordering cannot simply be re-run as-is. This is a structural change to the most security-sensitive function in the app.

Required before build (must be in the PLAN as explicit ACs + tests, not prose):
- **Buffer the capped body ONCE** (≤ the same `HTTP_MAX_BODY_BYTES` cap, enforced *before* classify so an over-cap challenge can't OOM/DoS the pre-auth path), then branch.
- **Only an exact `identity_challenge` op with a valid 64-hex nonce** takes the pre-Bearer MAC-answer path. Anything else — including a body that fails to parse, or parses as ANY `SocketRequest` mutation variant — MUST hit the Bearer gate before `handle_socket_request`.
- **Load-bearing test:** a well-formed mutation `SocketRequest` (e.g. `SendInput`/`Orchestrate{dispatch:true}`) sent with **no Bearer** must return **401** and execute **nothing**. (Today this is guaranteed by ordering; after the refactor it must be guaranteed by code + asserted.)
- **Test:** a challenge body *over* the cap is rejected before classify; a challenge with a malformed nonce does NOT get a MAC and does NOT bypass Bearer.

**Severity: BLOCKER-to-prove.** The design's intent is right; the refactor touches the auth ordering and must ship with the bypass explicitly tested, or it is a latent auth hole.

### A3 — Token-at-rest / "is 0600 sufficient?" (the same-user boundary)  ⟶  **scope ceiling, ACCEPTED residual**

The keying material for the HMAC challenge and the Bearer secret are the **same 32-byte token**, stored 0600 (`write_token_file_0600:2499`). On TCP the UDS peer-euid gate is gone (D47); 0600 is the only at-rest boundary.

Who can read it: the **owning user** (0600 = `rw-------`), and root. The challenge therefore earns its keep ONLY against a peer that does **not** already hold the token:
- A **different-user** local process / other-tenant: cannot read the 0600 file, cannot forge the MAC → challenge fails → no Bearer. **Defended.**
- A **non-malicious same-user** process that merely bound the reused port (the stale-port squatter that isn't an attacker): cannot forge the MAC → no Bearer. **Defended** (this is the common real case — protects against accidental Bearer leak).
- A **malicious same-user** process: reads `agent-teams-mcp-http.token` directly off disk and forges any MAC it likes. The challenge is **moot** against it — but so is everything else (it can also just read the Bearer and replay it). This is the **T5 / D47 boundary, explicitly out of scope and accepted.**

**Conclusion: 0600 is sufficient for the boundary the design claims** (same-user trust; defend against accidental leak + other-user peers). It is **not** a defense against a malicious same-user process, **by construction**, and the design correctly does not claim to be. This must be stated as the **security ceiling**, not silently assumed. Captured as Residual R-A below. No change required — but the PLAN/threat-model should keep saying this out loud (it does, §2 T5 + D47).

### A4 — Stale-port reuse, end-to-end (T1/T2/T3)  ⟶  **mitigated by S5 PROVIDED H1 lands**

Walk the canonical stale-port attack: app crashed without removing the port file (no removal on crash while `http_enabled` stayed true — confirmed, removal only on the disabled path `:2682-2684`); OS reassigns the port; sidecar reads the stale port file and dials.

- Discovery checks S1 (port file exists), S2 (registry present), and the MAC challenge S5 run **before** any Bearer.
- If the squatter does NOT hold the token: the challenge MAC mismatches (or the squatter can't answer the challenge shape) → **ABORT, no Bearer.** **Defended** — this is AC-2, the load-bearing squatter test.
- **BUT** the defense is only complete if H1 (same-connection) holds. Per A1, a squatter that appears *after* a legitimate challenge round-trip but *before* the Bearer still wins. So S5 mitigates the *static* stale-port squat (squatter present at challenge time) but **NOT** the *dynamic* one (squatter appears in the inter-request window) until single-connection is mandated.

**Net:** stale-port is mitigated for the case the AC-2 test covers (squatter present from the start), and only fully mitigated once H1 closes the inter-request window. Counts toward H1, not a separate hole.

### A5 — Registry-liveness gap (S2/S4 weaker than advertised)  ⟶  **HOLE (H3, MED — required change, not a gate-blocker)**

The stale-port table leans on **S2 — "live registry present ⇒ app up"** and **S4 — registry freshness**. But `read_registry` (`core/mcp/src/lib.rs:215`) returns `Some` for **any parseable `agent-teams-live.json`**, and verifies **neither** `app_pid` liveness **nor** `updated_at` freshness (both are `Option`, both ignored). A crashed app leaves a perfectly parseable registry on disk. So:

- After a crash, S2 still says "app up" (registry parses) → S2 does **not** abort the HTTP dial. S4 is described as `mtime`-based but the PLAN's discovery (`:296`, "registry present") only checks presence, not freshness.
- This means S2/S4 degrade to **advisory** — they do not catch the crashed-app case they're listed for. The real backstop is S5 (the MAC challenge), which is fine *as a squatter filter* but does nothing to detect "app is simply dead and nothing is listening" (that surfaces as connection-refused → `APP_NOT_RUNNING`, acceptable) — the danger is only when something *else* bound the port (A4/A1).

**Required change (MED):** either (a) make S2 verify the app is actually alive — `kill(app_pid, 0)` (ESRCH ⇒ app-down ⇒ no HTTP dial) and/or `updated_at` freshness within a bounded window — or (b) explicitly **downgrade S2/S4 to "advisory, non-load-bearing"** in the threat model and state that **S5 + H1 (single-connection) are the only load-bearing stale-port defenses.** Do not leave S2/S4 documented as protections they don't deliver. This is defense-in-depth erosion, not a gate-blocker, because S5+H1 carry the security property — but the PLAN must not over-claim.

### A6 — Replay of the challenge  ⟶  **no hole (nonce is client-chosen + fresh)**

The nonce is 32 random bytes chosen by the **client** per dial (PLAN `:262`, `:296`; threat model §3.2). The server's MAC is `HMAC(token, nonce)` — a pure function with no server state. A captured `(nonce, mac)` pair is useless to a squatter: the squatter cannot answer a *new* client nonce without the token, and the client only trusts a MAC over the nonce *it* just generated. There is no replay value because the secret (token) never crosses the wire on the challenge, and the MAC is bound to a fresh client nonce. **No server-side nonce store needed; correctly stateless.** No change required. (One nit folded into H4 below: the client must reject a response whose `mac` is over a *different* nonce — which is automatic since the client recomputes `HMAC(token, its_own_nonce)` and compares; just don't trust an `ok:true` with a missing/short mac.)

### A7 — Downgrade / skip-challenge / weak MAC-field acceptance  ⟶  **HOLE (H4, MED — required change)**

Two downgrade vectors:

- **Server downgrade:** can a squatter make the client *skip* the challenge? No — the client drives the protocol; it always sends the challenge first and aborts on non-200 / mismatch (PLAN step 4, `:153`). The squatter cannot force a skip. Good.
- **Client over-acceptance (the real risk):** the design says "compare `expected_mac` to the response `mac` with `constant_time_eq`" but does **not** explicitly require the response to carry a **present, full-length** mac. A squatter could return `200 {"ok":true}` with **no** `mac`, or `{"ok":true,"mac":""}`, or a truncated mac. If the client's deserialization defaults a missing `mac` to `""` and then `constant_time_eq(expected, "")` is reached, the length short-circuit returns `false` (safe) — **but only if the field is non-optional and the compare is actually invoked.** If `IdentityProof.mac` is modeled as `Option<String>` or the client treats `ok:true` as sufficient, that's an auth-skip.

**Required change (MED):** specify that the client ABORTS unless the response is `200` **AND** `ok == true` **AND** `mac` is present, **exactly 64 hex chars (32 bytes)**, **AND** `constant_time_eq(expected_mac, decoded_mac)` is `true`. The MAC check, not `ok:true`, is the decision. Add a test: `200 {"ok":true}` (no mac), `mac:""`, and a short/over-long mac each ABORT.

### A8 — Loopback MITM / another local user on the wire  ⟶  **no hole**

127.0.0.1 traffic does not leave the host; another machine cannot interpose. Another *local user* cannot read another user's loopback socket data in transit (kernel-enforced). The plaintext (no-TLS) choice is therefore acceptable on loopback (PLAN R5 — must NOT pull a TLS stack). The only "MITM" that matters is the **port-squat** (A1/A4), which is the connection-identity problem H1 addresses — not a wire-tap. **No change required** beyond H1.

### A9 — Validator composition (do the new pieces compose with Host/Origin/Bearer?)  ⟶  **OK once H2 is proven**

The challenge request carries `Host: 127.0.0.1:<port>` (passes `http_host_allowed`) and `Origin: http://127.0.0.1:<port>` (passes `http_origin_allowed`). The challenge branch is inserted **after** Host+Origin (so a rebinding/forged-Host probe is still 403'd before it can even ask for a MAC — good, this preserves Lens A on the challenge path) and **before** Bearer. The composition is correct **provided** H2 proves the non-challenge fall-through still hits Bearer. The mutation request reuses the unchanged Host→Origin→Bearer ordering. **No new hole in composition** — it is gated entirely on H2 being proven non-bypassing.

---

## 2. Holes found (summary)

| ID | Hole | Severity | Gates build? |
|----|------|----------|--------------|
| **H1** | Challenge and Bearer-mutation are NOT required to share one TCP connection → squatter in the inter-request window receives the Bearer (A1). "Same Host/Origin" ≠ same peer. | **BLOCKER (HIGH)** | **YES** |
| **H2** | Read-body-before-Bearer refactor must be PROVEN non-bypassing: buffer-once, cap-before-classify, and a no-Bearer mutation must still 401 (A2). | **BLOCKER-to-prove (HIGH)** | **YES** |
| **H3** | S2/S4 over-claim: `read_registry` never verifies `app_pid` liveness or `updated_at` freshness, so a crashed-app registry still reads "app up" (A5). | MED | No (tighten or downgrade) |
| **H4** | Client must require a present, full-length `mac` and decide on the constant-time MAC match, not on `ok:true` (A7). | MED | No (required change) |

Non-holes confirmed: replay (A6 — stateless nonce, client-chosen), loopback MITM / plaintext (A8), 0600 sufficiency for the claimed boundary (A3 — ceiling, not a hole), validator composition (A9 — gated on H2).

---

## 3. Verdict

### `design-needs-changes-then-build`

The verify-before-send pattern is the right design and is faithfully grounded in the shipped validators — this is **not** a rework. But the design as written has a **real Bearer-exfiltration path (H1)** through the gap between the challenge and the Bearer request, and a **structural auth-ordering change (H2)** that must be proven non-bypassing. Either one is sufficient to withhold `design-sound-build-can-proceed`. The build may proceed **only after** the PLAN text is amended with the required changes below (and those changes are reflected as ACs + tests the §7 checklist will verify).

This is the honest landing: the skeleton is sound; two seams are open. Close them in the spec, then build.

---

## 4. Required changes BEFORE build (must be in the PLAN + ACs, not just prose)

1. **[H1 — BLOCKER] Single-connection mandate.** D51 / §3.3 / PLAN step 5 MUST state that the `identity_challenge` and the subsequent Bearer mutation are sent on **one kept-alive TCP connection**. If that connection drops between request 1 and request 2, the dial **ABORTS** — never reconnect-and-send-Bearer. The HTTP-client choice (PLAN R5) is constrained accordingly: **no connection pooling that could hand the Bearer request a different socket** (pin one `TcpStream`, or hand-roll two-requests-on-one-stream). Add **AC-9**: an integration test where the genuine listener is killed *after* answering the challenge and a squatter binds the freed port → the dial must ABORT and the squatter must NEVER receive an `Authorization` header (the dynamic-squat sibling of AC-2).

2. **[H2 — BLOCKER-to-prove] Body-buffer correctness.** PLAN Task 2 MUST specify: cap-enforce the body BEFORE classify; buffer once; only an exact `identity_challenge{valid 64-hex nonce}` takes the pre-Bearer MAC path; **everything else hits the Bearer gate before `handle_socket_request`.** Add **AC-10**: a valid mutation `SocketRequest` with NO Bearer returns 401 and executes nothing; an over-cap challenge body is rejected pre-classify; a malformed-nonce challenge neither gets a MAC nor bypasses Bearer.

3. **[H4 — MED] Strict MAC-field acceptance.** PLAN step 4 / AC-5 MUST require: ABORT unless `status==200 && ok==true && mac present && mac is exactly 64 hex chars && constant_time_eq(expected, decoded)==true`. The MAC match is the decision, not `ok:true`. Add the negative tests (missing/empty/short/long mac all ABORT).

4. **[H3 — MED] Registry-liveness honesty.** Either tighten S2 to verify `kill(app_pid,0)` liveness and/or `updated_at` freshness (preferred), OR explicitly mark S2/S4 as **advisory, non-load-bearing** in the threat model and state that **S5 + the H1 single-connection mandate are the only load-bearing stale-port defenses.** Do not document S2/S4 as protections they don't deliver.

5. **[correctness, not security — pin in SSOT] HMAC key representation.** The threat model/PLAN say HMAC key = "**hex-decoded** token bytes" (32 bytes) (§3.2 `:149`, PLAN `:266`), but the token is read off disk as a **64-char hex string** (`read_http_token:2584` → `.trim()`). App-server and sidecar-client MUST agree on whether the HMAC key is the 64 ASCII hex chars or the 32 decoded bytes. A mismatch fails **CLOSED** (MACs never match → abort), so it is a **correctness/interop blocker, not a security hole** — but it WILL silently break every dial. Pin one representation in the core/mcp HMAC SSOT helper (Task 1) and add a **known-answer test** both crates share.

---

## 5. Residual risks (documented, accepted under the stated model)

- **R-A — Malicious same-user process (T5 / D47 ceiling).** The HMAC key and the Bearer are the same 0600 secret. A malicious process running **as the same user** reads the token off disk and forges any MAC (and could read the Bearer directly anyway). The challenge does NOT defend against this **by construction**; 0600 is the boundary, euid is gone on TCP (D47). This is the explicit, accepted out-of-scope boundary — keep stating it. Keychain (Task 5, gated on c3/stable signing identity) is the eventual hardening; until then 0600 is the ceiling.
- **R-B — TOCTOU residual even with single-connection (LOW).** Single-connection (H1) collapses the squat window to "the connection the app already proved itself on," which is the strongest achievable on connectionless-identity loopback TCP. A pathological in-kernel race during the single connection's lifetime is not reachable by a same-user squatter (the connection is already established to the proven peer). UDS-preferred (the euid gate) remains the stronger path whenever the socket is up — keep UDS preferred (AC-6).
- **R-C — Plaintext on loopback (LOW, accepted).** No TLS on 127.0.0.1; kernel isolates loopback from other hosts and (for the in-transit bytes) other users. Acceptable; do NOT add a TLS stack (PLAN R5).
- **R-D — Stale port file on crash (LOW, mitigated).** No port-file removal on a crash while `http_enabled` stayed true (`:2682-2684` only fires on the disabled path). Mitigated by S5 + H1; optional hardening is the port-file `{port,pid,boot_id}` enrichment (threat model §4 post-MVP) — not required for GO.

---

## 6. Process note — the gate doc location (NOT a design flaw)

The threat model `.paul/analysis/sidecar-dial-threat-model.md` is **absent from the local working tree** but **PRESENT on the authoritative build base origin/main @ 7c78184** (commit `443ebb7`, verified an ancestor of `7c78184`). The local HEAD (`e130e24`) is the diverged worktree the PLAN frontmatter explicitly flags. So the gate document exists where the build will branch from — its local-tree absence is **noise, not a missing gate.** No action beyond: build off `7c78184` (where both the listener AND the threat model are present), and re-ground the PLAN's line refs at build time (PLAN R6 readiness drift — the threat model audited `ff8e844`, the PLAN grounds `7c78184`; this review grounds `7c78184`).

---

## 7. GO/NO-GO against threat-model §6

Per §6, GO requires: identity challenge implemented both sides with tests; squatter mock NEVER receives the Bearer; stale-port S1/S2/S5 covered; UDS path unchanged; core validators green.

- Squatter NEVER receives Bearer: **NOT YET GUARANTEED** by the design — H1 (dynamic squat) is an open Bearer-exfil path. **Blocks GO.**
- Identity challenge both sides + the read-body refactor: design intent present but H2 (bypass proof) is unmet in spec. **Blocks GO.**
- UDS unchanged + preferred (AC-6): design preserves it; no concern.
- Core validators green / constant_time_eq exposed: correct in design (Task 1).

**Decision: NO-GO until the §4 required changes (H1, H2, H4, H3, HMAC-key SSOT) are written into the PLAN/threat-model and reflected as ACs + the two new tests (AC-9 dynamic-squat, AC-10 no-Bearer-mutation-still-401).** On those amendments the design becomes `design-sound-build-can-proceed`. Resume signal for the operator: re-run this review against the amended PLAN; type `security-approved` only when H1+H2 are closed in text and the new ACs exist.

*Review complete — this document is the build gate. Verdict: design-needs-changes-then-build.*
