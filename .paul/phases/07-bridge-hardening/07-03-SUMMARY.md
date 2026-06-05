---
phase: 07-bridge-hardening
plan: 03
subsystem: infra
tags: [git-worktree, supervisor, tauri, bridge, freshen, rust]

# Dependency graph
requires:
  - phase: 07-01
    provides: ground-truth STALE-BASE stamp (flags staleness after the fact; 07-03 removes it at the source)
provides:
  - "supervisor::freshen_worktree(wt, target) — destructive reset-to-pinned-SHA primitive, path/id/branch preserved"
  - "PendingSpawn.fresh_from_main flag (default FALSE) wired through spawn_workspace → PendingSpawn → do_spawn"
  - "reuse-only, before-spawn, fail-loud freshen call in do_spawn (Approach A: freshen-in-place)"
affects: [07-04 two-wave integration, Bridge spawn UI, any future reuse/reopen opt-in toggle]

# Tech tracking
tech-stack:
  added: []
  patterns:
    - "Freshen-in-place at spawn (Approach A): keep the identity triple (id == branch == cursor md5(cwd)) stable, reset the BASE — not a run-scoped id"
    - "Inert landing: ship the backend primitive + plumbing with no caller setting the flag → zero behavior change until a product call wires the opt-in"

key-files:
  created: []
  modified:
    - core/supervisor/src/lib.rs
    - app/src-tauri/src/lib.rs

key-decisions:
  - "D41: Approach A (freshen base in place) over Approach B (run-scoped id + cursor-chat migration) — preserves both resume keys"
  - "fresh_from_main default FALSE; landed INERT (no caller sets it true) → zero behavior change"
  - "AC-5 (Bridge spawn passes true) + the blocking human-verify checkpoint DEFERRED — opt-in UI pending a product call + data-loss review"

patterns-established:
  - "Destructive ops are opt-in + fail-loud: never silently fall through to a stale tree, never default-true a reset"

# Metrics
duration: backfill (not measured)
started: 2026-06-04
completed: 2026-06-04
---

# Phase 07 Plan 03: Fresh-from-main Worktrees (backend) Summary

**Landed the `freshen_worktree` primitive + a `fresh_from_main` (default FALSE) opt-in flag threaded through `do_spawn` to reset a REUSED worktree's base to current `main` before spawn — but INERT: no caller sets the flag, so behavior is unchanged. (PR #50 / D41; backfilled SUMMARY.)**

