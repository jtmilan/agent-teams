---
phase: 14-phase-d-task-store
plan: 01 (Phase D — Task store + true-kanban Tier B + persona store)
subsystem: tasks
tags: [task-store, kanban, tier-b, core-task, core-agent, persona, single-source, ac7]
completed: v0.5.0 (backend store/SSOT); Tier-B CRUD + persona crate in PR #232
provides:
  - backend task-store + task_* tools + tasks-log.jsonl append-only SSOT (v0.5.0)
  - Tier-B true-kanban CRUD over core/task (create/list/update/reorder/delete_task_kanban) with AC7 deny-unknown-fields guard
  - core/agent persona crate (create_agent / list_agents) — decoupled config, sibling-of-state_root
key-decisions:
  - "D53: Phase D is DEFAULT-NO behind a two-trigger + security-review gate; supersedes 09-03b Tier B; update_task.status INCOMPATIBLE (AC7 — status computed by rank(), never stored)"
  - "Tier B is a DISTINCT human-workflow surface (Backlog/Doing/Review/Done) over persisted Tasks, not a re-skin of the Tier A machine-state board"
key-files:
  created: [app/src/kanban-core.js, core/agent/src/lib.rs, core/agent/Cargo.toml]
  modified: [app/src-tauri/src/lib.rs, core/task/src/lib.rs]
---

# Phase 14 — Phase-D Task store + true-kanban Summary

**The backend task-store, `task_*` tools, and the append-only `tasks-log.jsonl` SSOT shipped in v0.5.0. Phase 14's gated build then landed the Tier-B true-kanban surface — CRUD over `core/task` (create/list/update/reorder/delete_task_kanban) with the AC7 deny-unknown-fields guard — plus a new `core/agent` persona crate (create_agent / list_agents), both in PR #232 (the `kanban-core.js` board + the CRUD commands). The ranked Queue stays default/primary; Tier B is opt-in. This is the ONE home for true-kanban (it supersedes the dropped 09-03b).**

## What landed

- **Backend task-store + SSOT (v0.5.0).** The `task_*` tools and the append-only `tasks-log.jsonl` source of truth — each row's lifecycle folded from the transition log, unioning the operator kanban with agent-created tasks. The durable foundation (`core/task`, sibling of state_root, survives the D7 wipe) is from Phase 09 (D48); it landed INERT and is consumed here.
- **Tier-B true-kanban CRUD (D-2, PR #232).** `app/src/kanban-core.js` renders the human-workflow board (Backlog/Doing/Review/Done — a DISTINCT surface from the Tier A machine-state board, not a re-skin). Five CRUD commands over `core/task` (`create / list / update / reorder / delete_task_kanban`) route every write through the existing `upsert_task` / `write_tasks` (full-rewrite, never append). Cross-column drag mutates `Task.column` and persists across restart (human-owned). A card's machine state-dot is a read-time JOIN via `rank()` — never written back onto the Task.
- **AC7 deny-unknown-fields guard.** The mutation surface rejects any `status`/`state` key — there is no such field on `Task`, and minting one would fork the single-source `rank()`. Status is computed, never client-written.
- **`core/agent` persona crate (D-3, PR #232).** New crate (`core/agent/src/lib.rs`), sibling-of-state_root + wipe-survival, mirroring `core/task` discipline. `create_agent` / `list_agents` persist a **decoupled persona definition** (harness + model + system-prompt template) — config, NOT a spawner (§15.2 #4): it never spins up a live `Supervisor`, so the app-independent read path is preserved. No `list_agents ≔ list_workspaces` alias.

## Gate & supersession

Phase D is **DEFAULT-NO** behind a two-trigger + security-review gate (D53): a named BridgeMind user + explicit operator SSOT acceptance + a passed security review. The Tier-B / persona build here landed under the Wave A+B remaining-phases effort (`.paul/REMAINING-PHASES-WAVEAB-SUMMARY.md`, PR #232) as the consolidated home for the true-kanban work that 09-01 anticipated as 09-03b — there is now ONE home for it, here. `core/task` (09-02) is the foundation, not superseded; the Tier A board (09-03a) stays in Phase 09.

## Acceptance Criteria Results

| AC | Status | Note |
|----|--------|------|
| AC2 store gains a reader/writer the app can call | Pass (PR #232) | thin Tauri CRUD over `core/task`; routes through `upsert_task` / `write_tasks` |
| AC3 reads + writes ship together (no read-only half) | Pass | list + create/update/reorder/delete in one surface |
| AC4 Tier B human-workflow columns persist across restart | Pass (code) | cross-column drag mutates `Task.column`; distinct from Tier A machine-state columns |
| AC5 machine state-dot is a read-time JOIN, never stored | Pass (code) | dot computed via `rank()`; orthogonal to human-owned `Task.column` |
| AC6 Agent/persona store is decoupled config, not a spawner | Pass (PR #232) | `core/agent`; `create_agent` writes config only, no Supervisor |
| AC7 `update_task.status` INCOMPATIBLE | Pass | `deny_unknown_fields` guard rejects status/state |
| AC8 durability + single-source invariants carried | Pass | siblings of state_root; one `rank()`; Model A holds |

Gates per `.paul/REMAINING-PHASES-WAVEAB-SUMMARY.md` / PR #232 (whole-branch integration green).

## Remaining

- **14-T1 — board MCP-card GUI-verify (OPERATOR-OWED).** Tauri can't be driven headlessly; the rendered Tier-B board (cards, drag-to-column persistence, restart survival, the read-time state-dot) awaits the operator's hands-on visual verify before close.
- **14-T5 — MCP task-mutation tools = DEMAND-GATED.** Do NOT build unless a named user requires the MCP write path — the Tauri/`task_*` surface (D-1) already satisfies the operator. Same writer (`upsert_task`), same AC7 guard, rides the `allow_mutations` capability gate + security review if/when a named demand appears.

---
*Phase D / Task store + Tier-B kanban + persona / D53 — backend SSOT v0.5.0; Tier-B CRUD + `core/agent` in PR #232. GUI-verify (14-T1) operator-owed; MCP mutations (14-T5) demand-gated. Recorded 2026-06-25.*
