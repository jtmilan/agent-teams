//! Load + stress tests for the bounded `ByteRing` resource buffer.
//!
//! `ByteRing` is the bounded replacement for the daemon/supervisor's previously
//! UNBOUNDED per-pane `Arc<Mutex<Vec<u8>>>` output buffer — it IS the resource
//! pool whose limit + eviction (cleanup) this suite stresses. The crate is
//! `Arc`/`Mutex`-free by design (the caller wraps it), so these tests wrap it
//! exactly as the supervisor would and hammer it from many threads.
//!
//! What this pins (the task contract):
//!   * high concurrency, 1000+ ops/sec  -> `concurrent_pushes_*`, throughput floors
//!   * limits enforced                  -> `len() <= capacity()` ALWAYS, every test
//!   * resource pooling stress          -> shared `Arc<Mutex<ByteRing>>`, mixed sizes
//!   * cleanup under sustained load     -> eviction keeps retained bytes FLAT while
//!                                          `total_pushed` grows without bound
//!
//! Determinism: chunk sizes/contents derive from loop indices (no RNG, no clock in
//! any assertion) so a failure reproduces. The ONLY timing assertion is a *floor*
//! (>= 1000 ops/sec) set ~1000x below the real in-memory rate, so it flags a
//! catastrophic (e.g. accidental O(n^2)) regression, never scheduler noise. A
//! flaky test is a bug, so nothing here asserts an upper bound or a tight rate.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use agent_teams_ringbuf::ByteRing;

/// Deterministic chunk length for (thread, index): 1..=13 bytes, no RNG.
fn chunk_len(t: usize, i: usize) -> usize {
    ((t * 1_000_003 + i) % 13) + 1
}

/// High concurrency: 16 threads share ONE ring and push 64k chunks total into a
/// small cap. Every push, mid-flight, must keep `len() <= cap` and the accounting
/// identity `evicted() + len() == total_pushed()`. The final `total_pushed()` is
/// checked against an INDEPENDENT byte sum, proving every push applied exactly
/// once (no lost or double-counted push under contention).
#[test]
fn concurrent_pushes_preserve_cap_and_accounting() {
    const THREADS: usize = 16;
    const PER: usize = 4_000; // 64_000 pushes total across the pool
    const CAP: usize = 256; // small cap -> heavy eviction (cleanup) pressure

    let ring = Arc::new(Mutex::new(ByteRing::with_capacity(CAP)));

    let mut expected_total: u64 = 0;
    for t in 0..THREADS {
        for i in 0..PER {
            expected_total += chunk_len(t, i) as u64;
        }
    }

    let start = Instant::now();
    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let ring = Arc::clone(&ring);
            thread::spawn(move || {
                for i in 0..PER {
                    let chunk = vec![0xABu8; chunk_len(t, i)];
                    let mut g = ring.lock().unwrap();
                    g.push(&chunk);
                    // Invariants must hold after EVERY push, mid-flight.
                    assert!(
                        g.len() <= g.capacity(),
                        "len {} exceeded cap {}",
                        g.len(),
                        g.capacity()
                    );
                    assert_eq!(
                        g.evicted() + g.len() as u64,
                        g.total_pushed(),
                        "accounting drift mid-load"
                    );
                }
            })
        })
        .collect();
    for h in handles {
        h.join().expect("worker thread panicked");
    }
    let elapsed = start.elapsed();

    let g = ring.lock().unwrap();
    // Limit enforced: retained bytes never exceed the bound.
    assert!(g.len() <= CAP);
    // Cleanup: with 64k tiny pushes into a 256-byte cap the ring is saturated,
    // so it retains EXACTLY CAP bytes and evicts the rest.
    assert_eq!(g.len(), CAP, "a saturated ring should retain exactly CAP");
    // No push lost / double-counted: total is the exact independent sum.
    assert_eq!(g.total_pushed(), expected_total);
    // The defining accounting identity, post-load.
    assert_eq!(g.evicted() + g.len() as u64, g.total_pushed());

    let ops = (THREADS * PER) as f64;
    let rate = ops / elapsed.as_secs_f64();
    eprintln!("ringbuf concurrent push rate: {rate:.0} ops/sec ({ops} ops in {elapsed:?})");
    assert!(rate >= 1000.0, "throughput {rate:.0} ops/sec below 1000 floor");
}

