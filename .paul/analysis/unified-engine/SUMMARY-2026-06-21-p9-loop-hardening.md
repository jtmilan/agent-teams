---
effort: unified-orchestration-engine — P9 live-hardening (autonomous loop end-to-end)
plan: DESIGN-2026-06-21-unified-orchestration-loop.md (§3.5 autonomous review→fix→merge loop) on top of the P1–P6 build (SUMMARY-2026-06-21-p1-p6.md)
completed: 2026-06-21 (live-validated end-to-end on flywheel-verify)
loop: APPLY ✓ · UNIFY ✓ · branch feat/unified-engine-p9-hud-loop-repo-fixes (2 commits, NONE merged to main)
key-decisions:
  - "Decompose-mode REPLACES best-of-N: split divisible goals 1-agent-per-disjoint-subtask, atomic→1 worker, integrate all (no pick-the-best)"
  - "Headless loop AUTO-PROVISIONS its own bash host pane on cfg.repo → true background autonomy (no manual pane first)"
  - "Stuck single-flight lock made RECOVERABLE: heartbeat (started/phase/last_tick) + human force-clear that REFUSES unless provably stale"
  - "Loop identity = hash(repo,goal) → stable PR-idempotency branch → exactly one PR per loop (dedup verified live)"
  - "Every fail-closed invariant preserved (calibration coercion, unforgeable verdict, security re-scan, never-merge, no LLM-set gates)"
key-files:
  modified: [app/src-tauri/src/lib.rs, app/src/main.js, app/src/styles.css, app/src-tauri/tests/phase05_02_smoke.rs]
  created: []
commits:
  - "6a25b0e feat(delegate): decompose-mode flywheel + clear the 6-bug autonomous-loop chain"
  - "91ade39 fix(delegate): stable loop id (repo+goal hash) + upsert — one PR per loop"
---

# Unified Engine P9 — Autonomous-Loop Live-Hardening Summary

**Live-validated the P1–P6 autonomous loop end-to-end (a saved, armed loop → a real PR), and hardened every failure surfaced: replaced best-of-N with decompose-mode, made the loop truly headless (auto-opens its host pane), added a progress HUD + stuck-lock recovery, fixed a loop-only push-refspec bug, and made loop identity stable so one loop owns one PR. Proven: flywheel-verify PR #30, decompose→1-worker, calibrated, dedup 2-runs→1-PR.**

## Objective

