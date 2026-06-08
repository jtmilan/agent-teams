---
phase: 16-autonomous-workers
plan: 16-01
subsystem: autonomous-agents
tags: [team_delegate, headless-worker, claude-p, stream-json, observability, tauri-events, worktree, raii-cleanup]

requires:
  - phase: 16-00 (spine)
    provides: SocketRequest::Delegate + socket_delegate gated handler + team_delegate dialer + delegate_precheck gate order
  - phase: 07 (Bridge round-trip)
    provides: gather_pane_truth / run_authoritative_tests / bridge_verdict / build_synthesis_prompt / run_claude_capture / route_synthesis (reused by delegate_synthesize)
provides:
  - real delegate_controller (orchestrate-first → spawn headless worker per task → settle → ground-truthed synthesize → digest)
  - headless worker model (claude -p stream-json, prompt via STDIN, isolated worktree, observable log)
  - Delegations observability panel (live per-worker cards + activity feed + auto-open)
  - core/supervisor::worker_args (permission-flag SSOT, capability Option A)
affects: [delegate-live flip-on decision, merge-back two-wave assembly, parent-pane digest UX rework]

tech-stack:
  added: [claude -p --output-format stream-json, Tauri Emitter events delegate-worker-log/status]
  patterns: [headless-worker-not-PTY, readers-before-stdin (deadlock-safe), self-registration (guard-leak close), snapshot-out-of-lock retire, ground-truthed synthesis over self-reports]

key-files:
  created: [scripts/verify-worker-capability.sh, scripts/trigger-delegate.py, .paul/analysis/worker-capability-model.md]
  modified: [app/src-tauri/src/lib.rs, app/src/main.js, app/src/index.html, app/src/styles.css, core/supervisor/src/lib.rs, core/mcp/src/lib.rs]

key-decisions:
  - "D-headless: spawn workers HEADLESS (claude -p), not interactive PTY — PTY stalls unattended (startup dialogs + plan-mode + long-task no-submit), proven live"
  - "D-capA: capability Option A = --permission-mode dontAsk (auto-DENY=fail-fast) + tight --allowedTools (incl Write) + --disallowedTools Bash(git push) + --add-dir; primary-source verified"
  - "D-stdin: prompt via STDIN (variadic --allowedTools eats a trailing positional)"
  - "D-autopen: auto-open the Delegations panel on first live worker event (keyed on run_id)"
  - "D-ground: delegate_synthesize resolves worktrees from headless_workers (not state.meta) + reuses Bridge truth primitives → no self-report laundering"

patterns-established:
  - "Headless workers live in AppState.headless_workers (NOT sups) → no stale empty rail tab; observability is event-driven"
  - "cargo {test,build,check} = arbitrary code exec → allowlist is a STALL-GUARD not a sandbox; trusted-repo posture only"

duration: ~1 session (multi-hour)
started: 2026-06-07
completed: 2026-06-07
---

# Phase 16 Plan 01: Autonomous Workers MVP Controller (headless + observable) Summary

**The `team_delegate` controller built end-to-end and LIVE-VALIDATED: a parent agent delegates → headless `claude -p` workers run autonomously in isolated worktrees, stream observable logs, write ground-truthed reports → synthesizer routes a PASS `final.md` → one digest line back. Feature stays gated-OFF (`delegate-live`).**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~1 session |
| Started | 2026-06-07 |
| Completed | 2026-06-07 |
| Tasks | controller body + capability model + headless redesign + observability panel + grounding fix + auto-open |
| Live Tier-2 runs | 4 (PTY-stall → headless-PASS) |

## Acceptance Criteria Results

Reconciled against PRD §12 MVP roadmap line ("flip delegate-live → real spawn-first loop + fan-in + write-back; fairness sub-budget + human-preempt live; FR-11 allowlist→needs_human; completion timeout") + 16-00-PHASE security gate.

