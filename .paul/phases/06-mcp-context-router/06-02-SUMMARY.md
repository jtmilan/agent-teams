# 06-02 SUMMARY — MCP Phase B, SOCKET LAYER ONLY (DRAFT, needs human security review)

> **Scope:** the LIVE mutation seam over a **Unix-domain socket** + peer-cred (euid)
> auth + capability gate + the two mutation tools. **NOT** HTTP / Keychain (a
> separate later PR — `auth.rs` stays the inert deny-by-default skeleton).
> **This is a DRAFT branch (`feat/06-02-phaseb-socket`). It MUST get a human security
> review + a GUI gate before merge — never merged blind.**

## What landed

### 0. PREREQUISITE: SSOT promotion (`core/mcp/src/lib.rs`)
Promoted the socket wire protocol + path policy + config OUT of the sidecar's
hand-defined copy INTO `agent_teams_core` (beside `registry_path`), so the **app
binder** and the **sidecar dialer** serialize ONE definition and can never drift:
- `SOCKET_FILE`, `socket_path(state_root)` — sibling of state_root (mirrors `registry_path`)
- `SocketRequest` (`{op:"send_input"|"focus", …}`), `SocketResponse {ok,code,detail}`,
  `SocketResponse::ok/err` ctors, `response_code` (OK / DEAD_PANE / UNKNOWN_WORKSPACE /
  FORBIDDEN / MUTATIONS_DISABLED / BAD_REQUEST)
- `McpConfig {allow_mutations}` + `Default` (mutations OFF), `MCP_CONFIG_FILE`,
  `mcp_config_path`, `read_mcp_config` (absent/malformed ⇒ SAFE default, **fail closed**)
- These are NOT behind `phase-b-mutations` — both crates always need the shape.
- `agent-teams-mcp/src/phase_b/socket.rs` now `pub use`s them (no sidecar-local copy).

### 1. App-side listener (`app/src-tauri/src/lib.rs`)
- `spawn_socket_listener` binds `std::os::unix::net::UnixListener` at
  `socket_path` on a DEDICATED `std::thread` (the app has NO tokio runtime in
  `setup()`; mirrors the existing HUD-timer thread). Removes a stale socket on bind;
  `chmod 0600`; **bind failure is NON-FATAL** (logged, reads keep working).
- Each accepted conn (`serve_socket_conn`): read-timeout (5s) so a silent peer can't
  wedge the serial loop; **peer euid via `getpeereid`** (macOS, NOT SO_PEERCRED) vs
  `geteuid()` — reject (`FORBIDDEN`) unless equal; one `SocketRequest` line → route →
  one `SocketResponse` line. One bad conn can never kill the listener.
- `handle_socket_request`: re-checks the capability gate (authoritative), routes
  `SendInput` through the EXISTING gated **`write_to_pane`** (extracted from
  `send_input` — ONE `is_alive`/D30 gate, shared by the webview command AND the
  socket), routes `Focus` through `focus_workspace_by_id`.
- AppState reached via `app.state::<AppState>()` from the thread.

### 2. `team_focus_workspace` (NET-NEW per-id focus, NOT `raise_and_jump`)
- Backend `focus_workspace_by_id`: validates id against the live sup set
  (`UNKNOWN_WORKSPACE` if absent), raises/shows/focuses the window, emits a NEW
  **`focus-workspace`** event carrying the id.
- Frontend (`app/src/main.js`): one new listener → `setActive(id)` (the existing
  per-pane select). Distinct from `jump-to-top` (queue top).

### 3. Sidecar (`agent-teams-mcp/src/main.rs`, `phase_b/{socket,mutations}.rs`)
- `socket::dial`: `UnixStream::connect` + line round-trip, 5s timeouts; absent/refused
  ⇒ mapped to `APP_NOT_RUNNING`.
- `mutations::{team_send_input,team_focus_workspace}` dial + `map_reply` (OK ⇒ ack;
  ok:false ⇒ `Rejected(code)` — never a silent vanish; transport fail ⇒ `AppNotRunning`).
- Tools registered in a SEPARATE `#[tool_router(router = mutation_tool_router)]` impl,
  cfg-gated by `phase-b-mutations`, MERGEd into the main router in `TeamServer::new`
  (the macro ignores per-method `#[cfg]`, so a gated tool can't share the always-on
  read router). Each tool: capability gate (read_mcp_config) → resolve path → dial on
  `spawn_blocking` → map. `outputSchema` stays object-rooted (`MutationAck`).

