//! Unix-domain socket SKELETON — the net-new MCP→app mutation seam (analysis §2).
//!
//! There is **no external IPC seam today**: the only path to the app's
//! `send_input` is the Tauri webview `invoke` bridge, which an external process
//! (the sidecar) cannot reach. Phase B adds a Unix-domain socket the **app binds**
//! and the **sidecar dials**. This module is the reviewable shape of that seam; it
//! binds nothing and connects nothing (every behavioral fn returns
//! [`PhaseBError::Incomplete`]). Pure path policy ([`socket_path`], [`SOCKET_FILE`])
//! and the wire types are real so the contract is concrete.
//!
//! **Who owns what.** [`bind`] + [`check_peer_cred`] run **APP-side** (in
//! `app/src-tauri/src/lib.rs`, a different lane) — captured here only so the design
//! is reviewable in one place. [`dial`] is the **sidecar's** real Phase-B job (this
//! crate). The [`SocketRequest`]/[`SocketResponse`]/`response_code` types are the
//! shared contract both sides serialize.

#![allow(dead_code)] // Scaffold: unbound, unconnected, unconsumed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::auth::AuthError;
use super::PhaseBError;

/// Filename of the Unix-domain mutation socket — a SIBLING of `state_root`,
/// alongside the live registry (`agent-teams-live.json`). `state_root` itself is
/// wiped on app startup (lib.rs:753), so durable IPC files live *beside* it.
pub const SOCKET_FILE: &str = "agent-teams-mcp.sock";

/// The mutation socket path: `<state_root>/../agent-teams-mcp.sock`. Mirrors
/// `agent_teams_core::registry_path` EXACTLY (take `state_root`, return its
/// sibling) so the `.sock` and `agent-teams-live.json` always co-locate. `None`
/// if `state_root` has no parent.
///
/// **NOT yet a single source of truth.** `registry_path` lives in `core/mcp` so the
/// app-side writer and the sidecar reader can never drift; this socket path does
/// not yet. Real Phase B MUST promote this (and the wire types below) into
/// `core/mcp` beside `registry_path` so the app-side binder imports the same
/// definition rather than re-deriving it.
pub fn socket_path(state_root: &Path) -> Option<PathBuf> {
    state_root.parent().map(|parent| parent.join(SOCKET_FILE))
}

// ───────────────────────────────── wire protocol ───────────────────────────────

/// One newline-delimited JSON request the sidecar writes to the socket. Tagged by
/// `op` so the on-wire JSON is exactly the plan's spec:
/// `{"op":"send_input","id":..,"text":..}` and `{"op":"focus","id":..}`. One
/// request per line; the app-side handler (lib.rs) deserializes, routes, and
/// replies a [`SocketResponse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SocketRequest {
    /// Route the human's reply to a live workspace PTY. `text` is exactly one
    /// line; the **app** appends the single trailing `\n` at the `send_input`
    /// boundary (the `\n`-submits-TUI invariant) — the sidecar passes it through.
    SendInput { id: String, text: String },
    /// Raise / jump to a workspace in the running app.
    Focus { id: String },
}

/// The app's structured reply to a [`SocketRequest`] (one line of JSON). Never
/// carries secret material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocketResponse {
    /// `true` iff the op was applied to the live app.
    pub ok: bool,
    /// Machine-readable code — one of [`response_code`].
    pub code: String,
    /// Human-readable detail (diagnostic only).
    pub detail: String,
}

/// The closed set of [`SocketResponse::code`] strings the app emits and the
/// sidecar maps. Defined here so both panes agree on the exact strings.
pub mod response_code {
    /// Op applied successfully.
    pub const OK: &str = "OK";
    /// Target PTY failed the `is_alive()` gate (D30) — write rejected, not
    /// silently dropped (AC-2).
    pub const DEAD_PANE: &str = "DEAD_PANE";
    /// No such workspace id in the live set.
    pub const UNKNOWN_WORKSPACE: &str = "UNKNOWN_WORKSPACE";
    /// Peer-cred (euid) check failed — the caller is not the same local user.
    pub const FORBIDDEN: &str = "FORBIDDEN";
    /// `allow_mutations` is off (or confirm-required and not confirmed) — the
    /// capability gate denied the op (AC-5).
    pub const MUTATIONS_DISABLED: &str = "MUTATIONS_DISABLED";
}

// ──────────────────────────── transport bind config ────────────────────────────

