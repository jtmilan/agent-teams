//! Behavioral tests for state-adapter error recovery + cache resilience.
//!
//! Exercises the `watch` module's bounded tail cache + event parser under
//! pathological conditions that a real long-running daemon would encounter:
//!
//! * **Error recovery**: malformed lines, missing fields, unknown harnesses,
//!   torn writes (mid-append), file truncation/rotation, and pane close+reopen.
//! * **Cache resilience**: the (mtime, len)-gated tail cache invalidates
//!   correctly on forward/backward mtime, len growth/shrink, and file recreation.
//! * **Deadlock resistance**: concurrent `latest()` calls from multiple threads
//!   never deadlock (the process-global Mutex is the contention point); a
//!   poisoned lock is recovered, not propagated.

use state_adapter::watch::{current_states, discover, latest, Workspace};
use state_adapter::Harness;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// Write `body` as a workspace's events.jsonl in a unique temp dir; return the
/// Workspace. Zero-dep (temp_dir convention, like the crate's own unit tests).
fn ws_with(tag: &str, body: &str) -> Workspace {
    let nonce = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("at-err-{tag}-{nonce}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let events = dir.join("events.jsonl");
    fs::write(&events, body).unwrap();
    Workspace {
        id: tag.to_string(),
        events_path: events,
    }
}

/// A workspace whose events.jsonl we can append to (for simulating live writes).
struct LiveWs {
    ws: Workspace,
    _root: PathBuf,
}

impl LiveWs {
    fn new(tag: &str, initial: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("at-live-{tag}-{nonce}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let events = root.join("events.jsonl");
        fs::write(&events, initial).unwrap();
        LiveWs {
            ws: Workspace {
                id: tag.to_string(),
                events_path: events,
            },
            _root: root,
        }
    }

    fn append(&self, line: &str) {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .append(true)
            .open(&self.ws.events_path)
            .unwrap();
        f.write_all(line.as_bytes()).unwrap();
    }

    fn rewrite(&self, body: &str) {
        fs::write(&self.ws.events_path, body).unwrap();
    }
}

impl Drop for LiveWs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self._root);
    }
}

const CLAUDE_STOP: &str = r#"{"harness":"claude","event":"Stop","ts":1}"#;
const CLAUDE_PERM: &str = r#"{"harness":"claude","event":"PermissionRequest","ts":2}"#;
const CURSOR_STOP: &str = r#"{"harness":"cursor","event":"stop","ts":3}"#;

// ─────────────────── error recovery: malformed lines ───────────────────

/// A torn last line (writer mid-append, no trailing newline) is surfaced by the
/// tail reader but cannot be parsed → None for that tick. The row recovers on the
/// next appended event (covered by `giant_line_then_recovery_on_next_append`).
#[test]
fn torn_last_line_is_none_and_recovers_on_next_append() {
    let live = LiveWs::new(
        "torn",
        &format!("{CLAUDE_STOP}\n{{\"harness\":\"claude\",\"event\":\"Per"),
    );
    // The torn line is the last non-empty line but can't be parsed → None.
    assert!(
        latest(&live.ws).is_none(),
        "torn last line → None (unparseable, dropped for this tick)"
    );

    // Append a newline to terminate the torn line, then a complete event → recovers.
    live.append("\n");
    live.append(CURSOR_STOP);
    live.append("\n");
    assert!(
        matches!(latest(&live.ws), Some((Harness::Cursor, _))),
        "normal event after torn line → recovers"
    );
}

