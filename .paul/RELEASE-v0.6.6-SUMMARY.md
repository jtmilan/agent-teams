---
release: v0.6.6
subsystem: flywheel/delegate, bridge-fold, release-eng, repo-hygiene
tags: [release, flywheel, observability, token-meter, run-history, fold-base, bridge-two-wave, repo-cleanup]
provides:
  - "v0.6.6 GitHub release + arm64 dmg + installed (default build = autonomous controller compiled OUT)"
  - "fold-base fix #156 (integration fold bases on fork-point, not hardcoded main) — corrects Bridge two-wave merge mechanics"
  - "repo mass-cleaned to main-only (local + origin), fully recoverable via bundle + patches"
key-decisions:
  - "Public release built DEFAULT (no delegate-live) — controller compiled OUT; only the meter/history reader UI ships (gated-OFF posture in release terms; matches v0.6.5)"
  - "Tag ce9fe6c directly (v0.6.6 was bumped at 3f3a3d6 but never released) — no version burned, no version-bump commit needed"
  - "Fold fix = MERGE MECHANICS only (Bridge two-wave win); flywheel PR still --base main so HEAD==main still wanted for a minimal diff — NOT 'HEAD≠main solved'"
  - "Mass branch deletion made reversible FIRST (git bundle --all + per-worktree patch dumps) before deleting one ref"
completed: 2026-06-08
duration: ~1 session
---

# Release v0.6.6 — Flywheel observability + fold-base fix + repo cleanup

**Shipped v0.6.6 (flywheel observability — token/cost meter + persistent run history + durable reports — public, with the autonomous fix→PR controller compiled OUT), landed the Bridge two-wave fold-base correctness fix (#156), and mass-cleaned the repo to main-only (local + origin), fully recoverable from a backup bundle.**

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|-----------|--------|----------|
| Release carries "all features incl. meter" | Pass | #155 (meter + run history + durable reports) already on main; #156 fold fix merged; all in v0.6.6 |
| fold-base fix merged to main | Pass | PR #156 → `707074a` (merge `ce9fe6c`); `assemble_integration_blocking` bases on `merge-base(branches+HEAD)`; new test `fold_bases_on_fork_point_when_head_ahead_of_main` |
| v0.6.6 released (tag + dmg + GitHub release) | Pass | tag `v0.6.6` @ `ce9fe6c`; `Agent Teams_0.6.6_aarch64.dmg` (80M) attached; https://github.com/jtmilan/agent-teams/releases/tag/v0.6.6 |
| Installed to /Applications | Pass | `install-app.sh` → stable "Agent Teams Dev" cert; packaged-app smoke: boots, reports **0.6.6**, process stable |
| Controller stays gated-OFF in the public build | Pass | DEFAULT `bun tauri build` (no `delegate-live`) → controller compiled OUT; only reader UI ships; matches v0.6.5 precedent |
| Repo cleaned to main-only | Pass | local + origin = `main` only; 61 worktrees + 104 local + 102 remote deleted, 0 failures; tags preserved |
| Cleanup reversible | Pass | `~/agent-teams-allrefs-20260608.bundle` (288 refs, "complete history") + dirty-worktree patches |

## What Shipped (release gate: workspace 208 / app-lib 89 / vitest 81)

| Piece | Where | PR/commit |
|-------|-------|-----------|
| Token/cost meter + persistent run history + durable reports (siblings of state_root) | app/lib.rs, main.js, styles.css | #155 (already on main) |
| **Fold base = fork-point** — `assemble_integration_blocking` bases the 3-way merge on `merge-base(pane branches + HEAD)` (fallback main) instead of pinning `main`; no more spurious conflicts/skipped panes when HEAD≠main | app/src-tauri/src/lib.rs | #156 → `707074a` |
| v0.6.6 release — tag, dmg, GitHub release, install | tauri.conf 0.6.6 @ ce9fe6c | tag `v0.6.6` |

## Verification

- Gate (default config = ship config): cargo `--workspace` **208 passed / 2 ignored** (23 crates), app-lib **89 passed** (delegate-live NOT compiled), **vitest 81**.
- Packaged-app smoke (honors the "GUI-verify in the packaged app" rule): installed bundle reports **0.6.6**, launches, process stable; **survived deletion of its 44 managed worktrees** (registry sibling = 0 dead pointers).
- Advisor-vetted twice (release plan + cleanup plan); the fold fix advisor-vetted for narrowed scope.

## Decisions

| Decision | Rationale |
|----------|-----------|
| Public release built DEFAULT (no `delegate-live`) | The flag is itself one of the three gates; compiling the autonomous controller into a public dmg would be its first public ship — security-review-owed. Reader UI ships; writer gated out. |
| Tag `ce9fe6c` as v0.6.6 directly | v0.6.6 was bumped (`3f3a3d6`) but never tagged/released (last release v0.6.5); fold fix is lib.rs-only, version unchanged → no bump commit needed. |
| Fold fix reported as merge-mechanics (Bridge two-wave), not "HEAD≠main flywheel PR solved" | Phase-3 PR still `--base main` → PR diff still `(HEAD−main)+fixes`; HEAD==main still wanted for a minimal flywheel PR. |
| Cleanup reversible before deletion | `git bundle --all` + per-worktree patch dumps; converts an irreversible mass-delete into recoverable. |
| #156 merged by the human (not auto) | Standing boundary: PR is the human merge boundary; auto-merge-to-main denied by design. |

## Deviations / Deferred

| Item | Status |
|------|--------|
| `.paul` loop-closure docs (SUMMARY/HANDOFF/STATE/PLAN) | UNCOMMITTED in the working tree — the ONE artifact NOT in the bundle (it captures commits, not working-tree changes). Safe on-disk in the primary checkout; user's call whether to push a `docs/` PR. |
| 3 dirty worktrees with real WIP (writeside-integ, bridge-chat-ui, bridgeswarm docs) | Backed up as patches at `~/agent-teams-cleanup-backup-20260608/` before removal; recoverable. |
| Flywheel autonomous controller | Stays GATED default-OFF (`delegate-live` + `allow_mutations` + `autonomy_ceiling`); broader security review owed before any non-throwaway live use. |
| `git branch --no-merged` overcounts stale | Ancestry-only → squash-merged branches show false-unmerged; the real "loses work" set was the dirty-worktree WIP, not the unmerged-branch list. |

## Next

- (Optional) push the `.paul` loop-closure docs as a `docs/` PR to make them git-durable.
- Flywheel stays gated-OFF; broader `delegate-live` security review before non-throwaway use.
- Fold fix's residual: `merge-base` is all-or-nothing (a dead pane branch → falls back to main) — documented, degrades safely.

---
*Release v0.6.6 — observability public (reader-only) + fold-base fix + repo hygiene*
*Completed: 2026-06-08*
