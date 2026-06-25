---
title: "Phase-12 sidecar verify-before-send HTTP dial — §7 three-lens MERGE-GATE sign-off"
type: security-signoff
created: 2026-06-25
phase: 12-sidecar-dial
gates: phase-b-sidecar-http-dial
method: post-build three-lens adversarial review (A transport / B identity-proof / C stale-port+UDS / D completeness) over the BUILT code
reviewed-pr: 236
reviewed-rev: agent-teams/p12-dial-build @ 1537206 (df6d4ed Tasks 0+2 + 1537206 Tasks 3+4)
gate-doc: .paul/analysis/sidecar-dial-security-review.md
threat-model: .paul/analysis/sidecar-dial-threat-model.md  (§6 GO/NO-GO, §7 checklist)
status: GO (merge-gate cleared)
---

# §7 three-lens MERGE-GATE sign-off — PR #236 (verify-before-send HTTP dial)

This is the **§7 post-build three-lens security review** required by the threat model §6
GO/NO-GO recommendation (`.paul/analysis/sidecar-dial-threat-model.md:240-256, 260-297`).
It covers the code **actually built** on branch `agent-teams/p12-dial-build` and proposed in
**PR #236** — the two feature commits:

- `df6d4ed` — `feat(p12): identity_challenge wire types + app-side verify-before-send handler (Tasks 0+2)`
- `1537206` — `feat(p12): sidecar dial_http_op (H1 single-connection) + transport selector + squat tests (Tasks 3+4)`

The threat model (audited at `main @ ff8e844`, "sidecar dial NOT implemented") returned
**NO-GO** until the identity challenge existed on **both** sides with tests, squatter-never-
gets-Bearer integration coverage, stale-port behaviors, and a signed three-lens review. PR
#236 builds all of it. This document is that review.

**Diff surface reviewed** (`git diff main..agent-teams/p12-dial-build --stat`):

```
 agent-teams-mcp/src/main.rs         |  28 +-
 agent-teams-mcp/src/phase_b.rs      |  33 ++   (dial_selected transport selector)
 agent-teams-mcp/src/phase_b/http.rs | 706 ++   (NEW — dial_http_op, http_post, read_response, tests)
 app/src-tauri/src/lib.rs            | 400 +++   (classify_http_request + identity_challenge branch + tests)
 core/mcp/src/lib.rs                 |  36 ++   (compute/verify_challenge_mac, IdentityProof, constant_time_eq made pub)
```

`core/mcp/src/lib.rs` is **purely additive** — `git diff` shows **0 removed lines**
(`grep -c '^-[^-]'` ⇒ 0); no existing validator was altered. `agent-teams-mcp/src/phase_b/
socket.rs` (UDS) is **byte-for-byte unchanged** — its diff is **empty**.

---

## 1. Verdict at a glance

| Lens | Scope | CRIT/HIGH | Verdict |
|------|-------|-----------|---------|
| A | Transport / network gates (host/origin/binding) | 0 | **GO** |
| B | Identity proof / no-Bearer-leak (verify-before-send) | 0 | **GO** |
| C | Stale-port / fail-closed / UDS-no-regression | 0 | **GO** |
| D | Completeness / no-bypass / hygiene | 0 | **GO** (concerns: 1 MED process/doc finding, non-code) |

**Aggregate: 0 CRITICAL, 0 HIGH.** All four lenses cleared the §6 "no HIGH/CRITICAL,
LOW residuals documented" bar. The single MED finding (D) is a **stale-PLAN-doc / gate-
provenance** issue, not a code-execution path — addressed in §6 below.

---

## 2. Per-lens findings

### Lens A — Transport / network gates (host/origin/binding surface) — **GO**

**Attacked:** Host rebinding against the new pre-Bearer challenge branch (`localhost:<port>`,
bare hostname, missing-port, missing Host header); Origin prefix/userinfo bypass
(`127.0.0.1.evil.com`, `127.0.0.1@evil.com`); Bearer-on-challenge leak; non-loopback bind/
connect (grep of every `TcpStream::connect`/`TcpListener::bind`/`Server::http`); gate-order
skip on the challenge branch; port-0, second-serve, dynamic inter-request rebind.