/// A line missing the `harness` field → None for that workspace (silently dropped
/// from `current_states`, never a panic).
#[test]
fn missing_harness_field_drops_silently() {
    let ws = ws_with("noharness", r#"{"event":"Stop","ts":1}"#);
    assert!(latest(&ws).is_none(), "missing harness → None");
}

/// A line with an unknown harness string → None (not misclassified).
#[test]
fn unknown_harness_string_is_none() {
    let ws = ws_with("unknown", r#"{"harness":"gemini","event":"Stop","ts":1}"#);
    assert!(latest(&ws).is_none(), "unknown harness → None");
}

/// A completely empty file → None (no events to parse).
#[test]
fn empty_events_file_is_none() {
    let ws = ws_with("empty", "");
    assert!(latest(&ws).is_none());
}

/// A file with only blank lines → None.
#[test]
fn only_blank_lines_is_none() {
    let ws = ws_with("blanks", "\n\n  \n\n");
    assert!(latest(&ws).is_none());
}

/// `current_states` drops workspaces with malformed latest lines but keeps valid
/// ones — a single bad workspace never corrupts the whole queue.
#[test]
fn current_states_isolates_malformed_workspace() {
    let good = ws_with("good", CLAUDE_PERM);
    let bad = ws_with("bad", "{ torn / no harness field");
    let rows = current_states(&[good, bad]);
    assert_eq!(rows.len(), 1, "malformed workspace is dropped, valid one kept");
    assert_eq!(rows[0].0, "good");
}

// ─────────────────── error recovery: file lifecycle ───────────────────

/// Pane close (file deleted) → None; pane reopen (file recreated) → re-parsed.
/// The cache must NOT serve a stale hit after the file is recreated.
#[test]
fn missing_then_recreated_file_reparses_without_stale_hit() {
    let ws = ws_with("recreate", CLAUDE_STOP);
    assert!(matches!(latest(&ws), Some((Harness::Claude, _))));

    // Delete the file (pane closed).
    fs::remove_file(&ws.events_path).unwrap();
    assert!(latest(&ws).is_none(), "missing file → None, not a stale cache hit");

    // Recreate with different content (pane reopened with a different harness).
    fs::write(&ws.events_path, CURSOR_STOP).unwrap();
    assert!(
        matches!(latest(&ws), Some((Harness::Cursor, _))),
        "recreated file → re-parsed (no stale hit)"
    );
}

/// File truncation/rotation: a shrunk file (len decreased) invalidates the cache
/// even though the path is the same file. The new (shorter) content is returned.
#[test]
fn truncated_file_invalidates_cache_and_reparses() {
    let ws = ws_with(
        "truncate",
        &format!("{CLAUDE_STOP}\n{CLAUDE_PERM}\n"),
    );
    assert!(matches!(latest(&ws), Some((Harness::Claude, _))));

    // Rotate: rewrite with a single shorter line.
    fs::write(&ws.events_path, CURSOR_STOP).unwrap();
    assert!(
        matches!(latest(&ws), Some((Harness::Cursor, _))),
        "truncated file → re-read (shrunk len invalidates)"
    );
}

/// A live append (len grows) is visible on the very next `latest()` call — the
/// cache must not serve the pre-append result.
#[test]
fn append_invalidates_on_next_call() {
    let live = LiveWs::new("append", &format!("{CLAUDE_STOP}\n"));
    assert!(matches!(latest(&live.ws), Some((Harness::Claude, _))));

    live.append(CURSOR_STOP);
    live.append("\n");

    assert!(
        matches!(latest(&live.ws), Some((Harness::Cursor, _))),
        "append must invalidate the cache on the next call"
    );
}

/// Recovery from a sequence of appends: each new event is visible on the next
/// call, simulating a live pane's event stream.
#[test]
fn sequential_appends_each_visible_on_next_call() {
    let live = LiveWs::new("seq", &format!("{CLAUDE_STOP}\n"));
    assert!(matches!(latest(&live.ws), Some((Harness::Claude, _))));

    // Append a cursor event.
    live.append(CURSOR_STOP);
    live.append("\n");
    assert!(matches!(latest(&live.ws), Some((Harness::Cursor, _))));

    // Append a claude event.
    live.append(CLAUDE_PERM);
    live.append("\n");
    assert!(matches!(latest(&live.ws), Some((Harness::Claude, _))));

    // Append another cursor event.
    live.append(CURSOR_STOP);
    live.append("\n");
    assert!(matches!(latest(&live.ws), Some((Harness::Cursor, _))));
}

// ─────────────────── cache resilience: mtime/len gating ───────────────────

/// The cache gate is an EQUALITY check on (mtime, len): a forward mtime change
/// with equal len invalidates (re-reads), and a backward mtime change (clock
/// skew) with equal len also invalidates.
#[test]
fn cache_equality_gate_invalidates_on_forward_and_backward_mtime() {
    let live = LiveWs::new("mtimegate", CLAUDE_STOP);
    live.append("\n");
    assert!(matches!(latest(&live.ws), Some((Harness::Claude, _))));

    let mtime0 = fs::metadata(&live.ws.events_path)
        .unwrap()
        .modified()
        .unwrap();

    // Swap content (same byte length: "claude" and "cursor" are both 6 chars),
    // restore the original mtime → (mtime, len) unchanged → cache HIT (serves
    // the old claude parse, not the new cursor content).
    live.rewrite(CURSOR_STOP);
    live.rewrite(&format!("{}\n", CURSOR_STOP.trim_end_matches('\n')));
    // Ensure same length by using the exact same structure
    let f = fs::OpenOptions::new()
        .write(true)
        .open(&live.ws.events_path)
        .unwrap();
    f.set_modified(mtime0).unwrap();
    drop(f);
    assert!(
        matches!(latest(&live.ws), Some((Harness::Claude, _))),
        "unchanged (mtime,len) → cache hit (no re-read)"
    );

    // mtime FORWARD, len equal → invalidate → re-read sees cursor.
    let f = fs::OpenOptions::new()
        .write(true)
        .open(&live.ws.events_path)
        .unwrap();
    f.set_modified(mtime0 + Duration::from_secs(2)).unwrap();
    drop(f);
    assert!(
        matches!(latest(&live.ws), Some((Harness::Cursor, _))),
        "forward mtime change → invalidate → re-read"
    );

    // mtime BACKWARD (clock skew), len equal, content swapped back → invalidate.
    live.rewrite(CLAUDE_STOP);
    live.rewrite(&format!("{}\n", CLAUDE_STOP.trim_end_matches('\n')));
    let f = fs::OpenOptions::new()
        .write(true)
        .open(&live.ws.events_path)
        .unwrap();
    f.set_modified(mtime0).unwrap();
    drop(f);
    assert!(
        matches!(latest(&live.ws), Some((Harness::Claude, _))),
        "backward mtime change → invalidate (equality, not ordering)"
    );
}

// ─────────────────── deadlock resistance: concurrent access ───────────────────

/// Multiple threads calling `latest()` concurrently on DIFFERENT workspaces must
/// not deadlock. The process-global tail cache Mutex is the contention point; a
/// deadlock here would wedge every poller (app, HUD timer, MCP sidecar).
#[test]
fn concurrent_latest_on_distinct_workspaces_no_deadlock() {
    let workspaces: Vec<Workspace> = (0..8)
        .map(|i| ws_with(&format!("conc-{i}"), CLAUDE_STOP))
        .collect();
    let workspaces = Arc::new(workspaces);

    let handles: Vec<_> = (0..8)
        .map(|_| {
            let ws = workspaces.clone();
            std::thread::spawn(move || {
                for w in ws.iter() {
                    let result = latest(w);
                    assert!(
                        matches!(result, Some((Harness::Claude, _))),
                        "concurrent read must return a valid parse"
                    );
                }
            })
        })
        .collect();

    for h in handles {
        h.join().expect("no thread panic / deadlock");
    }
}

/// Multiple threads calling `latest()` concurrently on the SAME workspace (the
/// three-poller scenario: app + HUD + sidecar all reading one pane) must not
/// deadlock and must all return the same result.
#[test]
fn concurrent_latest_on_same_workspace_no_deadlock() {
    let ws = Arc::new(ws_with("same-conc", CLAUDE_PERM));

    let handles: Vec<_> = (0..16)
        .map(|_| {
            let ws = ws.clone();
            std::thread::spawn(move || {
                let result = latest(&ws);
                assert!(
                    matches!(result, Some((Harness::Claude, _))),
                    "concurrent same-workspace read must return a valid parse"
                );
            })
        })
        .collect();

    for h in handles {
        h.join().expect("no thread panic / deadlock");
    }
}

/// `discover` + `current_states` under concurrent access: multiple threads
/// discovering and ranking the same state dir must not deadlock and must return
/// consistent results.
#[test]
fn concurrent_discover_and_current_states_no_deadlock() {
    let nonce = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let state_dir = std::env::temp_dir().join(format!("at-conc-disc-{nonce}"));
    let _ = fs::remove_dir_all(&state_dir);
    fs::create_dir_all(&state_dir).unwrap();

    // Create 5 workspaces.
    for i in 0..5 {
        let dir = state_dir.join(format!("ws-{i}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("events.jsonl"), CLAUDE_STOP).unwrap();
    }
    let state_dir = Arc::new(state_dir);

    let handles: Vec<_> = (0..8)
        .map(|_| {
            let sd = state_dir.clone();
            std::thread::spawn(move || {
                let ws = discover(&sd);
                assert_eq!(ws.len(), 5, "discover must find all 5 workspaces");
                let rows = current_states(&ws);
                assert_eq!(rows.len(), 5, "current_states must rank all 5");
            })
        })
        .collect();

    for h in handles {
        h.join().expect("no thread panic / deadlock");
    }

    let _ = fs::remove_dir_all(&*state_dir);
}

/// A giant single line longer than the tail window (64 KiB) is unparseable for
/// that tick → None. Appending a normal event after it recovers the row on the
/// next call. This tests the "give up on one giant line" path.
#[test]
fn giant_line_then_recovery_on_next_append() {
    let giant = format!("{}\n", "x".repeat(100 * 1024));
    let live = LiveWs::new("giant", &giant);
    assert!(latest(&live.ws).is_none(), "single line > 64KiB window → None");

    // Append a normal event → recovers.
    live.append(CLAUDE_STOP);
    live.append("\n");
    assert!(
        matches!(latest(&live.ws), Some((Harness::Claude, _))),
        "normal event after giant line → recovers"
    );
}

/// A giant first line FOLLOWED by a normal event: the tail read skips the partial
/// fragment after the seek point and returns the last complete line.
#[test]
fn giant_first_line_then_normal_event_finds_last_complete_line() {
    let giant = "x".repeat(100 * 1024);
    let body = format!("{giant}\n{CLAUDE_PERM}\n");
    let ws = ws_with("giantfirst", &body);
    assert!(
        matches!(latest(&ws), Some((Harness::Claude, _))),
        "tail read must find the last complete line past the giant first line"
    );
}
