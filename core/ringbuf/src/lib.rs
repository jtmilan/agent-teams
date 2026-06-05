//! A **bounded per-pane output ring buffer** for Agent Teams (Phase 08/09).
//!
//! # Why this crate exists
//! Today each live pane's PTY output is captured in an **unbounded**
//! `Arc<Mutex<Vec<u8>>>` (`core/supervisor` `Supervisor.output`), and the GUI
//! pulls the *whole* buffer every poll (`Supervisor::snapshot` → lossy-UTF-8
//! string) and diffs it against its own `last_len` to append the delta into
//! xterm. That is fine for a GUI you quit, but a **leak in a long-lived daemon**:
//! the buffer grows for the multi-day life of the pane
//! (`.paul/phases/08-daemon/08-01-PLAN.md` hard-problem #7).
//!
//! [`RingBuffer`] replaces that `Vec<u8>` with a fixed-capacity window: it
//! retains only the most recent `cap` bytes of scrollback, evicting the oldest as
//! new output arrives, so memory is bounded regardless of how long the pane runs.
//! [`RingBuffer::snapshot`] serves the retained recent-scrollback window — the
//! cheap "re-attach" payload a relaunched GUI repaints from.
//!
//! # The delta cursor (groundwork laid here; protocol stubbed)
//! Beyond a leak fix, the daemon needs the whole-buffer poll to become a
//! **snapshot + delta subscription**: re-attach gets one snapshot, then only the
//! bytes written since. To make that possible across eviction, this buffer tracks
//! [`RingBuffer::total_written`] — an **absolute, monotonic** count of every byte
//! ever pushed (including evicted ones). The retained window therefore covers the
//! absolute offset range `[base_offset(), total_written())`. A subscriber holds a
//! [`Cursor`] (an absolute offset); a future delta read returns the bytes from
//! `cursor` to `total_written`, or signals "cursor older than `base_offset` →
//! re-snapshot." That accounting is built and tested here; the **delta delivery +
//! streaming channel are the daemon Sub-build 3 protocol and are deliberately
//! left STUBBED** (see [`RingBuffer::delta_since`]). This lane builds the real
//! invariant buffer; it does not pick the subscription wire shape.
//!
//! # Seam — bytes, not lines, not frames
//! The buffer is a raw byte window. UTF-8 interpretation happens at the edge
//! ([`RingBuffer::snapshot_lossy`] is the drop-in for `Supervisor::snapshot`);
//! eviction can split a multi-byte UTF-8 sequence, which lossy decoding tolerates
//! exactly as the current whole-buffer path already does.

use std::collections::VecDeque;

/// An absolute byte offset into a pane's total output stream — monotonic, and
/// **stable across eviction** (it indexes the logical stream, not the retained
/// window). A future delta subscriber holds one of these; see the crate-level
/// note on [`RingBuffer::delta_since`].
pub type Cursor = u64;

/// A fixed-capacity ring buffer over a pane's PTY output bytes.
///
/// Invariant: `len() <= capacity()` at all times. `total_written()` is the
/// absolute count of every byte ever [`push`](RingBuffer::push)ed (evicted bytes
/// still counted), so the retained window spans absolute offsets
/// `[base_offset(), total_written())`.
#[derive(Debug, Clone)]
pub struct RingBuffer {
    buf: VecDeque<u8>,
    cap: usize,
    total_written: u64,
}

impl RingBuffer {
    /// Create an empty ring buffer retaining at most `cap` bytes. `cap` is
    /// clamped to `>= 1` (a zero-capacity buffer would retain nothing and is a
    /// degenerate state — mirror the `max`-clamp discipline used elsewhere in the
    /// codebase).
    pub fn new(cap: usize) -> Self {
        let cap = cap.max(1);
        RingBuffer {
            buf: VecDeque::with_capacity(cap),
            cap,
            total_written: 0,
        }
    }

