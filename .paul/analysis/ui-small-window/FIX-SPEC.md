# FIX-SPEC — small-window layout bugs (rail-over-modal, horizontal scrollbar, non-scrolling modals)

Branch: `feat/bridge-chat-pane` · Evidence: operator screenshot at ~1000px-wide non-fullscreen window.
All paths relative to repo root. Line numbers = current file state on this branch.

---

## Diagnosis (exact causes)

### 1. Rail paints OVER the open Bridge modal

**Root cause: modal overlays have NO z-index; the rail's sticky section headers have `z-index: 1`.**

- `app/src/styles.css:296-299` — the shared overlay rule:
  ```css
  #modal, #bridge, #delegate, #speak, #flywheel, #history {
    position: fixed; inset: 0; background: var(--scrim);
    display: flex; align-items: center; justify-content: center;
  }
  ```
  `position: fixed` with `z-index: auto` ⇒ the overlay sits at stacking level 0 of the **root** stacking context (neither `#app` at styles.css:72 nor `#rail` at :90 creates a stacking context — no position/z-index/transform/filter on them).
- `app/src/styles.css:95` (`#rail-head`), `:115` (`#ws-head`), `:192` (`#sched-head`) — all three are `position: sticky; top: 0; z-index: 1;` with an opaque `background: var(--panel)`. `z-index: 1` beats the modal's `auto` (level 0) **regardless of DOM order**, so "WHO NEEDS YOU", "SCHEDULER · 0/3", and "WORKSPACES" headers (each a full-width opaque bar, plus their `+ New` / stepper buttons) paint over the scrim AND the modal card. At 1000px the 640px `#bridge` card (`styles.css:528`) is centered ⇒ its left edge lands at x≈180px, i.e. ~110px of card lies under the 290px rail — exactly the buried-left-edge band in the screenshot. (The non-sticky `.wsrow`/`.qrow` rows are `position: relative; z-index: auto` and actually paint *under* the scrim; what reads as "the whole rail on top" is the three opaque z-1 headers slicing across the dimmed card.)
- Same hole in the two overlays declared elsewhere: `#delegations` (`styles.css:572`) and `#wizard` (`styles.css:986-990`) — also `position: fixed` with no z-index.
- Things that (correctly or not) also outrank modals today: grid handles z-5/z-6 (`styles.css:269,274`), board overlay z-5 (`:859`), diff overlay z-6 (`:921`), toast z-50 (`:508`), update-card z-60 (`:786`), JS-built settings overlay `zIndex: "50"` (`app/src/main.js:4078`). The grid handles / board / diff are `position: absolute` inside `#main` (`#main` is `position: relative`, styles.css:228 — a stacking context is NOT created since #main has no z-index, so those z-5/6 absolutes ALSO paint over a z-auto modal).

**App z scale today (document this, then slot modals in):** sticky rail heads = 1 · grid handles = 5/6 · board = 5 · diff = 6 · toast = 50 · settings(JS) = 50 · update-card = 60. → **Modal layer = 40** (above all shell chrome incl. handles/board/diff; below toast/update so transient + system notices still surface over a modal).

### 2. Horizontal scrollbar + cramped/cut-off topbar at ~1000px

**Root cause: the topbar button row has a min-content width of ~850-900px and nothing wraps or clips it; plus three unshrinkable fixed-basis columns.**

Fixed-cost inventory (an `#app` flex row, `styles.css:72`):

| element | rule | cost | shrinkable? |
|---|---|---|---|
| `#rail` | `width: 290px; min-width: 290px` — styles.css:91 | 290px | **no** (min-width pins it) |
| `#main` | `flex: 1; min-width: 0` — styles.css:228 | — | yes ✓ (correct) |
| `#bridge-dock` | `flex: 0 0 380px` — styles.css:1225 | 380px when open | **no** (`flex-shrink: 0`) |
| `#browser` | `flex: 0 0 420px` — styles.css:448 | 420px when open | **no** (`flex-shrink: 0`) |

So with dock + browser open the side chrome alone is 290+380+420 = **1090px** — `#main` is crushed to 0 even at 1100px (the default window width, `tauri.conf.json:14`).

The scrollbar itself comes from the **topbar**: `#topbar` (`styles.css:229-233`) is `display: flex` with no `flex-wrap` and default `overflow: visible`; `.topbar-actions` (`styles.css:244`) likewise. Its content — "no session" label + cols `<select>` + **10 buttons** (close, Grid, Broadcast, Speak, Bridge, Delegate, Delegations, History, Flywheel, Browser; `index.html:56-77`) — are flex items with the default `min-width: auto`, so the row's min-content width is ~850-900px and it cannot shrink. `#main` *can* shrink below that (min-width:0), so the buttons overflow `#main` visibly; nothing between them and `<html>` clips overflow, and descendant overflow joins the html element's scrollable-overflow region ⇒ **window-level horizontal scrollbar**, squished "no session ×", History/Flywheel cut at the right edge. At 1000px: 290 (rail) + ~870 (topbar min-content) ≈ 1160px > 1000px even with no dock/browser open.

### 3. Bridge (and sibling) modal cards don't clamp or scroll

**Root cause: base `.modal-card` has no `max-height` and no `overflow-y`.**

- `app/src/styles.css:300-304` — `.modal-card { ... padding: var(--s-5); width: 420px; max-width: 90vw; }` — nothing bounds height. The overlay centers it with `align-items: center`, so a card taller than the viewport overflows symmetrically top *and* bottom, and a centered flex item's overflow is unreachable (no scroll) — hence Spawn-team / Ship-mode cramped at the clipped bottom of `#bridge`.
- Per-modal width overrides that all inherit the missing max-height: `#bridge` 640px (`:528`), `#delegate` 560px (`:405`), `#flywheel` 560px (`:418`), `#speak` 460px (`:741`), `#modal` base 420px, settings 480px (inline, `main.js:4083`).
- The pattern already exists and works in three places — copy it, don't invent:
  - `#delegations .modal-card, #history .modal-card` — `max-height: 88vh; display: flex; flex-direction: column` + internal `.dg-scroll` (`styles.css:576-586`).
  - `#wizard .modal-card.wiz-card` — `max-height: 88vh; overflow-y: auto` (`styles.css:997-1000`).

---

## Fixes (minimal diffs)

### a) Modal overlay pattern + card clamp

**a1 — z scale token + overlay z-index.** Add one token to `:root` (after the elevation block, styles.css:48):

```css
  /* ---- Z scale (sticky 1 · handles 5/6 · modal 40 · toast 50 · system 60) ---- */
  --z-modal: 40;
```

Edit `styles.css:296-299` (the shared overlay rule) — add z-index + an edge gutter so cards never touch the window edge:

```css
#modal, #bridge, #delegate, #speak, #flywheel, #history {
  position: fixed; inset: 0; background: var(--scrim);
  display: flex; align-items: center; justify-content: center;
  z-index: var(--z-modal);
  padding: var(--s-4);
}
```

Same two lines (`z-index: var(--z-modal); padding: var(--s-4);`) appended to:
- `#delegations` (`styles.css:572`)
- `#wizard` (`styles.css:986-990`)

(`display: grid; place-items: center` is equivalent; keep `flex` — it's what all 8 overlays already use, smaller diff.)

**a2 — card clamp + scroll.** Edit `.modal-card` (`styles.css:300-304`), add two lines:

```css
.modal-card {
  background: var(--overlay); border: 1px solid var(--line-strong); border-top-color: var(--hairline-hi);
  border-radius: var(--r-4); box-shadow: var(--shadow-modal);
  padding: var(--s-5); width: 420px; max-width: min(90vw, calc(100vw - 2 * var(--s-4)));
  max-height: min(88vh, calc(100vh - 2 * var(--s-4)));
  overflow-y: auto;
}
```

88vh matches the precedent at styles.css:577 and :1000; the `calc` arm guards very short windows. The per-modal `max-width: 92vw` overrides (`:405`, `:418`, `:528`, `:577`) may stay (they only differ by 2vw) — or normalize to the base by deleting their `max-width` declarations; either is acceptable, deleting is cleaner.

**a3 — compliance table (every modal container):**

| container | overlay z-index today | card clamp today | needed after a1+a2 |
|---|---|---|---|
| `#modal` (create) — html:120 | none (styles.css:296) | none | covered by shared diffs ✓ |
| `#bridge` — html:166 | none (:296) | none (640px, :528) | covered ✓ |
| `#delegate` — html:202 | none (:296) | none (560px, :405) | covered ✓ |
| `#speak` — html:285 | none (:296) | none (460px, :741) | covered ✓ |
| `#flywheel` — html:256 | none (:296) | none (560px, :418) | covered ✓ |
| `#history` — html:238 | none (:296) | **compliant** (88vh flex + .dg-scroll, :577) | overlay z only ✓ |
| `#delegations` — html:223 | none (:572) | **compliant** (:577) | add z to :572 ✓ |
| `#wizard` — html:310 | none (:986) | **compliant** (88vh + scroll, :1000) | add z to :986 ✓ |
| `#settings` (JS, main.js:4071-4083) | `zIndex: "50"` ✓ (above 40 — fine, optionally normalize to `var(--z-modal)`) | none (480px card) | inherits a2 via `.modal-card` class ✓ |

Note for #delegations/#history: base `overflow-y: auto` on a flex-column card whose children already fit inside 88vh is inert — their internal `.dg-scroll` keeps doing the scrolling. No conflict.

**Do NOT** lower the rail headers' z-index instead — `z-index: 1` on the sticky heads is load-bearing (they must cover their own scrolling list rows). Raising modals is the correct, single-sided fix.

### b) Shell responsiveness — kill the horizontal scrollbar at ≥800px

**b1 — wrap the topbar.** Edit `#topbar` (`styles.css:229-233`) and `.topbar-actions` (`:244`):

```css
#topbar {
  padding: var(--s-2) var(--s-4); border-bottom: 1px solid var(--line);
  font-size: 13px; line-height: 1.4; color: var(--muted);
  display: flex; align-items: center; justify-content: space-between;
  flex-wrap: wrap; row-gap: var(--s-1); min-width: 0;
}
```
```css
.topbar-actions { display: flex; gap: var(--s-2); align-items: center; flex-wrap: wrap; row-gap: var(--s-1); justify-content: flex-end; min-width: 0; }
```

This converts "overflow off the right edge → window scrollbar" into "buttons wrap to a second row". `#terminal` below is `flex: 1` (styles.css:249) so it absorbs the height change; xterm refit fires from the existing `resize` listener (`main.js:5234`) and the `relayout()` calls on toggle (`main.js:2119`, `:2597`).

**b2 — ellipsize the session label** so "no session" / long ids shrink instead of forcing width. Edit `#active-label` (`styles.css:234`):

```css
#active-label { font-family: var(--font-mono); color: var(--fg); min-width: 0; flex: 0 1 auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
```

**b3 — overflow guard on the shell column.** Append to `#main` (`styles.css:228`): `overflow-x: clip;`
(`clip`, not `hidden` — no scroll container is created, no scroll-jump surface; any future child that re-grows past `#main` gets clipped at the seam instead of resurrecting the window scrollbar.)

**b4 — let the rail give a little at small widths** (it is the only other hard floor):

```css
@media (max-width: 1100px) {
  #rail { width: 240px; min-width: 240px; }
}
```

`.ws-name`/`.sched-id` already ellipsize (styles.css:143, :215) so 240px stays legible. Do not go below ~220px — the wsrow grid (12px + 1fr + 3×auto, :135) needs it.

After b1-b4 the hard fixed cost with no side panels is **240-290px (rail)** — the shell is scrollbar-free at any window ≥ ~600px; ≥800px gives `#main` ≥ 510px (enough for one comfortable pane column).

### c) Window minimums (tauri config)

`app/src-tauri/tauri.conf.json:11-17` — the window has `width: 1100, height: 720` and **no minimums**; `tauri.dev.conf.json` overrides nothing window-related (inherits). Add:

```json
"windows": [
  {
    "title": "Agent Teams",
    "width": 1100,
    "height": 720,
    "minWidth": 800,
    "minHeight": 600
  }
]
```

Rationale: 800 = rail 240 (b4 floor) + ~510px usable `#main` + window chrome; every modal card (widest = 680px history/delegations) fits inside `calc(100vw - 32px)` at 800px. 600 tall keeps an 88vh modal (≈528px) + scrim gutter usable and leaves ≥3 wrapped-topbar rows worth of slack for the grid. No change needed in `tauri.dev.conf.json` (it merges over prod conf and declares no `app.windows`).

### d) `#bridge-dock` + `#browser` at small widths

Both are in-flow right-side flex columns with `flex-shrink: 0` (styles.css:1225, :448). Two-stage rule, appended at the end of `styles.css`:

```css
/* ---- small-window shell: side panels narrow, then float ---- */
@media (max-width: 1280px) {
  #bridge-dock { flex-basis: 320px; }
  #browser     { flex-basis: 360px; }
}
@media (max-width: 1000px) {
  /* not enough room for rail + main + a docked column: float the panel over #main
     instead of crushing it. Same DOM, same toggles; relayout()/resize refit still fire. */
  #bridge-dock, #browser {
    position: fixed; top: 0; right: 0; bottom: 0;
    width: min(380px, calc(100vw - 2 * var(--s-8)));
    z-index: 30; /* above shell chrome (1-6), below modals (40) */
    box-shadow: var(--shadow-modal);
  }
}
```

Notes:
- `z-index: 30` keeps the floated panel under every modal/scrim (40) — a modal opened over a floating dock correctly dims it.
- When the panel goes `position: fixed` it leaves the flex row, so `#main` regains full width; the existing `relayout()` on toggle (`main.js:2119`, `:2597`, `:2605`) and the `resize` listener (`main.js:5234`) refit the xterms across the 1000px crossover — verify the resize handler calls `relayout()`/fit (it is the only listener; if it only fits the active pane, add a `relayout()` call there).
- If both panels are open at <1000px they stack on the same right edge (browser declared after dock in `index.html:97` paints on top). Acceptable for now — they're rarely open together; do not engineer a side-by-side float.

---

## Verification checklist

Resize the packaged app (or `scripts/dev-isolated.sh` instance) to each size and assert:

**900×700**
- [ ] No horizontal scrollbar at the window bottom; no vertical scrollbar on `<body>` (only inner lists scroll).
- [ ] Topbar wraps to 2 rows; all 10 buttons + cols select reachable; "no session" label ellipsizes, never pushes buttons off-edge.
- [ ] Rail is 240px (media query active); ws/queue row text ellipsizes.
- [ ] Open Bridge modal (`#bridge`): card fully above the rail — no "WHO NEEDS YOU"/"SCHEDULER"/"WORKSPACES" header strip visible over the card or scrim; scrim dims the entire rail including its sticky headers.
- [ ] Bridge modal: card ≤88vh, internal scrollbar appears, Spawn-team button + Ship-mode checkbox reachable by scrolling inside the card.
- [ ] Repeat open/scroll check for: create modal (⌘N), wizard, Delegate, Flywheel, Speak, History, Delegations, Settings — every card clamps + scrolls, none touches the window edge (16px gutter).
- [ ] Open `#bridge-dock` (Bridge button) and `#browser` (⌘B): each floats over `#main` (fixed right panel w/ shadow), `#main`/terminals keep full width underneath, no scrollbar. Open a modal over the floating dock → modal + scrim sit above it.
- [ ] Toast (trigger any) still visible above an open modal; update-card above everything.

**1280×800**
- [ ] Dock = 320px, browser = 360px, both in-flow (not floating); rail 290px; no horizontal scrollbar with BOTH open (290+320+360 = 970, `#main` ≥ 310px and terminals refit).
- [ ] Topbar fits on one row with dock closed; wraps gracefully (no scrollbar) with both panels open.
- [ ] Grid mode with 4 panes + column drag handles: handles never paint over an open modal.

**1600×1000**
- [ ] Identical render to pre-change baseline except: nothing — full-size layout must be pixel-identical (wrap rules inert, media queries inactive, z-index changes invisible when nothing overlaps).
- [ ] Modal entrance animations (`overlay-in`/`card-in`, styles.css:759-763) still play.

**Window minimums**
- [ ] App cannot be resized below 800×600 (drag the corner); at exactly 800×600 all of the 900×700 assertions hold.
- [ ] Dev-isolated instance (`tauri.dev.conf.json`) inherits the same minimums.
