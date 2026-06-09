# PAUL Session Handoff

**Session:** 2026-06-08
**Feature:** Flywheel (in-app autonomous fix→PR loop) + observability
**Context:** Continued from report-only verdict → taught the delegate/Bridge flow → built + live-verified the Flywheel + an audit-trail/observability layer. Loop CLOSED (`.paul/analysis/flywheel/SUMMARY.md`).

---

## Session Accomplishments

- **Report-only verdict** (earlier in session) — PR #146 `f9aaf0b`: clean audits → advisory `final.md`, skip the test gate (fixed "✓Verified-hold"). Merged to main.
- **Flywheel Phase 0** (chassis) — button + modal riding the `delegate` cmd, disarmed; + `bridge-tests.json` model-free gate. PR #148 → re-landed via recovery #152 (on main).
- **Flywheel Phases 2+3** (gated autonomous merge-back) — PR #153 **MERGED to main → `539c208`, v0.6.6**. Phase 2: `flywheel_apply`, write-mode `worker_args` (+git add/commit, push DENIED), `delegate_wrap_task` fix→commit→report-LAST, shared `assemble_integration_blocking` fold, controller fold + `integration.json`. Phase 3: `flywheel_ship` (separate flag), `flywheel_push_and_pr` (push integ branch + `gh pr create`, never merge/force, `integ_clean=res.pass` gate, idempotent, fail-soft), `!cancelled()` before push.
- **Observability** — PR #155 **OPEN** (off main): token/cost meter (`ClaudeUsage`), persistent run history (`delegate-runs.jsonl` + `delegate_run_history`), durable report copies, full-prompt audit, compact collapsible cards, + the **durability fix** (`state_sibling()` — moved history/reports OUT of the wiped state_root → siblings).
- **Live-verified end-to-end** on a throwaway repo (`~/flywheel-verify` + private GitHub `jtmilan/flywheel-verify`, seeded `combine()` bug): Stage 1 (write+fold+test, no PR) + Stage 2 (auto-PR) both passed, ground-truthed by hand.
- Tests green throughout: app-lib 89 (both feature configs), vitest 81, supervisor 24, core/mcp 40. 4-lens adversarial review (0 blockers) before merging #153.
- Docs/memory: SUMMARY + STATE updated; memories `flywheel-feature`, `state-root-startup-wipe`, `fold-base-head-mismatch`, `delegate-bridge-twowave-runbook`, `gh-merge-stale-base-wrong-branch`.

---

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| Two flags: `flywheel_apply` (write) + `flywheel_ship` (push/PR) | Staged live-verify — prove the contained half before the outward push | Both default-OFF, additive to triple-gate |
| Per-press, NOT a daemon | PR is the human boundary; settle-deadline + kill-switch already bound one press | No auto-advance/cron built |
| Build observability DIRECTLY, not via the flywheel | Flywheel gate = `cargo test` on `core/*`; can't verify an app+frontend feature (hollow Pass) | Knowing when NOT to use the flywheel |
| Durable data = SIBLING of state_root | state_root is WIPED every startup | `agent-teams-delegate-runs.jsonl` + `agent-teams-flywheel-reports/` |
| `integ_clean = res.pass` gates the PR (not just verdict==pass) | A degraded fold tests main → Pass without the fix | PR only on a clean merged tree |
| Untangle stacked PRs → clean main-based #153 | `gh pr merge` stale-base bug bit #148/#150 | #150 closed-superseded; #153 merged clean |

---

## Gap Analysis with Decisions

### fold-base / HEAD mismatch (latent, in SHIPPED code)
**Status:** DEFER → own work item
**Notes:** Workers fork from HEAD (`git worktree add -B`, no start-point) but the fold pins `--merge-base=main` → if HEAD≠main the merge pulls the whole branch delta, not just the fix. Affects shipped **Bridge two-wave** too, not just the flywheel. Interim mitigation: run from `HEAD==main` (live-verify prereq). Durable fix: base the fold on `merge-base(HEAD,main)` or sync workers to main at dispatch.
**Reference:** `fold-base-head-mismatch` memory; `.paul/analysis/flywheel/PLAN.md` §Phase-2 prereqs

### Durability of run history
**Status:** FIXED this session
**Notes:** First wrote the log/reports INSIDE state_root → wiped on restart. Fixed via `state_sibling()`. One already-wiped run unrecoverable.

### Worker model + harness selection
**Status:** DEFER
**Notes:** Workers are hardcoded `claude` + account-default model (no `--model` on the spawn; orchestrator pinned haiku). Model-picker = small add (thread `--model` to `spawn_headless_worker`). Harness = claude-ONLY by design (`worker_args` claude-specific).

### `delegate-runs.jsonl` unbounded growth
**Status:** INTENTIONAL (for now)
**Notes:** Render-capped at latest 200; file stays small for a long time. Rotate-at-N is a future nicety, not needed.

### delegate-live broader security review
**Status:** OWED — gate before any non-throwaway autonomous use
**Notes:** The flywheel (write+fold+PR) is a superset of the owed delegate-live review surface. Stays gated default-OFF.

---

## Open Questions

- Merge **PR #155** now? (clean, off main, all green — recommended.)
- Build the **worker model-picker** (opus/sonnet/haiku) next? (small; pairs with the cost meter.)
- Dedicated **History button** vs the in-panel "Run history" section? (user floated a button; went in-panel since the cards already are the persistent history — easy to add a button if wanted.)

---

## Reference Files for Next Session

```
@.paul/analysis/flywheel/PLAN.md          # design + Phase-2 live-verify prereqs
@.paul/analysis/flywheel/TEST-PLAN.md     # staged live-verify steps
@.paul/analysis/flywheel/SUMMARY.md       # loop closure
@app/src-tauri/src/lib.rs                 # delegate_controller, flywheel_push_and_pr, ClaudeUsage, state_sibling, delegate_run_history
@app/src/main.js                          # Flywheel modal, renderDelegations (history), loadDelegateHistory
~/flywheel-verify                         # throwaway verify repo (+ GitHub jtmilan/flywheel-verify, seeded bug)
~/Library/Application Support/agent-teams-delegate-runs.jsonl   # the persistent audit log (sibling)
```
Memories: `flywheel-feature` · `state-root-startup-wipe` · `fold-base-head-mismatch` · `delegate-bridge-twowave-runbook` · `gh-merge-stale-base-wrong-branch`

---

## Prioritized Next Actions

| Priority | Action | Effort |
|----------|--------|--------|
| 1 | Merge PR #155 (observability) — ready, clean off main | trivial (review + merge) |
| 2 | fold-base/HEAD fix — own work item (corrects shipped Bridge two-wave) | small-medium |
| 3 | (optional) worker model-picker in the Flywheel modal | small |
| 4 | Keep flywheel GATED-OFF; broader delegate-live security review before any non-throwaway use | (project gate) |

---

## State Summary

**Current:** Flywheel loop CLOSED (PLAN ✓ APPLY ✓ UNIFY ✓). main = **v0.6.6** (Phases 0/2/3 landed). PR #155 (observability) OPEN.
**Next:** Merge #155.
**Resume:** `/paul:resume` then read this handoff.

---

*Handoff created: 2026-06-08*