/// Sustained load: 1M pushes through a 1 KiB cap. Retained memory stays FLAT (the
/// leak-fix contract — "memory is flat regardless of how much output a pane
/// produces"), capacity is immutable, and eviction accounts for everything but the
/// retained tail.
#[test]
fn sustained_load_keeps_memory_flat() {
    const OPS: usize = 1_000_000;
    const CAP: usize = 1_024;

    let mut ring = ByteRing::with_capacity(CAP);
    let mut expected_total: u64 = 0;
    let start = Instant::now();
    for i in 0..OPS {
        let len = (i % 7) + 1;
        ring.push(&vec![0x5Au8; len]);
        expected_total += len as u64;
        // Sample the bound cheaply (keeps the loop fast) while still proving it
        // holds THROUGHOUT, not only at the end.
        if i % 4096 == 0 {
            assert!(ring.len() <= CAP);
        }
    }
    let elapsed = start.elapsed();

    assert!(ring.len() <= CAP, "retained {} exceeded cap {CAP}", ring.len());
    assert_eq!(ring.capacity(), CAP, "capacity must be immutable under load");
    assert_eq!(ring.total_pushed(), expected_total);
    // Memory flat: evicted == everything except the retained tail.
    assert_eq!(ring.evicted(), expected_total - ring.len() as u64);
    assert!(
        ring.evicted() >= expected_total - CAP as u64,
        "expected near-total eviction under sustained overflow"
    );

    let rate = OPS as f64 / elapsed.as_secs_f64();
    eprintln!("ringbuf sustained push rate: {rate:.0} ops/sec");
    assert!(rate >= 1000.0, "throughput {rate:.0} ops/sec below 1000 floor");
}

/// Mixed push sizes — including pushes LARGER than the cap — from many threads.
/// The `len() <= cap` bound holds no matter the push shape.
#[test]
fn cap_holds_under_mixed_oversize_pushes_concurrent() {
    const THREADS: usize = 8;
    const PER: usize = 2_000;
    const CAP: usize = 64;

    let ring = Arc::new(Mutex::new(ByteRing::with_capacity(CAP)));
    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let ring = Arc::clone(&ring);
            thread::spawn(move || {
                for i in 0..PER {
                    // Deterministically include pushes far larger than the cap.
                    let len = if (t + i) % 5 == 0 { CAP * 3 } else { (i % CAP) + 1 };
                    let chunk = vec![0xCDu8; len];
                    let mut g = ring.lock().unwrap();
                    g.push(&chunk);
                    assert!(
                        g.len() <= CAP,
                        "len {} > cap {CAP} after {len}-byte push",
                        g.len()
                    );
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let g = ring.lock().unwrap();
    assert!(g.len() <= CAP);
    assert_eq!(g.evicted() + g.len() as u64, g.total_pushed());
}

/// Extreme cleanup: a zero-cap ring retains NOTHING under load, yet still counts
/// every byte (`total_pushed`) and evicts all of it (`evicted == total`).
#[test]
fn zero_cap_retains_nothing_but_counts_under_load() {
    const THREADS: usize = 8;
    const PER: usize = 5_000;

    let ring = Arc::new(Mutex::new(ByteRing::with_capacity(0)));
    let mut expected_total: u64 = 0;
    for t in 0..THREADS {
        for i in 0..PER {
            expected_total += chunk_len(t, i) as u64;
        }
    }

    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let ring = Arc::clone(&ring);
            thread::spawn(move || {
                for i in 0..PER {
                    let mut g = ring.lock().unwrap();
                    g.push(&vec![1u8; chunk_len(t, i)]);
                    assert_eq!(g.len(), 0, "zero-cap ring must retain nothing");
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let g = ring.lock().unwrap();
    assert_eq!(g.len(), 0);
    assert!(g.recent().is_empty());
    assert_eq!(g.total_pushed(), expected_total);
    assert_eq!(g.evicted(), expected_total, "every pushed byte is evicted at cap 0");
}
