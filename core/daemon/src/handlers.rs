//! Daemon-side request handlers (Phase 08 Sub-build 2 / 08-T4).
//!
//! Pure functions over a [`DaemonSups`] that mirror the GUI's existing gated
//! pane-resolution sites: write (the D30 `is_alive` gate), read (a bounded recent
//! snapshot), resize, and list. They are NOT wired to a socket server here — the
//! daemon's socket server is Sub-build 3 (08-T5/T6), which will call these from its
//! connection loop. Keeping them pure lets the unit tests below exercise the exact
//! gate/branch logic with no socket and no PTY.
//!
//! ## The read substrate: `ByteRing::recent`
//!
//! [`handle_read_output`] returns "recent scrollback" via [`Supervisor::snapshot`],
//! which is the bounded whole-window read (equivalent to [`ringbuf::ByteRing::recent`]
//! — a tail-bounded copy, NOT the delta cursor). The GUI's `read_output_delta`
//! byte-cursor protocol (incomplete-trailing-codepoint held back, truncation signaled)
//! stays on the GUI's `output_handle()` + `PaneBuffer::delta(since)` path — that
//! cursor surface is preserved untouched (08-T4 invariant); the daemon read here is
//! the simple whole-window snapshot a future cold re-attach repaints from.

use crate::sups::DaemonSups;
use agent_teams_core::{response_code, SocketResponse};

/// Handle a write-to-pane request through the gated write path: resolve the pane,
/// reject a write to a dead PTY (the D30 `is_alive` gate, owned ONCE here so every
/// caller inherits it), else write the bytes.
///
/// - `Some(Ok(()))`  → `OK`
/// - `Some(Err(e))`  → `DEAD_PANE` (dead PTY or the underlying write error)
/// - `None`          → `UNKNOWN_WORKSPACE` (no such id)
pub fn handle_write_to_pane(sups: &DaemonSups, id: &str, data: &[u8]) -> SocketResponse {
    match sups.with_mut(id, |sup| {
        if !sup.is_alive() {
            Err("workspace is no longer alive".to_string())
        } else {
            sup.write(data).map_err(|e| e.to_string())
        }
    }) {
        Some(Ok(())) => SocketResponse::ok("written"),
        Some(Err(e)) => SocketResponse::err(response_code::DEAD_PANE, e),
        None => SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
    }
}

/// Handle a read-output request: return the pane's recent bounded scrollback
/// ([`Supervisor::snapshot`] — the `ByteRing::recent`-style whole-window read).
pub fn handle_read_output(sups: &DaemonSups, id: &str) -> SocketResponse {
    match sups.with_snapshot(id, |sup| sup.snapshot()) {
        Some(output) => SocketResponse::ok(output),
        None => SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
    }
}

/// Handle a resize-pty request (rows/cols → SIGWINCH). `resize` takes `&self`, so an
/// immutable snapshot borrow suffices.
pub fn handle_resize_pty(sups: &DaemonSups, id: &str, rows: u16, cols: u16) -> SocketResponse {
    match sups.with_snapshot(id, |sup| sup.resize(rows, cols)) {
        Some(()) => SocketResponse::ok("resized"),
        None => SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
    }
}

/// Handle a list-workspaces request: the live pane ids as a JSON `{ "ids": [...] }`
/// body on the response detail.
pub fn handle_list_workspaces(sups: &DaemonSups) -> SocketResponse {
    let ids = sups.live_ids();
    let body = serde_json::json!({ "ids": ids }).to_string();
    SocketResponse::ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_teams_core::response_code;

    // The handlers are GENERIC over the stored value only through DaemonSups<V>; a real
    // Supervisor can't be constructed in a unit test (it owns a spawned PTY). To exercise
    // the UNKNOWN_WORKSPACE branch — the one branch that does NOT touch the Supervisor —
    // we use a DaemonSups<Supervisor> that is simply empty. The Some(...) branches (write
    // gate, snapshot, resize) require a live PTY and are covered by the supervisor crate's
    // own PTY tests + the operator GUI-verify (AC-1), not a unit test here.

    #[test]
    fn write_to_absent_pane_is_unknown_workspace() {
        let sups = DaemonSups::new();
        let r = handle_write_to_pane(&sups, "ghost", b"hi");
        assert!(!r.ok);
        assert_eq!(r.code, response_code::UNKNOWN_WORKSPACE);
    }

    #[test]
    fn read_absent_pane_is_unknown_workspace() {
        let sups = DaemonSups::new();
        let r = handle_read_output(&sups, "ghost");
        assert!(!r.ok);
        assert_eq!(r.code, response_code::UNKNOWN_WORKSPACE);
    }

    #[test]
    fn resize_absent_pane_is_unknown_workspace() {
        let sups = DaemonSups::new();
        let r = handle_resize_pty(&sups, "ghost", 40, 120);
        assert!(!r.ok);
        assert_eq!(r.code, response_code::UNKNOWN_WORKSPACE);
    }

    #[test]
    fn list_empty_is_ok_with_empty_ids() {
        let sups = DaemonSups::new();
        let r = handle_list_workspaces(&sups);
        assert!(r.ok);
        let v: serde_json::Value = serde_json::from_str(&r.detail).unwrap();
        assert_eq!(v["ids"].as_array().unwrap().len(), 0);
    }
}
