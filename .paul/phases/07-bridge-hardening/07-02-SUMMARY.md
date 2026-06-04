---
phase: 07-bridge-hardening
plan: 02
type: execute
status: complete
loop: PLAN ✓ APPLY ✓ UNIFY ✓
---

# 07-02 SUMMARY — Bridge auto-synthesis

**Delivered:** PR #33 (`feat/bridge-auto-synth`) → merged to main `be1af88`. The Bridge now monitors the dispatched agents and fans-in automatically when they finish — no more repeated "Synthesize Results" clicks.

## What was built
### Backend — `app/src-tauri/src/lib.rs`
- **`bridge_ready(state, dir) -> Vec<PaneReady{id, bytes, complete, dead}>`** — manifest-driven (07-01 P2-B): per dispatched pane, the `<dir>/<id>.md` byte size, whether it contains the final mandated section **`## BOUNDARIES`** (the agent finished its whole report, the completion sentinel), and `is_alive` (absent from registry ⇒ dead). Reads each report once (KB); best-effort, never errors. Registered.

### Frontend — `app/src/main.js` + `index.html`
- **`pollBridgeReady`** — own ~2.5s timer, inert unless a dispatched run is live and not busy. Per pane: a **live** pane settles only when its report is **complete** (`## BOUNDARIES`) **and** byte-size-stable since the last poll; a **dead** pane settles when it has no output or its output is size-stable (no mid-truncation). When all panes settle + at least one produced output + Auto on → **auto-fire `synthesizeResults` once**.
- **`synthesizeResults(auto)`** — `bridgeSynthBusy` concurrency guard; clears the live-run state (`at_bridge_run`/`bridgeRunDir`/`bridgePaneIds`) **before** the long await; on failure restores the run for retry and increments `bridgeAutoFails` (the auto path stops after 3; manual never caps).
- Live "Agents done: X/N" note · **Auto** toggle (default ON, `at_bridge_auto`) · manual button + restore-across-modal-close preserved.

## Acceptance criteria
AC-1 readiness observable from manifest ✅ · AC-2 auto-fire exactly once ✅ · AC-3 half-written reports don't trigger (sentinel + stability) ✅ · AC-4 dead/stuck don't block; manual override + Auto-off ✅ · AC-5 no regression (manual flow + 07-01 synthesis unchanged) ✅.

## Adversarial review (3 lenses) → 4 real bugs fixed before merge
1. **HIGH double-fire** — `synthesizeResults` cleared run state only *after* its tens-of-seconds await, so a modal reopen mid-synth re-armed and the next poll fired a **second concurrent synthesis**. Fixed: clear-before-await + single `bridgeSynthBusy` flag; `restoreBridgeRun` resets no guard.
2. **MED auto-retry storm** — failure reset the guard with panes settled → unbounded re-fire. Fixed: `bridgeAutoFails` cap (3) on the auto path; manual uncapped.
3. **MED premature settle** — byte-stability alone catches a coding agent merely *paused* mid-report. Fixed: require the `## BOUNDARIES` completion sentinel + stable.
4. **LOW dead-pane truncation** — a pane that died mid-write settled instantly. Fixed: a dead pane with output must be size-stable too.
Review **cleared** the steady-state paths (at-most-once, all-dead/zero-output non-fire, partial-set never auto-fires, first-poll non-settle).

## Verification
- `cargo test -p app` (via `--manifest-path`): **19 unit + 6 smoke green**. `cargo check` + `node --check` clean.
- GUI gate (post-merge, user): dispatch → counts up → complete reports → auto-synthesizes once → `final.md` opens; Auto-off waits for click; killed pane not blocking.

## Deferred / follow-ups
Completion relies on the `## BOUNDARIES` sentinel → a non-template-compliant agent waits to the 5-min timeout then manual (acceptable, safe). Still open from 07-01: P0-B spawn-time fresh worktrees, P1 3-way integration, claude-synthesis timeout.

**Loop:** PLAN ✓ APPLY ✓ UNIFY ✓. Phase 07 now 2/2 (07-01 ground-truthed synthesizer + 07-02 auto-synthesis).
