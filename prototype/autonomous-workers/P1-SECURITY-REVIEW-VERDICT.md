# P1 SECURITY REVIEW — VERDICT (`socket_delegate` / `delegate-live` spawn body)

**Reviewer:** automated adversarial panel (10 agents — 5 lenses × {rule, cross-check}), run `wf_93035fe2-d14`
**Date:** 2026-06-09
**Scope:** the net-new mutating socket op that spawns child agents — `SocketRequest::Delegate` + `socket_delegate` + `delegate_controller` + `spawn_headless_worker` + `do_spawn` + `DelegateGuard` + `flywheel_push_and_pr` / `delegate_synthesize` / `fold_pane_branches`. Out of scope: contract types in `core/mcp`, the sidecar dialer (pure plumbing).
**Question:** is it safe to flip the `delegate-live` cargo feature ON and ship the live spawn body?

> The default build is already safe (three OFF-by-default gates: `allow_mutations=false` → handler rejects; `autonomy_ceiling=0` → `AUTONOMY_DISABLED`; `delegate-live` OFF → spawn body compiled out). This verdict rules on the LIVE body. The panel READ the live body (not just the default-build tests), per the review request.

---

## Overall verdict: **APPROVE — conditional on the HIGH fix below (now applied)**

| Q | Lens | Initial | After fix |
|---|------|---------|-----------|
| Q1 | Serial-listener wedge + concurrency re-entrancy | APPROVE | **APPROVE** |
| Q2 | Fairness / human-starvation (FR-7) | APPROVE | **APPROVE** |
| Q3 | Recursion / cycle guard (FR-12) | APPROVE | **APPROVE** |
| Q4 | Spawn safety off the main thread | ITERATE | **APPROVE** (HIGH fixed) |
| Q5 | Resource bounds / cleanup | ITERATE | **APPROVE** (HIGH fixed) |

All security GATES are sound and FAIL-CLOSED. The two ITERATE verdicts converged on a **single HIGH** — a worktree leak on *abnormal* exit — which is fixed in this change. No finding can authorize an unauthorized spawn or bypass the triple-gate.

---

## The blocking finding (HIGH) — FIXED

**Worker worktrees leak on abnormal exit (crash / SIGKILL / power-loss).** Confirmed by both Q4 and Q5.

- On a NORMAL exit the RAII `DelegateGuard::drop` reliably retires every worker: `child.kill()` + `child.wait()` (reaped — no zombie) + `remove_worktree` (git-removes the worktree + the `agent-teams/<wid>` branch) + drops the state dir. This path is sound.
- But headless workers were recorded only IN-MEMORY (`headless_workers` + `worker_registry`). They were NOT written to the **persistent** on-disk `worktree_registry` that the startup `sweep_orphan_worktrees` reads. So if the app died before `drop` ran, the worker worktrees were orphaned forever — the next launch's sweep could not see them.

**Fix applied** (mirrors the proven human-pane path `do_spawn`→`registry_add` / close→`registry_remove`):
- `spawn_headless_worker`: `registry_add(&worktree_registry, wid, &wt.git_root, &wt.root)` at spawn — so a crash leaves a record the startup sweep reclaims (a worktree with uncommitted changes is KEPT + logged; a clean one is git-removed with its branch — the same D7 policy human panes already follow).
- `retire_headless_worker`: `registry_remove(&worktree_registry, wid)` on normal cleanup — no stale entry left behind.
- Safe by construction: worker ids (`<run>-w<i>`) never collide with human pane ids (`<ws>-p<N>`), so `registry_remove`-by-id is exact.

Verification: `cargo check` default + `--features delegate-live` both clean; the delegate gate/contract tests pass (4 app + 6 core).

---

## Per-question rulings

### Q1 — serial-listener wedge + re-entrancy — APPROVE
Detached-thread + fast-ack is sound. The slot is claimed synchronously under the `delegation_in_flight` Mutex (`:3563`) BEFORE the controller is spawned and BEFORE the caller sees the ack, so no caller ever observes a free slot for an in-flight run. The serial accept loop runs one connection at a time; only the detached controller overlaps the listener, and single-flight (atomic check-and-set under one lock hold, no TOCTOU) makes two concurrent controllers impossible. `DelegateGuard` owns cleanup on every exit incl. panic. All findings FAIL-CLOSED.

### Q2 — fairness / human-starvation — APPROVE (zero residual)
The load-bearing fact: **headless workers live in `headless_workers`, never in `sups`**, and human admission (`admit_decision` / `working_count`) counts only `sups`. Workers are therefore INVISIBLE to the human admission gate → a delegation can never starve a human spawn. The socket gate (`cap-1`, conservative, no state read) and the controller gate (`cap − occupied_slots`, ground-truth) are an intentional two-layer design; both uphold `actual_workers_spawned ≤ cap`. The P2 occupancy change (free only provably-idle panes) does not weaken the reservation — idle panes consume no resource.