    /// Append `bytes` to the buffer, evicting the oldest bytes as needed to keep
    /// the retained window within `capacity()`. Every byte is counted in
    /// [`total_written`](RingBuffer::total_written), even one evicted in the same
    /// call. If a single `push` is larger than the capacity, only its **last
    /// `cap` bytes** are retained (you cannot retain more than the window).
    pub fn push(&mut self, bytes: &[u8]) {
        self.total_written += bytes.len() as u64;
        if bytes.len() >= self.cap {
            // Incoming alone fills/overflows the window: keep only its tail.
            self.buf.clear();
            self.buf.extend(&bytes[bytes.len() - self.cap..]);
            return;
        }
        self.buf.extend(bytes);
        while self.buf.len() > self.cap {
            self.buf.pop_front();
        }
    }

    /// The retained scrollback window, oldest byte first. This is the re-attach
    /// payload — a relaunched client repaints from it, then follows deltas.
    pub fn snapshot(&self) -> Vec<u8> {
        let (head, tail) = self.buf.as_slices();
        let mut out = Vec::with_capacity(self.buf.len());
        out.extend_from_slice(head);
        out.extend_from_slice(tail);
        out
    }

    /// The retained window as a lossy-UTF-8 string — the **drop-in replacement**
    /// for `core/supervisor` `Supervisor::snapshot`. Eviction may split a
    /// multi-byte sequence; lossy decoding tolerates it, exactly as the current
    /// whole-buffer path does.
    pub fn snapshot_lossy(&self) -> String {
        String::from_utf8_lossy(&self.snapshot()).into_owned()
    }

    /// Number of bytes currently retained. Always `<= capacity()`.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Whether the buffer currently retains no bytes.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// The retention bound (the clamped `cap` from [`new`](RingBuffer::new)).
    pub fn capacity(&self) -> usize {
        self.cap
    }

    /// Absolute count of every byte ever pushed, including evicted ones —
    /// monotonically non-decreasing. The upper bound (exclusive) of the retained
    /// window's absolute offset range, and the cursor a fresh subscriber starts
    /// from.
    pub fn total_written(&self) -> Cursor {
        self.total_written
    }

    /// Absolute offset of the oldest retained byte: `total_written() - len()`.
    /// A subscriber [`Cursor`] older than this has fallen off the window and must
    /// re-snapshot. Never underflows (`len() <= total_written()` always).
    pub fn base_offset(&self) -> Cursor {
        self.total_written - self.buf.len() as u64
    }

