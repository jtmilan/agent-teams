# Small-window layout audit — baseline (2026-06-09)

Harness: `scripts/layout-audit.mjs` — headless multi-viewport layout checker.

```
node scripts/layout-audit.mjs [--screens out/dir]
```

Serves `app/src` statically (node http, free port), loads `index.html` in headless
chromium (`playwright-core` auto-discovered from the npx cache + the matching
`~/Library/Caches/ms-playwright` chromium — zero new deps) with a mock
`window.__TAURI__` (`core.invoke` → `[]` for list-shaped commands / `{}` otherwise,
`event.listen` → unsubscriber), waits for `#app` + 500ms, then per viewport
(900×700, 1280×800, 1600×1000) checks:

- `no-h-overflow` — `documentElement.scrollWidth ≤ viewport` (+1px tolerance)
- per modal overlay (`bridge flywheel delegate history modal speak wizard delegations`),
  un-hidden one at a time (+400ms for the `card-in`/`overlay-in` entrance animations
  to finish — measuring at frame 0 reads `opacity:0` + a translated rect):
  - `.fit` — `.modal-card` bounding box inside the viewport (8px margin)
  - `.scroll` — if `scrollHeight > clientHeight`, computed `overflow-y` must be `auto|scroll`
  - `.stacking` — `elementFromPoint` at the card's center, left-center, AND top-left
    must resolve inside the overlay (top-left is where the sticky rail/topbar headers,
    `z-index:1`, beat a `z:auto` overlay — the operator's "rail over the modal" bug)
- `bridge-dock.no-h-overflow` — un-hiding `#bridge-dock` must not introduce h-overflow

Machine-parseable output: `RESULT\t<WxH>\t<check>\t<PASS|FAIL|SKIP>\t<detail>`.
Exit 1 on any FAIL; failing states screenshotted into `--screens`
(default `.paul/analysis/ui-small-window/screens`).

## TIMELINE NOTE — the fix landed mid-audit

While this harness was being built, the parallel fix agent shipped
`734dc42 fix(ui): small-window layout — modals above the rail, no h-scrollbar, cards clamp+scroll`
(2026-06-09 21:02) onto `feat/bridge-chat-pane`. So there are TWO baselines below:
the **pre-fix tree (`734dc42^` = `bf33cfc`)** — the bug the operator hit — and the
**current HEAD (`734dc42`)**, which the harness confirms green. The pre-fix run was
produced by extracting `git archive 734dc42^ app/src` to a temp dir and running the
same script against it.

## Pre-fix baseline (`bf33cfc`, the bug) — 70 PASS / 8 FAIL / 0 SKIP, exit 1

| viewport  | check                     | status | detail |
|-----------|---------------------------|--------|--------|
| 900×700   | no-h-overflow             | FAIL   | scrollWidth exceeds viewport by **451px** (topbar min-content; window-level h-scrollbar) |
| 900×700   | modal-flywheel.stacking   | FAIL   | topLeft → `div#rail-head` (rail header paints over the card) |
| 900×700   | modal-modal.fit           | FAIL   | card 420×855 @ (240,−77)..(660,777) — no clamp, clipped off-screen top+bottom |
| 900×700   | modal-modal.stacking      | FAIL   | topLeft → `div#rail-head` |
| 900×700   | bridge-dock.no-h-overflow | FAIL   | dock visible → 451px overflow |
| 1280×800  | no-h-overflow             | FAIL   | 71px overflow |
| 1280×800  | modal-modal.fit           | FAIL   | card 420×855 @ (430,−27)..(850,827) — bottom clipped |
| 1280×800  | bridge-dock.no-h-overflow | FAIL   | 71px overflow |
| 1600×1000 | (all)                     | PASS   | breakage is small-window-only |

These are exactly the operator's three symptoms: window-level horizontal scrollbar
(≤1351px wide), the New-Workspace modal (`#modal`) neither clamping nor scrolling
(855px-tall card in a 700px window, `scroll` check vacuously passes because the card
just grows instead of clipping), and the left rail's sticky headers (`#rail-head`,
`z-index:1`) painting over `z:auto` modal overlays. Stacking only trips where a modal
card overlaps the rail (modal/flywheel are the tall+wide-enough cards at 900×700).

Failing-state screenshots: `.paul/analysis/ui-small-window/screens-prefix/`
(e.g. `900x700-modal-modal.png` shows the rail headers over the clipped card).

## Current HEAD (`734dc42`, fix applied) — 78 PASS / 0 FAIL / 0 SKIP, exit 0

All checks green at all three viewports: `#main` gets `overflow-x: clip` + topbar
wraps (kills the h-scrollbar), `.modal-card` gets `max-height: min(88vh, …)` +
`overflow-y: auto` (cards clamp + scroll: e.g. `#modal` card 420×616 with
`scrollHeight 853 > clientHeight 614, overflowY=auto` at 900×700), and overlays get
`z-index` above the rail (stacking topLeft now resolves to `div.modal-card`).

The fix PR can cite this harness as its regression gate:
`node scripts/layout-audit.mjs` → exit 0.
