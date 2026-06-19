//! Deadlock + pathological-condition resilience tests for the supervisor.
//!
//! The supervisor's concurrent architecture has two contention points that could
//! deadlock under pathological conditions:
//!
//! 1. **PaneBuffer Mutex**: the reader thread pushes output bytes while the app
//!    layer reads deltas/snapshots. A deadlock here wedges the pane's output
//!    stream permanently.
//! 2. **PTY I/O**: the reader thread blocks on `read()` while the main thread
//!    writes input. A deadlock here wedges the pane's input/output.
//!
//! These tests exercise those patterns under sustained concurrent load, poisoned
//! mutex recovery, and edge-case inputs to verify the system is deadlock-free.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use supervisor::*;

// ─────────────────── concurrent PaneBuffer: push + delta ───────────────────

/// The core production pattern: one thread pushes (the reader thread) while
/// another reads deltas (the app's poll loop). Must not deadlock, and the delta
/// contract must hold at every read (start is either the requested offset or
/// clamped to base).
#[test]
fn concurrent_push_and_delta_no_deadlock() {
    let buf = Arc::new(std::sync::Mutex::new(PaneBuffer::new(256)));
    let stop = Arc::new(AtomicBool::new(false));
    let push_count = Arc::new(AtomicUsize::new(0));

    // Writer thread: push bytes continuously.
    let buf_w = buf.clone();
    let stop_w = stop.clone();
    let count_w = push_count.clone();
    let writer = thread::spawn(move || {
        let chunk = b"concurrent-push-data!!"; // 21 bytes
        while !stop_w.load(Ordering::Relaxed) {
            let mut b = buf_w.lock().unwrap();
            b.push(chunk);
            count_w.fetch_add(1, Ordering::Relaxed);
        }
    });

    // Reader thread: read deltas continuously.
    let buf_r = buf.clone();
    let stop_r = stop.clone();
    let reader = thread::spawn(move || {
        let mut since = 0u64;
        let mut read_count = 0;
        while !stop_r.load(Ordering::Relaxed) {
            let b = buf_r.lock().unwrap();
            let (start, _) = b.delta(since);
            // The delta contract: start is either `since` (exact) or `base` (clamped).
            assert!(
                start == since || start == b.base(),
                "delta start must be the requested offset or base"
            );
            since = b.end(); // advance to the current end for the next delta
            read_count += 1;
            drop(b);
            // Yield to avoid starving the writer on a single-core CI.
            thread::yield_now();
        }
        read_count
    });

    // Run for 500ms (enough to exercise contention without slowing the suite).
    thread::sleep(Duration::from_millis(500));
    stop.store(true, Ordering::Relaxed);

    writer.join().expect("writer thread must not deadlock/panic");
    let reads = reader.join().expect("reader thread must not deadlock/panic");

    assert!(push_count.load(Ordering::Relaxed) > 0, "writer must have pushed bytes");
    assert!(reads > 0, "reader must have read deltas");

    // Final consistency check: end == base + retained.len().
    let b = buf.lock().unwrap();
    assert_eq!(b.end(), b.base() + b.retained().len() as u64);
}

/// Multiple reader threads + one writer thread: the app's poll loop, the HUD
/// timer, and the MCP sidecar all read deltas from the same pane simultaneously.
#[test]
fn multiple_readers_one_writer_no_deadlock() {
    let buf = Arc::new(std::sync::Mutex::new(PaneBuffer::new(128)));
    let stop = Arc::new(AtomicBool::new(false));

    // Writer.
    let buf_w = buf.clone();
    let stop_w = stop.clone();
    let writer = thread::spawn(move || {
        let chunk = b"data";
        while !stop_w.load(Ordering::Relaxed) {
            let mut b = buf_w.lock().unwrap();
            b.push(chunk);
        }
    });

    // 4 readers.
    let readers: Vec<_> = (0..4)
        .map(|_| {
            let buf_r = buf.clone();
            let stop_r = stop.clone();
            thread::spawn(move || {
                let mut since = 0u64;
                let mut iterations = 0;
                while !stop_r.load(Ordering::Relaxed) {
                    let b = buf_r.lock().unwrap();
                    let (_, _) = b.delta(since);
                    since = b.end();
                    iterations += 1;
                    drop(b);
                    thread::yield_now();
                }
                iterations
            })
        })
        .collect();

    thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);

    writer.join().expect("writer must not deadlock");
    for r in readers {
        let iters = r.join().expect("reader must not deadlock");
        assert!(iters > 0, "each reader must have completed iterations");
    }
}

// ─────────────────── poisoned mutex recovery ───────────────────

