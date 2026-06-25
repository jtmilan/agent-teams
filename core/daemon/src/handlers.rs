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
use agent_teams_core::{
    harness_needs_split_submit, normalize_input, response_code, split_settle_ms, SocketResponse,
};

/// The minimal capability the gated split-write path needs from a daemon-owned pane
/// value. Implemented for the real [`supervisor::Supervisor`] (production) and for a
/// cheap test double (so the two-phase ordering is unit-testable without a live PTY —
/// a real `Supervisor` owns a spawned child and cannot be constructed in a test). The
/// `harness_wire` is the stable WIRE STRING (`descriptor().wire`) so the split-submit /
/// settle decision routes through the shared `agent_teams_core` helpers (MF-E).
pub trait PaneWrite {
    /// D30 liveness — `false` ⇒ the PTY is a corpse and the write must be rejected.
    fn is_alive(&mut self) -> bool;
    /// Write raw bytes to the PTY master.
    fn write(&mut self, data: &[u8]) -> std::io::Result<()>;
    /// The harness's stable wire id (`"claude"` / `"bash"` / …).
    fn harness_wire(&self) -> &'static str;
}

impl PaneWrite for supervisor::Supervisor {
    fn is_alive(&mut self) -> bool {
        supervisor::Supervisor::is_alive(self)
    }
    fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        supervisor::Supervisor::write(self, data)
    }
    fn harness_wire(&self) -> &'static str {
        self.harness.descriptor().wire
    }
}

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

/// The daemon-side `SendInput` entry (08 Sub-build 3 / MF-E): NORMALIZE the text
/// first (reject interior newline / control bytes — so a same-user socket peer can
/// neither inject a second TUI line nor drive the TUI via ESC/Ctrl-C/tab) and ONLY
/// then two-phase split-write it. This is the composition the slice-2 accept loop
/// calls — it is NOT a socket server, just the normalize→split wiring so the raw
/// [`handle_split_write`] is never reachable without the payload defense in front of
/// it. A non-normalizable payload → `BAD_REQUEST`, never written.
pub fn handle_send_input<V: PaneWrite>(sups: &DaemonSups<V>, id: &str, text: &str) -> SocketResponse {
    match normalize_input(text) {
        Ok(normalized) => handle_split_write(sups, id, normalized.as_bytes()),
        Err(e) => SocketResponse::err(response_code::BAD_REQUEST, e),
    }
}

