---
phase: 03-workspaces-browser
plan: 01
subsystem: ui
tags: [tauri, xterm, workspaces, localStorage, grid]

requires:
  - phase: 02-supervisor-queue
    provides: per-PTY spawn_workspace/close_workspace, ranked queue, grid/focus host, per-tile header
provides:
  - frontend "workspace" grouping over per-PTY backend (no backend change)
  - two-section sidebar (WHO NEEDS YOU + WORKSPACES)
  - workspace create-with-N-agents, per-row add-agent, group close, dormant reopen
  - click-to-focus pane selection within grid
affects: [v1 HUD, multi-pane view, scheduler]

tech-stack:
  added: []
  patterns:
    - "workspace = frontend grouping (wsId -> paneIds); backend stays per-PTY"
    - "machine-safe pane ids (${wsId}-p${n}) never derived from the user's display Name"
    - "relayout() scoped to activeWs.paneIds; other workspaces hidden but alive (D7)"

key-files:
  created: []
  modified:
    - app/src/main.js
    - app/src/index.html
    - app/src/styles.css

key-decisions:
  - "Backend stays per-PTY; a workspace is a pure frontend grouping (advisor)"
  - "Pane id derived from wsId, not the Name field, since it becomes a git branch/worktree"
  - "Persist workspace defs only; PTYs don't survive restart -> dormant reopen rows (D7)"
  - "Per-row + opens a harness picker (changed from silent same-harness clone during verify)"

patterns-established:
  - "setActive/focusTop switch activeWs to the clicked pane's owner before relayout"
  - "relayout() iterates all sessions, shows only active-ws members, hides the rest"
  - "click-to-focus: setActivePane moves the active outline without leaving grid"

duration: ~90min (incl. live verify)
started: 2026-06-02T16:00:00Z
completed: 2026-06-02T17:40:00Z
---

# Phase 03 Plan 01: Workspaces Summary

**Flat per-PTY tiles consolidated into named, color-dotted Workspaces — a frontend grouping over the unchanged per-PTY backend, with a two-section sidebar, create-with-N-agents, per-row add (harness picker), group close, and dormant reopen.**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~90 min (incl. live verify) |
| Tasks | Frontend model + sidebar + modal + persistence |
| Files modified | 3 (main.js, index.html, styles.css) |
| Backend changes | 0 |

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: Two-section sidebar (WHO NEEDS YOU above WORKSPACES) | Pass | Live-verified |
| AC-2: Create workspace with N agents + Name field | Pass | "Agents-team" (4 agents) created live; Name defaults to folder basename |
| AC-3: Switch workspace → grid shows only active ws panes | Pass | relayout() scoped to activeWs.paneIds; others display:none, PTY alive |
| AC-4: Per-row `+` adds an agent | Pass | Now opens a harness picker (claude/cursor/bash); spawned p4 live |
| AC-5: `✕` closes group → kills PTYs + removes worktrees | Pass | close loops close_workspace (kill PTY + remove_worktree from Phase 02) |
| AC-6: needs_human → amber dot + WHO NEEDS YOU | Pass (logic) | Dot/queue logic in renderWorkspaces; not explicitly triggered an approval during verify (claude folder-trust prompt is not a hook-deferred needs_human) |
| AC-7: Restart → dormant rows; click respawns N panes | Pass | Live-verified reopen of "Agents-team" after app reload |
| AC-8: Click-to-focus pane (verify add) | Pass | setActivePane moves active outline; ⤢/⌘G maximize |

## Accomplishments

- `workspaces` model (`wsId -> {name,color,repo,harness,paneIds,counter,count,dormant}`) layered over the per-PTY backend with **zero backend changes**.
- Five advisor-flagged wiring landmines all handled: owner-switch on `setActive`/`focusTop`, explicit hide of non-active panes in `relayout()`, splice-on-close, active-ws-scoped window resize, machine-safe ids.
- Persistence of workspace defs to `localStorage:at_workspaces`; dormant grey "reopen" rows respawn N panes in place (same wsId, no duplicate).

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src/main.js` | Modified | workspaces model, helpers (spawnPane/createWorkspace/addAgent/closeWorkspaceGroup/setActiveWs/reopenWorkspace), renderWorkspaces, persistence, scoped relayout/resize, setActivePane |
| `app/src/index.html` | Modified | two-section rail (WORKSPACES list + header), modal Name field |
| `app/src/styles.css` | Modified | workspace rows (dot/name/badge/+/✕), section headers |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| Backend stays per-PTY; workspace is frontend grouping | Avoid rename churn (advisor) | No backend risk; grid/resize/z-index inherited |
| Pane id from wsId, not Name | id becomes git branch/worktree | User-facing Name can be arbitrary |
| Per-row `+` → harness picker | User wanted per-agent harness choice (verify) | spawnPane takes harness override; ws.harness stays default |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Scope additions (verify-driven) | 2 | click-to-focus fix; per-row harness picker |
| Deferred | 1 | needs_human amber dot not explicitly exercised (logic present) |

- **click-to-focus** (commit `865fc4d`): clicking a grid tile body did nothing; added `setActivePane`.
- **per-agent harness picker** (commit `865fc4d`): `+` now opens the modal in "add" mode.

## Next Phase Readiness

**Ready:** named workspaces are the unit v1 features (HUD, multi-pane, scheduler) attach to.
**Concerns:** closing the last pane via per-tile `✕` leaves an empty badge-0 row until group-✕ (cosmetic; filtered from persistence). needs_human amber dot unverified end-to-end.
**Blockers:** None.

---
*Phase: 03-workspaces-browser, Plan: 01*
*Completed: 2026-06-02*