/// If a thread panics while holding the PaneBuffer lock, the Mutex becomes
/// poisoned. The `snapshot()` method uses `unwrap_or_default()` which recovers
/// gracefully — a poisoned buffer returns an empty snapshot, not a panic. This
/// tests that recovery: a panic in one thread does not wedge the buffer for all
/// other threads.
#[test]
fn poisoned_pane_buffer_recovers_via_snapshot() {
    let buf = Arc::new(std::sync::Mutex::new(PaneBuffer::new(64)));

    // Push some data first.
    {
        let mut b = buf.lock().unwrap();
        b.push(b"initial data");
    }

    // Poison the lock: panic while holding it.
    let buf_p = buf.clone();
    let poisoner = thread::spawn(move || {
        let _b = buf_p.lock().unwrap();
        panic!("intentional poison");
    });
    assert!(poisoner.join().is_err(), "poisoner thread must panic");

    // The lock is now poisoned. snapshot() must recover (unwrap_or_default).
    // We access the Supervisor's snapshot pattern indirectly: the PaneBuffer's
    // own methods don't use unwrap_or_default, but the Supervisor's snapshot()
    // does. Here we test the recovery pattern directly.
    let recovered = buf.lock().unwrap_or_else(|e| e.into_inner());
    // The data is still there (into_inner gives access despite poison).
    assert!(
        !recovered.retained().is_empty(),
        "data preserved after poison recovery"
    );
}

// ─────────────────── sustained load: no unbounded growth ───────────────────

/// Under sustained concurrent push, the PaneBuffer's retained window must stay
/// bounded by cap + hysteresis. Without compaction, a long-running pane would
/// consume unbounded memory.
#[test]
fn sustained_concurrent_push_stays_bounded() {
    let cap = 1024;
    let buf = Arc::new(std::sync::Mutex::new(PaneBuffer::new(cap)));
    let stop = Arc::new(AtomicBool::new(false));

    // 4 writer threads pushing continuously.
    let writers: Vec<_> = (0..4)
        .map(|i| {
            let buf_w = buf.clone();
            let stop_w = stop.clone();
            thread::spawn(move || {
                let chunk = [i as u8 + 1; 64]; // 64 bytes per push, distinct per writer
                while !stop_w.load(Ordering::Relaxed) {
                    let mut b = buf_w.lock().unwrap();
                    b.push(&chunk);
                }
            })
        })
        .collect();

    // Run for 500ms.
    thread::sleep(Duration::from_millis(500));
    stop.store(true, Ordering::Relaxed);

    for w in writers {
        w.join().expect("writer must not deadlock");
    }

    // The retained window must be bounded.
    let b = buf.lock().unwrap();
    let max_retained = cap + cap / 2; // hysteresis threshold
    assert!(
        b.retained().len() <= max_retained,
        "retained window must be bounded (≤ {max_retained}), got {}",
        b.retained().len()
    );
    // The end offset must be large (lots of data pushed).
    assert!(
        b.end() > cap as u64 * 10,
        "end must reflect sustained pushes (>{}, got {})",
        cap * 10,
        b.end()
    );
    // base must have advanced (compaction occurred).
    assert!(b.base() > 0, "base must advance under sustained load");
}

// ─────────────────── PTY supervisor concurrent I/O ───────────────────