/// Handle a write through the gated split-submit two-phase path (08 Sub-build 3 /
/// MF-E) — the companion to the raw [`handle_write_to_pane`] that closes the
/// "SUB-BUILD 3 TRANSFER OBLIGATION" for the split-submit half. The caller (the accept
/// loop, via [`handle_send_input`]) MUST have already passed the bytes through
/// [`normalize_input`]; this function owns only the D30 gate + the split-submit two
/// PTY writes.
///
/// Mirrors the GUI `write_to_pane` shape (`app/src-tauri/src/lib.rs:1378-1418`):
///  - Phase 1 under ONE `with_mut` lock: D30 `is_alive` gate; for a
///    `harness_needs_split_submit` harness whose data ends in `\r`, write the BODY and
///    record `(wire, body_len)` to defer the lone `\r`; otherwise write the data in one
///    shot (bash, or a payload with no trailing `\r`).
///  - The lock is RELEASED before the settle `sleep` (never held across the sleep).
///  - Phase 2 (only when deferred): sleep `split_settle_ms(wire, body_len)` OUTSIDE the
///    lock so the harness's paste/Ink coalescer flushes the body, then re-acquire and
///    write the lone `\r` as its OWN PTY read event (else it folds into the composer and
///    the task never submits). A pane that vanished during the settle is a no-op.
///
/// - `Some(Ok)`  → `OK` (`"written"`)
/// - `Some(Err)` → `DEAD_PANE`
/// - `None`      → `UNKNOWN_WORKSPACE`
pub fn handle_split_write<V: PaneWrite>(sups: &DaemonSups<V>, id: &str, data: &[u8]) -> SocketResponse {
    // Phase 1: D30 gate + body write under ONE lock; yields whether to defer the \r.
    let defer = sups.with_mut(id, |sup| -> Result<Option<(&'static str, usize)>, String> {
        // D30: reject writes to a dead PTY instead of silently swallowing them.
        if !sup.is_alive() {
            return Err("workspace is no longer alive".to_string());
        }
        match data.strip_suffix(b"\r") {
            // split-submit harness with a trailing \r → write the body now, defer the \r.
            Some(body) if harness_needs_split_submit(sup.harness_wire()) => {
                sup.write(body).map_err(|e| e.to_string())?;
                Ok(Some((sup.harness_wire(), body.len())))
            }
            // bash, or no trailing \r → single write, no defer.
            _ => {
                sup.write(data).map_err(|e| e.to_string())?;
                Ok(None)
            }
        }
    });
    // `with_mut` released the lock on return — the settle sleep below stays OUTSIDE it.
    let defer = match defer {
        None => return SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
        Some(Err(e)) => return SocketResponse::err(response_code::DEAD_PANE, e),
        Some(Ok(d)) => d,
    };
    if let Some((wire, body_len)) = defer {
        // Per-harness, payload-scaled settle before the lone submit \r (OUTSIDE the lock).
        std::thread::sleep(std::time::Duration::from_millis(split_settle_ms(wire, body_len)));
        // Absent id here is a no-op (the pane vanished during the settle); only a
        // live-pane write error propagates as DEAD_PANE.
        let outcome = sups
            .with_mut(id, |sup| {
                if sup.is_alive() {
                    sup.write(b"\r").map_err(|e| e.to_string())
                } else {
                    Ok(())
                }
            })
            .unwrap_or(Ok(()));
        if let Err(e) = outcome {
            return SocketResponse::err(response_code::DEAD_PANE, e);
        }
    }
    SocketResponse::ok("written")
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

    /// A cheap pane stand-in for the split-write tests. A real `Supervisor` owns a
    /// spawned PTY child and cannot be constructed in a unit test, so this records each
    /// PTY write in ORDER (proving the two-phase body-then-`\r` ordering) and exposes a
    /// harness wire string + a liveness flag — the exact surface [`PaneWrite`] needs.
    #[derive(Debug, Clone)]
    struct FakePane {
        harness: &'static str,
        alive: bool,
        writes: Vec<Vec<u8>>,
    }

    impl FakePane {
        fn new(harness: &'static str) -> Self {
            FakePane { harness, alive: true, writes: Vec::new() }
        }
    }

    impl PaneWrite for FakePane {
        fn is_alive(&mut self) -> bool {
            self.alive
        }
        fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
            self.writes.push(data.to_vec());
            Ok(())
        }
        fn harness_wire(&self) -> &'static str {
            self.harness
        }
    }

    #[test]
    fn split_write_for_split_harness_does_two_writes_body_then_cr() {
        // A split-submit harness (codex) with a trailing \r → body and the lone \r must
        // be SEPARATE PTY writes, in that order (the load-bearing MF-E split-submit ACs).
        let sups: DaemonSups<FakePane> = DaemonSups::new();
        sups.insert("ws", FakePane::new("codex"));
        let r = handle_split_write(&sups, "ws", b"do the thing\r");
        assert!(r.ok, "live split-write must succeed");
        let writes = sups.with_snapshot("ws", |p| p.writes.clone()).unwrap();
        assert_eq!(
            writes,
            vec![b"do the thing".to_vec(), b"\r".to_vec()],
            "split harness: body first, then the lone \\r as its own write"
        );
    }

    #[test]
    fn split_write_for_bash_does_single_write() {
        // bash never coalesces a glued \r → it submits on the SINGLE concat write.
        let sups: DaemonSups<FakePane> = DaemonSups::new();
        sups.insert("sh", FakePane::new("bash"));
        let r = handle_split_write(&sups, "sh", b"ls\r");
        assert!(r.ok);
        let writes = sups.with_snapshot("sh", |p| p.writes.clone()).unwrap();
        assert_eq!(writes, vec![b"ls\r".to_vec()], "bash: one shot, no deferred \\r");
    }

    #[test]
    fn split_write_to_absent_pane_is_unknown_workspace() {
        let sups: DaemonSups<FakePane> = DaemonSups::new();
        let r = handle_split_write(&sups, "ghost", b"hi\r");
        assert!(!r.ok);
        assert_eq!(r.code, response_code::UNKNOWN_WORKSPACE);
    }

    #[test]
    fn split_write_to_dead_pane_is_dead_pane() {
        // D30 gate: a write to a dead PTY is rejected (never silently swallowed), and
        // nothing is written to the corpse.
        let sups: DaemonSups<FakePane> = DaemonSups::new();
        sups.insert("ws", FakePane { harness: "codex", alive: false, writes: Vec::new() });
        let r = handle_split_write(&sups, "ws", b"do the thing\r");
        assert!(!r.ok);
        assert_eq!(r.code, response_code::DEAD_PANE);
        let writes = sups.with_snapshot("ws", |p| p.writes.clone()).unwrap();
        assert!(writes.is_empty(), "dead pane must receive no bytes");
    }

    #[test]
    fn send_input_normalizes_before_split_write() {
        // The composed entry: a single line is normalized (+\r appended) then split-written.
        let sups: DaemonSups<FakePane> = DaemonSups::new();
        sups.insert("ws", FakePane::new("claude"));
        let r = handle_send_input(&sups, "ws", "approve");
        assert!(r.ok);
        let writes = sups.with_snapshot("ws", |p| p.writes.clone()).unwrap();
        // claude splits → body "approve" then the lone \r normalize appended.
        assert_eq!(writes, vec![b"approve".to_vec(), b"\r".to_vec()]);
    }

    #[test]
    fn send_input_rejects_interior_newline_without_writing() {
        // MF-E: a multi-line payload is rejected at normalize — never reaches the PTY,
        // so a socket peer cannot sneak a second TUI submission ("yes\nyes").
        let sups: DaemonSups<FakePane> = DaemonSups::new();
        sups.insert("ws", FakePane::new("claude"));
        let r = handle_send_input(&sups, "ws", "yes\nyes");
        assert!(!r.ok);
        assert_eq!(r.code, response_code::BAD_REQUEST);
        let writes = sups.with_snapshot("ws", |p| p.writes.clone()).unwrap();
        assert!(writes.is_empty(), "a rejected payload must not write any bytes");
    }

    #[test]
    fn send_input_rejects_control_byte_without_writing() {
        // MF-E: a control byte (ESC) is rejected — can't drive the TUI history/signals.
        let sups: DaemonSups<FakePane> = DaemonSups::new();
        sups.insert("ws", FakePane::new("codex"));
        let r = handle_send_input(&sups, "ws", "\x1b[A");
        assert!(!r.ok);
        assert_eq!(r.code, response_code::BAD_REQUEST);
        assert!(sups.with_snapshot("ws", |p| p.writes.clone()).unwrap().is_empty());
    }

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
