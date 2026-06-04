---
phase: 06-mcp-context-router
plan: 01
subsystem: api
tags: [ssot, queue-projection, agent-teams-core, live-registry, tauri, rust]

requires:
  - phase: 06-mcp-context-router (Phase A, PR #22)
    provides: agent_teams_core::{QueueRow, compute_queue, registry_path, read_registry, LiveRegistry, LiveWorkspace}
provides:
  - app/src-tauri is a thin caller of agent_teams_core (one wire projection, app + MCP both callers)
  - live-registry WRITER (agent-teams-live.json) — the app side of the Phase A→B live-registry contract
affects: [06-02 Phase B, 05-04 mic, v0.3 release]

tech-stack:
  added: [app/src-tauri depends on agent-teams-core path crate]
  patterns: [single-source queue projection; best-effort lock-guarded live-registry RMW]

key-files:
  created: [app/src-tauri/tests/phase06_01_qe.rs]
  modified: [app/src-tauri/src/lib.rs, app/src-tauri/Cargo.toml, app/src-tauri/Cargo.lock]

key-decisions:
  - "D37 (implemented): delete app-local QueueRow/compute_queue/state_str/reason_str; import from agent_teams_core"
  - "Scope addition: live-registry WRITER (startup/spawn/retire) beyond the dedup plan — from the Bridge goal"
  - "AC-3 satisfied by the pre-existing truthy guard, not a new reason ?? '-' coalesce"

patterns-established:
  - "One QueueRow + compute_queue in the workspace (agent_teams_core); app + sidecar both thin callers"
  - "Writer uses core's registry_path + typed LiveRegistry so writer/reader cannot drift"

duration: ~1 session (Bridge-produced draft → reconcile → re-apply → verify)
started: 2026-06-04
completed: 2026-06-04T07:25:00Z
---

# Phase 06 Plan 01: SSOT queue projection + live-registry writer — Summary

**The app deleted its private queue projection and now imports `QueueRow`/`compute_queue` from `agent_teams_core` (one wire projection, app + MCP sidecar both thin callers); plus it WRITES `agent-teams-live.json` at startup/spawn/retire — GUI-verified end-to-end.**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~1 session |
| Completed | 2026-06-04 |
| Tasks | 3 (2 auto + 1 human-verify checkpoint) |
| Files modified | 3 + 1 new test |
| PR | #42 (merge `34e2e53`, branch `4f771c1`) → main `2f3dd42` (now `4213fc4`) |

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: One projection — app imports core | **Pass** | `lib.rs:7-10` imports `agent_teams_core::{compute_queue, QueueRow, registry_path, read_registry, LiveRegistry, LiveWorkspace, LIVE_REGISTRY_SCHEMA}`; app-local `QueueRow`/`compute_queue`/`state_str`/`reason_str` DELETED (rg-confirmed clean); `list_queue` + HUD timer call `compute_queue(state_root, Some(&live))`. |
| AC-2: Identical ranked output | **Pass** | Single-source by construction (app now calls the same core fn; ranking = unchanged `state_adapter::rank`). Only wire diffs: `reason` → `null` (was `"-"`), additive `since:u64`. cur0 QE tests lock the core projection. (No before/after golden — superseded by single-source.) |
| AC-3: Frontend handles null reason + since | **Pass (different mechanism)** | Plan prescribed a new `reason ?? "-"` coalesce; the **pre-existing** `r.reason && r.reason !== "-"` guard (`main.js:317,1442`) already short-circuits `null` → idle rows render the same as old `"-"`, never literal `"null"`; `since` has zero consumers (ignored). No frontend edit needed. App ran clean. |
| AC-4: list_workspaces command unchanged | **Pass** | Only the projection imported; the app's `list_workspaces` command (live `AppState.sups` keys) left alone. |
| AC-5: No regression to sidecar / zero-dep core | **Pass** | Baseline gates green: `agent-teams-core` 8/8 · `agent-teams-mcp --features phase-b-mutations` builds + 9/9 · app 19+6+5=30. Sidecar unchanged; `state-adapter` stays zero-dep (serde in `agent_teams_core`). |

## Accomplishments

- **Killed the duplicate queue projection** — one `QueueRow`/`compute_queue` (in `agent_teams_core`); app + MCP sidecar are both thin callers. Drift risk eliminated before Phase B/C build on it.
- **Live-registry WRITER shipped** (scope addition): `live_registry_write` / `live_registry_update` (lock-guarded best-effort RMW) write `agent-teams-live.json` (schema v1, sibling of state_root) at startup (clear + stamp pid), spawn (add `LiveWorkspace`), retire (remove). This is the app side of the Phase A→B live-registry contract whose reader side already lived in `core/mcp` + the MCP sidecar's `resolve_live`.
- **GUI-verified end-to-end** on the installed `/Applications` build: startup wrote `{schema:1, app_pid:<real pid>, updated_at, workspaces:[]}` at the correct sibling path; a 4-pane spawn added all 4 `{id,harness,repo,spawned_at}`; whole-workspace close cleared the registry to `[]` (+ reaped worktrees/branches).
- **cur0 QE regression net**: `app/src-tauri/tests/phase06_01_qe.rs` (5 ACs) locks the core projection wire strings, `needs_human` ranking, live-registry round-trip, sibling path, phase-b feature.

## Task Commits

| Task | Commit | Type | Description |
|------|--------|------|-------------|
| T1+T2: dedup import + (frontend no-op) + writer | `4f771c1` | feat | lib.rs SSOT import + delete locals + live-registry writer; Cargo dep; cur0 test folded |
| Merge | `34e2e53` | merge | PR #42 → main `2f3dd42` |

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src-tauri/src/lib.rs` | Modified | Delete app-local projection; import core; `compute_queue(.., Some(&live))`; add `live_registry_write`/`live_registry_update` + `live_registry_lock`; wire at startup/spawn/retire |
| `app/src-tauri/Cargo.toml` | Modified | Add `agent-teams-core = { path = "../../core/mcp" }` |
| `app/src-tauri/Cargo.lock` | Modified | Regenerated once (absorbs the core dep) |
| `app/src-tauri/tests/phase06_01_qe.rs` | Created | 5 QE ACs locking the core projection + live-registry (cur0) |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| D37 implemented as planned (dedup) | one wire projection kills drift | app + MCP both thin callers of `agent_teams_core` |
| **Scope addition: live-registry writer** | the Phase A reader side existed but had no app writer; the Bridge goal asked c0 to write it | completes the live-registry contract; unblocks MCP `resolve_live` end-to-end |
| AC-3 via existing guard, not a new coalesce | `r.reason && r.reason !== "-"` already handles `null` identically | zero frontend edit; no "null" regression |
| cur0's redundant `[dev-dependencies]` block dropped | `agent-teams-core` is now a normal dep; `state-adapter`/`serde_json` already normal — all visible to integration tests | clean manifest; one Cargo.lock regen |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Scope additions | 2 | live-registry writer + cur0 QE test file — both beneficial, advance the v2 contract |
| Auto-fixed | 1 | AC-3 mechanism (existing guard vs planned coalesce) — same outcome, no edit |
| Deferred | 0 | — |

**Unusual APPLY path:** 06-01 was NOT executed via a normal `/paul:apply`. It was produced as the c0 lane of the **10-pane Bridge run `2026-06-04-001951`** (uncommitted worktree draft), then ground-truth reconciled (`bridge/2026-06-04-001951/REUNIFY.md` / `.paul/analysis/bridge-reunify-2026-06-04.md`), re-applied clean onto main, and verified via a compile oracle → integrated tree (30 tests) → GUI dogfood. final.md's "writer absent" was a false-negative *relative to main* (the synthesizer can't see uncommitted worktree work); the writer existed in p0 and is now on main + runtime-verified.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| Cargo.toml/lock triple-touch (c0 + cur0) | Folded into one manifest; regenerated `Cargo.lock` once via cargo (dropped cur0's redundant dev-dep block) |
| Stale STATE/reunify docs (written pre-landing) | Corrected via PR #44/#45 |

## Next Phase Readiness

**Ready:**
- One projection home — Phase B/C can build on `agent_teams_core` without a second copy.
- Live-registry contract complete (writer + reader) — MCP `resolve_live` now has a real producer.
- `lib.rs` free for 05-04 mic APPLY (was blocked behind this rewire).

**Concerns:**
- c3 cert gap: `apply_update` (lib.rs) still re-signs ad-hoc `-s -` → in-app updater path still churns cdhash → cert TCC fix half-complete (small follow-up).
- Phase 06 is 1/2 — **06-02 (Phase B real impl)** is OPEN; only the inert skeleton landed (PR #41). Real wiring is gated by cur2's HIGH security items.

**Blockers:** None.

---
*Phase: 06-mcp-context-router, Plan: 01*
*Completed: 2026-06-04*