> **Backfill note.** This SUMMARY documents work that already landed (PR #50, feature commit `ec732e1`, merged 2026-06-04) but never got a SUMMARY, leaving Phase 07 at 4/5. It is reconstructed from the landed code + D41, not from a fresh execution. Per the boundary, no `cargo`/`node` was run here; gate status is as recorded for PR #50.

## Performance

| Metric | Value |
|--------|-------|
| Duration | Backfill (not measured) |
| Landed | 2026-06-04 (PR #50, feature commit `ec732e1`) |
| Completed (SUMMARY) | 2026-06-04 |
| Tasks | 2 of 3 auto tasks landed (Task 3 deferred) |
| Files modified | 2 (`core/supervisor/src/lib.rs`, `app/src-tauri/src/lib.rs`) |

## What was built (Approach A — freshen-in-place)

The 07-01 ground-truth STALE-BASE stamp *flags* staleness after the fact; this plan was meant to *remove* it at the source (RC-2: the stale-base SOURCE of a Bridge run's false data). The chosen design is **Approach A**: freshen the worktree's BASE in place at spawn, keeping the load-bearing identity triple (`id == branch == cursor md5(cwd) resume-key`) unchanged so both cursor (`--continue`) and claude (`--resume`) keep resolving. (Approach B — run-scoped id + cursor-chat-dir migration — was documented in the plan but NOT chosen.)

**1. `supervisor::freshen_worktree(wt: &Worktree, target: &str) -> io::Result<()>`** (`core/supervisor/src/lib.rs`):
- Pins `target` → SHA first via `rev-parse --verify` (a concurrent `main` move can't shift it mid-reset).
- **No-op (Ok) when HEAD already == that SHA** — so calling it on a freshly-created worktree (already at `main`) does nothing destructive (AC-3).
- Otherwise **DESTRUCTIVE**: `git reset --hard <sha>` + `git clean -fd` — discards uncommitted AND committed-ahead prior-run work.
- Re-applies the sparse cone (`sparse-checkout reapply`) if the worktree is sparse, so a reset can't re-materialize the full repo.
- **Path, id, and branch are UNCHANGED** (the identity triple is preserved → resume keys still resolve).

**2. `PendingSpawn.fresh_from_main: bool` (default FALSE)** threaded `spawn_workspace` → `PendingSpawn` → `do_spawn` (`app/src-tauri/src/lib.rs`):
- In `do_spawn`, AFTER `add_worktree` returns but BEFORE `Supervisor::spawn` freezes the cwd, `if ps.fresh_from_main { freshen_worktree(w, "main") }` — only when a real worktree exists (never the non-git fallback dir).
- **Fail-loud**: on error it `?`-propagates `"freshen worktree to main failed: {e}"` — never silently falls through to a stale tree.
- The reset only ever matters on REUSE; for a just-created tree the SHA already == HEAD so the freshen is the no-op above (AC-3). The default-FALSE keeps the normal reopen on the D19 dirty-keep path (AC-4).

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: Flag-gated freshen brings base to current main at spawn | Pass (by design) | `freshen_worktree(w, "main")` fires in `do_spawn` before `Supervisor::spawn`; resets branch to pinned main SHA + clean; path/id/branch unchanged. Capability present; live spawn path not exercised (inert). |
| AC-2: Resume identity preserved across the freshen | Pass (by design + unit) | Path unchanged → cursor `md5(cwd)` resolves; claude session-id is frontend-owned + glob-found → unaffected. Unit test asserts SAME branch + SAME path after reset; live `--continue`/`--resume` not exercised (inert). |
| AC-3: Fresh CREATE already forks from main; only REUSE needed fixing | Pass | `freshen_worktree` no-ops when HEAD == pinned target SHA → a just-created (main-forked) tree is untouched; the destructive path only triggers on a diverged reused tree. |
| AC-4: Normal (non-Bridge) workspaces keep D19 dirty-keep | Pass | `fresh_from_main` defaults FALSE at both `PendingSpawn` construction sites → reopen reuses the tree at its current HEAD, no reset, uncommitted files preserved. |
| AC-5: Bridge spawn path requests fresh-from-main | **NOT MET — Deferred** | `app/src/main.js` never references `fresh_from_main`; both `PendingSpawn` sites hardcode `false`. Nothing sets the flag true → the feature is INERT. Opt-in UI deferred per D41. |
| AC-6: No regression; destructive path is honest | Pass (per PR #50 gates) | New unit test `freshen_worktree_resets_diverged_and_dirty_to_base` (real temp git repo). Destructive reset is explicitly documented in code/doc-comments as discarding (never silent). `node --check` N/A — main.js untouched. cargo not run in this backfill. |

**Blocking human-verify checkpoint** (`checkpoint:human-verify` at the end of the plan's `<tasks>`): **NOT performed.** There is nothing to GUI-verify because the feature is inert — no spawn path sets the flag, so no live worktree ever resets, no resume ever exercises the freshened path. The checkpoint is deferred together with AC-5.

## Accomplishments

- **The deferred P0-B (07-01 / D39) is now feasible and partially landed**: the spawn-time freshen primitive exists and is wired, resolving the "infeasible as drafted" run-scoped-id problem by switching to in-place base reset (Approach A) — identity preserved, no worktree/branch proliferation, no cursor-chat migration.
- **`freshen_worktree` is unit-tested against a real git repo** — diverged + dirty worktree (a committed-ahead file + an untracked dirty file) resets back to a pinned base SHA; asserts HEAD == base, both extra files gone, base file restored, branch + path unchanged, and idempotent no-op on a second call.
- **Zero blast radius**: default-FALSE flag + no caller → the change is provably behavior-neutral on main (both `PendingSpawn` sites pass `false`; main.js untouched).

## Task Commits

| Task | Commit | Type | Description |
|------|--------|------|-------------|
| Task 1: `freshen_worktree()` in the supervisor | `ec732e1` | feat | Destructive freshen primitive + the `freshen_worktree_resets_diverged_and_dirty_to_base` unit test |
| Task 2: wire `fresh_from_main` through `do_spawn` | `ec732e1` | feat | `PendingSpawn.fresh_from_main` (default false) → reuse-only, before-spawn, fail-loud freshen call |
| Task 3: Bridge spawn requests fresh-from-main | — | — | **NOT done** (deferred — see Deferred Items) |

PR #50 (`feat/07-03-fresh-worktrees`), merged `2cd9518`. (Note: PR #50 also bundled an unrelated commit `b9c6cec` — the c3 cert-gap `apply_update` re-sign fix — which is NOT part of 07-03 and is excluded from this SUMMARY's scope.)

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `core/supervisor/src/lib.rs` | Modified (+118) | `pub fn freshen_worktree` (pin SHA → no-op-if-fresh → reset --hard + clean -fd + sparse reapply) + unit test |
| `app/src-tauri/src/lib.rs` | Modified (+19) | `PendingSpawn.fresh_from_main: bool` (default false) threaded through `spawn_workspace` → `do_spawn`; reuse-only, before-spawn, fail-loud freshen call |
| `app/src/main.js` | **NOT modified** | Confirmed by grep: zero `fresh_from_main` references. The frontend opt-in (AC-5) was deferred → the feature is inert. |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| **D41: Approach A (freshen-in-place)** over Approach B (run-scoped id + cursor-chat migration) | Preserves the load-bearing identity triple (id == branch == cursor `md5(cwd)`), so both cursor and claude resume keep working; no worktree/branch proliferation, no chat-dir migration/GC | Future Bridge reuse can reset-to-main without orphaning conversations; Approach B remains the documented fallback if cross-run cursor continuity is ever explicitly sacrificed |
| **Land INERT** (default-FALSE flag, no caller, UI toggle deferred) | Bridge is dispatch-only today (panes are already-live PTYs at dispatch); "real reuse" = reopen / add-agent. Whether to expose a destructive reset, and where, is a product call that also needs a data-loss review | Backend is ready; wiring AC-5 (Bridge spawn passes true) + an opt-in affordance is a follow-up once the product/data-loss questions are answered |

## Deviations from Plan

### Summary

| Type | Count | Impact |
|------|-------|--------|
| Auto-fixed | 0 | — |
| Scope additions | 0 | — |
| Deferred | 1 task (+ its AC + the human-verify checkpoint) | Feature landed INERT; zero behavior change on main |

**Total impact:** Backend primitive + plumbing complete and tested; the frontend opt-in that would activate it was deliberately deferred, so nothing changes at runtime yet.

### Deferred Items

- **Task 3 / AC-5 — Bridge spawn passes `fresh_from_main: true`** (and any opt-in UI affordance). Deferred per D41 pending (a) a product call on whether/where to expose a destructive reset-to-main given Bridge is dispatch-only and real reuse means reopen/add-agent, and (b) a data-loss review of the destructive `reset --hard` + `clean -fd`. Both `PendingSpawn` construction sites in `spawn_workspace` currently hardcode `fresh_from_main: false`; `app/src/main.js` does not reference the flag.
- **The blocking `checkpoint:human-verify`** — not performed; there is nothing live to verify while the flag is never set true.

### INERT status (explicit)

The backend primitive (`freshen_worktree`) and the `do_spawn` plumbing both exist and compile, but **no code path ever sets `fresh_from_main` to true**. Therefore the destructive reset never runs in production, no resume is ever exercised through the freshened path, and **the change is behavior-neutral on `main`**. Activating the feature is a one-line frontend change (pass `fresh_from_main: true` at the Bridge spawn call site) plus the deferred product/data-loss review.

## Issues Encountered

None — the work landed cleanly. The only "issue" is the structural one this SUMMARY records: it landed without a SUMMARY, leaving Phase 07 at 4/5, which this backfill closes.

## Next Phase Readiness

**Ready:**
- `supervisor::freshen_worktree` is a tested, reusable primitive any caller can invoke (reuse-time base reset with identity preserved).
- The `fresh_from_main` seam is in place end-to-end through `do_spawn`, so activation is a single frontend flag flip once approved.

**Concerns:**
- The feature is INERT — anyone reading "fresh-from-main landed" must understand no behavior changed yet; the activating wire (AC-5) is still open.
- The destructive `reset --hard` + `clean -fd` discards committed-ahead AND uncommitted prior-run work by design — the deferred data-loss review must precede any UI that lets an operator trigger it on a reused workspace.

**Blockers:**
- None for the backend. The follow-up (AC-5 wiring + opt-in UI) is gated on a product call + data-loss review, not on missing engineering.

---
*Phase: 07-bridge-hardening, Plan: 03*
*Landed: PR #50 (`ec732e1`), 2026-06-04 — SUMMARY backfilled 2026-06-04*
