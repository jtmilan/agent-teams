---
phase: 07-bridge-hardening
plan: 05
subsystem: infra
tags: [bridge, synthesis, timeout, claude-headless, robustness]
requires:
  - phase: 07-bridge-hardening (07-01 run_authoritative_tests deadline pattern; 07-02 auto-synth)
    provides: the try_wait/kill deadline shape + bridgeSynthBusy/bridgeAutoFails absorbers
provides:
  - kill-timeout on both headless claude -p synthesis calls (bridge_synthesize + orchestrate)
  - testable run_capture_cmd(cmd, deadline) helper (two-temp-files capture)
affects: [bridge runs, auto-synth reliability]
key-files:
  modified: [app/src-tauri/src/lib.rs]
key-decisions:
  - "D43: time-box both claude -p synthesis calls (120s); kill + typed Err on overrun"
  - "Two SEPARATE temp files (stdout envelope / stderr tail) — NOT the single-file clone run_authoritative_tests uses"
patterns-established:
  - "run_capture_cmd takes a pre-built Command → deadline path is unit-testable with a stub (sh) child"
duration: ~1 session
completed: 2026-06-04
---

# Phase 07 Plan 05: claude-synthesis kill-timeout — Summary

**Both headless `claude -p` synthesis calls (fan-in `bridge_synthesize` + `orchestrate`) are now time-boxed at 120s: on overrun the child is killed and a typed `Err` returned, so a hung synthesizer can never wedge the Bridge.**

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: synthesis call has a deadline + kill | **Pass** | `run_capture_cmd` try_wait loop vs `Instant + 120s`; `kill()`+`wait()` on expiry (unit-tested: `run_capture_cmd_times_out_and_kills`) |
| AC-2: timeout returns a typed Err, never a false pass | **Pass** | "synthesis TIMED OUT (>120s) — killed; not a pass or fail" (unit-tested) |
| AC-3: both call sites covered | **Pass** | `bridge_synthesize` (fan-in) + `orchestrate` both route through `run_claude_capture` |
| AC-4: frontend absorbs the timeout | **Pass** | No frontend change needed — 07-02 `synthesizeResults` already routes a rejected invoke through `catch → bridgeAutoFails++ → finally clears bridgeSynthBusy` |
| AC-5: happy path unchanged | **Pass (mechanics)** | stdout captured verbatim → same envelope to the serde parser; stderr kept separate (unit-tested clean-stdout + stderr-tail-on-failure). Live `claude -p` happy path exercised on the next real Bridge run. |

## What Was Built

| File | Change | Purpose |
|------|--------|---------|
| `app/src-tauri/src/lib.rs` | `run_capture_cmd(cmd, deadline)` + `run_claude_capture(prompt, deadline)` added after `run_authoritative_tests`; both `claude -p` sites swapped to call it | time-boxed capture with **two** temp files (stdout envelope, stderr tail) |
| `app/src-tauri/src/lib.rs` (tests) | `mod synth_timeout_tests` — 4 tests (timeout+kill, stdout-on-success, stderr-tail-on-failure, stdout-clean-when-stderr-written) | deterministic, stub `sh` child — no real claude needed |

## Key Decision

| Decision | Rationale | Impact |
|----------|-----------|--------|
| **D43**: 120s kill-timeout on both synthesis calls; two separate temp files | a hung headless claude would wedge auto-synth indefinitely; the callers serde-parse stdout, so stderr must never interleave (the trap if it mirrored `run_authoritative_tests`' single-file clone) | bridge can't hang; envelope parse stays clean; 120s (single `claude -p`) not 240s (cold cargo compile) |

## Verification

`cargo build` ✓ · `cargo test --manifest-path app/src-tauri/Cargo.toml` → **23 lib + 6 smoke + 5 qe = 34 pass** (incl. the 4 new) · `node --check app/src/main.js` ✓.

## Deviations

- Factored `run_capture_cmd(cmd, deadline)` out of `run_claude_capture` so the deadline/kill path is unit-testable with a stub `sh` child (plan suggested "stub sleeper binary on PATH" — this is cleaner, no PATH manipulation).
- Frontend: zero change (07-02 already absorbs the Err) — confirmed, not just assumed.

## Next Phase Readiness

**Ready:** all Bridge synthesis paths are now time-bounded. **Blockers:** none. (Residual: the live-`claude` happy path is exercised on the next real Bridge run — additive, preserved-equivalent capture.)

---
*Phase: 07-bridge-hardening, Plan: 05 · Completed: 2026-06-04*
