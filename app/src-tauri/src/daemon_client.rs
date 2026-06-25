//! Thin socket client to the daemon — the GUI's dial-the-daemon seam (Phase 08
//! Sub-build 2 / 08-T4).
//!
//! ## Status: STUBS (the daemon is not yet the socket server)
//!
//! In this slice the live-pane map (`AppState.sups`, a [`DaemonSups`]) runs
//! IN-PROCESS: every `send_input` / `read_output_delta` / `resize_pty` /
//! `spawn_workspace` still resolves its pane through the in-process `DaemonSups`, with
//! NO behavior change. The daemon binary is still the Sub-build-1 skeleton (no socket
//! server — that is Sub-build 3 / 08-T5/T6, where the socket role inverts and the
//! daemon BECOMES the server).
//!
//! These functions are the seam that Sub-build 3 fills in: each will dial the daemon's
//! Unix-domain socket (`agent_teams_core::socket_path`) and forward the op. Until then
//! they return `Err("daemon socket not yet implemented")` so a caller that opts into
//! the daemon path falls back to the in-process `DaemonSups` (the current behavior).
//! They are deliberately NOT wired into the hot commands yet: wiring a try-daemon-first
//! fallback whose daemon arm always errors would only add churn + a per-keystroke
//! failed dial, with zero behavior change. Wiring happens in Sub-build 3, together with
//! the server that makes the daemon arm actually succeed.
//!
//! [`DaemonSups`]: agent_teams_daemon::sups::DaemonSups

#![allow(dead_code)] // the Sub-build-3 seam: defined now, called once the daemon is the server.

use std::path::Path;

/// The "daemon is not the socket server yet" sentinel every stub returns. A caller
/// matches on `Err(_)` and falls back to the in-process `DaemonSups`; Sub-build 3
/// replaces these bodies with a real socket dial.
const NOT_YET: &str = "daemon socket not yet implemented (Sub-build 3)";

/// Send input bytes to a pane via the daemon's socket. Sub-build 3 dials the socket and
/// forwards a `SendInput` request (the gated write path); for now it errors so the GUI
/// keeps using the in-process `DaemonSups::with_mut` write.
pub fn daemon_send_input(_state_root: &Path, _id: &str, _data: &[u8]) -> Result<(), String> {
    Err(NOT_YET.into())
}

/// Read a pane's recent bounded scrollback via the daemon's socket. Sub-build 3 forwards
/// a read-output request; for now it errors so the GUI keeps reading the in-process
/// `PaneBuffer` delta via `output_handle`.
pub fn daemon_read_output(_state_root: &Path, _id: &str) -> Result<String, String> {
    Err(NOT_YET.into())
}

/// Resize a pane's PTY via the daemon's socket. Sub-build 3 forwards a resize request;
/// for now it errors so the GUI keeps using the in-process `DaemonSups` resize.
pub fn daemon_resize_pty(
    _state_root: &Path,
    _id: &str,
    _rows: u16,
    _cols: u16,
) -> Result<(), String> {
    Err(NOT_YET.into())
}

/// Spawn a workspace IN THE DAEMON (so the PTY master fd never enters the GUI). Sub-build
/// 3 forwards a `Spawn` request and the daemon creates the `Supervisor`; for now it errors
/// so the GUI keeps spawning locally and inserting into the in-process `DaemonSups`.
pub fn daemon_spawn(
    _state_root: &Path,
    _id: &str,
    _harness: &str,
    _worktree: &str,
    _session_id: Option<&str>,
    _resume: bool,
    _role: Option<&str>,
) -> Result<(), String> {
    Err(NOT_YET.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    // The Sub-build-2 contract: every stub errs (so a caller falls back to the in-process
    // DaemonSups), never silently succeeds. Sub-build 3 flips these to real dials + tests.
    #[test]
    fn all_stubs_error_until_daemon_is_server() {
        let sr = Path::new("/tmp/agent-teams");
        assert!(daemon_send_input(sr, "ws-1", b"hi").is_err());
        assert!(daemon_read_output(sr, "ws-1").is_err());
        assert!(daemon_resize_pty(sr, "ws-1", 40, 120).is_err());
        assert!(daemon_spawn(sr, "ws-1", "claude", "/repo", None, false, None).is_err());
    }
}
