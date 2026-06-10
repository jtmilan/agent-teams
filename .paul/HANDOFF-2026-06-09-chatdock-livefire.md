# PAUL Session Handoff

**Session:** 2026-06-09 (evening/night continuation)
**Phase:** analysis/bridge-chat-pane (slice 1) + live-fire hardening — PR #182 OPEN
**Context:** After merging the unify (#180) + model-at-spawn (#181) loops, built the docked
chat-pane Bridge (2 deep agents + integration) and then hardened the whole Bridge pipeline
through the operator's FIRST REAL-WORLD run (a 3-lane audit on the Earnest work repo). Five
live-fire failures → five structural fixes, all on `feat/bridge-chat-pane`.

---

## Session Accomplishments

- **PR #180 MERGED** (Bridge→Flywheel unification, E2E-verified earlier) and **PR #181 MERGED** (per-pane model-at-spawn) → main `150f2cc`+.
- **Chat dock slice 1** (2-deep-agent build): `bridge-chat-core.js` pure reducer (21 tests) + dock chassis + phase-machine PROJECTOR (W1 `setBridgePhase` / W2 `setPaneState` wrappers + `#br-note`/`#br-error` MutationObservers w/ dedupe) + `#bc-action` mirroring `#br-primary` (forwarded click). Flag `at_bridge_chat_dock` default OFF; **Shift-click the Bridge button toggles it**.
- **Small-window layout fixed + PROVEN** (2-deep-agent: FIX-SPEC + audit harness): `--z-modal:40` (rail z-1 was painting over z-auto overlays), topbar wrap, `.modal-card` 88vh clamp+scroll, 800×600 window minimums, side panels float ≤1000px. `scripts/layout-audit.mjs`: pre-fix **70/8 FAIL** → **78/78 PASS** (repo-permanent regression gate).
- **Model lists**: per-harness fetch tokens — the global token discarded 4 of 5 parallel live-list loads (operator: "no deepseek under commandcode"); wizard now loads all live lists.
- **Spawn UX**: the invisible UA-chip submit → full-width **"Spawn team & plan →"** that auto-plans when a goal is typed.
- **Goal robustness (3 layers)**: persistent localStorage draft (Cancel/reopen can't blank), dispatch keep-last-goal, synthesize fallback sentinel — the "PRD build failed: empty goal" class is dead.
- **SELF-HEALING FAN-IN** (`bee8dd8`): `bridge_ready` adopts a pane's late report from a PRIOR run dir (mtime ≥ manifest = late delivery only; stale never leaks; no overwrite) — the claude-report-in-the-old-folder failure now resolves itself through to auto-PRD. +1 lib test.
- **Real-world milestone**: the operator pointed the engine at `~/Earnest/disaster-recovery-service` (3-lane perf/tests/UI audit goal, claude-opus + codex-mini + cursor). claude (14 KB) + codex (16 KB) reports landed; PRD path unblocked by the fixes.

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| Dock = in-flow flex sibling (#browser pattern), phase machine = SSOT, dock = projector | no overlay/z-war; zero forked flow logic | two surfaces can't drift |
| Goal = persistent draft cleared only on PRD completion | Cancel→reopen blanking caused the empty-goal cascade | label can't go missing |
| Late-report adoption gated on mtime ≥ dispatch | only late deliveries; ancient reports can never leak into a new run | safe self-healing |
| Work-repo boundary held | I never read Earnest content — wrote the goal prompt, ls'd metadata, blind-cp'd a report | operator's agents do work-repo work under their auth |
| Earnest Flywheel tail = PRD-as-deliverable for now | auto-verdict gate is cargo-shaped; Python repo can't pass it | pytest gate = offered next upgrade |

## Open Questions / Next Actions (prioritized)

| # | Action | Effort |
|---|--------|--------|
| 1 | Operator: smoke the chat dock (Shift-click Bridge → dock ON → run a goal; verify no focus theft) + resize test → then **merge PR #182** | S (operator) |
| 2 | Earnest: Build PRD → read it → fix wave via a 2nd Bridge run (PRD findings as goal) | S (operator) |
| 3 | **pytest test-gate** for the flywheel verdict (Python repos become first-class targets — operator interested) | M |
| 4 | Run-dir write-grant at pane spawn (kills the out-of-worktree approval prompt, claude+codex panes) | S-M |
| 5 | Chat-dock slices 2-3 (PRD re-offer turns, dock pins, in-dock spawn card, default-ON) | M |
| 6 | Re-dispatch-to-busy-pane warning (adoption makes it survivable; warn prevents the interleave) | S |

## Reference Files

```
@.paul/analysis/bridge-chat-pane/INTEGRATION-SPEC.md      (24-row touchpoint table — slices 2-3 follow it)
@.paul/analysis/bridge-chat-pane/SLICE1-LIVEFIRE-SUMMARY.md
@.paul/analysis/ui-small-window/FIX-SPEC.md + AUDIT-BASELINE.md
@scripts/layout-audit.mjs                                  (run: node scripts/layout-audit.mjs → must stay 78/78)
@app/src/bridge-chat-core.js                               (pure reducer + 21 tests)
@app/src-tauri/src/lib.rs                                  (adopt_stray_report in bridge_ready)
```

## State Summary

**Current:** branch `feat/bridge-chat-pane` (11 commits, pushed), **PR #182 OPEN**. main has #180+#181. Dev instance = isolated `tauri dev --features delegate-live` on `agent-teams-dev/` state (armed, flywheel-verify trusted). Prod /Applications carries a pre-#182 unify build.
**Gates:** vitest 118/0 · app lib 104/2-ignored · delegate-live compiles · layout-audit 78/78.
**Next:** operator dock-smoke → merge #182 → pick from the table above (pytest gate is the highest-leverage build item).
**Resume:** `/paul:resume` → this handoff.

---
*Handoff created: 2026-06-09 (night)*
