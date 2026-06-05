# Release v0.4.1 — Phase B loopback-HTTP transport

**Tag:** v0.4.1 (Latest) · **Cut from:** main (Phase B merged) · **Artifact:** unsigned ad-hoc arm64 `.dmg` (D17)
**Date:** 2026-06-04

---

## Headline

**v0.4.1 ships PRD §14 Phase B's deferred HTTP half** — the opt-in loopback-HTTP + Bearer transport — on top of v0.4.0's Context Router. Built on a draft branch (PR #62), security-reviewed by 3 independent adversarial lenses (all PASS, zero critical/high), and **merged on the operator's explicit sign-off** (the operator accepted the automated 3-lens review in lieu of a separately-recorded live exercise).

**Both gates default OFF — a default install reaches nothing:**
- `http_enabled` (new `McpConfig` field, default `false`) — the HTTP listener BINDS only when true.
- `allow_mutations` (unchanged, default `false`) — still gates every mutating op inside `handle_socket_request`.

## What landed (PR #62, `8dbbe90` → merge `dc5620c`)

A second transport into the **existing** `handle_socket_request` (the same capability-gated handler the 06-02 Unix socket uses) — no new mutation logic, no second write path.

- **core/mcp** (pure, 21 tests): `http_host_allowed` (exact `127.0.0.1:<bound_port>`), `http_origin_allowed` (exact-host loopback only → rejects `http://127.0.0.1.evil.com` rebinding), `bearer_token_matches` (hand-rolled **constant-time** compare; empty-expected → false) + token/port path helpers + the `http_enabled` field.
- **app**: **0600 token file** sibling of `state_root` (deliberately NOT Keychain — Keychain ACLs key on the churning ad-hoc code identity; deferred), written 0600 from the first byte (unlink-first, order-independent). `spawn_http_listener` binds **`127.0.0.1:0` only**, gated on `http_enabled`, dedicated std thread, non-fatal. Per-request gate order: POST(405) → Host(403) → Origin(403) → **Bearer(401, before the body is read)** → 64 KiB body → parse(400) → handler. 4 Tauri commands (status / set_enabled / regenerate_token / reveal_token). Deps: `tiny_http 0.12` + `getrandom 0.2`.
- **frontend**: Settings overlay "MCP loopback HTTP (advanced)" — toggle, status, token reveal/copy/regenerate, explicit warning. Token via `textContent`, masked by default, never logged.

## Security model (the reframe vs UDS)

On TCP `127.0.0.1` the peer-euid same-user gate is **gone** (macOS gives no clean TCP peer-cred). So the **Bearer token + Host/Origin checks ARE the gate**, and the **token's at-rest secrecy (0600 file) is the new same-user boundary**. Reviewed against four discriminators (auth-before-route; Origin/Host/rebinding; token-at-rest readability; fail-closed when disabled) — all held.

**Residual LOWs (documented, none are boundary breaks):** no header-read idle timeout on the opt-in listener (same-user local DoS, not a bypass); port-discovery file is 0644 (the port is not the secret). **DEFERRED:** sidecar HTTP **dial** client (must verify it's talking to OUR listener before sending the Bearer), Keychain storage (ties to the c3 stable-identity work), Model-A approval-token blocklist (`normalize_input`'s single-line + control-char gate remains the protection).

## Gates (green at cut)

- `cargo test -p agent-teams-core` 21 ✓
- `cargo test --manifest-path app/src-tauri/Cargo.toml --lib` 54 (1 ignored) ✓ · `http_token` 3 ✓
- `cargo build -p agent-teams-mcp` (default) — mutation tools EXCLUDED ✓ · app build + sidecar build clean ✓
- clippy clean on new code · `node --check` ✓ · `tauri build` arm64 → `.dmg` ✓

## Install (D17)

Unsigned ad-hoc arm64 `.dmg`, private GitHub Release. Gatekeeper: `xattr -dr com.apple.quarantine "/Applications/Agent Teams.app"`. The HTTP transport stays inert unless the operator sets BOTH `http_enabled` and `allow_mutations`.

## Also in this release (planning, not shipped code)

- `.paul/phases/08-daemon/08-01-PLAN.md` — design PLAN for the detached cross-restart daemon (pain #3 / B5).
- `.paul/phases/09-surfaces/09-01-PLAN.md` — scoping PLAN for the v2 kanban + in-window editor surfaces (operator override of the PRD §12 cut; leads with the persisted-Task-model prerequisite + the wedge tradeoff).
