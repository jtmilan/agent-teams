# Phase 12 — Sidecar verify-before-send HTTP dial — SUMMARY

*Loop closed 2026-06-25. PLAN: `12-01-PLAN.md` (D51). Built on `agent-teams/p12-dial-build` → **PR #236**. Security gate: re-review `12-02-SECURITY-REREVIEW.md` (GO) → build → §7 three-lens sign-off `12-03-S7-SECURITY-SIGNOFF.md` (GO).*

## What was built

The gated Tasks 2–4 (the H1/H2 listener/dial surface). Task 1 (the pure HMAC SSOT primitive) had already landed on main via #118 and was **reused**, not reimplemented. Task 5 (Keychain) stays deferred under D47.

| Task | Surface | Result |
|------|---------|--------|
| **0** (wire) | `core/mcp` — `IdentityChallenge{nonce}` / `IdentityProof{ok,mac}` (mac a **non-optional String** → absent mac hits the strict 64-hex reject, never a bypass). Transport types, NOT a `SocketRequest` variant. | done |
| **2** (app, H2) | `serve_http_request` `identity_challenge` branch **after Host+Origin, before Bearer**: cap-before-classify (over-cap → 413), buffer-once, only an exact valid-64-hex challenge gets a core-SSOT MAC; everything else falls through to the unchanged Bearer gate before `handle_socket_request`. Refactored into a pure `classify_http_request` so AC-4/AC-10 unit-test without an `AppHandle`. | done |
| **3** (sidecar, H1) | `agent-teams-mcp/src/phase_b/http.rs` `dial_http_op`: discovery gates (http_enabled + allow_mutations + 0600 token + u16 port; S1/S5 load-bearing, S2/S4 advisory) → **ONE kept-alive `TcpStream`** for challenge+Bearer → `verify_challenge_mac` (MAC-match is the decision, 64-hex strict, constant-time) → ABORT on mismatch/non-200/**dropped-stream, never reconnect-and-Bearer**. Hand-rolled minimal HTTP/1.1, no TLS/async/pooling, 127.0.0.1 only. Selector `dial_selected`: UDS preferred (byte-for-byte unchanged), HTTP additive fallback, else APP_NOT_RUNNING. | done |
| **4** (tests) | AC-2 static squat + **AC-9 dynamic squat** (load-bearing H1 pair) + AC-10 no-bypass + happy path. | done |

## Acceptance criteria

AC-1..AC-10 all GREEN (see `12-03-S7-SECURITY-SIGNOFF.md` for the lens-by-lens evidence). Load-bearing pair — AC-2 (`ac2_static_squat_never_receives_bearer`) + AC-9 (`ac9_dynamic_squat_inter_request_window_never_leaks_bearer`) — assert the squatter captures **zero** `Authorization` headers. AC-10 (`ac10_no_bearer_mutation_is_401_and_executes_nothing` + over-cap + malformed-nonce) proves the H2 read-body-before-Bearer is non-bypassing.

## Verification

- `cargo test --workspace` → 297 passed / 0 failed; `agent-teams-mcp --features phase-b-mutations` → 28 passed (AC-2 + AC-9); `app` (excluded from workspace) AC-10 → 3 passed.
- **UDS `socket.rs` byte-for-byte unchanged** — no regression; new dial is a separate file.
- Build process: 1 implementer → 7-lens adversarial security panel (0 HIGH/MED) → gate. Merge-gate: §7 three-lens audit (Lens A/B/C/D) → **GO**, 0 CRITICAL/0 HIGH, 20 §6/§7 blockers GREEN.

## Decisions / deviations

- HTTP client hand-rolled (minimal HTTP/1.1 over one `TcpStream`) to satisfy H1 single-connection without a pooling client or TLS/async dep.
- Scoped to three crates (core/mcp · app · agent-teams-mcp). A pre-existing clippy-1.95 toolchain-drift cleanup (daemon/memory/state-adapter/supervisor) was deliberately **excluded** to keep the security diff minimal — it fires on `main` too and warrants its own PR.
- `hmac`/`sha2`/`hex` dep-add (landed with #118) remains **provisional** pending the dep-lean ruling.

## Accepted residuals (documented, under the stated model)

- **R-A** — malicious same-user process reads the 0600 token directly (T5/D47 ceiling; euid gone on TCP). Accepted; Keychain (D47, gated on c3) is the eventual hardening.
- **R-B** — TOCTOU residual even with single-connection; collapsed to the already-proven connection (strongest achievable on connectionless-identity loopback TCP).
- **R-D** — stale port file on crash; mitigated by S5 + H1; a squatter receives only the public nonce, never the Bearer.

## Deferred / still owed (NOT in this loop)

- **Merge timing** is gated on the operator runtime-verifying **Phase 08 SB1 + Phase 09 Tier A** (hands-on GUI) — a sequencing/readiness caveat, not a build dependency. The security verdict itself is GO.
- **CI gap:** the `app` crate is excluded from the workspace, so `cargo test --workspace` does not exercise AC-10 — wire `cargo test -p app` into the gate.
- **Task 5 (Keychain)** — deferred under D47, gated on a stable signing identity (c3).