| Criterion | Status | Notes |
|-----------|--------|-------|
| Real spawn-first loop (not scaffold) | PASS | `delegate_controller` orchestrate-first → `spawn_headless_worker` per task → settle loop; Run 2/4 ran live |
| Worker actually executes its task | PASS | Headless worker added `mul`/`sub`, ran `cargo test` (3 passed), ~56–84s (PTY model STALLED — root-caused + redesigned) |
| Fan-in + write-back | PASS | `delegate_synthesize` (SYNC, reuses Bridge truth primitives) → `final.md` PASS / `final.HELD.md` Hold; digest to parent |
| Fairness sub-budget + right-sizing | PASS | small goal → manifest=[w0], 2nd worker idled (verified live) |
| FR-11 allowlist → fail-fast | PASS | `worker_args` Option A: `dontAsk` auto-DENIES non-allowlisted (no stall) — primary-source verified |
| FR-14 kill-switch + cleanup | PASS | autonomy→0 mid-run → worker KILLED + worktree SWEPT + registry pruned + in-flight released, zero leak (verified live) |
| Observability (user-watchable) | PASS | Delegations panel: per-worker cards + live stream-json feed + status pills; auto-open on first event |
| Completion timeout | PARTIAL | per-sub-step bounded (orchestrate 120s / per-suite test 240s / synth 180s); NO top-level synthesis deadline (INTENTIONAL MVP — trusted repo) |
| Security review before flip | NOT MET (by design) | `delegate-live` stays OFF; P1 review (`REVIEW-REQUEST.md`) still owed before the flag flips |

## Accomplishments

