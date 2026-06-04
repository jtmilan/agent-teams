---
phase: 05-hud-scheduler-voice
plan: 02
type: execute
status: complete
loop: PLAN ✓ APPLY ✓ UNIFY ✓
---

# 05-02 SUMMARY — BYO Scheduler (proactive admission cap + Session Run Log)

**Delivered:** PR #20 (`feat/05-02-scheduler`, commit `cd5cbfa`) → merged to main `5561046`.
**APPLY method:** 6-pane **Bridge** orchestration run (`bridge/2026-06-03-164926`) → file-disjoint lanes → **assembled + re-verified on main** (each lane diffed against its worktree; combined suite re-run; report claims not trusted).

## What was built

### Backend — `app/src-tauri/src/lib.rs` (lane p0)
- **Proactive admission cap on the `working` signal (D33):** `AppState` gains `max_concurrent: Mutex<usize>` (default 3) + `pending: Mutex<VecDeque<PendingSpawn>>` + `runs_log: PathBuf`. `spawn_workspace` gates **fresh creates only** (`!resume && !already_live`): at/over cap → enqueue, return `SpawnResult { queued: true, position }`; under cap / reopen → `do_spawn` now → `{queued:false, position:0}`.
- **`do_spawn()`** — single extracted spawn body (worktree + `Supervisor::spawn` + registry/meta + run-log append), shared by the command, the admission tick, and `run_now`.
- **Admission tick on the existing 1s HUD timer (D26):** `while admit_decision(working_count, max)` pop oldest pending → `do_spawn` → emit **`workspace-admitted { id, harness }`** → reserve the slot in-tick (`wc += 1`) so one tick never drains past the cap. Spawn errors drop that pending entry (logged), never block the timer.
- **Durable Session Run Log** `runs.jsonl` — `RunRecord { id, harness, enqueued_at, admitted_at, queued_ms }`, written via `default_runs_path()` = **sibling of `state_root`** (`sr.parent().join("{name}-runs.jsonl")`, mirrors `default_registry_path`) so the startup `state_root` wipe (D7) never erases it. Best-effort append (spawn path never fails on log I/O); tolerant reader for future consumers.
- **Pure, unit-tested core:** `admit_decision(working, max) -> bool` (= `working < max`) and `working_count(state_root, live) -> usize` (current_states == Working ∩ live).
- **Commands** (registered): `set_max_concurrent(n)` (clamp ≥1, returns effective) + `run_now(id)` (force-admit a pending id, bypass cap, emits `workspace-admitted`).
- **Folded fixes (same file, one owner — no conflict):** `turnend`→`turn_end` projection (was lib.rs:373-377; `compute_queue` now uses explicit snake_case match arms) + **D30** `is_alive()` gate on `send_input` (rejects writes to a dead PTY).

### Frontend — `app/src/main.js` + `index.html` + `styles.css` (lane p1)
- **Scheduler rail section** `Scheduler · {working}/{N}`, separate from the "who needs you" ranked queue (D26). `{working}` = `list_queue` rows where `state === "working"` (same signal the backend caps on). Queued rows: `--muted` identity dot, mono id, `#{pos} · {harness} · queued {elapsed}`, **run now** (Lucide `i-play` → `run_now`).
- **Cap stepper** `[− +]` (clamp ≥1) persisted to `localStorage["at_max_concurrent"]` (default 3), pushed via `set_max_concurrent` on change + startup.
- **`workspace-admitted` listener** transitions queued → live (creates the xterm session, folds into its workspace, sends deferred prompt, lays into the active grid).
- Design tokens (D27) + AA ink (D28); queued items never enter the ranked queue; transient (never persisted).

### QE — `app/src-tauri/tests/phase05_02_smoke.rs` (lane p5)
Integration smoke for AC-1..AC-5 (source-level) + an **admit-no-drop regression guard**.

## Acceptance criteria

| AC | Result |
|----|--------|
| AC-1 admission cap holds spawns over cap | ✅ gate enqueues, returns `{queued,position}`, no PTY |
| AC-2 auto-admit when a slot frees | ✅ 1s tick pops oldest → `do_spawn` → `workspace-admitted` |
| AC-3 Run Log durable, survives startup wipe | ✅ `runs.jsonl` sibling of `state_root`, required fields |
| AC-4 manual override + Scheduler surface | ✅ `run_now` bypasses cap; rail shows slots + queue live |
| AC-5 no regression under the cap | ✅ under-cap spawns unchanged; supervisor 9 / state-adapter 8 green |

## Bug found + fixed during fan-in
The QE lane (p5) caught a real **reload-desync** defect: `admitPending` had `if (!rec) return;`, so after a webview reload (transient `pending` wiped) a backend `workspace-admitted` arrived with no local record and **silently orphaned a now-live PTY**. **Fixed** in this PR: recover via `ensureSession(id)` from the event's `{id, harness}`. The QE regression guard now passes.

## Verification
- `cargo test -p app`: **15 unit + 6 smoke** green (incl. AC-5 `runs.jsonl`-sibling + the reload-desync guard).
- `cargo test -p supervisor` 9 · `-p state-adapter` 8 — no regression. `cargo check` / `node --check` clean.
- **GUI gate (user-verified):** `max=1`, spawn 3 → 1 live + 2 queued → finish one → auto-admit → `run now` overrides. ✅ merged.

## Report corrections (vs `bridge/2026-06-03-164926/final.md`)
- p4 was **not** "read-only review" — its worktree was the **p0+p1 integration tree** (byte-identical). No boundary violation.
- §8's AC-5 "re-point" was **moot** — p0's source satisfies the grep as-is; AC-5 passed unmodified.

## Decisions
- **D33** confirmed (proactive admission cap, admission-only, `runs.jsonl` sibling of state_root) — see STATE.
- **D35** recorded via the sibling 05-03 plan (BridgeVoice / whisper.cpp `tiny.en`) — PR #21, not part of this code.

## Accepted limitations (per plan spec)
Under-cap fresh spawns aren't FIFO vs a non-empty pending queue (launch immediately); transient over-cap when a blocked agent resumes or two distinct ids race the gate (no global scheduler lock); position display `#{i+1}` (live order) can diverge from enqueue-time `position` after `run_now` on a non-head item.

## Known follow-ups (deferred)
- **Reload mid-queue desync** is now *recovered* (orphan attached) but `pending`/wsId/prompt are still lost on reload — decide persist-vs-reconcile (tracked).
- Silent `set_max_concurrent` failure (swallowed `.catch`) — surface invoke errors.
- Frontend dead-pane surfacing ("N dead, skipped" + error dot) — backend gate shipped (D30), UI half remains.

## Files
`app/src-tauri/src/lib.rs` · `app/src/main.js` · `app/src/index.html` · `app/src/styles.css` · `app/src-tauri/tests/phase05_02_smoke.rs`

**Loop:** PLAN ✓ APPLY ✓ UNIFY ✓ — Phase 05 now 2/3 (05-01 HUD ✅, 05-02 Scheduler ✅, 05-03 Voice planned).
