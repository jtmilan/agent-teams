//! Resource-leak + error-path tests for the agent-teams session loop.
//!
//! The "loop" under test is the per-pane reader thread started in
//! `Supervisor::spawn` (lib.rs ~1394): a `loop { reader.read() }` that drains the
//! PTY master into a shared `Arc<Mutex<PaneBuffer>>` until EOF/error. A pane owns a
//! background THREAD, a PTY master + writer + cloned-reader FILE HANDLE, and a child
//! PROCESS. This file pins that those resources are released on every exit path:
//!
//!   - natural child exit (the loop's `Ok(0)` EOF break),
//!   - explicit `kill()` cancellation (EOF via SIGKILL → reader read error),
//!   - a spawn ERROR after the PTY is opened (no fd leak on the unwind),
//!
//! and that the buffer the loop writes into is MEMORY-bounded (cannot grow without
//! limit no matter how much a runaway agent prints).
//!
//! No agent quota is burned — every live-process case uses the `bash` test harness.
//!
//! Leak-detection strategy (portable, no valgrind/tokio-console needed in CI; this
//! crate is std-threads + std::process, not tokio):
//!   - FILE HANDLES: count `/dev/fd` entries (the calling process's open fds; a
//!     symlink to `/proc/self/fd` on Linux) before/after N spawn→kill cycles. A leak
//!     of the master/writer/reader fds would grow the count by ~2-3 per iteration.
//!   - THREAD + its MEMORY: the reader thread holds a `sink = output.clone()`. While
//!     the thread is live the `Arc<Mutex<PaneBuffer>>` strong count is 3 (the
//!     Supervisor's `output`, the thread's `sink`, and a handle we hold); once the
//!     loop breaks and the closure returns, `sink` drops → strong count falls to 2.
//!     Polling that drop is a direct, race-free signal that the thread (and the
//!     memory it pinned) was reclaimed — no `JoinHandle` is exposed to join on.
//!   - CHILD PROCESS: `is_alive()` (`try_wait`) returning false after kill proves the
//!     child was reaped (no zombie), not merely signalled.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use supervisor::*;

/// Open file-descriptor count for THIS process. `/dev/fd` exists on macOS and Linux
/// (Linux: symlink → `/proc/self/fd`). The transient dir fd `read_dir` itself opens
/// is closed when the iterator is consumed, so successive calls are comparable.
fn open_fds() -> usize {
    std::fs::read_dir("/dev/fd").map(|d| d.count()).unwrap_or(0)
}

fn bash_spec(id: &str, worktree: PathBuf) -> WorkspaceSpec {
    WorkspaceSpec {
        id: id.into(),
        harness: Harness::Bash,
        worktree,
        session_id: None,
        resume: false,
        role: None,
        is_worker: false,
        extra_dirs: vec![],
        model: None,
    }
}

fn hooks_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hooks")
}