- **Headless worker redesign** (the load-bearing fix): `spawn_headless_worker` = `claude -p --output-format stream-json --verbose --no-session-persistence` in an isolated worktree, prompt via STDIN, stdout streamed on a reader thread → `bridge/<run>/<id>.log` + `delegate-worker-log` Tauri events. Killed the live PTY stall.
- **Capability model Option A** (`core/supervisor::worker_args`, the permission SSOT): `dontAsk` + tight allowlist (incl. Write) + push-deny + `--add-dir`. Merged to main (PR #137).
- **Delegations observability panel** (5-agent workflow build + 4-lens review): toolbar button + modal, XSS-safe live cards, auto-open. Closed the "I can't see what the worker is doing" gap.
- **Ground-truthed synthesis**: `delegate_synthesize` reuses the Bridge truth primitives + resolves worktrees from `headless_workers` → routes PASS/HELD; auto-flagged (CONTRADICTED) that single-wave deliverables aren't in the tested target (anti-laundering working).
- **Live Tier-2 verification** on a throwaway repo, user-watched: Run 1 PTY STALL (root-caused) → Run 4 `final.md` PASS.

## Task Commits

| Slice | Commit | Type | Description |
|------|--------|------|-------------|
| B1/B3/B5 infra + live controller body | `ca1f1a2` (PR #136, main) | feat | require_worktree, delegation_in_flight, worker_registry, DelegateGuard, sync delegate_synthesize |
| Capability Option A | `3cc4f83` (PR #137, main) | feat | worker_args + WorkspaceSpec is_worker/extra_dirs; delegate_wrap_task drops $() |
| Headless worker model | `1032162` (feat/delegate-headless) | feat | spawn_headless_worker / retire / settle; orchestrate-first |
| Observability panel + review fixes | `018491f` (feat/delegate-headless) | feat | Delegations panel; readers-before-stdin, self-register, snapshot-out-of-lock |
| Synthesis grounding fix | `21a75b2` (feat/delegate-headless) | fix | resolve worktrees from headless_workers (false-HOLD fix) |
| Auto-open panel | `bc3799c` (feat/delegate-headless) | feat | auto-open on first live event (run_id-keyed) |

Plus PR #138 OPEN (`scripts/verify-worker-capability.sh` + doc).

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src-tauri/src/lib.rs` | Modified | spawn_headless_worker / retire_headless_worker / headless_run_settled / delegate_controller / delegate_synthesize / DelegateGuard / AppState.headless_workers |
| `app/src/main.js` | Modified | Delegations panel (dgWorkers, dgIngestLine, renderDelegations, dgMaybeAutoOpen, 2 listeners) |
| `app/src/index.html`, `app/src/styles.css` | Modified | #delegations modal + #delegations-btn + #dg-badge |
| `core/supervisor/src/lib.rs` | Modified | worker_args (permission SSOT) + WorkspaceSpec is_worker/extra_dirs + skip-mcp-for-workers |
| `core/mcp/src/lib.rs` | Modified | DELEGATION_IN_FLIGHT const |
| `scripts/verify-worker-capability.sh` | Created | real claude -p capability smoke (PR #138) |
| `scripts/trigger-delegate.py` | Created (untracked) | dial the app UDS socket to fire team_delegate |
| `.paul/analysis/worker-capability-model.md` | Created | Option A rationale + verified semantics + security boundary |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| Headless `claude -p` workers (not PTY) | PTY stalls unattended (dialogs/plan-mode + long-task no-submit), proven live | The redesign that makes delegation run at all |
| Capability Option A (`dontAsk` + tight allowlist) | auto-DENY = fail-fast no-stall (primary-source verified); acceptEdits misses Bash + auto-approves rm/mv/cp; bypass = what P1 gates | Bounded autonomy, honors FR-11 |
| Prompt via STDIN | variadic `--allowedTools` swallows a trailing positional | Worker receives its task |
| Auto-open Delegations panel | user saw nothing live (badge too subtle) | Workers visible without hunting |
| Everything stays gated-OFF | unreviewed autonomous exec (P1 owed) | Default build unchanged + safe |

## Deviations from Plan

### Summary

| Type | Count | Impact |
|------|-------|--------|
| Scope additions | 2 | Observability panel + auto-open (user feedback made observability first-class, not polish) |
| Approach change | 1 | PTY → headless worker model (the spine PRD assumed "invisible PTY workers"; live test proved that structurally wrong for unattended workers) |
| Deferred | 3 | merge-back, parent-pane digest UX, vestigial PTY scaffolding |

**Total impact:** The PTY→headless pivot is a real design correction (16-00 vision said "invisible PTY workers" — corrected to headless), surfaced only by the live Tier-2 run. Observability scope-add was user-driven and essential.

### Deferred Items

- **Merge-back (single-wave MVP):** workers do work in ephemeral worktrees (swept after); code is NOT merged to the repo (`grep mul ~/delegate-test-repo/src/lib.rs` → 0). Delegate is a *grounded-report* tool today, not an *apply-changes* tool. The synthesizer auto-flags it. Real fix = two-wave assembly (`git merge-tree`, like the GUI Bridge). Multi-step feature.
- **Parent-pane digest UX:** the `[delegate] … done` digest lands in the parent agent's input box (unsubmitted) — read as a stray prompt. Route status to the panel/notification instead.
- **Vestigial PTY scaffolding:** `PendingSpawn.require_worktree`/`is_worker`/`extra_dirs` + B1 guard + `live_pane_ctxs` filter are now never-true for delegates (headless bypasses `do_spawn`). Small cleanup.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| PTY worker STALLED live (only SessionStart fired) | Root-caused: interactive claude startup dialogs/plan-mode + long-task no-submit → HEADLESS redesign |
| False HOLD (`final.HELD.md` "tree unverifiable") | `delegate_synthesize` read `state.meta`; headless worktrees are in `headless_workers` → grounding fix (`21a75b2`) |
| HOLD "tests UNVERIFIED" | throwaway repo had no recognized manifest → added `bridge-tests.json` → PASS |
| "I cannot see the logs" | events flowed but panel closed-by-default → auto-open fix (`bc3799c`) |
| `block_on(bridge_synthesize)` tokio re-entry deadlock (caught pre-build by advisor) | wrote SYNC `delegate_synthesize` reusing pure primitives |
| rtk swallows cargo output; `bundle_dmg.sh` hangs | use `/opt/homebrew/bin/cargo`; install the built `.app` directly |

## Next Phase Readiness

**Ready:**
- Controller + capability model MERGED to main gated-OFF (PR #136/#137); headless redesign + panel LIVE-VALIDATED end-to-end.
- The live-verify GATE (throwaway-repo, user-watched, PASS verdict) is now SATISFIED for the happy path + safety (kill-switch/cleanup).

**Concerns:**
- **The 4 `feat/delegate-headless` commits are UNPUSHED (no remote branch).** Durability risk — next action is push + PR.
- Security boundary: `cargo` = arbitrary code exec → allowlist is a stall-guard NOT a sandbox; flip-ON needs a TRUSTED repo + operator goal. Real isolation (container/VM, repo pin, post-run audit) is future work.
- Single-wave (no merge-back) — delegate is "report" not "apply" until two-wave lands.

**Blockers (before `delegate-live` flips ON in a shipped build):**
- P1 security review (`prototype/autonomous-workers/REVIEW-REQUEST.md`) still owed — do NOT approve on a green test run alone.
- `feat/delegate-headless` PR merged + operator sign-off.

---
*Phase: 16-autonomous-workers, Plan: 16-01*
*Completed: 2026-06-07*
