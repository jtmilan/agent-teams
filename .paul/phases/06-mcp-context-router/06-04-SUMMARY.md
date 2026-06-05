---
phase: 06-mcp-context-router
plan: 04
subsystem: mcp
tags: [loopback-http, bearer, tiny_http, getrandom, security, phase-b, dns-rebinding, constant-time]
requires:
  - phase: 06-02
    provides: the euid+capability-gated Unix-socket mutation seam + handle_socket_request (the transport-agnostic handler this reuses)
  - phase: 06-03
    provides: the Context Router ops (orchestrate/broadcast/handoff) the HTTP transport also reaches through the same handler
provides:
  - opt-in loopback-HTTP + Bearer transport into the existing handle_socket_request (second transport, no new mutation/write path)
  - core/mcp pure validators (http_host_allowed / http_origin_allowed / bearer_token_matches constant-time) + McpConfig.http_enabled + token/port path helpers
  - 0600 token-at-rest store + 127.0.0.1:0 listener + Settings UI toggle
affects: [phase-b-sidecar-dial, daemon-08, keychain-hardening]
tech-stack:
  added: [tiny_http 0.12, getrandom 0.2]
  patterns: ["loopback HTTP as a second transport into one shared handler", "0600-file token-at-rest = same-user gate on TCP (euid gone)", "auth-before-route gate order", "hand-rolled constant-time compare in core (no dep)"]
key-files:
  created: []
  modified: [core/mcp/src/lib.rs, app/src-tauri/src/lib.rs, app/src-tauri/Cargo.toml, app/src/main.js]
key-decisions:
  - "0600-file token, NOT Keychain — Keychain ACLs key on the churning ad-hoc code identity (D47)"
  - "Bearer + Origin/Host ARE the gate on TCP (euid replacement), not belt-and-suspenders"
  - "Both gates default OFF (http_enabled AND allow_mutations) → default install reaches nothing"
patterns-established:
  - "Reuse the one transport-agnostic handler; add transports, never second write paths"
  - "Adversarial security review = 3 independent lenses (rebinding / at-rest / fail-closed) before an auth merge"
duration: ~1 session
started: 2026-06-04
completed: 2026-06-04
---

# Phase 06 Plan 04: Phase B loopback-HTTP transport Summary

**Opt-in loopback-HTTP + Bearer transport (PRD §14 Phase B's deferred HTTP half) into the EXISTING `handle_socket_request` — shipped in v0.4.1, both gates default OFF, 3 adversarial security lenses all PASS.**

> **Provenance:** the deferred HTTP half of 06-02 (D38). Built this session on the **operator's explicit authorization** via a reviewed 6-agent workflow (core → app ∥ frontend → 3 security lenses), not a separate `/paul:plan` cycle. Opened as draft PR #62, merged on operator sign-off (`8dbbe90` → `dc5620c`), released as **v0.4.1** (`81a24b8`).

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: HTTP is a second transport into the SAME handler (no second write path) | Pass | `serve_http_request` → `handle_socket_request` (the 06-02 capability-gated handler); validators imported from core |
| AC-2: Bind 127.0.0.1 ONLY, ephemeral port → sibling file | Pass | `tiny_http::Server::http("127.0.0.1:0")`; bound port → `http_port_path` + AppState |
| AC-3: Auth BEFORE route; fail-closed | Pass | gate order POST(405)→Host(403)→Origin(403)→Bearer(401, before body read)→64KiB body→parse(400)→handler |
| AC-4: Token-at-rest readable only by same user | Pass | 0600 file (sibling of state_root), written 0600 from first byte (unlink-first, order-independent); never logged |
| AC-5: Anti-DNS-rebinding | Pass | exact Host `127.0.0.1:<bound_port>`; Origin exact-host loopback only (rejects `http://127.0.0.1.evil.com`, userinfo tricks) |
| AC-6: Both gates default OFF | Pass | `http_enabled` (binds listener) AND `allow_mutations` (gates mutating ops) both default false |
| AC-7: Gates green | Pass | core 21 · app lib 54 (1 ignored) · http_token 3 · app+sidecar build · clippy clean on new code · node ✓ |

## Adversarial Security Review (3 independent lenses — all PASS, zero critical/high)

| Lens | Verdict | Residual (all LOW, not boundary breaks) |
|------|---------|------------------------------------------|
| Origin/Host/bind/DNS-rebinding | PASS | Origin also accepts localhost/None (token-gated) |
| Bearer + at-rest secrecy (the real same-user gate on TCP) | PASS (tests run) | regenerate write-ordering window — **fixed** (unlink-first); port file 0644 (port not secret) |
| Auth-before-route / fail-closed / double-gate / deps | PASS | no header-read idle timeout → same-user local DoS of the opt-in listener (not a bypass) |

## Files Modified

| File | Change | Purpose |
|------|--------|---------|
| `core/mcp/src/lib.rs` | Modified | `McpConfig.http_enabled`; `http_token_path`/`http_port_path`; pure validators `http_host_allowed`/`http_origin_allowed`/`bearer_token_matches` (hand-rolled constant-time, no dep); 6 new tests (21 total) |
| `app/src-tauri/src/lib.rs` | Modified | 0600 token store (getrandom 32B→64hex, unlink-first 0600); `spawn_http_listener` (127.0.0.1:0, gated, std thread); `serve_http_request` gate order; 4 Tauri cmds; `AppState.http_port` |
| `app/src-tauri/Cargo.toml` | Modified | + `tiny_http 0.12`, `getrandom 0.2` |
| `app/src/main.js` | Modified | Settings overlay "MCP loopback HTTP (advanced)" — toggle/status/token reveal-copy-regenerate/warning; token via textContent, masked, never logged |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| **D47** — 0600-file token, NOT Keychain | Keychain ACLs key on code identity; the ad-hoc-signed app churns identity per build → Keychain reads would prompt/fail. On TCP the euid gate is gone, so the **0600 token-at-rest IS the new same-user boundary**. | Deterministic same-user-only token; Keychain hardening deferred (ties to a stable signing identity — the c3 work) |
| Bearer + Origin/Host are the gate (not extra layers) | Loopback TCP is not user-scoped; macOS gives no clean TCP peer-cred | Designed/reviewed them AS the gate; constant-time compare, fail-closed |

## Deviations from Plan

- **0600 file instead of the Keychain Bearer named in D38** — deliberate (D47 above); the advisor-confirmed simplest-correct store given the ad-hoc identity churn.
- **Sidecar HTTP dial DEFERRED** — a curl-testable listener is enough to review the security core; the dial client is more attack surface for the same threat model (must verify it's talking to OUR listener before sending the Bearer). Land after a security review.

## Deferred Items

- Sidecar HTTP **dial** client (cur2 follow-on); Keychain storage (needs stable signing identity); Model-A approval-token blocklist (`normalize_input` single-line/control-char gate remains the protection); header-read idle timeout on the opt-in listener.

## Next Phase Readiness

**Ready:** v2 Context Router is reachable over both UDS and loopback HTTP (opt-in). The transport pattern + the 06-02 socket are the control-plane the **Phase 08 daemon** (D45) will role-invert onto.
**Concerns:** the deferred sidecar dial must verify listener identity before sending the Bearer (stale-port caveat).
**Blockers:** None.

---
*Phase: 06-mcp-context-router, Plan: 04 (operator-authorized HTTP follow-on to 06-02/D38)*
*Completed: 2026-06-04 — shipped v0.4.1*
