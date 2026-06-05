# Manual drag-to-resize for the tiled agent grid — concrete design

**Scope:** frontend only — `app/src/main.js` + `app/src/styles.css` (and 2 `<select>`-adjacent
lines that already live in `index.html` are *not* touched). Grounded in `origin/main` (`b10ddb5`).
**Goal:** user grabs a divider between tiles in grid mode, drags, panes resize live, terminals
follow on release.

All line anchors below refer to `git show origin/main:app/src/main.js` / `:app/src/styles.css`.

---

## 0. The constraint that decides everything

Panes **auto-flow** into the grid. `relayout()` (main.js:209) sets only
`host.style.gridTemplateColumns = repeat(cols, 1fr)` (main.js:218) and never sets
`grid-column` / `grid-row` on any `.term-pane`. Tiles fall into cells by source order.
`cols = gridCols>0 ? gridCols : Math.min(5, Math.ceil(Math.sqrt(n)))` — note the **clamp at 5**;
the fraction array length must track the *clamped* column count, not raw `ceil(sqrt(n))`.

This single fact rules the handle approach and the state-reset design below.

---

## 1. STATE MODEL

### 1.1 The replacement

Replace the fixed `repeat(cols, 1fr)` track string with a **per-axis fraction array** rendered as
explicit `fr` tracks:

```
gridTemplateColumns = colFr.map(f => f + "fr").join(" ")   // e.g. "1.4fr 0.6fr 1fr"
```

`fr` is the correct unit: the tracks still divide the host's content box exactly like `1fr`
columns do, gap is unchanged, and the browser resolves them to pixels for us (we read those back
during drag — §3).

### 1.2 Where it lives

A **module-level map keyed by workspace id**, NOT a field on the workspace object:

```js
const gridFr = {};   // wsId -> { col: number[], row?: number[] }
```

- **Per-workspace** because each workspace tiles its own pane set and the user expects a
  workspace's layout to be its own. `relayout()` is already scoped to `activeWs`.
- **Off the workspace object on purpose.** `persistWorkspaces()` (main.js:1109) serializes an
  explicit field list (`name,color,repo,harness,count,sessionIds,harnesses`). Keeping `colFr` out
  of that object means it is automatically excluded from the durable workspace blob — no risk of a
  stale fraction array riding along into a dormant "reopen" row. (See §5 persistence.)

### 1.3 Reset logic — the load-bearing simplification

**Do not hook reset into lifecycle events.** Instead, reset is driven by a single
**length-mismatch check inside `relayout()`**, evaluated every call right after `cols` is computed:

```js
const fr = gridFr[activeWs] || (gridFr[activeWs] = {});
if (!Array.isArray(fr.col) || fr.col.length !== cols) {
  fr.col = Array(cols).fill(1);          // reset to equal
}
host.style.gridTemplateColumns = fr.col.map(f => f + "fr").join(" ");
```

This one check **subsumes every reset trigger** the task lists:

| Trigger | Why the mismatch check covers it |
|---|---|
| cols-sel control change (`gridCols`) | `cols` recomputes → length differs → reset. **`cols-sel.onchange` at main.js:2680 needs NO change** (it already calls `relayout()`). |
| pane add (`addAgentsToWorkspace`, main.js:1014) | `n` grows → `cols` may grow → reset. Relayout already called. |
| pane remove (`closeWorkspace`, main.js:1335) | `n` shrinks → `cols` may shrink → reset. Relayout already called (main.js:1354). |
| workspace switch (`setActiveWs`, main.js:1047 / `setActivePane`, main.js:173) | different `activeWs` key → `gridFr[activeWs]` is a different (or fresh) entry, used as-is. Relayout already called. |
| first entry to grid (`toggleGrid`, main.js:248) | `gridFr[ws]` absent → fresh equal array. |

Because of this, **none of the `gridMode = n>1` sites (main.js:1184, 1306, 1329, 1020) and the
cols-sel handler (main.js:2680) need to be modified.** That is the reason the whole feature is
small. State this explicitly: the design is cheap *because* reset is derived, not dispatched.

**Edge note:** when `cols` is unchanged but `n` changes within the same column count (e.g. 4→5
panes both still 3 cols after the clamp, or removing a pane in the last partial row), the
fraction array is *intentionally preserved* — the user's column proportions survive a pane
add/remove that doesn't change column count. This is the desirable behavior (IDE-like), not a bug.

---

## 2. DIVIDER HANDLES — overlay absolute, chosen

### 2.1 The two candidates