**Passed (grounded):**
- `classify_http_request` runs **method → host → origin → over-cap → identity_challenge →
  Bearer** (`app/src-tauri/src/lib.rs:12737-12820`). Host and Origin are checked **before**
  the challenge branch and before any token read — confirmed at `lib.rs:12750-12758`.
- `http_host_allowed` is **exact-equality** on `127.0.0.1:<bound_port>`
  (`core/mcp/src/lib.rs:736`); `http_origin_allowed` is equality + `@`/userinfo reject, **not**
  `starts_with` (`core/mcp/src/lib.rs:753`). `forged_host_challenge_is_403` confirms a forged
  Host is 403'd **before** the MAC path.
- The challenge request carries `bearer=None` — the sidecar's `http_post` for the challenge
  attaches **no** `Authorization` (`agent-teams-mcp/src/phase_b/http.rs`, challenge call);
  `Authorization` is written exactly once, at `http.rs:279`, only on the post-verify mutation.
- All sockets are hardcoded loopback: the dial builds `SocketAddr` `127.0.0.1` (no DNS) at
  `http.rs:172` (`TcpStream::connect_timeout`); the app listener binds `127.0.0.1:0`. Port `0`
  is refused pre-connect (`http.rs:95`).

**Residual (LOW, accepted) — R-H2-comment:** `app/src-tauri/src/lib.rs:12655-12668`. The body
is buffered (bounded `take(HTTP_MAX_BODY_BYTES + 1)`, 64 KiB+1) **before** `classify_http_
request` runs Host/Origin. The comment at `:12659-12661` claims the read happens only "AFTER
the cheap method/host/origin checks pass," which the code self-corrects two lines later ("but
reading here is bounded regardless, so it is safe to read first and classify after"). A
forged-Host probe thus triggers a **hard-capped ≤64 KiB+1 same-user loopback read** before its
403. **Not a transport bypass or DoS:** no token is read and no MAC/dispatch occurs for a
forged host; the read is read-once and bounded. Hygiene only. Verdict unaffected.

### Lens B — Identity proof / no-Bearer-leak (verify-before-send end-to-end) — **GO**

