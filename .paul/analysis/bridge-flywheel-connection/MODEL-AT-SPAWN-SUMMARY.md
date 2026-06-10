---
phase: analysis/bridge-flywheel-connection (follow-on slice)
plan: operator directive 2026-06-09 ("per-pane model at spawn — wizard + add-agent + Bridge auto-spawn, reuse list_harness_models, thread model→spawn_workspace→CLI flag") + Explore-agent change-point map
subsystem: spawn
tags: [model-at-spawn, spawn_workspace, model_args, datalist, wizard, add-agent, bridge-spawn, runs-jsonl, benchmark]
requires:
  - phase: bridge-flywheel-unification (UNIFY-SUMMARY.md, PR #180 merged 150f2cc)
    provides: Bridge auto-spawn UI + Ship-mode flow + Flywheel model machinery (list_harness_models, FW_MODELS, ensureModelsLoaded)
provides:
  - per-pane MODEL override at spawn on every surface (add-agent modal, Bridge auto-spawn per-harness inputs, wizard step-3 per-pane inputs)
  - supervisor model_args() (pure, per-harness CLI flags) + WorkspaceSpec.model
  - runs.jsonl model attribution (RunRecord.model) for benchmarks
  - pane-visible "harness · model" meta (grid header + Bridge row tooltips)
  - shared per-harness <datalist>s (dl-models-<h>) backing all model inputs
affects: [history/benchmark model matchups, codex-pane sandbox grant (queued), bridge chat-pane redesign]
key-files:
  created: []
  modified: [core/supervisor/src/lib.rs, app/src-tauri/src/lib.rs, app/src/main.js, app/src/wizard.js, app/src/wizard-core.js, app/src/bridge-panes.js, app/src/index.html, app/src/styles.css, app/src/wizard-core.test.js]
key-decisions:
  - "Model flags MIRROR the live-verified headless worker_spawn arms (claude/cursor --model, codex/commandcode -m, opencode -m provider/model); unset → [] = argv byte-identical"
  - "Model keyed BY HARNESS in mixed-team UIs (ids are harness-specific — one flat input can't fit claude+codex)"
  - "App never validates model ids — verbatim pass-through, the harness TUI fails loudly (right surface)"
  - "models[] idx-keyed beside harnesses[]/roles[] (same persist/reopen lifecycle)"
patterns-established:
  - "Shared lazy <datalist> per harness (dl-models-<h>): curated FW_MODELS floor sync, live list_harness_models upgrade async"
  - "Ground-truth a 'feature ignored' report against runs.jsonl before debugging (it was applied — just invisible)"
duration: ~2h (2026-06-09 evening)
started: 2026-06-09
completed: 2026-06-09
---

# Model-at-Spawn — Summary

**Every spawn surface now takes an optional per-pane MODEL, threaded to the harness CLI's model
flag — a mixed team like claude-opus + codex-mini in one Bridge run is a real knob, runs.jsonl
attributes panes to models for the benchmark table, and each pane's grid header shows what it
runs.** Branch `feat/model-at-spawn`, **PR #181 OPEN** (4 commits `3bccddb`→`ce50f9d`), built on
post-#180 main.

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|-----------|--------|----------|
| Backend: model → harness CLI flag, back-compat when unset | ✅ Pass | `model_args()` pure + tested (supervisor 31/0); None/"" → [] argv byte-identical |
| spawn_workspace → PendingSpawn → spec (queued spawns keep model) | ✅ Pass | threaded incl. the admission-queue literal; app default + delegate-live compile |
| Add-agent modal picker | ✅ Pass | #f-model input, harness-switch retargets autocomplete + clears, never sticky |
| Bridge auto-spawn per-harness pickers | ✅ Pass | one input per selected harness, values survive chip toggles, mapped per pane |
| Wizard step-3 per-pane picker | ✅ Pass | wiz-model-input + wizard-core models[] invariant + setPaneModel + toCreateArgs (+2 vitest) |
| Persist/reopen re-applies model | ✅ Pass | ws.models[] idx-keyed, persistWorkspaces/loadWorkspaces/reopen path |
| runs.jsonl attribution | ✅ Pass | RunRecord.model (serde default + skip → JSONL compatible both directions) |
| LIVE: picked models actually applied | ✅ Pass | ground truth runs.jsonl: `ws61287x1-p0 claude claude-opus-4-8` + `p1 codex gpt-5.4-mini`; codex pane worked on the mini |
| Pane model VISIBLE in UI | ✅ Built (eyeball owed) | `.ph-meta` "harness · model" in grid header + Bridge row tooltips (`ce50f9d`); new panes/reopen only |

Gates: supervisor 31/0 · app lib 101/2-ignored · default + delegate-live compile · vitest 97/0 · node-check clean.

## Task Commits

| Commit | What |
|--------|------|
| `3bccddb` | the feature: model_args + WorkspaceSpec.model + spawn threading + RunRecord.model + all three UI pickers + shared datalists + persist/reopen |
| `e3830b3` | (ride-along) history 💬 block labeled "goal:" + PRD in-body "MACHINE VERDICT" relabeled "RECON VERDICT (before the fix…)" — second misread sighting |
| `ce50f9d` | pane-visible meta: grid-header "harness · model" + Bridge row tooltips + model in bridgeLivePanes/allLivePanes |

## Deviations from Plan

| Type | Count | Notes |
|------|-------|-------|
| Scope additions | 2 | (a) verdict-preview relabel `e3830b3` (operator hit the REJECT-in-prompt misread again, one layer deeper than the #180 banner strip); (b) pane-visible meta `ce50f9d` (operator: "I only see default" — ground truth proved the pick WAS applied, the gap was display) |
| Deferred | 2 | wizard per-pane datalists are curated-floor only (live lists load lazily for modal/bridge selections; wizard pre-seeds curated — good-enough autocomplete); codex TUI pane sandbox grant for the bridge run dir (codex prompts to write its fan-in report outside the worktree every Bridge run — polish, queued) |

**The "it didn't work" lesson (pattern):** the operator read the Flywheel run card's separate
"default model" field and concluded the pane picks were ignored. `runs.jsonl` proved both panes
ran exactly the picked models. Root cause = no display surface, not a broken feature —
ground-truth the registry/log BEFORE debugging the apply path.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| wizard-core pinned-shape test failed (exact key list) | updated to include `models` + new setPaneModel/fit/toCreateArgs test |
| rtk eats `npx vitest \| tail` PASS line + cwd drift broke a gate chain | re-ran with explicit grep PASS/FAIL from app/; commit only after explicit green |

## Next Phase Readiness

**Ready:** PR #181 merge-ready on the operator's eyeball of the new pane header (spawn-applied
already proven by ground truth). Benchmark table gains real model matchups as runs accrue.
**Concerns:** TUI model flags mirror the headless arms; claude+codex TUI live-verified via the
operator's run — cursor/commandcode/opencode TUI model flags not yet exercised (loud, harmless
failure mode in-pane).
**Blockers:** none.

---
*Analysis: bridge-flywheel-connection · model-at-spawn slice*
*Completed: 2026-06-09*
