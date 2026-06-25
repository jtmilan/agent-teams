---
phase: 09-surfaces (Tier A)
plan: 01 (umbrella scope + D46; Tier A slice of the decomposition)
subsystem: ui
tags: [surfaces, board, diff-viewer, alt-view, model-a, single-source, core-task]
completed: 2026-06-05 (landed); GUI-verify OPERATOR-OWED
provides:
  - read-only diff viewer over an agent's git worktree (diff_changed_files / diff_unified / diff_read_file)
  - state-machine alt-view board (machine-owned columns, Model-A auto-placement, cross-column drag = NO-OP)
  - core/task — the first durable backend product entity (sibling-of-state_root, survives D7 wipe)
key-decisions:
  - "D46: override PRD §12 CUT for the v2 surfaces; scope Tier A (alt-view board + diff viewer + core/task) as the wedge-safe MVP, Queue stays primary"
  - "D48: core/task landed as the durable prerequisite; Tier A board derives columns from the adapter State (machine-owned), never sets state"
key-files:
  created: [core/task/src/lib.rs]
  modified: [app/src/main.js, app/src/styles.css, app/src-tauri/src/lib.rs]
---

# Phase 09 — Surfaces Tier A Summary

**The wedge-safe slice of the D46 override LANDED on main (D48, `7c78184`): a read-only diff viewer over an agent's worktree, a state-machine alt-view board (machine-owned columns, auto-placed cards, drag forbidden across columns), and `core/task` — the product's first durable, human-owned backend entity (sibling of state_root, survives the D7 startup wipe). The ranked Queue stays the default/primary surface. Tier A is runtime-UNVERIFIED — it awaits the operator's hands-on Tauri GUI-verify (09-T1).**

## What landed (D48, main `7c78184`)

- **Read-only diff viewer (AC-5).** New read-only Tauri commands (`diff_changed_files` / `diff_unified` / `diff_read_file`, `app/src-tauri/src/lib.rs`) shell `git diff` + changed-file list for a workspace's worktree, rendered client-side against the D27 tokens. No write path; `write_to_pane`'s `is_alive` gate (D30) is untouched.
- **Alt-view board, Tier A (AC-2/AC-3/AC-6).** `BOARD_COLS` are machine-state buckets ("Needs you" / "Working" / "Scheduled" / "Idle" / "Done" / "Error" / "Starting"); `columnFor(row)` auto-places each card from the adapter `State`. Cross-column drag is a NO-OP (Model A — the app reflects state, never sets it). In-column order reuses the single-source `rank()`; no second ranker. The board is an opt-in toggle alongside the Queue — the Queue stays default/primary and ⌘⇧J is unchanged.
- **`core/task` — the durable prerequisite (AC-1).** New crate (`core/task/src/lib.rs`): `Task{id,title,column,order,created_at,updated_at, opt workspace_id/pane_id/run_id}` with `Column{Backlog,Doing,Review,Done}`; `tasks_path` resolves a `*-tasks.jsonl` **sibling of state_root** (survives the D7 wipe, proven by `survives_state_root_wipe`); `read_tasks` / `write_tasks` (full-rewrite) / `upsert_task`. By design there is **no status/state field** — machine status is computed by `rank()`, never stored. Landed INERT here (no app CRUD wrapper yet); consumed later by Phase 14.

## Tier B consolidation (scope change)

The 09-01 PLAN anticipated a sub-build **09-03b "Tier B" true-kanban** (human-workflow columns over persisted Tasks, cross-column drag mutates + persists). That work was **CONSOLIDATED into Phase 14** (14-T2 / D-2 of `14-01-PLAN.md`) and **shipped in PR #232** — there is now exactly ONE home for true-kanban, under the Phase-D gate. **09-T4 is the dropped duplicate** (do not re-author it in Phase 09). `core/task` (09-02) is NOT superseded — it is the foundation Phase 14 builds on; the Tier A board + diff viewer (09-03a) stay here.

## Acceptance Criteria Results

| AC | Status | Note |
|----|--------|------|
| AC-1 core/task durable, sibling of state_root, survives D7 wipe | Pass (D48) | `survives_state_root_wipe` test green; landed INERT (consumed by Phase 14) |
| AC-2 board columns derive from state machine, never replaces Queue | Pass (code) | machine-state `BOARD_COLS`; in-column order via single-source `rank()` |
| AC-3 board placement machine-owned (Model A); cross-column drag forbidden | Pass (code) | `columnFor` auto-places; cross-column drag is a NO-OP |
| AC-5 read-only diff viewer over the worktree | Pass (code) | `diff_*` read-only commands; no new write path |
| AC-6 wedge preserved (Queue default, ⌘⇧J unchanged) | Pass (code) | board/diff are additive opt-in views |
| AC-4 true kanban (Tier B, cross-column drag persists) | N/A here | CONSOLIDATED into Phase 14 (14-T2, PR #232); 09-T4 dropped |

## OPERATOR-OWED — 09-T1 (Tier A GUI-verify)

Tier A is **runtime-UNVERIFIED** — Tauri cannot be driven headlessly, so the surfaces await the operator's hands-on verify in the packaged app:

- Toggle the alt-view board; with **≥3 live panes in mixed states**, confirm each card lands in the correct machine-state column, and that a card **auto-moves to its new column within ≤2s** when the agent's real state changes.
- Open the **diff viewer on a pane with uncommitted changes**; confirm the changed-file list + unified diff render correctly and read-only (no write to the worktree).

Until 09-T1 passes, Phase 09 cannot close.

---
*Surfaces Tier A / D46 + D48 — code landed on main `7c78184`; Tier B consolidated into Phase 14 (PR #232). GUI-verify (09-T1) operator-owed. Recorded 2026-06-25.*
