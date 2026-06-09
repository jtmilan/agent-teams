---
phase: analysis/bridge-flywheel-connection
plan: plan-mode plan "Bridge → Flywheel Unification" (approved in-session 2026-06-09) + operator-driven UX redesign
subsystem: bridge
tags: [bridge, flywheel, unify, ship-mode, prd-seam, phase-button, dispatch-submit, ghost-run]
requires:
  - phase: ABC-ROADMAP-SUMMARY (same dir)
    provides: feature-complete gated engine (security A, coordinator B, installed tool C)
provides:
  - Bridge→Flywheel UNIFICATION behind "Ship mode" (at_bridge_unify, default OFF)
  - PRD seam (Run Flywheel loads synthesized PRD content into the gated Flywheel goal)
  - cross-workspace distribute (active repo) + mixed-team auto-spawn (ideate from nothing)
  - Bridge UX redesign: ONE phase-button flow + per-pane status chips
  - dispatch no-submit root-cause fix (paste + deferred Enter, both waves)
  - ghost-run discard + on-disk-report rescue + PRD persistence across reopen
affects: [model-at-spawn slice, bridge chat-pane redesign (queued)]
key-files:
  created: [app/src/bridge-panes.js, app/src/bridge-panes.test.js]
  modified: [app/src/main.js, app/src/index.html, app/src/styles.css, app/src-tauri/src/lib.rs]
key-decisions:
  - "PRD checkpoint 1-click, never auto-chained (gate fires at Start cycle, unchanged triple gate)"
  - "PRD travels as CONTENT (workers' fresh worktrees can't see untracked bridge/<run>/final.md)"
  - "ONE primary button phase machine replaces the 4-button cluster (operator UX verdict)"
  - "Verdict banner stripped at PRD handoff (recon REJECT = 'bug confirmed, unfixed' — not an instruction)"
patterns-established:
  - "Bridge modal = viewport onto a persistent run (close/reopen restores phase + chips + PRD)"
  - "TUI dispatch = paste, 350ms, separate Enter (long-paste \\n-in-paste never submits)"
duration: ~1 session (2026-06-09)
started: 2026-06-09
completed: 2026-06-09
---

# Bridge → Flywheel Unification + UX Redesign — Summary

**The unified flow is LIVE and operator-verified end-to-end in the dev instance: idea typed into
the Bridge → recon → synthesized PRD → 1-click checkpoint → Flywheel → ✓ Verified + a REAL PR
(claude default, 2m9s, $1.69).** PR #180 carries it all (7 commits `0df6783`→`cf3a182`), gated
behind the default-OFF "Ship mode" toggle.

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|-----------|--------|----------|
| Seam: PRD → Flywheel goal, gate unchanged | ✅ Pass | `read_text_file` + Run Flywheel; triple gate fires at Start cycle |
| Cross-workspace distribute (active repo only) | ✅ Pass | `bridge-panes.js` allLivePanes + 5 vitest |
| Mixed-team auto-spawn (ideate from nothing) | ✅ Pass | `spawnBridgeTeam` via createWorkspace({harnesses,count}) |
| Flag-OFF Bridge byte-identical | ✅→superseded | held for slices 1–3; the operator then explicitly ordered the UX redesign, which changes default Bridge too (authorized) |
| E2E: idea → PR | ✅ Pass | operator-confirmed: ✓ Verified + PR on flywheel-verify |
| Gates | ✅ Pass | vitest 96/0 (+5) · node-check · cargo default + delegate-live compile |

## What live-fire taught (each → a shipped fix)

| Operator finding | Root cause | Fix (commit) |
|---|---|---|
| "Pasted but I never entered it" | long paste w/ trailing `\n` inside = TUI paste-mode no-submit | `sendTaskSubmit` paste+350ms+`\r`, both waves (`37887a8`) |
| "0/1 stuck" forever | ghost run restored after its panes died | ghost-discard + on-disk-report rescue (`37887a8`) |
| 3 buttons, "it does nothing" | button cluster + silent state | ONE `#br-primary` phase machine + per-pane chips (`37887a8`) |
| Reopened to a blank modal after auto-synth | run consumed while modal closed, PRD dropped | `at_bridge_prd` persist + reopen re-offer (`8c64247`) |
| Scary REJECT banner as History "prompt" | PRD loaded verbatim incl. synthesizer verdict banner | banner stripped at handoff (`cf3a182`) |

## Deviations

- **Flag-OFF byte-identical guard intentionally relaxed** mid-loop: the operator explicitly ordered
  the dispatch UX redesigned for everyone ("redesign the dispatch button… not intuitive"). The
  submit fix + redesign apply to default Bridge too; Ship-mode-only behavior (seam, spawn,
  cross-ws) stays flagged.
- P2 coordinator wiring needed: NONE (came free via the existing `delegate()` path — verified in
  plan phase, held true).

## Deferred / queued

- **Per-pane MODEL at spawn** (next slice, operator-ordered): picker next to harness chips
  (wizard + add-agent + Bridge auto-spawn), reuse `list_harness_models`, thread `model` into
  `spawn_workspace` → harness CLI flag. Unlocks real model-matchup benchmarks.
- **Bridge as docked CHAT PANE** ("Hermes agent") — modal blocks multitasking; WIP patch survives
  at `~/agent-teams-cleanup-backup-20260608/` (bridge-chat-ui); rebase onto the phase machine.
- Bridge-brain model choice (orchestrator pinned haiku / synth default) — tuning knob, unasked.
- Prod /Applications app carries a unify-branch build (pre-instruction); rebuild from main on request.

## Next

Merge PR #180 (operator approved) → model-at-spawn slice on a fresh branch.

---
*Completed: 2026-06-09*
