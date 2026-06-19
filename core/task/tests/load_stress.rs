//! Load + stress tests for the task transition-log write path.
//!
//! `append_transition` is documented as THE concurrency-safe write path: an
//! `O_APPEND` handle per call + a single `write_all` of a whole `\n`-terminated
//! line, so N concurrent appenders never clobber and never tear a line. The
//! read-modify-write store path (`upsert_task`/`write_tasks`) is the multi-writer
//! HAZARD this design exists to avoid, so this suite deliberately hammers ONLY the
//! append/create/transition surface — that is the loop the task contract is about.
//!
//! What this pins (the task contract):
//!   * high concurrency, 1000+ ops/sec  -> `concurrent_genesis_appends_*`
//!   * limits enforced                  -> caps are SSOT consts; the boundary count
//!                                          primitive (`per-task line count`,
//!                                          `log_task_ids` dedup) reports correctly;
//!                                          `validate_title` rejects oversize
//!   * resource pooling stress          -> many threads appending to ONE log file
//!   * cleanup under sustained load      -> append-only log has no cleanup; instead
//!                                          we prove tolerant reads survive garbage
//!                                          debris (partial/foreign lines)
//!
//! Hermetic: a hand-rolled `Scratch` tempdir (this crate forbids a `tempfile`
//! dev-dep), removed on Drop. Caller-supplied `at` timestamps keep it clock-free.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use agent_teams_task::{
    append_transition, create_task, current_lifecycle, log_task_ids, read_transitions, transition,
    validate_title, Actor, Lifecycle, Transition, MAX_TASKS, MAX_TASK_TITLE_BYTES,
    MAX_TRANSITIONS_PER_TASK,
};

/// A unique scratch dir, cleaned on Drop. The log file is a child of it.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Self {
        static C: AtomicU64 = AtomicU64::new(0);
        let n = C.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "at-task-load-{tag}-{}-{}-{}",
            std::process::id(),
            nanos,
            n
        ));
        std::fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    fn log(&self) -> PathBuf {
        self.root.join("x-tasks-log.jsonl")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// High concurrency: 16 threads append 3200 genesis lines into ONE log file.
/// Proves the `O_APPEND` single-syscall contract end to end — NO lost writes
/// (every append lands), NO torn writes (every line is whole, valid JSON), and the
/// boundary's dedup count primitive (`log_task_ids`) sees every distinct task.
#[test]
fn concurrent_genesis_appends_no_lost_or_torn_writes() {
    const THREADS: usize = 16;
    const PER: usize = 200; // 3200 genesis lines into one file

    let s = Scratch::new("genesis");
    let log = Arc::new(s.log());

    let start = Instant::now();
    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let log = Arc::clone(&log);
            thread::spawn(move || {
                for i in 0..PER {
                    let id = format!("t{t}_{i}");
                    create_task(
                        log.as_path(),
                        &id,
                        &format!("title {t}/{i}"),
                        Actor::Operator,
                        (t * PER + i) as u64,
                    )
                    .expect("append failed under concurrency");
                }
            })
        })
        .collect();
    for h in handles {
        h.join().expect("worker thread panicked");
    }
    let elapsed = start.elapsed();

    // No lost writes: every append landed and parsed.
    let txns = read_transitions(log.as_path());
    assert_eq!(
        txns.len(),
        THREADS * PER,
        "lost / dropped appends under concurrency"
    );

    // No torn writes: raw non-empty line count == parsed count. `read_transitions`
    // only drops blank/garbage lines, so equality proves every line is a whole,
    // valid JSON object (no interleaved / half-written line).
    let raw = std::fs::read_to_string(log.as_path()).unwrap();
    let nonempty_lines = raw.lines().filter(|l| !l.trim().is_empty()).count();
    assert_eq!(nonempty_lines, THREADS * PER, "a torn / interleaved line was written");
    assert_eq!(nonempty_lines, txns.len(), "a line failed to parse -> torn write");

    // Every genesis is distinct + countable (the boundary's MAX_TASKS dedup count).
    assert_eq!(log_task_ids(&txns).len(), THREADS * PER);

    let ops = (THREADS * PER) as f64;
    let rate = ops / elapsed.as_secs_f64();
    eprintln!("task concurrent append rate: {rate:.0} ops/sec ({ops} ops in {elapsed:?})");
    assert!(rate >= 1000.0, "throughput {rate:.0} ops/sec below 1000 floor");
}