    /// **STUB — daemon Sub-build 3 streaming protocol; not built in this lane.**
    ///
    /// The real method returns the bytes written since `cursor` (an absolute
    /// offset) for an attached subscriber, or signals that `cursor < base_offset()`
    /// so the caller re-snapshots. The byte accounting it needs
    /// ([`total_written`](RingBuffer::total_written) / [`base_offset`](RingBuffer::base_offset))
    /// is built and tested here, but the delta **delivery** is part of the
    /// long-lived subscription channel (snapshot-then-deltas re-attach protocol,
    /// `08-01-PLAN.md` Sub-build 3) whose wire shape is not settled in this lane.
    /// Deliberately left unimplemented, mirroring the daemon lane's `todo!()`
    /// launch surface. No test exercises it.
    pub fn delta_since(&self, _cursor: Cursor) -> Vec<u8> {
        todo!(
            "delta read is the daemon Sub-build 3 streaming subscription \
             (snapshot + deltas over a long-lived channel); the cursor accounting \
             is ready (total_written/base_offset) but the protocol is out of scope \
             for the ring-buffer lane — see 08-01-PLAN.md"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The core invariant: pushing far more than capacity never grows the
    /// retained window beyond `cap`.
    #[test]
    fn bounded_never_exceeds_capacity() {
        let mut rb = RingBuffer::new(8);
        for _ in 0..100 {
            rb.push(b"0123456789"); // 1000 bytes total through an 8-byte window
        }
        assert!(rb.len() <= rb.capacity());
        assert_eq!(rb.len(), 8);
    }

    /// Eviction drops the OLDEST bytes; the window holds the most recent `cap`.
    #[test]
    fn eviction_drops_oldest() {
        let mut rb = RingBuffer::new(4);
        rb.push(b"abcdef"); // single push longer than cap → keep last 4
        assert_eq!(rb.snapshot(), b"cdef");

        let mut rb = RingBuffer::new(4);
        rb.push(b"ab");
        rb.push(b"cd");
        rb.push(b"ef"); // "abcdef" streamed in 2-byte chunks → still "cdef"
        assert_eq!(rb.snapshot(), b"cdef");
    }

    /// A single push larger than the whole window keeps only its tail, and still
    /// counts every byte as written.
    #[test]
    fn single_push_larger_than_cap_keeps_tail() {
        let mut rb = RingBuffer::new(3);
        rb.push(b"abcdefg");
        assert_eq!(rb.snapshot(), b"efg");
        assert_eq!(rb.total_written(), 7);
        assert_eq!(rb.len(), 3);
    }

    /// `total_written` is absolute and monotonic — it counts evicted bytes too,
    /// so it is a valid delta cursor basis.
    #[test]
    fn total_written_is_monotonic_absolute() {
        let mut rb = RingBuffer::new(4);
        assert_eq!(rb.total_written(), 0);
        rb.push(b"abc");
        assert_eq!(rb.total_written(), 3);
        rb.push(b"defgh"); // evicts past bytes, but the count keeps climbing
        assert_eq!(rb.total_written(), 8);
        assert!(rb.len() <= 4);
    }

    /// `base_offset = total_written - len`, equals the number of evicted bytes,
    /// and the window covers `[base_offset, total_written)`.
    #[test]
    fn base_offset_tracks_evicted_bytes() {
        let mut rb = RingBuffer::new(4);
        rb.push(b"abcdef"); // 6 written, 4 retained ("cdef"), 2 evicted
        assert_eq!(rb.total_written(), 6);
        assert_eq!(rb.base_offset(), 2);
        assert_eq!(rb.base_offset(), rb.total_written() - rb.len() as u64);
    }

    /// Within capacity, the snapshot is exactly what was pushed (no loss).
    #[test]
    fn snapshot_returns_retained_window() {
        let mut rb = RingBuffer::new(100);
        rb.push(b"hello ");
        rb.push(b"world");
        assert_eq!(rb.snapshot(), b"hello world");
        assert_eq!(rb.len(), 11);
        assert_eq!(rb.total_written(), 11);
        assert_eq!(rb.base_offset(), 0);
    }

    /// `snapshot_lossy` is the drop-in for `Supervisor::snapshot` (UTF-8 in,
    /// String out).
    #[test]
    fn snapshot_lossy_roundtrips_utf8() {
        let mut rb = RingBuffer::new(64);
        rb.push("héllo→".as_bytes());
        assert_eq!(rb.snapshot_lossy(), "héllo→");
    }

    /// A fresh buffer is empty with a zeroed cursor.
    #[test]
    fn empty_buffer_starts_zeroed() {
        let rb = RingBuffer::new(16);
        assert!(rb.is_empty());
        assert_eq!(rb.len(), 0);
        assert_eq!(rb.total_written(), 0);
        assert_eq!(rb.base_offset(), 0);
        assert_eq!(rb.snapshot(), b"");
    }

    /// `cap` is clamped to `>= 1`; a zero request does not panic or divide by zero.
    #[test]
    fn zero_capacity_is_clamped_to_one() {
        let mut rb = RingBuffer::new(0);
        assert_eq!(rb.capacity(), 1);
        rb.push(b"xyz");
        assert_eq!(rb.snapshot(), b"z");
        assert_eq!(rb.total_written(), 3);
    }

    /// Boundary: a push of EXACTLY `cap` bytes hits the `bytes.len() >= cap`
    /// branch with `==` and retains the whole push (the existing tail-only test
    /// only covers the strictly-larger case).
    #[test]
    fn push_exactly_cap_fills_window() {
        let mut rb = RingBuffer::new(4);
        rb.push(b"abcd"); // len == cap
        assert_eq!(rb.snapshot(), b"abcd");
        assert_eq!(rb.len(), 4);
        assert_eq!(rb.total_written(), 4);
        assert_eq!(rb.base_offset(), 0);
        // one more byte now evicts the oldest
        rb.push(b"e");
        assert_eq!(rb.snapshot(), b"bcde");
        assert_eq!(rb.base_offset(), 1);
    }

    /// Sweep the window invariants after EVERY push of a varied sequence
    /// (empty push, within-cap, over-cap): `len <= cap`, `total_written` exact,
    /// `base_offset == total_written - len`, and `snapshot().len() == len()`.
    #[test]
    fn window_invariants_hold_across_many_pushes() {
        let mut rb = RingBuffer::new(16);
        let chunks: [&[u8]; 7] = [
            b"a",
            b"bcde",
            b"",
            b"fghijklmno",
            b"pqrstuvwxyz0123456789", // 21 bytes > cap → tail-only path
            b"!",
            b"xy",
        ];
        let mut expected_total: u64 = 0;
        for c in chunks {
            rb.push(c);
            expected_total += c.len() as u64;
            assert!(rb.len() <= rb.capacity(), "len exceeded capacity");
            assert_eq!(rb.total_written(), expected_total);
            assert_eq!(rb.base_offset(), rb.total_written() - rb.len() as u64);
            assert_eq!(rb.snapshot().len(), rb.len(), "snapshot len != len()");
        }
    }

    /// Force the VecDeque's internal ring to wrap (pops then extends) so
    /// `as_slices()` returns a non-empty (head, tail) split, and assert
    /// `snapshot` reassembles the two slices in the correct logical order.
    #[test]
    fn snapshot_correct_when_deque_wraps_internally() {
        let mut rb = RingBuffer::new(6);
        rb.push(b"abcdef"); // full, contiguous
        rb.push(b"gh"); // evict a,b → "cdefgh"; internal buffer now wraps
        rb.push(b"ij"); // evict c,d → "efghij"
        assert_eq!(rb.snapshot(), b"efghij");
        assert_eq!(rb.snapshot_lossy(), "efghij");
        assert_eq!(rb.len(), 6);
    }

    /// PROPERTY (dep-free deterministic LCG): drive ~512 random pushes through several
    /// small capacities and assert the window invariants after EVERY push — a far wider
    /// wraparound exercise than the fixed-chunk sweep above.
    #[test]
    fn invariants_hold_over_randomized_push_sequences() {
        let mut seed: u64 = 0xC2B2_AE3D_27D4_EB4F;
        let rng = |s: &mut u64| -> u32 {
            *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (*s >> 33) as u32
        };
        for cap in [1usize, 2, 3, 7, 16] {
            let mut rb = RingBuffer::new(cap);
            let mut expected_total: u64 = 0;
            for _ in 0..512 {
                let len = (rng(&mut seed) % 10) as usize; // 0..9 bytes, incl. > cap
                let bytes: Vec<u8> = (0..len).map(|_| (rng(&mut seed) & 0xff) as u8).collect();
                rb.push(&bytes);
                expected_total += len as u64;
                assert!(rb.len() <= rb.capacity(), "len exceeded cap");
                assert_eq!(rb.total_written(), expected_total, "total_written drifted");
                assert_eq!(rb.base_offset(), rb.total_written() - rb.len() as u64, "base_offset relation");
                assert_eq!(rb.snapshot().len(), rb.len(), "snapshot len != len()");
            }
        }
    }
}