/// Bind config for the loopback transports. Inert placeholder — never acted on in
/// this scaffold; the real binder lives APP-side (lib.rs). Safe defaults are
/// `http_addr: None` and `allow_mutations: false`.
#[derive(Debug, Clone)]
pub struct LoopbackConfig {
    /// Unix-domain socket path (peer-cred / euid trust, no token).
    pub socket: PathBuf,
    /// Optional loopback HTTP bind (`127.0.0.1:<port>`) — opt-in, Phase-B-LAST.
    pub http_addr: Option<String>,
    /// Capability gate: are mutating tools permitted at all? Default `false`.
    pub allow_mutations: bool,
}

// ──────────── APP-SIDE listener skeleton (runs in lib.rs in production) ──────────
// Captured here for review only. The sidecar does NOT bind; it dials (see `dial`).

/// Bind the Unix-domain mutation listener (APP side). Inert: NO socket is created.
/// Real impl: `tokio::net::UnixListener::bind(`[`socket_path`]`)` after removing a
/// stale socket, on its own task, never blocking the Tauri main thread.
pub fn bind(_cfg: &LoopbackConfig) -> Result<(), PhaseBError> {
    Err(PhaseBError::Incomplete(
        "socket::bind: Phase B (APP side) — UnixListener bind + stale-socket cleanup not implemented",
    ))
}

/// Validate a freshly-accepted peer's credentials (APP side): the connecting euid
/// MUST equal the app's uid — same-user local only (analysis §4). Inert: no socket,
/// no `getpeereid` / `SO_PEERCRED`. The real check rejects with
/// `PhaseBError::Auth(`[`AuthError::PeerCredMismatch`]`)`.
pub fn check_peer_cred(/* &tokio::net::UnixStream */) -> Result<(), PhaseBError> {
    let _ = AuthError::PeerCredMismatch; // the failure the real check returns
    Err(PhaseBError::Incomplete(
        "socket::check_peer_cred: Phase B (APP side) — getpeereid/SO_PEERCRED euid check not implemented",
    ))
}

// ─────────────────────────── SIDECAR-SIDE dial client ───────────────────────────
// This crate's real Phase-B job.

/// Dial the app's mutation socket and round-trip one request (SIDECAR side).
/// Inert: nothing is connected. Real impl: connect [`socket_path`]; a socket that
/// is absent / refuses ⇒ the caller maps to
/// [`super::mutations::APP_NOT_RUNNING`]; otherwise write one JSON line, read one
/// [`SocketResponse`] line.
pub fn dial(_socket: &Path, _req: &SocketRequest) -> Result<SocketResponse, PhaseBError> {
    Err(PhaseBError::Incomplete(
        "socket::dial: Phase B (sidecar) — UnixStream connect + line round-trip not implemented",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_path_is_sibling_of_state_root() {
        assert_eq!(
            socket_path(Path::new("/var/app/agent-teams")),
            Some(PathBuf::from("/var/app/agent-teams-mcp.sock"))
        );
        // No parent ⇒ no socket path (mirrors registry_path's None case).
        assert_eq!(socket_path(Path::new("/")), None);
    }

    #[test]
    fn wire_protocol_serializes_to_the_exact_contract() {
        // send_input → {"op":"send_input","id":..,"text":..}
        let s = serde_json::to_string(&SocketRequest::SendInput {
            id: "w1".into(),
            text: "approve".into(),
        })
        .unwrap();
        assert_eq!(s, r#"{"op":"send_input","id":"w1","text":"approve"}"#);
        // focus → {"op":"focus","id":..}
        let f = serde_json::to_string(&SocketRequest::Focus { id: "w1".into() }).unwrap();
        assert_eq!(f, r#"{"op":"focus","id":"w1"}"#);
        // round-trips
        assert_eq!(
            serde_json::from_str::<SocketRequest>(&s).unwrap(),
            SocketRequest::SendInput {
                id: "w1".into(),
                text: "approve".into()
            }
        );
    }

    #[test]
    fn listener_and_dial_are_inert_not_panicking() {
        let cfg = LoopbackConfig {
            socket: socket_path(Path::new("/var/app/agent-teams")).unwrap(),
            http_addr: None,
            allow_mutations: false,
        };
        assert!(matches!(bind(&cfg), Err(PhaseBError::Incomplete(_))));
        assert!(matches!(check_peer_cred(), Err(PhaseBError::Incomplete(_))));
        assert!(matches!(
            dial(&cfg.socket, &SocketRequest::Focus { id: "w".into() }),
            Err(PhaseBError::Incomplete(_))
        ));
    }
}
