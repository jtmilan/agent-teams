---
phase: flywheel
subsystem: delegate/autonomous-workers
tags: [flywheel, delegate, autonomous, gated, observability, audit-trail, cost-meter]
provides:
  - in-app Flywheel button (goal → delegate → synthesize → process → verdict → PR, per-press)
  - gated autonomous write+fold+test+PR controller (delegate-live, default-OFF)
  - run observability: token/cost meter, persistent run history, durable reports, full-prompt audit
key-decisions:
  - "Separate flywheel_apply (write) + flywheel_ship (push/PR) flags → STAGED live-verify"
  - "Per-press, never a daemon; PR is the human boundary; controller never merges to main"
  - "Observability built DIRECTLY, not via the flywheel (gate is cargo/core-* — can't verify app+frontend)"
  - "Durable data MUST be a SIBLING of state_root (wiped on startup) — state_sibling() helper"
completed: 2026-06-08
duration: ~1 session
---

# Flywheel — Summary (design → ship → live-verify → observability)

**Shipped an in-app Flywheel: one press runs goal → delegate workers fix+commit → headless 3-way fold → authoritative cargo gate → verdict → (on a clean Pass) auto-PR. Gated default-OFF, human-merge-only, per-press. Plus a full audit trail (prompt · verdict · cost · report · PR) that persists across restart + workspace teardown. Live-verified end-to-end on a throwaway repo.**

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|-----------|--------|----------|
| Button runs the full loop (delegate→synthesize→verdict) | Pass | GUI-verified; verdict card + durable report |
| Workers fix + COMMIT, fold merges, cargo gate tests the MERGE | Pass | Stage-1 live: diff = only the fix, gate FAIL→PASS, main untouched |
| On clean Pass → auto-PR (never merge) | Pass | Stage-2 live: PR #1 on jtmilan/flywheel-verify (base main, not merged, only the fix) |
| Gated default-OFF, additive to triple-gate | Pass | 4-lens adversarial review (PR #153): gating 5/5; default build refuses |
| Token/cost meter on the card | Pass | GUI: `💰 $0.5888 · 29k in / 4.8k out · 349k cached` |
| Persistent run history (survives restart + workspace teardown) | Pass | sibling `agent-teams-delegate-runs.jsonl` + `agent-teams-flywheel-reports/`; FS-verified |
| Full prompt preserved + compact collapsible cards | Pass | GUI: "Run history · N", one-line rows, expand-on-click |

## What Was Built (by phase / PR)

| Piece | Where | PR |
|-------|-------|-----|
| **Phase 0** chassis — Flywheel button + modal (rides `delegate` cmd, disarmed) + `bridge-tests.json` model-free gate | index.html, main.js, styles.css | #148 → re-landed via recovery #152 (on main) |
| **Phase 2** gated write+fold+test — `flywheel_apply`; `worker_args` write-mode (+git add/commit, push DENIED); `delegate_wrap_task` fix→commit→report-LAST; `assemble_integration_blocking` (shared fold); controller fold + `integration.json` | core/mcp, core/supervisor, app/lib.rs | #153 (merged to main) |
| **Phase 3** gated PR tail — `flywheel_ship` (separate flag); `flywheel_push_and_pr` (push integ branch + `gh pr create`, never merge/force; `integ_clean=res.pass` gate; idempotent; fail-soft); `pr_url` on card; `!cancelled()` before push | app/lib.rs, main.js | #153 (merged → main `539c208`, v0.6.6) |
| **Observability** — `ClaudeUsage` cost meter; persistent run history (`delegate-runs.jsonl` + `delegate_run_history`); durable report copies; full prompt; compact collapsible cards | app/lib.rs, main.js, styles.css | #155 (OPEN) |
| **Durability fix** — `state_sibling()`; history+reports moved OUT of (wiped) state_root → siblings | app/lib.rs | #155 |

## Verification

- cargo: **89** app-lib tests (default + delegate-live), supervisor 24, core/mcp 40; **vitest 81**; both feature configs compile clean.
- **Live, throwaway repo** (`~/flywheel-verify` + private GitHub `jtmilan/flywheel-verify`, seeded `combine()` bug): Stage 1 (contained) + Stage 2 (PR) both passed, ground-truth-verified by hand. Cost/history/durable/compact GUI-confirmed.
- 4-lens adversarial review before merging #153 to main: 0 blockers (gating 5/5, fold-lift byte-equivalent → Bridge two-wave untouched).

## Decisions

| Decision | Rationale |
|----------|-----------|
| Two flags (`flywheel_apply` write, `flywheel_ship` push) | Staged live-verify: prove the contained half before enabling the outward push |
| Per-press, not a daemon | PR is the human boundary; existing settle-deadline + kill-switch bound one press |
| Build observability directly, not via the flywheel | The flywheel gate is `cargo test` on `core/*`; it can't verify an app+frontend feature (hollow Pass) — knowing when NOT to use it |
| Durable data as a SIBLING of state_root | state_root is WIPED on every startup; siblings survive ([[state-root-startup-wipe]]) |

## Deviations / Deferred

| Item | Status |
|------|--------|
| **fold-base/HEAD mismatch** — workers fork from HEAD, fold pins `--merge-base=main` → HEAD≠main pulls the whole branch delta | LATENT bug in shipped Bridge two-wave too; tracked (`fold-base-head-mismatch` memory); interim = run from `HEAD==main` |
| Durability bug — history first written INSIDE state_root → wiped on restart | FOUND + FIXED (state_sibling) |
| One already-wiped run | Unrecoverable; re-run repopulates |
| Worker model-picker (opus/sonnet/haiku) | Deferred (small: thread `--model` to spawn); workers default-model today |
| Worker harness | claude-ONLY by design (`worker_args` claude-specific) |
| `delegate-runs.jsonl` unbounded growth | Render-capped at latest 200; rotate-at-N is a future nicety |
| Stacked-PR + `gh pr merge` stale-base pain (#148/#150 batch) | Recovered via #152 + clean main-based #153 ([[gh-merge-stale-base-wrong-branch]]) |

## Next

- **Merge PR #155** (observability) — clean off main.
- The autonomous flywheel stays **GATED default-OFF** (`flywheel_apply`/`flywheel_ship`, delegate-live). Any non-throwaway use needs a broader security review (the owed delegate-live review is a superset).
- **fold-base fix** as its own work item (corrects shipped Bridge two-wave too).

---
*Flywheel arc — design (`wf_6ac14fa3-001`) → Phases 0/2/3 → live-verify → observability*
*Completed: 2026-06-08*