Take the P1–P6 build (consolidated engine + schedulable loop, all default-OFF) and prove the headline §3.5 promise live: an armed loop autonomously runs → reviews → and **opens a PR**. Fix whatever blocks it. The implicit acceptance criterion: *a human arms the loop, fires it, and a PR appears with a calibrated PASS — no babysitting.*

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|---|---|---|
| Armed loop runs headless (no manual pane) | **Pass** | `ensure_loop_parent_pane` auto-spawns a bash host on `cfg.repo`; live run spawned `loophost-loop-…` + worker with no pane open |
| Atomic goal → 1 worker (no redundant best-of-N) | **Pass** | decompose-mode: `optimize count_unique` → 1 task → 1 worker (`w0` only) |
| Clean PASS opens a PR | **Pass** | PR #30 opened (verdict PASS, review approve, calibrated=True, real O(n) `HashSet` fix) |
| Calibration robust under load | **Pass** | `run_calibration_probe` retries ≤3×; flaky run that HELD before now → calibrated=True |
| Loop opens exactly ONE PR (idempotent) | **Pass** | stable loop id; 2 fires of the same loop → 1 PR (#30 reused, no #31) — verified live |
| Stuck run recoverable without app restart | **Pass (mechanism)** | heartbeat + `delegate_force_clear_in_flight` (refuses unless idle > 240s); HUD surfaces it |
| Background progress visible | **Pass** | persistent HUD chip: phase + live elapsed + animated bar; stale → warn + Force-clear |
| All new behavior default-OFF / fail-closed invariants intact | **Pass** | gates unchanged; calibration still coerces an untrusted reviewer; verdict still test-backed; never auto-merges main |
| Tests green | **Pass** | 232 lib + 6 smoke; new `decompose_mode_…` + `stable_loop_id_…` contract tests |

## The six-bug chain (each unmasked the next, all fixed + live-proven)

| # | Bug | Root cause | Fix |
|---|---|---|---|
| 1 | wrong-repo | `loop_iteration` resolved parent pane as "first git pane", ignoring `cfg.repo` → ran against an unrelated open repo (disaster-recovery-service) | `resolve_loop_parent_pane` pins to `cfg.repo` (git_root match) or refuses |
| 2 | stuck-lock | a hung controller never ran its RAII release → `delegation_in_flight` (a bare run_id, no timestamp) jammed; only an app restart cleared it | heartbeat struct (`InFlight{run_id,started_at,phase,last_tick}`) + `delegate_force_clear_in_flight` (refuses unless stale) + HUD |
| 3 | no-headless-pane | loop required a pane already open on its repo | `ensure_loop_parent_pane` auto-provisions a bash host pane on `cfg.repo` |
| 4 | calibration-flake | the 2-call reviewer self-test fail-closed on ONE transient claude error → sank a clean run | `run_calibration_probe` retries ≤3× (a real mis-rank still fails all) |
| 5 | push-refspec | a loop ships `loop/<id>/<base>` but did `git push origin <branch>` while the integ worktree was on `agent-teams/bridge-integ-<run>` → "src refspec does not match any" → no PR (loop-only; manual runs matched) | push `HEAD:refs/heads/<branch>` (correct for loop + manual) |
| 6 | best-of-N redundancy | `orchestrate_sync` was driven to fill all `budget` panes → an atomic goal got replicated across workers, then the fan-in picked one | decompose-mode (below) |

## Decompose-mode (the architecture change)

`build_orchestration_prompt` gained a `decompose` flag with HARD rules: split the goal into **minimal, disjoint, non-overlapping** subtasks — one agent per subtask; an **atomic goal → exactly one task** (idle the rest); **never two tasks on the same file/region**; "there is NO pick-the-best — the integrator MERGES every pane's work." The delegate controller runs `decompose=true`; the live-panes orchestrate + preview paths stay `false` (they map onto the user's real open panes). Untasked panes don't spawn, so worker count = the goal's natural subtask count. Best-of-N is gone: disjoint tasks → the fold integrates all, nothing to "pick between."

## HUD + stuck-lock recovery (new)

Persistent bottom-right chip, app-wide: a detached background run shows phase + live elapsed + an animated bar; on no heartbeat past 240s it flips to a warning + a **Force-clear** button. `delegate_gate_status` exposes the active-run heartbeat (`active{run_id,phase,elapsed_ms,idle_ms,stale}`); `say_back` + the worker-log pump bump `last_tick`.

## Loop identity / PR-idempotency (commit `91ade39`)

`loop_create` minted `loop-<now_millis()>` fresh every call + appended → each "Start cycle" of the same goal got a new identity → a new `loop/<id>/<base>` branch the within-loop dedup never matched → a duplicate PR every fire (live: #28 + #29). Fixed: `stable_loop_id` derives the id from a fixed-seed hash of `(repo, goal)` (domain-separated, trim-insensitive) and `loop_create` UPSERTS by it. **Verified live: 2 fires of one loop → 1 PR (#30 reused).**

## Files Modified

| File | Change |
|---|---|
| `app/src-tauri/src/lib.rs` | decompose flag + prompt; `resolve_/ensure_loop_parent_pane`; `InFlight` heartbeat + `beat_in_flight` + `delegate_force_clear_in_flight`; gate-status active block; `run_calibration_probe` retry; `flywheel_push_and_pr` HEAD-refspec; `stable_loop_id` + upsert `loop_create` |
| `app/src/main.js` | persistent HUD poll/render + force-clear; modal strip shows live phase/elapsed |
| `app/src/styles.css` | `.dl-hud` chip styles + indeterminate bar + stale state |
| `app/src-tauri/tests/phase05_02_smoke.rs` | fixed a pre-existing brittle `route_synthesis` source-grep test (arg string drifted on p6) |

## Deviations from plan

The DESIGN's next phases were P7 (durable launchd) + P8 (auto-merge). This session did **neither** — instead it executed the *live-validation* of P1–P6 that the design implied, and the six bugs + decompose-mode are work the design did not anticipate (surfaced only by running it end-to-end). Decompose-mode is a genuine architecture revision driven by user direction ("split divisible goals, 1 agent per subtask, drop best-of-N"), not in the original DESIGN. No scope creep — every change traces to a live failure or an explicit user decision.

## Decisions Made

| Decision | Rationale |
|---|---|
| Decompose-mode (not best-of-N) as the delegate default | User: redundant N-on-same-task is wasteful; divide-and-conquer for divisible work, 1 worker for atomic |
| Auto-provision the loop's host pane (don't require a manual pane) | A saved headless loop must run from its own config; matches "headless in the background" intent |
| Force-clear refuses unless idle > 240s | Can never kill a healthy live run; only a provably-hung one |
| Stable loop id from (repo, goal), upsert | A loop IS its (repo, goal) → one identity → one PR; kills duplicate-per-fire |
| Commit only when asked; SUMMARY/STATE left uncommitted | User's standing rule |

## Next Phase Readiness

**Ready / proven:** the full autonomous chain runs end-to-end (auto-open host → decompose → 1 agent per disjoint subtask → integrate → test → calibrated review → push → one PR), all default-OFF, all fail-closed invariants intact.

**Deferred / open (next PLAN):**
- **Disarm the dev gates** (`flywheel_apply/ship/review/remediate` still armed in the dev mcp-config) — human action.
- **Land the chain to `main`** — P1–P6 + this P9 branch are all unmerged; needs a merge strategy (squash / one PR / branch-by-branch).
- **P7** durable launchd · **P8** auto-merge → integration branch (the deferred, highest-consequence phases).
- Decompose reliability: the weak Haiku orchestrator can still over-split an atomic goal occasionally (prompt-hardened, not guaranteed) — consider a stronger model for the decompose decision, or a deterministic atomic-detector.
- Optional: bulk-close the older flywheel-verify PR backlog (#1–27).

**Blockers:** none.

---
*Effort: unified-orchestration-engine · P9 live-hardening · Plan: DESIGN-2026-06-21 (§3.5) + P1–P6*
*Completed: 2026-06-21 · branch feat/unified-engine-p9-hud-loop-repo-fixes (6a25b0e, 91ade39), unmerged*