### Q3 — recursion / cycle guard — APPROVE
`delegate_depth_ok` rejects `depth>1` → `DEPTH_EXCEEDED`; `parent_id`+`depth` stamped in `manifest.json` for the future ancestor-cycle guard. Single-flight independently blocks a worker from re-entering `socket_delegate` while a delegation is in flight. Reject-at-boundary is sufficient for the depth-1 MVP.

### Q4 — spawn safety off the main thread — APPROVE (after HIGH fix)
`spawn_headless_worker` is thread-safe on the detached controller thread (cloned AppState is Send+Sync; `std::process::Command` not a PTY; `app.emit` is Send+Sync; mutexes held only for the insert). Worktree creation does not corrupt under concurrent human spawns — `add_worktree` uses uniquely-namespaced dirs per id and worker/human ids never collide; git ref/index locking covers the rest. The per-delegation worker cap is bounded by single-flight + `DELEGATE_MAX_WORKERS=3`. The only blocker was the worktree-leak HIGH (now fixed).

### Q5 — resource bounds / cleanup — APPROVE (after HIGH fix)
Normal-exit cleanup is reliable (kill+reap child, git-remove worktree, drop state dir) via RAII `DelegateGuard`, which runs on early-return, `?`, and panic. The kill-switch (`delegate_cancel` OR `autonomy_ceiling`→0) is checked at each phase boundary and on each settle-poll, so an in-flight worker is terminated within ≤ one poll interval (~3s), not at the end of its whole call. The worktree-leak-on-crash HIGH is fixed above.

---

## Accepted residuals (documented; non-blocking for the sign-off)

1. **MEDIUM — an orphaned worker child keeps running/billing after an app crash.** On abnormal exit the `claude -p` (etc.) child is reparented to init and runs to its own completion (bounded by its task + the in-app 900s deadline does not apply once the app is gone). It is intentionally **not** killed on next startup: killing a recorded pid after a restart is unsafe (pid-reuse → could kill an innocent process). The worktree it produced IS reclaimed by the startup sweep (the HIGH fix). Net: bounded, one run's worth of compute, no security impact.
2. **LOW — panic boundary in the serial accept loop.** `std::thread::spawn` (controller launch) panics on OS thread-creation failure (EAGAIN/ENOMEM), and `serve_socket_conn` has no `catch_unwind`, so a panic in any handler (e.g. a poisoned-Mutex `.unwrap()`) could kill the listener and disable ALL socket mutations until restart. Fail-closed (no unauthorized spawn), but an operational-resilience gap. **Advisory follow-up:** `std::thread::Builder::spawn().…` releasing the slot on error + `std::panic::catch_unwind` around the handler → 500 instead of a dead listener. Deferred from this change because it touches the hot socket path and warrants its own focused review.
3. **LOW — kill-switch granularity ~3s** (phase/poll boundary, not instant). By design; acceptable.
4. **Environmental — `flywheel_push_and_pr` relies on the target repo's `origin` auth.** It pushes only the integration branch (explicit refspec, never `main`, never `--force`, never merges) with `GITHUB_TOKEN` stripped, and fails soft (says back the manual command). On a machine where `git@github.com:` resolves to the wrong identity, the target repo's `origin` must use the working ssh-alias (as the throwaway verify repo does). Not a code defect.

---

## §9.2 still owed (orthogonal, separately gated)

This review covers the SPAWN/cleanup safety of the controller. It does **not** clear the SYNTHESIS §9.2 debt: structural, harness-agnostic worker **push-denial**. claude workers run a tight allowlist (push-denied); `commandcode --yolo` / `cursor --force` CAN push. Before any **non-throwaway** non-claude WRITE-mode use, the env-level credential strip + scoped `pre-push` hook (§9.2) must be built and live-verified per harness. On throwaway repos (no valuable remote) this is contained.

---

## Live-fire runbook (the human's final confirmation before arming)

The panel read the live body; the prior session already live-verified the full loop end-to-end (write→fold→`cargo test`→verdict→real PR) with claude AND commandcode on `jtmilan/flywheel-verify`. The remaining hands-on check is the crash-reclaim path the HIGH fix addresses:

1. Build the dev app `--features delegate-live` (`scripts/dev-isolated.sh` pattern); arm `mcp-config.json` (`allow_mutations` + `autonomy_ceiling≥1`, `flywheel_apply` for write).
2. Open a 1-pane workspace on `~/flywheel-verify` (HEAD==main, `combine()` bug present).
3. Fire a delegation; mid-run, **force-quit the app** (simulate a crash). Confirm a worker worktree + a `worktree_registry` entry remain on disk.
4. Relaunch. Confirm `sweep_orphan_worktrees` removed the clean worktree (or KEPT it if it had uncommitted changes) and the registry is clean.
5. Fire a normal delegation to completion; confirm worktrees are swept and `registry_remove` left no entry.

**Recommendation:** APPROVE flipping `delegate-live` for THROWAWAY-repo use once the live-fire runbook passes. Keep `flywheel_ship` (the outward PR push) gated to throwaway repos until §9.2 push-denial is built. The arm itself is a human action (a security gate is not self-authorizable).

---
*Generated from `wf_93035fe2-d14`. The HIGH fix lands with this doc.*