### 4. `mcp-config.json` (sample at `agent-teams-mcp/mcp-config.sample.json`)
Runtime file is a SIBLING of state_root (`~/Library/Application Support/mcp-config.json`).
SAFE defaults: `allow_mutations: false`. Honored on BOTH the app socket handler
(load-bearing) and the sidecar tools (UX). Enabling in this draft = hand-edit the file.

### 5. Model-A invariant (LOAD-BEARING)
`SendInput` takes only `(id, text)`, delivers the operator's text VERBATIM after
`normalize_input`, NEVER reads queue/approval state, has NO branch on "y"/"yes". That
absence IS the invariant. `normalize_input` REJECTS interior newlines (a second line
could inject a second TUI submission — the auto-confirm risk). Tested.

## Security self-audit — cur2 HIGH items
| Item | Where / how enforced |
|---|---|
| UDS same-user-only (euid) | `serve_socket_conn` → `socket_peer_euid` (`getpeereid`) vs `our_euid` (`geteuid`); reject `FORBIDDEN` unless equal. **The load-bearing gate.** `peer_allowed` is pure-tested both ways. |
| socket 0600 + owner check | `set_permissions(0o600)` after bind — DEFENSE-IN-DEPTH only. macOS does NOT reliably honor socket-file perms at connect(); the **euid/owner check** carries this item. Documented in-code. |
| getpeereid vs SO_PEERCRED portability | Uses macOS `getpeereid` (NOT Linux `SO_PEERCRED`), `#[cfg(unix)]`. libc, not nix. |
| Model-A no-auto-approve | text verbatim, no queue read, no "y"/"yes" branch, interior-newline reject. Tested (`model_a_…`, `normalize_rejects_interior_newlines_…`). |
| capability gate | `read_mcp_config` fail-closed; re-checked app-side (authoritative vs a rogue dialer) AND sidecar-side; `MUTATIONS_DISABLED` on deny. Tested. |

## UNVERIFIED — needs the human security review + GUI gate
- **Live socket** bind/accept/dial, real PTY delivery, app-down→`APP_NOT_RUNNING`
  end-to-end — only the pure helpers + dial-on-absent-socket are headless-tested.
- **Real foreign-euid REJECT** — only `peer_allowed`/`socket_peer_euid` (same-user
  accept path) are exercised; a true different-uid connection needs a second user.
- **External MCP client (Cursor)** integration end-to-end.
- 0600's connect-time enforcement on macOS (assumed weak; euid is the real gate).

## Decisions needing the human
- **std vs tokio:** chose `std::thread` + `std::os::unix::net` (app has no tokio in
  `setup()`; mirrors the HUD timer). Sidecar `dial` is blocking std I/O on a
  `spawn_blocking` thread.
- **libc vs nix:** libc (lighter; `getpeereid`/`geteuid`).
- **focus-by-id contract:** new `focus-workspace` event (string id payload) →
  `setActive(id)`. Distinct from `jump-to-top`.
- **Kept an explicit `impl Default for McpConfig`** (not `#[derive]`) for an
  auditable safe-default; `#[allow(clippy::derivable_impls)]`.
- **Socket binds UNCONDITIONALLY** (even when `allow_mutations=false`); the gate is
  per-request, not at-bind. Rationale: live toggle without an app restart; lets the
  sidecar distinguish app-up→`MUTATIONS_DISABLED` from app-down→`APP_NOT_RUNNING`;
  the socket is euid-gated regardless. A reviewer may prefer "no socket at all when
  default-off" — flagged as a reviewed choice, not unexamined.
- **Request read capped at 64 KiB** (`take`) so a same-user client that never sends a
  newline can't grow app memory unbounded (low severity — euid-gated). Plus a 5s
  read/write timeout. The euid gate means the only possible abuser is the same user.

## lib.rs regions touched (for 05-04 / 07-03 overlap resolution)
- imports: ~L11–14 (socket SSOT use)
- `write_to_pane` extraction + `send_input` refactor: ~L634–660
- whole seam block: `// ════ 06-02 phase-b socket seam [START/END] ════` ~L1542–1771
- `setup()`: `state_root_socket` clone ~L1796–1798; `spawn_socket_listener` call ~L1818–1824
- tests: `mod socket_seam_tests` ~L2411–end

## Verify (all GREEN by exit status)
`cargo test -p agent-teams-core` (11) · `cargo build/test -p agent-teams-mcp
--features phase-b-mutations` (10) · `cargo build/test --manifest-path
app/src-tauri/Cargo.toml --no-fail-fast` (41) · `node --check app/src/main.js`.
Clippy clean on all new code; the only `clippy -D warnings` failure is the
PRE-EXISTING `compute_queue` `map_or` at `core/mcp/src/lib.rs:109` (the read
projection — out of scope per boundaries).
