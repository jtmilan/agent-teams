---
release: v0.6.5
tag: v0.6.5
main: 3dfaa52 (tag) → eab68e5 (post-release additions)
completed: 2026-06-08
type: off-phase release + PR-batch orchestration
---

# Release v0.6.5 — Autonomous Workers delegation UX (gated default-OFF) + PR-batch close

**Shipped the `team_delegate` P0+P1 delegation UX (default-OFF), a worker-capability verify script, and the worktree-exclude fix; then triaged + landed the remaining open PR pile (#147 ringbuf, #148 flywheel-phase0) and held the autonomous-write-back (#150) for security review.**

## What shipped in the v0.6.5 tag (`3dfaa52`)

| PR | Content | Gate |
|----|---------|------|
| **#146** (⊃ #145) | Delegate UX **P0+P1** — verdict-aware completion card, Delegate button, Stop-all kill-switch, arm-delegation Settings UI, discovery nudge, report-only verdict | DISARMED — triple-gated behind compile-time `delegate-live` (default OFF); "arm" UI cannot reach the live spawn path |
| **#138** | `worker-capability` verify script + corrected `--add-dir` scope analysis | test/docs only, 0 code blast radius |
| **#141** (prior) | worktree-aware `exclude_from_git` (rode in from the v0.6.4 window) | std-only, real `git worktree add` test |
| **#149** | STATE/ROADMAP reconcile — restored **D49–D55** (dropped by #114), Phase 12/14 status | docs |
| **#151** | version bump 0.6.4 → 0.6.5 | — |

**Combined-tree gate (before any merge):** cargo `--workspace` 202 passed / 2 ignored · app `cargo check` clean (**`delegate-live` NOT compiled**) · vitest 81. dmg `Agent.Teams_0.6.5_aarch64.dmg` (74 MB, whisper model + sidecar bundled, version-verified). GitHub Release = Latest.

## Acceptance / verification

| Criterion | Status |
|-----------|--------|
| Delegate UX surfaces but delegation NOT live in default build | Pass — `delegate-live` default-OFF verified in the built bundle (feature not compiled) |
| #145/#146/#138 merge clean onto main | Pass — ground-truthed via local test-merge + full gate, not GitHub's flag |
| #121 (stale docs) not force-merged | Pass — closed; legit residual (D49–D55) hand-applied via #149 |
| Release artifacts published | Pass — tag v0.6.5, GitHub Release, dmg |

## Post-release PR-batch (on main, after the v0.6.5 tag → `eab68e5`)

The user asked to review the remaining open PRs (#147–#150):

| PR | Verdict | Outcome |
|----|---------|---------|
| **#147** ringbuf `evicted()` + `auto-ship.sh` | clean, independent, inert | **MERGED** → main |
| **#148** flywheel Phase 0 chassis | DISARMED chassis + `bridge-tests.json` bug-fix | content **landed on main via #152** (see deviation) |
| **#150** flywheel Phase 2 — gated WRITE + fold + test-gate | the autonomous write-back | **HELD** — review posted as a PR comment; needs security-review + throwaway live-verify |

## Decisions made

| Decision | Rationale |
|----------|-----------|
| Ship v0.6.5 from known-good main; land the exclude fix separately (it was already on main) | Don't graft shared-code changes into a release cut |
| Close #121 + hand-apply only its non-stale residual (D49–D55) via #149 | #121's base was pre-v0.6.0; merging it would re-introduce a D61/D62 collision (main D61=queue-rail) + drop v0.6.x content |
| Hold #150 (autonomous write-back) rather than merge | Arming it = `cargo test` over folded agent-authored code = arbitrary local code execution; project's own gate is throwaway live-verify |
| Build the dmg from committed `binaries/` (no sidecar rebuild) | Bundled sidecar excludes phase-b-mutations → delegate UX changes don't alter it → tag == artifact stays clean |

## Deviations

**#148 merged into the wrong branch (recovered).** Retargeting #148's base from the already-merged `feat/delegate-ux-p1` to `main` silently failed — `gh pr edit --base` aborts on GitHub's projects-classic GraphQL error. Not re-checking the base, `gh pr merge 148 --merge --delete-branch` then merged #148 **into the stale base** (off-main) and deleted `feat/flywheel-phase0`, which auto-**closed #150** (stacked on it). Recovery: (1) restored `feat/flywheel-phase0` via the refs API + reopened #150; (2) cherry-picked #148's two commits onto a fresh branch off main → **#152** (identical 5-file diff, vitest 81 + `node --check` green) → merged. Flywheel Phase 0 + `bridge-tests.json` are now properly on main. Lesson saved to memory `[[gh-merge-stale-base-wrong-branch]]`: retarget via REST `gh api PATCH`, assert `base==main` before merging.

## Findings handed off (on #150, not shipping)

- **[HIGH]** `delegate_report_only`'s "no worker code ever applied" invariant breaks under the Phase-2 fold (empty `diff_stat` can skip the test-gate on folded code).
- **[MED]** fold pins merge-base to `main` but workers fork from `HEAD` → `HEAD≠main` drags the whole delta in (the latent fork-point/fold bug; also affects existing Bridge two-wave).
- **[MED → resolved]** `bridge-tests.json` must be on main as the fold base — satisfied by #152.
- **[LOW]** `delegate_wrap_task` shell-quoting (`git commit -m 'flywheel:{id}'`); `id` is server-minted (`fw-N-wM`) → not exploitable today, cheap to harden.

## Process

Two review workflows, both read-only `Explore` agents with ground-truthed local test-merges (never GitHub's mergeable flag alone): a 5-agent pass on the v0.6.5 batch (#146/#145/#138/#121), a 4-agent pass on #147/#148/#150. Both verified the `delegate-live` / flywheel gates are default-OFF.

## Next

Operator-go: **#150** security review + throwaway live-verify (before any `delegate-live` flip or flywheel arm) · Phase 08 daemon Sub-builds 2–4 · rest of the UI-aesthetics arc. The flywheel stack (#150) is the sibling session's actively-evolving work.

---
*Released 2026-06-08 · tag v0.6.5 @ `3dfaa52` · post-batch main `eab68e5`*