**(a) Overlay absolutely-positioned handle divs** computed from the grid's resolved track sizes
(`getComputedStyle(host).gridTemplateColumns` → resolved px widths; handle left = running sum of
track widths + gaps).

**(b) Interleaved explicit gutter tracks** — `1fr 6px 1fr 6px 1fr ...` with handle divs placed in
the 6px cells.

### 2.2 Decision: **(a) overlay absolute handles**

**Why (b) is rejected — it doesn't merely "fight" auto-flow, it forces a placement rewrite.**
With interleaved gutter tracks, auto-placement drops a *pane* into the 6px gutter cell (the
browser doesn't know that column is "decorative"). To stop that you must compute and set explicit
`grid-column` (and, once gutter *rows* exist, `grid-row`) on **every** `.term-pane` in
`relayout()` — abandoning the auto-flow that the codebase deliberately relies on. It compounds for
rows (gutter rows interleave too) and for the ragged last row when `n % cols !== 0`. Net: option
(b) converts a 1-line track-string change into a full manual-placement engine. No.

**Why (a) fits the grain:**
- `gridTemplateColumns` stays a pure list of `fr` tracks → **auto-flow is untouched**, every
  existing `gridMode`/relayout path keeps working verbatim.
- `#terminal` is already `position: relative` (styles.css:235). Handle divs are
  `position: absolute` children of it → they are **removed from grid flow**, so they consume zero
  auto-flow cells and never displace a pane.
- Handles sit centered on the 6px gutter (styles.css:240 `gap:6px`), so they never overlap a
  terminal's text area and a click on a handle never bubbles into a pane's
  `mousedown → setActivePane(id)` (main.js:114) — different DOM subtree, and we `stopPropagation`
  anyway.
- Rebuild is trivial: `cols-1` vertical handles, cleared and rebuilt each relayout. Pane counts
  are tiny (≤ ~25), so cost is irrelevant.

**Rejected outright:** `css-resize-property` (a per-element corner handle can't coordinate the
*adjacent-track sum* — it resizes one box, not a divider between two tracks) and
`third-party-library` (Split.js/Allotment etc.) — against the no-bundler, ESM-vendored grain
(main.js:1-5 vendors xterm by hand) and overkill for `cols-1` dividers.

### 2.3 Positioning (`positionHandles()`)

Read resolved pixel track widths straight from the browser — never trust our own fr→px math for
geometry:

```js
function positionHandles() {
  if (!host.classList.contains("grid")) return;       // focus mode: no handles
  const widths = getComputedStyle(host).gridTemplateColumns.split(" ").map(parseFloat);
  // host content box: track widths + (cols-1) gaps, offset by padding (6px, styles.css:240)
  const gap = 6, pad = 6;
  let x = pad;
  const handles = host.querySelectorAll(".grid-handle.col");
  for (let i = 0; i < widths.length - 1; i++) {
    x += widths[i];                                    // right edge of track i
    const h = handles[i];
    if (h) { h.style.left = (x + gap / 2) + "px"; }    // center on the gutter
    x += gap;
  }
}
```

`buildHandles()` clears `host.querySelectorAll(".grid-handle")` and appends `cols-1` fresh divs
(each `.grid-handle.col` with `dataset.idx = i`), then calls `positionHandles()`. Handles span the
full grid height via CSS (`top:6px; bottom:6px`). Build + position happen inside relayout's
existing trailing `requestAnimationFrame` (main.js:234) — after the grid has laid out, so
`getComputedStyle` returns resolved widths.

---

## 3. DRAG MATH

Pointer events with pointer capture (single code path for mouse/trackpad; capture means we keep
receiving moves even if the cursor outruns the 8px handle).

**Constants:** `MIN_PX = 200` (matches `.term-pane { min-height:200px }` at styles.css:242 for the
row case; a sane column floor — a terminal narrower than ~200px is useless).

**Key invariant:** for the dragged pair `(i, i+1)`, both the **total pixels** and the **total fr**
are constant during the drag. So `pxPerFr = pairPx / pairFr` is computed **once at pointerdown**
and is invariant — which is exactly why the *other* columns don't move while you drag one divider.

```
startColResize(e, i):                                  // pointerdown on .grid-handle.col[i]
  e.preventDefault(); e.stopPropagation()              // don't reach pane mousedown→setActivePane
  handle.setPointerCapture(e.pointerId)
  document.body.classList.add("resizing")              // global col-resize cursor + no text-select
  const W   = getComputedStyle(host).gridTemplateColumns.split(" ").map(parseFloat)  // resolved px
  const fr  = gridFr[activeWs].col
  drag = { i,
           x0:      e.clientX,
           leftPx0: W[i],
           pairPx:  W[i] + W[i+1],
           pairFr:  fr[i] + fr[i+1] }
  drag.pxPerFr = drag.pairPx / drag.pairFr

onMove(e):                                             // pointermove (only while drag set)
  let leftPx = drag.leftPx0 + (e.clientX - drag.x0)
  leftPx = clamp(leftPx, MIN_PX, drag.pairPx - MIN_PX) // clamp BOTH neighbors to MIN_PX
  const fr = gridFr[activeWs].col
  fr[i]   = leftPx / drag.pxPerFr
  fr[i+1] = drag.pairFr - fr[i]                        // sum preserved → neighbors stay put
  host.style.gridTemplateColumns = fr.map(f => f + "fr").join(" ")  // LIVE update
  requestAnimationFrame(positionHandles)               // handle tracks the divider live

onUp(e):                                               // pointerup
  handle.releasePointerCapture(e.pointerId)
  document.body.classList.remove("resizing")
  drag = null
  refitVisible()                                       // §4 — refit ONCE here, not per move
```

Notes:
- `getComputedStyle().gridTemplateColumns` returns **resolved pixel widths**, so the geometry
  source is the browser's truth for both `positionHandles` and `pxPerFr`. We never compute pixels
  from fr ourselves.
- Clamping `leftPx` into `[MIN_PX, pairPx - MIN_PX]` enforces the floor on *both* adjacent panes
  in one expression. If `pairPx < 2*MIN_PX` (very narrow grid), the clamp pins at the midpoint —
  acceptable degenerate behavior.
- No persistence write here for MVP (see §5).

---

## 4. TERMINAL REFIT

**When:** on **pointerup only** — never on pointermove.

The feedback-loop comment at `fitSession` (main.js:146-155) is the reason: `fit()` recomputes
char rows/cols from pixel size; as a pane widens, char `cols` *will* change, so the
`s.term.cols !== s.lastCols` guard passes and `invoke("resize_pty", ...)` *will* fire. Doing that
every pointermove is precisely the `resize → SIGWINCH → repaint → resize` storm the comment warns
about — multiplied across every visible pane, every frame. Live-updating CSS during the drag is
cheap and is enough for the "panes resize live" requirement; xterm reflows its canvas to the new
box visually without a PTY resize. The PTY catches up once on release.

**Which panes:** all currently-visible panes = `activePanes` (the active workspace's live panes).

```js
function refitVisible() {
  const ws = activeWs ? workspaces[activeWs] : null;
  const ids = ws ? ws.paneIds.filter((id) => sessions[id]) : [];
  for (const id of ids) { const s = sessions[id]; if (s) fitSession(s, id); }
}
```

Refitting *all* visible panes (not just the dragged pair) is both simpler and more correct: in a
multi-row grid, dragging a column divider changes the width of **every** pane in those two columns
across all rows, not just two tiles. Mapping divider→affected-panes is unnecessary complexity for
a ≤25-pane grid — `fitSession`'s own changed-guard makes the unaffected panes' calls no-ops
(rows/cols unchanged → no `resize_pty`).

**Optional (not MVP):** an rAF-throttled mid-drag fit (one fit per frame, coalesced) for buttery
reflow on slow terminals. Explicitly deferred — pointerup refit is the correct default.

---

## 5. PERSISTENCE — recommendation: in-memory only for MVP

**Recommendation: do NOT persist for MVP. Keep `gridFr` purely in-memory.**

Reasoning (this holds plainly):
1. **The D7 startup wipe makes it moot.** On a full app restart, persisted workspaces load as
   **dormant** "reopen" rows (`loadWorkspaces`, main.js:1124, sets `dormant:true`); there are no
   live PTYs and no live grid to restore *into*. Panes respawn fresh on reopen. A restored
   fraction array would have nothing to apply to until the workspace is live again — and by then
   the mismatch check (§1.3) would already have reset it to equal anyway on the relayout that
   follows reopen.
2. **The durable sibling-of-`state_root` file pattern is backend (Rust).** That pattern
   (`registry_path` single-source written sidecar-side) is out of a frontend-only scope; bolting
   the frontend onto it would break the stated boundary.
3. **A webview *reload* (not restart) does keep the backend alive** — that's the case where
   `pending`/`at_pending` (main.js:1137) earns persistence. But losing column proportions across
   a reload is a cosmetic non-event the user re-drags in two seconds; not worth the reconcile
   surface.

**Documented trivial future add (if ever wanted):** a single `localStorage` key `at_gridfr`
holding `{ [wsId]: number[] }`, written (debounced) on pointerup, and restored **only** inside
`relayout()` *after* the mismatch check, guarded so it's applied only when the stored array length
equals the current `cols` (so a stale layout for a different pane count is silently ignored):

```js
// future: after the mismatch reset, optionally overlay a saved layout of matching length
const saved = savedGridFr[activeWs];
if (saved && saved.length === cols) fr.col = saved.slice();
```

That mirrors the existing localStorage convention (`at_workspaces`, `at_pending`, `at_max_concurrent`)
and stays frontend-only. Not built for MVP.

---

## 6. INTERACTIONS

### 6.1 Double-click handle = reset to equal (adjacent pair)

Default to **plain divider semantics**, like an IDE split: double-clicking a divider resets the
**adjacent pair** to equal, redistributing only that pair's combined span:

```js
function resetPair(i) {
  const fr = gridFr[activeWs].col;
  const span = fr[i] + fr[i+1];
  fr[i] = fr[i+1] = span / 2;
  host.style.gridTemplateColumns = fr.map(f => f + "fr").join(" ");
  requestAnimationFrame(positionHandles);
  refitVisible();
}
```

(A "reset *all* columns to 1fr" affordance — e.g. via the cols-sel "Auto" option, which already
recomputes and the mismatch check already equalizes — exists implicitly; selecting Auto/any value
re-runs relayout and, on a column-count change, resets. No extra control needed for MVP.)

### 6.2 `relayout()` integration — must respect colFr

`relayout()` currently *unconditionally* writes `repeat(cols,1fr)` every call (main.js:218). The
modification (full text in §7) replaces that line with the mismatch-reset + `colFr` render from
§1.3, and adds `buildHandles()` into the existing trailing rAF (main.js:234). The **focus-mode
branch** (main.js:225-233) already sets `gridTemplateColumns = ""`; it additionally must clear
handles (`host.querySelectorAll(".grid-handle").forEach(h => h.remove())`) — `positionHandles`/
`buildHandles` early-return when `#terminal` lacks `.grid`, so a stray call is safe, but clearing
on focus keeps the DOM tidy.

### 6.3 cols-sel control

No change. `cols-sel.onchange` (main.js:2680) sets `gridCols` and calls `relayout()`; the new
`cols` differs from the prior `colFr.length` whenever the column count actually changes, so the
mismatch check resets to equal. Selecting the same count is a no-op that preserves the layout.

### 6.4 Window resize handler — DO NOT MISS

The debounced `window 'resize'` handler (main.js:2662) refits terminals but **does not call
`relayout()`** — so handles would go stale (wrong `left`) after a window resize. Add
`positionHandles()` after the refit loop (main.js:2671):

```js
for (const id of ids) { const s = sessions[id]; if (s) fitSession(s, id); }
positionHandles();   // <-- ADD: keep divider handles aligned after window resize
```

### 6.5 Row resize — documented extension, NOT MVP

Ship columns only for MVP. Rows are a clean follow-on but carry one genuine ambiguity:

- Add `gridFr[ws].row` and write `host.style.gridTemplateRows = row.map(f=>f+"fr").join(" ")`
  (today rows are implicit — `grid-auto-rows`; you must make them explicit to resize them).
- `rowCount = ceil(n / cols)`. The **last row is partially filled** when `n % cols !== 0`, so a
  full-width horizontal handle on the boundary above a ragged last row is ambiguous (it borders a
  full row above and a partial row below). MVP-row scope should either (a) only render row handles
  between fully-populated rows, or (b) accept the partial-row handle resizing the full track.
- Floor: the existing `.term-pane { min-height:200px }` (styles.css:242) is the row `MIN_PX`.
- The drag math is identical with `clientY`/heights swapped for `clientX`/widths; a second handle
  class `.grid-handle.row` (cursor `row-resize`, `left:6px; right:6px`, draggable in Y).

The task explicitly permits "row resize as an extension" — taken.

---

## 7. EXACT FUNCTIONS TO ADD / MODIFY (with anchors)

### MODIFY

1. **`relayout()` — main.js:209.**
   - Add `const fr = gridFr[activeWs] || (gridFr[activeWs] = {});` and the mismatch-reset block.
   - Replace `host.style.gridTemplateColumns = repeat(${cols}, 1fr)` (main.js:218) with the
     `colFr`-rendered track string.
   - In the trailing `requestAnimationFrame` (main.js:234), after the fit loop, call
     `buildHandles()`.
   - In the focus-mode `else` branch (main.js:225-233), after `gridTemplateColumns = ""`, clear
     handles.

2. **window 'resize' handler — main.js:2662.** Append `positionHandles();` after the refit loop
   (§6.4).

3. **cols-sel `onchange` — main.js:2680.** *No code change* (documented as covered).

### ADD (new module-scope code in main.js, near the grid block ~main.js:158-252)

4. **`const gridFr = {};`** — the wsId → `{col, row?}` fraction map (§1.2).
5. **`let drag = null;`** — in-flight drag descriptor.
6. **`buildHandles()`** — clear + append `cols-1` `.grid-handle.col` divs (wired to
   `startColResize` on `pointerdown` and `resetPair` on `dblclick`), then `positionHandles()`.
7. **`positionHandles()`** — §2.3.
8. **`startColResize(e, i)` / `onMove(e)` / `onUp(e)`** — pointer-capture drag, §3. (Move/up can be
   closures registered in `startColResize` and removed on up, or module fns guarded by `drag`.)
9. **`resetPair(i)`** — double-click equalize, §6.1.
10. **`refitVisible()`** — §4.

### CSS — styles.css (near the grid block, styles.css:240-250)

```css
.grid-handle { position: absolute; z-index: 5; }
.grid-handle.col {
  top: 6px; bottom: 6px; width: 8px; margin-left: -4px;   /* centered on the 6px gutter */
  cursor: col-resize;
}
.grid-handle.col:hover, body.resizing .grid-handle.col { background: var(--accent); opacity: .35; }
.grid-handle.row {                                         /* extension (§6.5) */
  left: 6px; right: 6px; height: 8px; margin-top: -4px; cursor: row-resize;
}
body.resizing { user-select: none; cursor: col-resize; }   /* no text-select / flicker mid-drag */
```

Handles are children of `#terminal` (already `position: relative`, styles.css:235), so `absolute`
positioning is relative to the grid host and they consume no grid cells.

---

## 8. WHY THE BLAST RADIUS IS SMALL (summary)

- **One** unconditional line in `relayout()` becomes conditional (`colFr` render + mismatch reset).
- **One** added call (`positionHandles()`) in the window-resize handler.
- Everything else is **new, additive** functions + CSS.
- **Untouched on purpose:** `cols-sel.onchange` (2680), all four `gridMode = n>1` sites
  (1020, 1184, 1306, 1329), `fitSession` (146), `spawnPane`, `closeWorkspace`, `persistWorkspaces`.
  They need no change *because* reset is derived from a length mismatch inside `relayout()` and
  `colFr` is kept off the persisted workspace object.

---

## 9. PSEUDOCODE — the two hot paths, condensed

```js
// ---- relayout() grid branch (replaces the repeat(cols,1fr) write) ----
const cols = gridCols > 0 ? gridCols : Math.min(5, Math.ceil(Math.sqrt(activePanes.length)));
const fr = gridFr[activeWs] || (gridFr[activeWs] = {});
if (!Array.isArray(fr.col) || fr.col.length !== cols) fr.col = Array(cols).fill(1);
host.style.gridTemplateColumns = fr.col.map(f => f + "fr").join(" ");
// ... existing per-pane show/hide ...
requestAnimationFrame(() => { /* existing fit loop */ ; buildHandles(); });

// ---- drag (pointer capture; sum-preserving; px from getComputedStyle) ----
down(i): W=resolvedPx(host); d={i,x0:e.clientX,leftPx0:W[i],
         pairPx:W[i]+W[i+1],pairFr:fr.col[i]+fr.col[i+1]}; d.pxPerFr=d.pairPx/d.pairFr;
         capture; body.resizing=on
move:    L=clamp(d.leftPx0+(e.clientX-d.x0), MIN_PX, d.pairPx-MIN_PX);
         fr.col[i]=L/d.pxPerFr; fr.col[i+1]=d.pairFr-fr.col[i];
         host.style.gridTemplateColumns=render(fr.col); rAF(positionHandles)
up:      release; body.resizing=off; d=null; refitVisible()   // SINGLE PTY resize, here only
dblclick(i): span=fr.col[i]+fr.col[i+1]; fr.col[i]=fr.col[i+1]=span/2;
             host.style...=render; rAF(positionHandles); refitVisible()
```
