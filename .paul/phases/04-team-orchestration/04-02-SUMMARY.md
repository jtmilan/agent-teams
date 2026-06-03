---
phase: 04-team-orchestration
plan: 02
subsystem: infra
tags: [claude-resume, session-id, cursor-continue, git-worktree, tauri, localStorage]

requires:
  - phase: 04-team-orchestration/04-01
    provides: Worktree{cwd, root, git_root, branch}, deterministic pane→cwd mapping
provides:
  - resume-aware harness spawn (claude --session-id / --resume, cursor --continue)
  - add_worktree reuse of a live worktree dir (no re-add error on reopen)
  - per-pane session ids minted on create + persisted, replayed on reopen
affects: [04-03 orchestrator]

tech-stack:
  added: []
  patterns:
    - "stable per-pane session id (uuid) → claude --session-id on create, --resume on reopen"
    - "resume = frontend-driven replay (localStorage-owned id); backend stays stateless across restart (D7)"

key-files:
  created: []
  modified:
    - core/supervisor/src/lib.rs
    - core/supervisor/tests/pty.rs
    - core/supervisor/examples/probe_claude.rs
    - app/src-tauri/src/lib.rs
    - app/src/main.js

key-decisions:
  - "D19: resume is CONVERSATION-level (transcript), not full git-state persistence"
  - "D20: session id is frontend-owned + persisted in localStorage; backend stateless across restart"
  - "D21: cursor resume = --continue (no settable id); claude = dictated --session-id + --resume"

patterns-established:
  - "session_args(harness, id, resume) pure arg-builder — unit-testable without spawning"
  - "add_worktree reuses an existing live worktree (dirty-kept or same-session) instead of erroring"

duration: ~50min
started: 2026-06-03T07:30:00Z
completed: 2026-06-03T08:20:00Z
---

# Phase 04 Plan 02: Persistence / Resume Summary

**Reopening a dormant workspace now continues the prior agent CONVERSATION (`claude --resume <id>` / `cursor-agent --continue`) instead of spawning a blank agent — the resume mechanic was proven headlessly before any plumbing.**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~50 min |
| Tasks | 3 + headless pre-verification |
| Files modified | 5 |
| Tests | core 17 pass (8 suites); +6 new (4 session_args, 1 worktree-reuse, +1 spec field updates) |

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: Reopen resumes the conversation (claude) | Pass (headless) + Pending GUI | Proven via `--print` round-trip incl. worktree-delete-recreate; full GUI path pending user |
| AC-2: Fresh create dictates + persists a session id | Pass | `--session-id <uuid>`; uuid stored in def, survives restart as dormant row |
| AC-3: Reopen reuses an existing worktree dir | Pass | `worktree_reused_when_dir_exists` integration test (preserves uncommitted file) |
| AC-4: Cursor reopen uses --continue, no-prior safe | Pass (unit) | `session_args(Cursor,_,true) == ["--continue"]`; create = none |
| AC-5: No regressions | Pass | full core suite green; create/add-agent/close/fallback paths untouched |

## Verification Results

- **Headless resume round-trip (the load-bearing proof):** `claude --session-id <uuid> -p "codeword BANANA"` → `claude --resume <uuid> -p "what's the codeword?"` → **BANANA**, and again **after deleting + recreating the worktree at the same path** → **BANANA** (transcript is cwd-path-keyed, lives in `~/.claude/projects/`, outside the worktree). `claude -c` (continue) → BANANA. This is exactly the reopen-after-restart path.
- `cargo test` (core): **17 passed, 8 suites.**
- `cargo check` (app backend): clean (187 crates).
- `node --check app/src/main.js`: OK.

## What Was Built

| File | Change | Purpose |
|------|--------|---------|
| `core/supervisor/src/lib.rs` | Modified | `WorkspaceSpec{session_id, resume}`; `session_args()` pure arg-builder; spawn pushes flags; `add_worktree` reuses a live worktree dir; 4 unit tests |
| `core/supervisor/tests/pty.rs` | Modified | `worktree_reused_when_dir_exists` test; spec-field updates |
| `core/supervisor/examples/probe_claude.rs` | Modified | spec-field update |
| `app/src-tauri/src/lib.rs` | Modified | `spawn_workspace` accepts `session_id: Option<String>` + `resume: Option<bool>`, sets them on the spec |
| `app/src/main.js` | Modified | per-pane `sessionIds[]` minted on create, persisted in def, replayed (`resume=true`) on reopen |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| D19: resume = conversation-level only | Harnesses persist transcripts cwd-keyed; full git-state survival is out of scope | A CLEAN worktree resets to committed git state on restart; the existing dirty-keep sweep preserves uncommitted files. **Not marketed as full persistence.** |
| D20: session id frontend-owned (localStorage) | Backend state_root is wiped on startup (D7); the durable store that survives restart is localStorage | Backend stays stateless across restart; resume is a frontend-driven replay, not a live-PTY reattach |
| D21: claude dictated id + `--resume`; cursor `--continue` | claude supports `--session-id`; cursor has no settable id but supports `--continue` (1:1 with pane cwd) | Deterministic resume for claude; best-effort for cursor |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Auto-fixed | 1 | `examples/probe_claude.rs` also constructed `WorkspaceSpec` → updated for new fields (compile fix) |
| Scope additions | 0 | — |
| Deferred | 0 | — |

**Total impact:** none beyond the compile-fix; scope held to the 3 planned changes.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| `cargo test` failed: `examples/probe_claude.rs` missing new spec fields | Added `session_id: None, resume: false` to the example |

## Next Phase Readiness

**Ready:**
- Resume mechanic proven + wired end-to-end through code; 04-03 orchestrator can dispatch to resumable panes.

**Concerns / known limits (intentional):**
- **GUI-verify pending** — the conversation-resume-in-a-real-PTY path can only be confirmed by clicking the Tauri app (cannot be driven headlessly). All buildable + mechanic verification is green. See the consolidated GUI checklist at phase end.
- Clean worktrees reset git file state on restart (D19) — by design; dirty ones are kept by the existing sweep.
- `claude --resume <id>` on a missing transcript degrades to an error in-pane (PTY stays alive); not blocking.

**Blockers:** None.

---
*Phase: 04-team-orchestration, Plan: 02*
*Completed: 2026-06-03*
</content>