/// Concurrent lifecycle chains into one shared log: each of 64 tasks is driven
/// Created -> Doing -> Review -> Done from its own thread. The fold must be exact
/// for every task (interleaved appends never corrupt another task's history).
#[test]
fn concurrent_lifecycle_chains_fold_correctly() {
    const TASKS: usize = 64;

    let s = Scratch::new("lifecycle");
    let log = Arc::new(s.log());

    // Seed all genesis lines first (deterministic, sequential).
    for k in 0..TASKS {
        create_task(log.as_path(), &format!("k{k}"), "t", Actor::Operator, 0).unwrap();
    }

    let handles: Vec<_> = (0..TASKS)
        .map(|k| {
            let log = Arc::clone(&log);
            thread::spawn(move || {
                let id = format!("k{k}");
                let by = Actor::Pane {
                    workspace_id: format!("ws{k}"),
                };
                transition(log.as_path(), &id, Some(Lifecycle::Created), Lifecycle::Doing, by.clone(), 1).unwrap();
                transition(log.as_path(), &id, Some(Lifecycle::Doing), Lifecycle::Review, by.clone(), 2).unwrap();
                transition(log.as_path(), &id, Some(Lifecycle::Review), Lifecycle::Done, by, 3).unwrap();
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    let txns = read_transitions(log.as_path());
    assert_eq!(txns.len(), TASKS * 4, "genesis + 3 transitions per task");
    for k in 0..TASKS {
        let id = format!("k{k}");
        assert_eq!(
            current_lifecycle(&txns, &id),
            Lifecycle::Done,
            "task {id} did not fold to Done"
        );
        let per = txns.iter().filter(|t| t.task_id == id).count();
        assert_eq!(per, 4, "task {id} has the wrong transition count");
    }
}

/// The caps are a stable on-disk / boundary contract — pin the SSOT values so a
/// silent loosening is caught.
#[test]
fn caps_are_the_documented_ssot_values() {
    assert_eq!(MAX_TASKS, 10_000);
    assert_eq!(MAX_TRANSITIONS_PER_TASK, 64);
    assert_eq!(MAX_TASK_TITLE_BYTES, 4_096);
}

/// The per-task transition cap is enforced at the MCP boundary, which reads the
/// log and counts. This proves the COUNT primitive the boundary relies on: a task
/// driven to exactly `MAX_TRANSITIONS_PER_TASK` lines reports that count, so a
/// `>= MAX` guard fires on the next append. (The crate stays append-only-no-read;
/// the count lives at the boundary, so we test the count, not a crate-side reject.)
#[test]
fn per_task_transition_cap_is_countable_at_boundary() {
    let s = Scratch::new("txncap");
    let log = s.log();
    let id = "loopy";

    create_task(&log, id, "t", Actor::Operator, 0).unwrap(); // line 1: genesis Created
    let mut cur = Lifecycle::Created;
    let mut at = 1u64;
    // Append legal Doing<->Review cycling until the task hits the cap.
    while read_transitions(&log)
        .iter()
        .filter(|t| t.task_id == id)
        .count()
        < MAX_TRANSITIONS_PER_TASK
    {
        let next = match cur {
            Lifecycle::Created => Lifecycle::Doing,
            Lifecycle::Doing => Lifecycle::Review,
            _ => Lifecycle::Doing,
        };
        transition(&log, id, Some(cur), next, Actor::Operator, at).unwrap();
        cur = next;
        at += 1;
    }

    let count = read_transitions(&log)
        .iter()
        .filter(|t| t.task_id == id)
        .count();
    assert_eq!(count, MAX_TRANSITIONS_PER_TASK, "filled to the cap exactly");
    // The boundary guard: at the cap, the next transition would be rejected.
    assert!(count >= MAX_TRANSITIONS_PER_TASK, "boundary `>= cap` check would fire");
}

/// An oversize title is rejected AND appends nothing — the validate-then-append
/// contract holds even at the byte boundary.
#[test]
fn oversize_title_rejected_and_appends_nothing() {
    // Boundary: exactly MAX is OK, MAX+1 is rejected.
    assert!(validate_title(&"x".repeat(MAX_TASK_TITLE_BYTES)).is_ok());
    assert!(validate_title(&"x".repeat(MAX_TASK_TITLE_BYTES + 1)).is_err());

    let s = Scratch::new("titlecap");
    let log = s.log();
    let before = read_transitions(&log).len();
    let big = "x".repeat(MAX_TASK_TITLE_BYTES + 1);
    assert!(
        create_task(&log, "big", &big, Actor::Operator, 0).is_err(),
        "oversize title must be rejected"
    );
    assert_eq!(
        read_transitions(&log).len(),
        before,
        "a rejected create must append NOTHING"
    );
}

/// Sustained debris: blank + foreign + half-written lines interleaved with valid
/// ones. The tolerant reader keeps the valid lines, skips garbage, never panics,
/// and the fold stays correct — the read path survives a messy on-disk log.
#[test]
fn read_transitions_tolerant_of_interleaved_garbage() {
    use std::io::Write;

    let s = Scratch::new("garbage");
    let log = s.log();

    create_task(&log, "a", "t", Actor::Operator, 0).unwrap();
    {
        let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        f.write_all(b"\n").unwrap(); // blank
        f.write_all(b"{ not valid json\n").unwrap(); // torn / foreign
        f.write_all(b"   \n").unwrap(); // whitespace-only
    }
    transition(&log, "a", Some(Lifecycle::Created), Lifecycle::Doing, Actor::Operator, 1).unwrap();

    let txns = read_transitions(&log);
    assert_eq!(txns.len(), 2, "tolerant read keeps the 2 valid lines, skips garbage");
    assert_eq!(current_lifecycle(&txns, "a"), Lifecycle::Doing);
}

/// `append_transition` directly (the lowest-level write) is also lossless under
/// concurrency — a raw fan-in of N appenders to one file yields N readable lines.
#[test]
fn raw_append_transition_lossless_under_fanin() {
    const THREADS: usize = 12;
    const PER: usize = 150;

    let s = Scratch::new("rawappend");
    let log = Arc::new(s.log());

    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let log = Arc::clone(&log);
            thread::spawn(move || {
                for i in 0..PER {
                    let txn = Transition {
                        task_id: format!("r{t}"),
                        from: Some(Lifecycle::Doing),
                        to: Lifecycle::Review,
                        by: Actor::Pane {
                            workspace_id: format!("ws{t}"),
                        },
                        at: i as u64,
                        title: None,
                    };
                    append_transition(log.as_path(), &txn).expect("append failed");
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    let txns = read_transitions(log.as_path());
    assert_eq!(txns.len(), THREADS * PER, "raw fan-in lost or tore a line");
}
