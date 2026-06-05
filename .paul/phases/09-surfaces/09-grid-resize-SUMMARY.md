---
phase: 09-surfaces (Tier A polish)
plan: none (research-driven, operator-requested)
subsystem: ui
tags: [grid, resize, drag, css-grid, xterm, frontend]
completed: 2026-06-05
provides:
  - manual drag-to-resize for the tiled agent grid (column track edges)
key-decisions:
  - "D55: hand-rolled CSS-grid fr-array column resize, zero deps; mid-drag CSS-only + one refit on release; pointer-capture isolates the drag"
key-files:
  modified: [app/src/main.js, app/src/styles.css]
  created: [.paul/analysis/grid-resize-design.md, .paul/analysis/grid-resize-pitfalls.md]
---

# Grid resize — drag-to-resize columns Summary

**Manual column resize for the tiled agent grid: grab the seam between panes, drag, columns resize live, terminals follow. Hand-rolled CSS-grid fr-array (zero deps). Operator-verified in a separate test build, merged PR #102 → main `2b89d69`.**

## Approach (research-backed — 2 deep agents, `.paul/analysis/grid-resize-{design,pitfalls}.md`)
- **Hand-roll, no library.** split-grid/Split.js lose on FIT — they need gutter *elements* + author-fixed tracks + `gridTemplateRows`; this grid is `gap:6px` (no gutters), runtime-variable `cols` (`ceil(sqrt(n))`), implicit rows, no build step. ~130 JS + ~10 CSS lines.
- Replace `repeat(cols,1fr)` with a per-workspace `colFr` array (`gridFr[wsId]`, kept off the workspace object → not persisted). One `colFr.length !== cols` check in `relayout()` subsumes every reset (cols-sel / pane add+remove / ws-switch).
- Handles = **absolute overlay** (not grid items — would corrupt auto-flow), positioned from **measured geometry** in content coords (scroll with the grid), rebuilt in `relayout()`'s rAF pass.

## Acceptance Criteria Results (operator GUI-verified — "drag feels smooth")

| AC | Status | Note |
|----|--------|------|
| Drag a seam → live resize, neighbors shrink/grow (sum preserved) | Pass | smooth |
| No `resize_pty` storm mid-drag; one refit on release | Pass | mid-drag mutates ONLY CSS (zero IPC); `overflow:hidden` letterboxes invisibly |
| Drag over a pane body → active-tile NOT flipped, no text-select | Pass | `preventDefault`+`stopPropagation`+`setPointerCapture` |
| Column floor (~160px), no collapse | Pass | delta clamp |
| Double-click handle → reset pair to equal | Pass | |
| Structural resets (cols-sel / pane ±/ ws-switch) → equal cols | Pass | length-mismatch reset |
| Window resize → handles reposition, custom widths preserved | Pass | px recompute, fr unchanged |

## Verification
- `node --check app/src/main.js` — parses.
- Built + signed a **separate "Agent Teams Dev"** app (forked bundle id `…agentteams.dev`, isolated state dir) so the operator drag-tested **without touching production** — confirmed smooth.
- Frontend-only; no Rust touched; 105 crate + 80 app tests unaffected.

## Deviations / scope
- **MVP = column resize only** (matched the operator's need). **Rows** (horizontal dividers), **persistence** (localStorage `at_gridfr` keyed by wsId), and **arrow-key a11y** are explicit follow-ons — the `role=separator`+`tabindex` DOM shape is already in place for the a11y one.
- In-memory only (no persist) — the D7 startup wipe makes per-session persistence low-value for MVP.

## Next
- Production deploy: rebuild + cert-sign + install the real `/Applications/Agent Teams.app` to ship the feature to the operator's daily app (separate from the merge).
- Follow-ons (rows / persistence / a11y) when wanted.

---
*Surfaces Tier-A polish / D55 — operator-verified, merged PR #102, main `2b89d69`. 2026-06-05.*
