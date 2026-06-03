---
phase: 04-team-orchestration
plan: 01
subsystem: infra
tags: [git-worktree, sparse-checkout, tauri, rust, localStorage, ux]

requires:
  - phase: 02-supervisor-queue
    provides: add_worktree/remove_worktree, PTY supervisor, WorkspaceSpec
  - phase: 03-workspaces-browser
    provides: workspace model, create modal, worktree sweep registry
provides:
  - git-root-aware sparse-checkout worktrees (subfolder targets stay small)
  - Worktree { cwd, root, git_root, branch } return type
  - app tracks git_root + worktree_root (meta + sweep registry key off these)
  - faster create: last-used defaults, Enter-to-submit, ⚡ Quick Create
affects: [04-02 persistence, 04-03 orchestrator]

tech-stack:
  added: []
  patterns:
    - "git worktree add --no-checkout + cone sparse-checkout scoped to subpath"
    - "agent cwd = worktree_root/subpath; removal/sweep use worktree_root + git_root"

key-files:
  created: []
  modified:
    - core/supervisor/src/lib.rs
    - core/supervisor/tests/pty.rs
    - app/src-tauri/src/lib.rs
    - app/src/main.js
    - app/src/index.html
    - app/src/styles.css

key-decisions:
  - "D15: worktree scoping = git-root detect + cone sparse-checkout (not skip-worktree, not git-root-only)"
  - "Worktree lives at <git_root>/.agent-teams-worktrees/<id> (moved off the selected subfolder)"

patterns-established:
  - "add_worktree returns cwd vs root vs git_root; callers must use the right one"
  - "non-git target → Err at rev-parse (before creating anything) → caller runs in folder"

duration: ~45min
started: 2026-06-03T00:00:00Z
completed: 2026-06-03T00:45:00Z
---

# Phase 04 Plan 01: Worktree scoping + faster create Summary

**Subfolder workspace targets now create cone-sparse-checkout worktrees that materialize only that subtree (no more whole-repo/vault copies, ~137 MB/pane → subtree size); workspace creation gained last-used defaults, Enter-to-submit, and a ⚡ Quick Create that repeats the last def with no modal.**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~45 min |
| Tasks | 4 (3 auto + 1 human-verify), all PASS |
| Files modified | 6 |
| Tests | core 11 pass (10 → 11, +sparse subfolder test) |

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: Scoped worktree for a subfolder of a larger repo | Pass | New core test `worktree_subfolder_is_sparse` asserts only the subtree + root files materialize; `other/big` excluded; agent cwd = subfolder. Live-verified. |
| AC-2: Repo-root target unchanged (full worktree) | Pass | `worktree_add_then_remove` asserts cwd == root, git_root == repo when selected is the root |
| AC-3: Non-git target falls back, no empty dir | Pass | add_worktree Errs at `rev-parse --show-toplevel` before creating anything → caller runs in the folder; nothing left behind |
| AC-4: Clean removal + sweep after scoping | Pass | meta stores `(git_root, worktree_root)`; close + startup sweep key off these; app builds clean |
| AC-5: Faster create | Pass | modal defaults to `at_last_harness`/`at_last_count`; Enter in Name/folder submits; ⚡ Quick Create spawns from last def. Live-verified. |

## Accomplishments

- Killed the headline bloat: targeting a subfolder of a large repo (e.g. `~/Memory/apps/agent-teams`, git root = the whole vault) no longer checks out the entire repo — cone sparse-checkout scopes it to the subtree.
- `add_worktree` returns `Worktree { cwd, root, git_root, branch }`; the Tauri app threads `git_root` + `worktree_root` through `meta` and the orphan-sweep registry so removal targets the correct path.
- Workspace creation is now low-friction: defaults remembered, Enter submits, ⚡ Quick Create for one-click repeats.

## Task Commits

| Task | Commit | Type | Description |
|------|--------|------|-------------|
| 1: sparse worktree in supervisor | `90ac3f7` | feat | git-root + cone sparse-checkout; Worktree struct; +sparse test |
| 2: track root vs cwd in app | `90ac3f7` | feat | meta `(git_root, worktree_root)`; spawn cwd; close/sweep |
| 3: faster create | `90ac3f7` | feat | defaults + Enter-submit + ⚡ Quick Create |
| Plan + state | `eb0b169`, state chores | docs | plan doc + STATE/ROADMAP |

(All three code tasks landed in one commit `90ac3f7`.)

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `core/supervisor/src/lib.rs` | Modified | `add_worktree` git-root + sparse; `Worktree` struct; `git_out` helper |
| `core/supervisor/tests/pty.rs` | Modified | updated existing test; +`worktree_subfolder_is_sparse` |
| `app/src-tauri/src/lib.rs` | Modified | meta `Option<(git_root, worktree_root)>`; spawn uses cwd + cleans on spawn-fail; close/registry |
| `app/src/main.js` | Modified | last-used defaults, `submitModal()` + Enter, `quickCreate()` |
| `app/src/index.html` | Modified | ⚡ `#ws-quick-btn` in WORKSPACES header |
| `app/src/styles.css` | Modified | quick-btn styling |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| D15: scope via git-root detect + cone sparse-checkout | git worktrees are repo-level; sparse is the only way to materialize just a subtree while staying a real worktree | subfolder targets stay small; agent cwd = subfolder |
| Worktree root at `<git_root>/.agent-teams-worktrees/<id>` | avoid deep nesting inside the selected subfolder; one consistent location per repo | sweep/registry store the worktree root explicitly, so location is free |
| Clean worktree on spawn failure | avoid leaking a worktree the registry wouldn't catch (registered after spawn) | more robust than Phase 03 path |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Scope additions | 2 | +sparse Rust test (beyond "throwaway test"); spawn-failure cleanup |
| Behavior change | 1 | worktree placement moved selected → git_root (sensible; sweep unaffected) |
| Deferred | 0 | — |

**Total impact:** Tightened the plan, no scope creep.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| Exact sparse-checkout incantation uncertain | Validated `worktree add --no-checkout` → `sparse-checkout init --cone` → `set <sub>` → `checkout` on a throwaway repo before coding, then cemented as a Rust test |

## Next Phase Readiness

**Ready:** small, fast-to-create isolated worktrees make 04-02 (persistence) and 04-03 (orchestrator) pleasant to iterate on (no GB-scale churn per test).
**Concerns:** worktree now sits at the repo's git root (`<git_root>/.agent-teams-worktrees/`) — for a multi-project monorepo, all projects' worktrees pool there. Acceptable; revisit if it confuses.
**Blockers:** None.

---
*Phase: 04-team-orchestration, Plan: 01*
*Completed: 2026-06-03*
