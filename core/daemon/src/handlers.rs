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
///
/// SUB-BUILD 3 TRANSFER OBLIGATION (not done here — these handlers are unwired):
/// the GUI's `write_to_pane` does TWO things this raw handler does NOT, and the
/// daemon's accept loop (08-T5/T6) MUST replicate them BEFORE calling this:
///  1. `normalize_input` — reject interior newlines and control characters so a
///     same-user socket peer cannot inject a second TUI line / drive the TUI via
///     ESC/Ctrl-C/tab. This handler writes raw bytes and does NOT normalize.
///  2. the split-submit two-phase write — for `harness_needs_split_submit` harnesses
///     (every interactive agent TUI; only bash is exempt) the body and the lone `\r`
///     must be SEPARATE PTY writes with a settle between them, else the task is
///     swallowed mid-paste. This handler issues a single raw write.
/// Both currently live only in `app/src-tauri/src/lib.rs`; Sub-build 3 either lifts
/// them into `agent_teams_core` for reuse or applies them in the accept loop ahead of
/// this call. See the ACs added to `08-03-SUBBUILD3-SOCKET-DESIGN.md`.
pub fn handle_write_to_pane(sups: &DaemonSups, id: &str, data: &[u8]) -> SocketResponse {
    let outcome = sups.with_mut(id, |sup| {
        if !sup.is_alive() {
            Err("workspace is no longer alive".to_string())
        } else {
            sup.write(data).map_err(|e| e.to_string())
        }
    });
    write_outcome_to_response(outcome)
}

/// Map the `with_mut` gated-write outcome to its wire response. Extracted so the
/// branch logic — the D30 `is_alive` gate's `DEAD_PANE` arm in particular — is
/// unit-testable WITHOUT a real PTY (a `Supervisor` owns a spawned child and can't
/// be constructed in a test). The three arms mirror `handle_write_to_pane`'s doc:
/// `Some(Ok)` → OK, `Some(Err)` → DEAD_PANE, `None` → UNKNOWN_WORKSPACE.
fn write_outcome_to_response(outcome: Option<Result<(), String>>) -> SocketResponse {
    match outcome {
        Some(Ok(())) => SocketResponse::ok("written"),
        Some(Err(e)) => SocketResponse::err(response_code::DEAD_PANE, e),
        None => SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
    }
}

/// Handle a read-output request: return the pane's recent bounded scrollback
/// (the `ByteRing::recent`-style whole-window read).
///
/// LOCK SHEDDING (the load-bearing invariant): the `DaemonSups` map lock is
/// released BEFORE this pane's output buffer is locked — exactly the
/// `output_handle()`-clone-then-read pattern the GUI's `read_output_delta` uses.
/// `with_snapshot` clones the `Arc<Mutex<PaneBuffer>>` handle (O(1), no buffer
/// lock) and the map guard drops on return; only THEN is the per-pane buffer
/// locked for the bounded-window copy. This prevents a write (which takes the
/// map lock via `with_mut`) from queuing behind a snapshot read — and it never
/// nests the two locks (map → buffer), so no lock-ordering hazard exists for a
/// future Sub-build 3 reader-thread callback that holds the buffer lock first.
pub fn handle_read_output(sups: &DaemonSups, id: &str) -> SocketResponse {
    let Some(handle) = sups.with_snapshot(id, |sup| sup.output_handle()) else {
        return SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace");
    };
    // The map lock is released here — only this pane's buffer is locked below.
    let output = handle
        .lock()
        .map(|o| String::from_utf8_lossy(&o.recent_ring().recent()).to_string())
        .unwrap_or_default();
    SocketResponse::ok(output)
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
    // Supervisor can't be constructed in a unit test (it owns a spawned PTY). The
    // UNKNOWN_WORKSPACE branch — the one branch that does NOT touch the Supervisor — is
    // driven with an empty DaemonSups<Supervisor>. The write handler's Some(Ok)/Some(Err)
    // arms (the D30 dead-pane gate's DEAD_PANE response in particular) are driven via the
    // extracted pure `write_outcome_to_response` mapper below, so the branch logic is
    // covered WITHOUT a live PTY. The read/resize Some(...) arms still require a live PTY
    // and are covered by the supervisor crate's own PTY tests + the operator GUI-verify (AC-1).

    #[test]
    fn write_to_absent_pane_is_unknown_workspace() {
        let sups = DaemonSups::new();
        let r = handle_write_to_pane(&sups, "ghost", b"hi");
        assert!(!r.ok);
        assert_eq!(r.code, response_code::UNKNOWN_WORKSPACE);
    }

    // The Some(Ok) / Some(Err) arms of handle_write_to_pane require a live PTY to drive
    // through with_mut, so they're exercised via the extracted pure mapper. This covers
    // the load-bearing D30 gate: a dead-pane write (gate returns Err) MUST surface
    // DEAD_PANE, never OK.
    #[test]
    fn write_outcome_dead_pane_maps_to_dead_pane_code() {
        let r = write_outcome_to_response(Some(Err("workspace is no longer alive".into())));
        assert!(!r.ok);
        assert_eq!(r.code, response_code::DEAD_PANE);
        assert_eq!(r.detail, "workspace is no longer alive");
    }

    #[test]
    fn write_outcome_ok_maps_to_ok() {
        let r = write_outcome_to_response(Some(Ok(())));
        assert!(r.ok);
    }

    #[test]
    fn write_outcome_absent_maps_to_unknown_workspace() {
        let r = write_outcome_to_response(None);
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
