---
phase: analysis/bridge-chat-pane (slice 1) + live-fire hardening
plan: INTEGRATION-SPEC.md (2-deep-agent design) + operator live-fire on a REAL work repo
subsystem: bridge
tags: [chat-dock, projector, layout, z-index, goal-draft, self-healing-fanin, model-datalist, spawn-ux]
requires:
  - phase: bridge-flywheel unification + model-at-spawn (PRs #180/#181, merged)
    provides: phase machine SSOT, Ship-mode seam, per-pane models, spawn UI
provides:
  - Bridge docked CHAT PANE slice 1 (flag at_bridge_chat_dock, default OFF; Shift-click Bridge toggles)
  - bridge-chat-core.js pure event→timeline reducer (21 tests)
  - per-harness model-list fix (global→per-harness fetch tokens; full live lists in wizard/Bridge/add-agent)
  - small-window layout fixes (--z-modal 40, topbar wrap, card clamp+scroll, 800×600 minimums, panel float ≤1000px)
  - scripts/layout-audit.mjs (headless 3-viewport regression gate; pre-fix 70/8 FAIL → 78/78 PASS)
  - spawn UX (visible primary "Spawn team & plan →" + auto-plan after spawn)
  - goal robustness (persistent draft + dispatch keep-last + synthesize fallback chain)
  - SELF-HEALING FAN-IN (bridge_ready adopts late reports from prior run dirs; +1 lib test)
affects: [chat-dock slices 2-3, pytest test-gate for Python repos, run-dir write-grant at spawn]
key-files:
  created: [app/src/bridge-chat-core.js, app/src/bridge-chat-core.test.js, scripts/layout-audit.mjs, .paul/analysis/bridge-chat-pane/INTEGRATION-SPEC.md, .paul/analysis/ui-small-window/FIX-SPEC.md, .paul/analysis/ui-small-window/AUDIT-BASELINE.md]
  modified: [app/src/main.js, app/src/index.html, app/src/styles.css, app/src-tauri/src/lib.rs, app/src-tauri/tauri.conf.json]
key-decisions:
  - "Dock = in-flow #browser-pattern flex sibling (no overlay/z-war); phase machine stays SSOT, dock is a PROJECTOR (W1/W2 wrappers + note/error MutationObservers)"
  - "#bc-action mirrors #br-primary verbatim (forwarded click) — two surfaces can never drift"
  - "Goal = persistent localStorage draft, cleared only on PRD completion (Cancel/reopen blanked it → empty-goal cascade)"
  - "Late-report adoption gated on mtime >= manifest mtime (only LATE deliveries; stale reports can never leak in)"
patterns-established:
  - "MutationObserver projection: capture all #br-note/#br-error writes with text-dedupe — zero call-site edits"
  - "Headless layout audit (playwright-core + mocked __TAURI__) as a repo-permanent regression gate"
  - "Ground-truth the run dir (ls) before debugging 'stuck' reports — the chip was honest both times"
duration: ~1 evening (2026-06-09)
started: 2026-06-09
completed: 2026-06-09
---

# Bridge Chat-Dock Slice 1 + Live-Fire Hardening — Summary

**The docked "Hermes" Bridge shipped (slice 1, flag-gated) and the whole Bridge pipeline was
hardened by REAL-WORLD live fire: the operator ran a 3-lane audit on an actual work repo
(disaster-recovery-service) and every failure hit became a structural fix + test.** Branch
`feat/bridge-chat-pane`, **PR #182 OPEN**, 11 commits `26b181c`→`bee8dd8`.

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|-----------|--------|----------|
| Chat dock slice 1 (chassis + projector, flag OFF byte-identical) | ✅ Built | W1/W2 wrappers + observers + composer + action-mirror; vitest 118/0 |
| bridge-chat-core pure reducer | ✅ Pass | 21 tests (cap retention, thinking-replace, status fold) |
| Model lists full per harness | ✅ Pass | per-harness fetch tokens (global token discarded 4/5 parallel loads — operator: "no deepseek") |
| Small-window layout | ✅ Proven | layout-audit: pre-fix 70/8 FAIL → 78/78 PASS (rail-over-modal, h-scrollbar, card clamp all root-caused) |
| Spawn submit visible + one-click flow | ✅ Pass | .primary was scoped to .modal-actions → UA-default chip; now full-width + auto-plan |
| Goal can never go missing | ✅ Pass | 3 layers: persistent draft + dispatch keep-last + synthesize fallback |
| Late reports self-heal | ✅ Pass | adopt_stray_report in bridge_ready + unit test (late adopted / stale refused / no overwrite) |
| REAL-WORLD run | ✅ Operator | Earnest audit: claude+codex reports → (after fixes) PRD path unblocked |

Gates: vitest 118/0 · app lib 104/2-ignored · delegate-live compiles · layout-audit 78/78 · node-check clean.

## Live-fire findings → fixes (the story of the evening)

| Operator hit | Root cause | Fix (commit) |
|---|---|---|
| "No deepseek under commandcode" | ONE global fetch token; 5-harness loop discarded 4/5 live lists | per-harness tokens (`bf33cfc`) |
| Rail over modal, h-scrollbar, cut-off modal at ~1000px | overlays z-auto vs rail z-1; ~870px unwrappable topbar; no card max-height | `--z-modal:40` + wrap + clamp + minimums (`734dc42`), proven by audit (`7b93ad8`) |
| "No button to submit the spawn" | .primary skin scoped to .modal-actions → UA chip | styled + "Spawn team & plan →" auto-plans (`be9394d`) |
| "PRD build failed: empty goal" w/ reports ready | Cancel→reopen blanks #br-goal → poisoned dispatch+synthesis | fallback chain (`c5845af`) + goal-as-draft (`85fa1d1`) |
| claude "working…" forever, report "ready" | pane finished RUN 1's instruction → delivered to the OLD run dir | manual cp (band-aid) → **self-healing adoption** (`bee8dd8`) |

## Deviations / open

- Chat-dock slices 2-3 (PRD re-offer turns, dock focus-pins, spawn card in-dock, default-ON flip) — pending operator dock smoke.
- Earnest flywheel tail: the auto-verdict is cargo-shaped → on Python repos the PRD is the deliverable; **pytest test-gate** is the offered upgrade (operator interested, not yet ordered).
- Run-dir write-grant at pane spawn (kills the out-of-worktree approval prompt for claude+codex panes) — queued.
- Re-dispatch-to-busy-pane warn — adoption makes it survivable; a warn would prevent the interleave.

---
*Completed: 2026-06-09 (night)*