**Attacked:** H1 (force request 2's Bearer onto a different socket via pool/reconnect); H1
dynamic squat (kill genuine listener after challenge, rebind freed port before req 2); H2
(well-formed mutation with no Bearer reaching the handler); challenge/mutation type-collision;
AC-5 (`ok:true` + bogus/short/missing MAC); AC-2 static squat; AC-1 (Bearer on challenge);
over-cap pre-auth OOM; malformed-nonce earning a MAC or bypass; alternate eager-Bearer write
paths; secret leakage in proof/error strings; same-user HMAC oracle.

**Passed (grounded):**
- **One connection, no reconnect (H1):** `dial_http_op` opens a single `TcpStream`
  (`http.rs:172`) and reuses `&mut stream` for the challenge **and** the mutation
  (`http.rs:161-242`). A broken stream on the mutation write/read maps to `Err` → **abort**;
  there is **no** reconnect path that could re-send the Bearer. `ac1_happy_path_..._one_stream`
  (`http.rs:478`) asserts the single-stream property.
- **Dynamic squat (AC-9):** the established 4-tuple routes the kept-alive write to the dead
  connection, not a freshly-bound squatter; `ac9_dynamic_squat_inter_request_window_never_
  leaks_bearer` (`http.rs:564`) passes and asserts the squatter saw **zero** `Authorization`.
- **Static squat (AC-2):** `ac2_static_squat_never_receives_bearer` (`http.rs:518`) — squatter
  answers with a wrong MAC (`'0'*64`), `verify_challenge_mac` fails, dial aborts before any
  Bearer; the real request-parser capture shows no auth header.
- **No-Bearer mutation (H2/AC-10):** `classify_http_request` routes only `op ==
  identity_challenge` to the pre-Bearer branch; a mutation falls to the Bearer gate
  (`lib.rs:12800-12810`) → 401. Only `HttpGateDecision::Dispatch` reaches `handle_socket_
  request`, and `Dispatch` is unreachable without passing Bearer. `ac10_no_bearer_mutation_is_
  401_and_executes_nothing` passes.
- **Type-disjointness:** the challenge branch is terminal — it returns `ChallengeProof` or
  `Reject`, **never** `Dispatch` (`lib.rs:12773-12798`). `identity_challenge` is **not** a
  `SocketRequest` variant; it is recognized by raw JSON `op`, so the challenge and mutation
  sets are disjoint.
- **MAC verification (AC-5):** the dial decides on `verify_challenge_mac` (`http.rs:217`) and
  ignores `proof.ok`. `verify_challenge_mac` (`core/mcp/src/lib.rs:935`) is **64-hex-strict
  before** the compare and constant-time via `constant_time_eq` (`core/mcp/src/lib.rs:827`).
  `IdentityProof.mac` is a non-Option `String`, so an absent `mac` fails parse → abort.

**Residuals (LOW, accepted):** the R-H2-comment ordering note above (same root); and an
AC-10 **spec-vs-impl wording** gap (`lib.rs:12795`) — the AC gherkin says a malformed-nonce
challenge "falls through to the Bearer gate," but the impl returns a **terminal 400**, which
is strictly **safer** (never dispatches) and still meets the required outcome ("neither a MAC
nor a Bearer bypass"). No code change required.

### Lens C — Stale-port / fail-closed / UDS-no-regression — **GO**

**Attacked:** UDS regression (diff of `phase_b/socket.rs`); static stale-port squatter Bearer-
exfil; dynamic inter-request squat; fail-open discovery (`http_enabled=false`,
`allow_mutations=false`, empty token, 0644-loose token, missing/corrupt/zero port);
registry-absent fail-open; squatter response OOM/hang; transport-downgrade (force HTTP when UDS
down + HTTP disabled); core validator regression; app-side gate-order bypass.

**Passed (grounded):**
- **UDS unchanged + preferred:** `git diff main..agent-teams/p12-dial-build -- agent-teams-mcp/
  src/phase_b/socket.rs` is **empty**. `dial_selected` (`phase_b.rs:90`) probes
  `UnixStream::connect` **first** (`phase_b.rs:97`) and uses the unchanged `socket::dial_op` on
  success; `http::dial_http_op` (`phase_b.rs:105`) is reached **only** when UDS is absent.
- **Squatter never gets Bearer:** AC-2 + AC-9 tests pass (re-run, see §4).
- **Fail-closed discovery:** `discover` refuses (no TCP) on each negative gate
  (`http.rs:61-129`): disabled HTTP/mutations, empty/loose-perm token, missing/corrupt/zero
  port. Response reads are bounded by `HTTP_MAX_RESPONSE_BYTES` (256 KiB, `http.rs:43`) on
  headers and Content-Length, with connect/read timeouts (`http.rs:172,179`).
- **Core validators green, unchanged:** `bearer_token_matches`, `constant_time_eq`,
  `http_host_allowed`, `http_origin_allowed`, `read_mcp_config` bodies are byte-identical
  (0 removed lines); `constant_time_eq` is now `pub` (`core/mcp/src/lib.rs:827`), body unchanged.

**Residual (LOW, accepted) — R-D stale-port-file (AC-6 wording):** `http.rs:61-102`
(`discover`) never calls `read_registry`, so AC-6's literal clause "live registry absent (app-
down) ⇒ refuse WITHOUT an HTTP dial" is **not** implemented as written. **Exploit ceiling:**
app crashes leaving a stale port file; a same-user squatter binds the freed port;
`discover` passes and the sidecar POSTs the identity_challenge (Host/Origin + a fresh **public
nonce**, **no** Authorization). The squatter cannot forge the MAC (lacks the 0600 token) →
`verify_challenge_mac` fails → dial **aborts**. **Only the public nonce — never the Bearer —
reaches the squatter.** This is a spec-text gap, not a regression: the design deliberately
downgraded S2/S4 to advisory (threat-model §4 / PLAN H3) and relies on **connect-refused + S5
(MAC verify)** as the load-bearing pair. Accepted; optional `kill(pid,0)` hardening noted
(PLAN H3), not required for GO.

### Lens D — Completeness / no-bypass / hygiene — **GO** (1 MED, non-code)

**Attacked:** mutation smuggled through the challenge branch (op spoofing); no-Bearer mutation
executing anything; over-cap pre-auth OOM; malformed-nonce bypass; static + dynamic squat;
forged/missing/empty/short/over-long/non-hex MAC; timing oracle / `==` on MAC bytes; duplicated
HMAC/CT compare in the sidecar; secret logging; eager Bearer-first dial; `identity_challenge`
as a routed `SocketRequest`; default (no-feature) build pulling in the dial surface; fail-closed
discovery.

**Passed (grounded):**
- **Single HMAC SSOT:** grep finds **no** `constant_time_eq`/`compute_challenge_mac`/
  `verify_challenge_mac`/`Hmac`/`sha2` in `agent-teams-mcp/src` — the sidecar imports only the
  core SSOT (`http.rs:33`). No divergent compare.
- **No secret logging:** `http.rs` and the app handler region log only an I/O-error string and
  the bound port — token/nonce/Bearer/MAC never logged.
- **Default build clean:** the dial/mutation surface is reachable only via the
  `phase-b-mutations`-gated tools.

**Finding (MED, process / gate-provenance) — F-D1:** `.paul/phases/12-sidecar-dial/
12-01-PLAN.md` is **stale relative to the shipped PR**. It still marks Tasks 2-4 (app
`identity_challenge` handler [H2], sidecar `dial_http_op` + transport selector [H1], squatter
integration tests) as "GATED — NOT built until re-review" and lists only `core/mcp` in
`files_modified`, yet PR #236 builds all of them (`app/src-tauri/src/lib.rs` +400, `agent-
teams-mcp/src/phase_b/http.rs` 706 new lines, `dial_selected`, AC-2/AC-9/AC-10 tests), and no
`12-01-SUMMARY.md` was produced though the PLAN's `<output>` requires one. **Risk:** a human
merger trusting the PLAN's task statuses could approve believing only the inert HMAC primitive
shipped, never confirming the blocking re-review actually rendered "design-sound, build-can-
proceed" before the H1/H2 listener/dial surface was authored. **This is a process/under-review
risk, not a code path.** The code itself is sound and fully tested.

**Disposition of F-D1:** This sign-off **is** the §7 three-lens re-review the PLAN gated on,
performed over the built code with passing tests — it supplies the missing "design-sound-build-
can-proceed" verdict. Recommended **doc reconciliation before merge** (non-blocking for the
security verdict): flip Tasks 2-4 to BUILT in `12-01-PLAN.md`, extend `files_modified` to
`app/src-tauri/src/lib.rs` + `agent-teams-mcp/*`, link this doc as the completed re-review, and
write `12-01-SUMMARY.md`. The human merger should explicitly confirm this re-review happened.

---

## 3. §6 GO-criteria → BLOCKER status map

Every BLOCKER from the threat model §6 GO list and §7 lens checklist, mapped to its status
with evidence on the built code.

| # | BLOCKER (§6 / §7) | Status | Evidence (file:line / test) |
|---|-------------------|--------|------------------------------|
| 1 | Identity challenge implemented **app-side** (pre-Bearer, after Host/Origin) | **GREEN** | `classify_http_request` challenge branch `app/src-tauri/src/lib.rs:12773-12798`; order method→host→origin→cap→challenge→Bearer `:12737-12820` |
| 2 | Identity challenge implemented **sidecar-side** | **GREEN** | `dial_http_op` `agent-teams-mcp/src/phase_b/http.rs:161-242` (challenge → verify → Bearer, one stream) |
| 3 | Identity-challenge **tests** both sides | **GREEN** | app `http_token_tests` (10 passed) incl. `ac4_...`, `forged_host_challenge_is_403`; sidecar `http` tests (8 passed) incl. `ac1_...one_stream` |
| 4 | Squatter **NEVER** receives Bearer — **static** (AC-2) | **GREEN** | `ac2_static_squat_never_receives_bearer` `http.rs:518` (asserts `!saw_auth`) |
| 5 | Squatter **NEVER** receives Bearer — **dynamic** (AC-9 / H1) | **GREEN** | `ac9_dynamic_squat_inter_request_window_never_leaks_bearer` `http.rs:564` (kept-alive stream drop → abort, zero auth) |
| 6 | No-Bearer mutation **401s, executes nothing** (AC-10 / H2) | **GREEN** | `ac10_no_bearer_mutation_is_401_and_executes_nothing`; Bearer gate `lib.rs:12800-12810`; only `Dispatch` touches handler |
| 7 | S1 — port-file-present-iff-HTTP / fail-closed discovery | **GREEN** | `discover` refuses pre-connect on missing/zero/corrupt port + disabled config `http.rs:61-129` |
| 8 | S5 — challenge MAC verify **mandatory** (strongest signal) | **GREEN** | `verify_challenge_mac` 64-hex-strict + constant-time `core/mcp/src/lib.rs:935-953`; dial gates on it `http.rs:217` |
| 9 | H1 — Bearer cannot reach a 2nd/wrong socket | **GREEN** | single `TcpStream`, reused `&mut stream`, no reconnect `http.rs:161-242`; AC-9 |
| 10 | H2 — challenge body cannot execute a mutation | **GREEN** | challenge branch terminal (`ChallengeProof`/`Reject`, never `Dispatch`) `lib.rs:12773-12798`; not a `SocketRequest` variant |
| 11 | Bearer **not** sent on challenge (AC-1) | **GREEN** | challenge `http_post` `bearer=None`; sole `Authorization` write `http.rs:279` post-verify; `ac1` asserts no auth on challenge |
| 12 | MAC compared constant-time (no `==`) | **GREEN** | `constant_time_eq` XOR-accumulate `core/mcp/src/lib.rs:827`, used by `verify_challenge_mac:952` and `bearer_token_matches` |
| 13 | Empty / loose-perm token ⇒ refuse | **GREEN** | `discover` rejects empty + non-0600 token `http.rs:61-129`; app `compute_challenge_mac` returns None on empty token |
| 14 | Over-cap body ⇒ reject pre-classify (no pre-auth OOM) | **GREEN** | `take(HTTP_MAX_BODY_BYTES+1)` then `len > cap ⇒ 413` `lib.rs:12663-12668, 12765-12767`; `ac10_over_cap_body_rejected_pre_classify` |
| 15 | Loopback-only bind/connect, no DNS | **GREEN** | dial `SocketAddr 127.0.0.1` `http.rs:172`; listener `127.0.0.1:0`; grep clean of `0.0.0.0`/`::`/hostname |
| 16 | **UDS path unchanged**, additive fallback | **GREEN** | `phase_b/socket.rs` diff **empty** (byte-for-byte) |
| 17 | **UDS preferred** when socket present | **GREEN** | `dial_selected` probes `UnixStream::connect` first `phase_b.rs:90-105`; HTTP only on UDS-absent |
| 18 | Core validator tests **green** + purely additive | **GREEN** | `core/mcp` 0 removed lines; `cargo test -p agent-teams-core` ⇒ 48 passed |
| 19 | Gate order for mutations preserved (POST→Host→Origin→Bearer→body) | **GREEN** | `classify_http_request` `lib.rs:12747-12810` |
| 20 | No second/duplicate HMAC or CT compare in sidecar | **GREEN** | grep: no `Hmac`/`sha2`/local `constant_time_eq` in `agent-teams-mcp/src`; imports core SSOT `http.rs:33` |

**All 20 BLOCKERs GREEN.** §6 NO-GO conditions are cleared.

---

## 4. Test evidence (re-run this review)

Re-run on `agent-teams/p12-dial-build @ 1537206`:

| Suite | Command | Result |
|-------|---------|--------|
| Sidecar HTTP dial (AC-1/2/9 + discovery) | `cargo test -p agent-teams-mcp --features phase-b-mutations http` | **8 passed**, 20 filtered |
| Core SSOT (MAC, CT compare, host/origin) | `cargo test -p agent-teams-core` | **48 passed** (2 suites) |
| App identity_challenge handler (AC-4/10 + forged-host) | `cargo test --lib http_token_tests` (from `app/src-tauri`) | **10 passed**, 240 filtered |

---

## 5. Accepted LOW residuals (documented & accepted)

These match the threat-model's same-user trust ceiling (§2 T5, §4) and are **accepted**, not
fixed by verify-before-send:

- **R-A — malicious same-user process.** Loopback is not user-scoped; the 0600 token is
  readable by the same uid (`T5`). A same-user attacker can read the token directly and adds
  no new capability via the dial (the HMAC oracle is only reachable while the genuine app holds
  the port — a squatter cannot bind it). **Accepted ceiling.**
- **R-B — TOCTOU between port-read and connect (T3).** Mitigated by ephemeral ports + connect-
  refused + the mandatory S5 MAC verify; a squatter winning the race still cannot forge the MAC
  and never receives the Bearer (AC-9 proves this). **Accepted; residual is "public nonce only."**
- **R-D — stale port file (T2 / AC-6 wording).** `discover` does not read the registry, so a
  crashed-app + freed-port squatter receives the **public nonce challenge** (no secret) before
  the S5 MAC verify aborts the dial. Spec-text gap, not a Bearer-exfil or regression
  (Lens C). **Accepted; optional `kill(pid,0)` hardening deferred (PLAN H3).**
- **R-H2-comment — pre-auth bounded read + misleading comment** (`lib.rs:12655-12668`). A
  forged-Host probe triggers a hard-capped ≤64 KiB+1 same-user loopback read before its 403; no
  secret exposed, read-once, bounded. Hygiene; **accepted**, optional comment/ordering fix noted.

---

## 6. Pre-merge doc reconciliation (recommended, non-blocking)

The MED finding **F-D1** is a documentation/gate-provenance issue, not a code defect. Before
or at merge, reconcile `.paul/phases/12-sidecar-dial/12-01-PLAN.md`: flip Tasks 2-4 to BUILT,
update `files_modified`, link **this** sign-off as the completed §7 re-review, and add
`12-01-SUMMARY.md`. The human merger should confirm the re-review (this doc) is the verdict
that unblocked the H1/H2 build. This does **not** gate the security verdict — the code is
sound and fully tested.

---

## 7. GATE VERDICT

> ### **GO** — the operator MAY merge PR #236.
>
> 0 CRITICAL, 0 HIGH across all four lenses. All 20 §6/§7 BLOCKERs GREEN. The identity
> challenge exists on both sides with passing tests; the squatter NEVER receives the Bearer
> (AC-2 static + AC-9 dynamic, proven by header-capture); a no-Bearer mutation 401s and
> executes nothing (AC-10); S1/S5 + H1/H2 are covered; the UDS path is byte-for-byte unchanged
> and preferred; the core validators are green and purely additive. Residuals are LOW and
> documented (R-A / R-B / R-D / R-H2-comment); the lone MED is a stale-PLAN doc, reconciled in
> §6 with no code change.

### SEPARATE operator-readiness caveat (gates merge **timing**, not the security verdict)

This sign-off clears the **security merge-gate** for PR #236. It does **not** clear the
broader operator-readiness gate that still governs *when* the merge actually lands: the
outstanding **Phase 08 SB1 + Phase 09 Tier-A GUI-verify** owed on the same train must complete
before the operator merges, per the remaining-phases handoff. Security: **GO**. Merge timing:
**hold for Phase 08 SB1 + 09 Tier-A GUI-verify.**

---

*§7 three-lens review complete. Reviewers: Lens A (transport), Lens B (identity-proof), Lens C
(stale-port/UDS), Lens D (completeness). Aggregate 0 CRIT / 0 HIGH → GO.*