/// Spawn a live `bash` pane in a fresh temp worktree. Bash skips all injection, so
/// the sidecar path is never read.
fn spawn_bash(id: &str) -> (Supervisor, PathBuf) {
    let dir = std::env::temp_dir().join(format!("at-leak-{id}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let state = std::env::temp_dir().join("at-leak-state");
    let sidecar = PathBuf::from("/unused/agent-teams-mcp");
    let sup = Supervisor::spawn(&bash_spec(id, dir.clone()), &hooks_dir(), &state, &sidecar)
        .expect("bash spawn");
    (sup, dir)
}

/// Poll `cond` until true or `budget` elapses. Returns whether it became true.
fn wait_until(budget: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < budget {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}

// ---------------------------------------------------------------------------
// MEMORY: the buffer the reader loop writes into is hard-bounded.
// ---------------------------------------------------------------------------

#[test]
fn pane_buffer_is_bounded_under_unbounded_flood() {
    // The reader loop calls `PaneBuffer::push` for every chunk it reads. A runaway
    // agent (or `yes`) prints forever; the retained window must NOT. Push 4 MiB into a
    // 1 KiB-cap buffer and assert the resident bytes never exceed the cap + hysteresis
    // slack — the leak this replaced was an unbounded `Vec<u8>` that grew with
    // scrollback (perf-2026-06-10 A).
    let cap = 1024usize;
    let mut b = PaneBuffer::new(cap);
    let chunk = vec![b'x'; 4096];
    let mut pushed = 0u64;
    for _ in 0..1024 {
        b.push(&chunk);
        pushed += chunk.len() as u64;
        // invariant after EVERY push: never above the compaction ceiling.
        assert!(
            b.retained().len() <= cap + cap / 2,
            "retained {} exceeded ceiling {}",
            b.retained().len(),
            cap + cap / 2
        );
    }
    // total bytes ever seen is tracked, but only a bounded tail is resident.
    assert_eq!(b.end(), pushed, "end() = total bytes pushed");
    assert!(b.base() > 0, "compaction advanced the base (front was evicted)");
    assert_eq!(b.end() - b.base(), b.retained().len() as u64, "base/end frame the window");
}

#[test]
fn pane_buffer_delta_self_heals_on_desync_without_panic() {
    // delta() is the steady-state read the app polls. The error/desync paths
    // (cursor below the evicted base, or above the stream end after a pane respawn)
    // must NOT panic or index out of bounds — they replay the whole window. A panic
    // here would poison the pane mutex and wedge the reader loop.
    let mut b = PaneBuffer::new(64);
    b.push(&vec![b'a'; 4096]); // forces eviction → base > 0
    let base = b.base();
    let end = b.end();
    assert!(base > 0 && end > base);

    // below base (evicted) → full window from base, no panic.
    let (start, bytes) = b.delta(0);
    assert_eq!(start, base);
    assert_eq!(bytes.as_slice(), b.retained());

    // above end (stale/respawned cursor) → full window, no panic.
    let (start, bytes) = b.delta(end + 9_999);
    assert_eq!(start, base);
    assert_eq!(bytes.as_slice(), b.retained());

    // exact tail → empty, start echoes the cursor (steady state).
    let (start, bytes) = b.delta(end);
    assert_eq!(start, end);
    assert!(bytes.is_empty());
}

// ---------------------------------------------------------------------------
// THREAD + CHILD: the reader loop terminates and releases its Arc on each exit path.
// ---------------------------------------------------------------------------

#[test]
fn reader_thread_exits_and_child_reaped_on_natural_exit() {
    // Natural EOF path: the child exits on its own → master read returns Ok(0) → the
    // loop breaks → the closure drops its `sink` clone. We observe the strong count
    // fall 3→2 (thread gone, its pinned memory reclaimed) and is_alive()→false (child
    // reaped, no zombie). This is the leak-free shape of a pane that finished its turn.
    let (mut sup, dir) = spawn_bash("nat");
    let handle: Arc<Mutex<PaneBuffer>> = sup.output_handle();
    assert_eq!(
        Arc::strong_count(&handle),
        3,
        "while the reader loop is live: Supervisor.output + thread.sink + this handle"
    );
    assert!(sup.is_alive(), "bash idles alive before we tell it to exit");

    sup.write(b"exit\n").unwrap();

    assert!(
        wait_until(Duration::from_secs(10), || !sup.is_alive()),
        "child must exit and be reaped (try_wait → Some) after `exit`"
    );
    assert!(
        wait_until(Duration::from_secs(10), || Arc::strong_count(&handle) == 2),
        "reader thread must break its loop on EOF and drop its Arc clone (3→2); got {}",
        Arc::strong_count(&handle)
    );

    drop(sup);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reader_thread_exits_and_child_reaped_on_kill() {
    // Cancellation path: an idle (blocked-on-read) child is force-killed. SIGKILL
    // closes the slave → the master read errors → the loop's `Err(_)` arm breaks →
    // `sink` drops. Same leak-free shape as natural exit, but driven by kill() — the
    // path a pane-close / workspace-teardown actually takes.
    let (mut sup, dir) = spawn_bash("kill");
    let handle: Arc<Mutex<PaneBuffer>> = sup.output_handle();
    assert_eq!(Arc::strong_count(&handle), 3, "reader loop live before kill");
    assert!(sup.is_alive());

    sup.kill();

    assert!(
        wait_until(Duration::from_secs(10), || !sup.is_alive()),
        "killed child must be reaped (no zombie)"
    );
    assert!(
        wait_until(Duration::from_secs(10), || Arc::strong_count(&handle) == 2),
        "reader thread must exit after the killed PTY EOFs (3→2); got {}",
        Arc::strong_count(&handle)
    );

    drop(sup);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kill_is_idempotent_and_panic_free() {
    // Teardown must tolerate double-kill and kill-after-natural-death (a pane can be
    // closed while it is already exiting — a real race). Every call is a no-op `Result`
    // swallowed inside kill(); none may panic and is_alive must stay false.
    let (mut sup, dir) = spawn_bash("idem");
    sup.kill();
    assert!(wait_until(Duration::from_secs(10), || !sup.is_alive()), "dead after first kill");
    // already dead — these must be harmless no-ops, not panics or double-reap errors.
    sup.kill();
    sup.kill();
    assert!(!sup.is_alive(), "still dead, no resurrection");
    drop(sup);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// FILE HANDLES: repeated spawn/kill cycles do not leak fds; nor does the spawn
// error path.
// ---------------------------------------------------------------------------

#[test]
fn repeated_spawn_kill_cycles_do_not_leak_file_descriptors() {
    // The fd-leak guard for the pane lifecycle. Each pane opens a PTY master, a
    // writer, and a cloned reader fd. If any escaped Drop, N cycles would leak ~2-3 fds
    // each. We fully tear each pane down (kill → reaped → reader thread exited → drop)
    // before measuring, so a stable count proves every handle was released.
    const CYCLES: usize = 20;
    // warm up one cycle so first-call lazy allocations (pty system init, etc.) don't
    // count against the delta.
    {
        let (mut sup, dir) = spawn_bash("warm");
        sup.kill();
        wait_until(Duration::from_secs(10), || !sup.is_alive());
        let h = sup.output_handle();
        wait_until(Duration::from_secs(10), || Arc::strong_count(&h) == 2);
        drop(sup);
        let _ = std::fs::remove_dir_all(&dir);
    }

    let before = open_fds();
    for i in 0..CYCLES {
        let (mut sup, dir) = spawn_bash(&format!("fd{i}"));
        let h = sup.output_handle();
        assert!(sup.is_alive(), "pane {i} alive");
        sup.write(b"echo x\n").unwrap();
        sup.kill();
        assert!(
            wait_until(Duration::from_secs(10), || !sup.is_alive()),
            "pane {i} child reaped"
        );
        // wait for the reader thread to exit so its cloned reader fd is closed BEFORE
        // we drop (drop closes master + writer; the thread owns the reader).
        assert!(
            wait_until(Duration::from_secs(10), || Arc::strong_count(&h) == 2),
            "pane {i} reader thread exited"
        );
        drop(sup);
        let _ = std::fs::remove_dir_all(&dir);
    }
    let after = open_fds();

    // A genuine leak would be ~CYCLES * 2..3 fds (40-60); allow a small slack for
    // unrelated runtime fds churning between the two samples.
    assert!(
        after <= before + 6,
        "fd leak across {CYCLES} spawn/kill cycles: before={before} after={after} (delta {})",
        after as i64 - before as i64
    );
}

#[test]
fn spawn_into_missing_cwd_does_not_leak_on_the_error_path() {
    // Error-path unwind. spawn() opens the PTY pair BEFORE the child is launched.
    // Targeting a NON-EXISTENT cwd is the failure injection: depending on the
    // platform, `spawn()` either returns Err (the early `?` must drop the pair and
    // close both fds) OR returns a pane whose child dies immediately (EOF → the reader
    // loop must break and release the thread/reader fd). Either way no resource may
    // survive. Loop it so a per-iteration leak would accumulate linearly; the assert is
    // robust to BOTH outcomes — what it pins is "no fd survives the unwind".
    const CYCLES: usize = 20;
    let state = std::env::temp_dir().join("at-leak-state");
    let sidecar = PathBuf::from("/unused/agent-teams-mcp");
    let missing = std::env::temp_dir().join(format!("at-leak-nonexistent-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&missing); // ensure it does NOT exist
    assert!(!missing.exists());

    // warm-up (lazy pty-system init shouldn't score against the delta).
    if let Ok(mut s) = Supervisor::spawn(&bash_spec("warm", missing.clone()), &hooks_dir(), &state, &sidecar) {
        s.kill();
        let h = s.output_handle();
        wait_until(Duration::from_secs(10), || Arc::strong_count(&h) == 2);
    }

    let before = open_fds();
    for i in 0..CYCLES {
        match Supervisor::spawn(
            &bash_spec(&format!("err{i}"), missing.clone()),
            &hooks_dir(),
            &state,
            &sidecar,
        ) {
            // Err path: the pair was dropped on the early return — nothing to clean.
            Err(_) => {}
            // Ok path: the child will die in the bad cwd. Force teardown and wait for
            // the reader loop to break (3→2) so its cloned fd is closed before drop.
            Ok(mut sup) => {
                let h = sup.output_handle();
                sup.kill();
                assert!(
                    wait_until(Duration::from_secs(10), || !sup.is_alive()),
                    "child must be reaped (iter {i})"
                );
                assert!(
                    wait_until(Duration::from_secs(10), || Arc::strong_count(&h) == 2),
                    "reader thread must exit on the error path (iter {i}); got {}",
                    Arc::strong_count(&h)
                );
                drop(sup);
            }
        }
    }
    let after = open_fds();
    assert!(
        after <= before + 6,
        "fd leak on the spawn error path across {CYCLES} iterations: before={before} after={after} (delta {})",
        after as i64 - before as i64
    );
}

// ---------------------------------------------------------------------------
// WORKTREE: add/remove cycles fully reclaim the on-disk worktree (no orphan dirs)
// and do not leak fds via the git subprocesses.
// ---------------------------------------------------------------------------

#[test]
fn worktree_add_remove_cycles_leave_no_orphans_or_fd_leak() {
    let repo = std::env::temp_dir().join(format!("at-leak-wt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .expect("git");
    };
    git(&["init", "-q"]);
    std::fs::write(repo.join("README.md"), "x").unwrap();
    git(&["add", "."]);
    git(&["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);

    // warm up git's first-run fd churn.
    {
        let wt = add_worktree(&repo, "wtwarm").unwrap();
        remove_worktree(&wt.git_root, "wtwarm", &wt.root).unwrap();
    }

    let before = open_fds();
    for i in 0..10 {
        let wsid = format!("wtcyc{i}");
        let wt = add_worktree(&repo, &wsid).unwrap();
        assert!(wt.root.exists(), "worktree {i} materialized");
        remove_worktree(&wt.git_root, &wsid, &wt.root).unwrap();
        assert!(!wt.root.exists(), "worktree {i} fully removed (no orphan dir)");
    }
    let after = open_fds();
    assert!(
        after <= before + 6,
        "fd leak across worktree add/remove cycles: before={before} after={after}"
    );

    let _ = std::fs::remove_dir_all(&repo);
}