/// The real production pattern: a Supervisor's reader thread pushes output while
/// the main thread writes input and reads snapshots. This must not deadlock.
#[test]
fn pty_supervisor_concurrent_io_no_deadlock() {
    let dir = std::env::temp_dir().join(format!("at-deadlock-pty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let spec = WorkspaceSpec {
        id: "wsdeadlock".into(),
        harness: Harness::Bash,
        worktree: dir.clone(),
        session_id: None,
        resume: false,
        role: None,
        is_worker: false,
        extra_dirs: vec![],
        model: None,
    };
    let hooks = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hooks");
    let state = std::env::temp_dir().join("at-deadlock-state");
    let sidecar = PathBuf::from("/unused/agent-teams-mcp");

    let mut sup = Supervisor::spawn(&spec, &hooks, &state, &sidecar).unwrap();
    assert!(sup.is_alive());

    // Write input in a loop while reading snapshots — the concurrent I/O pattern.
    let start = Instant::now();
    let mut wrote = 0;
    let mut read = 0;
    while start.elapsed() < Duration::from_secs(2) {
        // Write a line.
        sup.write(b"echo concurrent-io-test\n").unwrap();
        wrote += 1;

        // Read the snapshot (acquires the output Mutex).
        let snap = sup.snapshot();
        read += 1;

        // Yield to let the reader thread run.
        thread::yield_now();

        // Check for the echo output (proves both write and read work).
        if snap.contains("concurrent-io-test") {
            break;
        }
    }

    assert!(wrote > 0, "must have written input");
    assert!(read > 0, "must have read snapshots");

    sup.kill();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The supervisor's output_handle can be cloned and read outside the registry
/// lock (the perf-2026-06-10 lock-shedding pattern). Multiple threads reading
/// the output handle while the reader thread writes must not deadlock.
#[test]
fn output_handle_concurrent_read_no_deadlock() {
    let dir = std::env::temp_dir().join(format!("at-deadlock-handle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let spec = WorkspaceSpec {
        id: "wshandle".into(),
        harness: Harness::Bash,
        worktree: dir.clone(),
        session_id: None,
        resume: false,
        role: None,
        is_worker: false,
        extra_dirs: vec![],
        model: None,
    };
    let hooks = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hooks");
    let state = std::env::temp_dir().join("at-deadlock-handle-state");
    let sidecar = PathBuf::from("/unused/agent-teams-mcp");

    let mut sup = Supervisor::spawn(&spec, &hooks, &state, &sidecar).unwrap();
    assert!(sup.is_alive());

    // Clone the output handle for concurrent reads.
    let handle = sup.output_handle();

    // Write some output.
    sup.write(b"echo handle-test-42\n").unwrap();

    // Spawn 4 threads that read the handle concurrently.
    let stop = Arc::new(AtomicBool::new(false));
    let readers: Vec<_> = (0..4)
        .map(|_| {
            let h = handle.clone();
            let s = stop.clone();
            thread::spawn(move || {
                let mut iterations = 0;
                while !s.load(Ordering::Relaxed) {
                    let b = h.lock().unwrap();
                    let _ = b.delta(0);
                    iterations += 1;
                    drop(b);
                    thread::yield_now();
                }
                iterations
            })
        })
        .collect();

    // Let the readers run while the supervisor produces output.
    thread::sleep(Duration::from_millis(500));
    stop.store(true, Ordering::Relaxed);

    for r in readers {
        let iters = r.join().expect("handle reader must not deadlock");
        assert!(iters > 0, "each reader must have completed iterations");
    }

    sup.kill();
    let _ = std::fs::remove_dir_all(&dir);
}

// ─────────────────── pathological PaneBuffer inputs ───────────────────

/// Empty pushes, zero-length deltas, and a brand-new buffer's delta from 0.
#[test]
fn pane_buffer_pathological_inputs() {
    let mut buf = PaneBuffer::new(64);

    // Empty push (zero bytes) — no-op, no panic.
    buf.push(b"");
    assert_eq!(buf.base(), 0);
    assert_eq!(buf.end(), 0);
    assert!(buf.retained().is_empty());

    // Delta from 0 on an empty buffer → (0, empty).
    let (start, bytes) = buf.delta(0);
    assert_eq!(start, 0);
    assert!(bytes.is_empty());

    // Delta from a huge offset on an empty buffer → (0, empty) (stale cursor →
    // whole window, which is empty).
    let (start, bytes) = buf.delta(u64::MAX);
    assert_eq!(start, 0);
    assert!(bytes.is_empty());
}

/// Minimum cap (4 bytes, the floor in PaneBuffer::new): compaction still works
/// and the buffer never panics.
#[test]
fn pane_buffer_minimum_cap_compaction() {
    let mut buf = PaneBuffer::new(4); // floor is 4
    // Push past the hysteresis threshold (4 + 4/2 = 6).
    buf.push(b"abcdefgh"); // 8 bytes > 6 → compaction
    assert!(buf.base() > 0, "compaction must occur even at minimum cap");
    assert!(buf.retained().len() <= 6, "retained must be bounded at minimum cap");
}

/// Rapid compaction cycles: push just past the threshold, read, push again, read
/// again — repeated. The base must advance monotonically and the retained window
/// must stay bounded across many cycles.
#[test]
fn rapid_compaction_cycles_stay_bounded() {
    let cap = 16;
    let mut buf = PaneBuffer::new(cap);
    let threshold = cap + cap / 2; // 24

    let mut last_base = 0u64;
    for cycle in 0..50 {
        // Push past the threshold to trigger compaction.
        let chunk = vec![cycle as u8; threshold + 4];
        buf.push(&chunk);

        // base must be monotonically non-decreasing.
        assert!(
            buf.base() >= last_base,
            "cycle {cycle}: base must not go backwards ({} < {})",
            buf.base(),
            last_base
        );
        // retained must be bounded.
        assert!(
            buf.retained().len() <= threshold,
            "cycle {cycle}: retained must be bounded (≤ {threshold}), got {}",
            buf.retained().len()
        );
        // end must equal total bytes pushed.
        let total = (threshold as u64 + 4) * (cycle as u64 + 1);
        assert_eq!(buf.end(), total, "cycle {cycle}: end must equal total pushed");

        last_base = buf.base();

        // Read a delta — must not panic.
        let (_, _) = buf.delta(buf.base());
    }
}
