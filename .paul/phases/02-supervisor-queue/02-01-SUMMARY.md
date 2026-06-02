---
phase: 02-supervisor-queue
plan: 01
subsystem: orchestration
tags: [pty, portable-pty, git-worktree, supervisor, rust]
requires:
  - phase: 01-spine
    provides: state_adapter::inject (per-workspace hook injection)
provides:
  - supervisor crate — spawn harness in a PTY inside a git worktree, stream I/O, lifecycle
  - cargo workspace root (fixes the `-p` deviation; shared target)
key-files:
  created: [Cargo.toml (workspace), core/supervisor/src/lib.rs, core/supervisor/tests/pty.rs]
key-decisions:
  - "portable-pty 0.8.1 for PTY spawn/IO (compiled clean)"
  - "background reader thread → Arc<Mutex<Vec<u8>>> output buffer; take_writer for input"
  - "Bash test harness skips injection → PTY plumbing tested without burning agent quota"
duration: ~part of MVP build session
completed: 2026-06-02
---

# Phase 02 Plan 01: PTY Supervisor + Worktree

**A real PTY session supervisor: spawns a harness CLI (claude/cursor; bash for tests) in a git worktree with Phase-01 hooks injected + `AGENT_TEAMS_STATE_DIR` set, streams output via a background reader thread, accepts input, and exposes is_alive/kill. portable-pty 0.8.1 compiled clean; 2 supervisor tests + full workspace (10 tests) green.**

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|---|---|---|
| AC-1: worktree isolation | **Pass** | `worktree_add_then_remove` test: `agent-teams/wsx` branch + dir created, then removed |
| AC-2: spawn with hooks + state-dir env | **Pass (code+Phase01)** | spawn() calls `inject()` for claude/cursor (proven Phase 01) + `cmd.env(AGENT_TEAMS_STATE_DIR)`; full live wiring re-checked at 02-03 GUI verify |
| AC-3: PTY I/O round-trip | **Pass** | `pty_io_roundtrip`: wrote `echo hello-pty-42`, read it back from the PTY within 5s |
| AC-4: lifecycle | **Pass** | is_alive() true after spawn; kill() works |

## Files

| File | Change | Purpose |
|---|---|---|
| `Cargo.toml` | Created | workspace root (members: state-adapter, supervisor) |
| `core/supervisor/src/lib.rs` | Created | Harness registry + add/remove_worktree + Supervisor (spawn/write/snapshot/is_alive/kill) |
| `core/supervisor/tests/pty.rs` | Created | worktree + PTY I/O + lifecycle |

## Deviations
- Workspace root created → `cargo test -p <crate>` now works (resolves the Phase-01 `-p` note).
- AC-2's live claude/cursor spawn-with-hooks is exercised at the 02-03 final GUI verify (tests use bash to avoid quota burn) — honest partial, code path proven.

## Next
02-02: Tauri shell + xterm.js — render a Supervisor's PTY in a webview, type into it.

---
*Phase 02-supervisor-queue, Plan 01 · Completed 2026-06-02*
