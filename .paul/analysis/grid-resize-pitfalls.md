# Manual Drag-to-Resize for the Tiled Agent Grid — Pitfalls & Robust Technique

**Scope:** Adversarial deep-research on adding **manual drag-to-resize** to the xterm tiled grid.
**Grounded against:** `origin/main` @ `b10ddb5` — `app/src/main.js` (2714 LOC), `app/src/styles.css` (679 LOC), `app/src/index.html`.
**Audience:** the impl-design agent. Read the "Technique verdict" and "Scope decision" first — they change the answer.

---

## 0. SCOPE DECISION (read this first — it changes the whole technique section)

The grid today is **auto-flow with implicit rows and no explicit placement**:

- `relayout()` (main.js:218) sets only `host.style.gridTemplateColumns = repeat(${cols}, 1fr)`. **No `gridTemplateRows` is ever set** — rows are implicit (`grid-auto-rows`), each pane floored by `min-height: 200px` (styles.css:242).
- Panes have **no `grid-column` / `grid-row`** — they auto-flow in DOM order. Column count is derived: `gridCols > 0 ? gridCols : Math.min(5, Math.ceil(Math.sqrt(n)))` (main.js:217).

**Consequence:** the only thing you can coherently drag in this structure is a **track boundary**:

- Dragging a **column edge** resizes the whole column of panes (every pane in that grid column).
- Dragging a **row edge** resizes the whole row.

**Arbitrary per-pane resize (tmux-style binary split tree, where one tile grows and its neighbor shrinks independently) is NOT reachable** from this DOM/CSS. It would require abandoning auto-flow entirely — either absolute-positioned panes or a nested split-container tree — which rewrites `relayout()`, `setActivePane`, `setActive`, the cols-sel path, and the `ceil(sqrt(n))` math wholesale. That is a different, much larger project.

**This document recommends TRACK RESIZE** (column edges; optionally row edges). It is what "drag-to-resize of the tiled grid" most plausibly means and it is the only thing the current structure supports without a rewrite. **Per-pane arbitrary resize is explicitly out of scope** here; if the product needs it, that is a separate "splitter-tree refactor" plan, not an increment on this grid.

---

## 1. TECHNIQUE VERDICT — hand-roll an fr-array track adjuster. NO library.

**Recommendation: hand-rolled CSS-grid `fr`-array track adjuster with an absolute handle overlay. Add NO dependency.**

The task says "if a library clearly wins, say so loudly." Adversarially, the library **loses** here, and the reason is **fit, not the 2 KB**. Saying it loudly the other way:

### Why split-grid / Split.js do NOT fit this codebase

| Library assumption | This grid's reality | Verdict |
|---|---|---|
| Gutters are **explicit grid-item divs** interleaved between tracks (`split-grid` reads/writes `grid-template-*` but you must place gutter elements as real grid children) | Grid uses CSS `gap: 6px` (styles.css:240), **no gutter elements**. Panes auto-flow; inserting gutter divs would break `ceil(sqrt(n))` placement and the `inActive` show/hide loop | **Mismatch** |
| Stable, author-defined track structure | Track count **changes at runtime** with pane count and with cols-sel (`min(5, ceil(sqrt(n)))`); rows are implicit and never templated | **Mismatch** |
| `gridTemplateRows` exists to resize against | **Never set.** Row resize would require first materializing a rows template | **Mismatch** |
| Drop-in via npm | **No build step.** App imports only `@xterm/*` as vendored ESM (`/vendor/xterm.mjs`, `/vendor/addon-fit.mjs`). Adding a dep means vendoring its ESM by hand anyway | **Cost, no payoff** |

Making this grid "library-shaped" (inserting gutter items, freezing the track structure, templating rows) is **more invasive than hand-rolling**. And the library does **nothing** for the actually-hard parts — the `resize_pty` throttle and the `relayout()` re-integration are bespoke regardless of who owns the grid math.

- **flexbox:** wrong tool — flex doesn't give you draggable shared track edges across a 2-D tile field; you'd fake a grid. Reject.
- **absolutely-positioned panes:** enables true per-pane resize but is the "rewrite `relayout()`" path (Scope §0). Out of scope. Reject for this increment.
- **react-resizable-panels:** N/A — no React. Vanilla JS only.

### What "hand-roll" concretely means

1. Keep auto-flow. Replace the `1fr`-repeat string with an **explicit fr array** the user can perturb:
   `host.style.gridTemplateColumns = colFr.map(f => f + "fr").join(" ")` where `colFr` defaults to `Array(cols).fill(1)`.
2. (Optional, for row resize) **materialize** a rows template the same way: `host.style.gridTemplateRows = rowFr.map(...).join(" ")`, `rowFr = Array(rowCount).fill(1)` where `rowCount = ceil(n / cols)`. Without this, leave rows implicit and ship **columns-only** first (simpler, lower risk).
3. **Handles are an absolute overlay** (see §4 — this is the spine of the whole design).
4. On drag, mutate only the fr arrays → rewrite the template string. CSS does the visual reflow. xterm/PTY refit happens **once on release** (§3).

**Total cost:** ~one `dragHandles()` builder + one `pointermove` math handler + fr-array state. Zero new deps, zero bundling, zero vendoring. This is the right call for a vanilla-JS, no-build, xterm-tiled frontend.

---

## 2. THE SPINE: handles are an absolute overlay recomputed on every `relayout()`

Every edge case in §6 collapses onto this one structural rule, so state it up front:

> **Handles must NOT be in-flow grid items.** An in-flow child would consume an auto-flow slot and corrupt the `ceil(sqrt(n))` placement and the `inActive` show/hide loop. Handles live in an **absolute-positioned overlay layer** stacked over `#terminal`, positioned from **measured** track boundaries.

- Measure boundaries from the **panes themselves**: for column `c`, the boundary x = `pane.offsetLeft + pane.offsetWidth + gap/2` (or read `getBoundingClientRect()` of the last pane in column `c` vs the first pane in column `c+1`). Do **not** try to parse fr values into px — measure the rendered result; it already accounts for `gap`, padding, and sub-cell snapping.
- **Rebuild + reposition the overlay at the end of `relayout()`** (and after the `requestAnimationFrame` fit pass, so measurements reflect the final layout). `relayout()` already runs on: grid toggle, workspace switch, pane add/remove, cols-sel change, focus/maximize, and `#main` width changes (main.js:1486). Hooking handle regeneration there means **one code path** keeps handles correct for free.

**Derived rule for all structural changes:** when the pane count `n` or the column count `cols` changes, the fr arrays no longer match the track count → **reset them** (`colFr = Array(cols).fill(1)`, `rowFr = Array(rowCount).fill(1)`) before rebuilding handles. A stale fr array of the wrong length silently mis-renders `grid-template-columns`.

**fr-array scope decision:** the template lives on the **single `#terminal` host**, shared across workspaces (panes are hidden, not unmounted — D7). So a workspace switch to a different pane count **must reset** the fr arrays, OR you persist a per-workspace fr array (`workspaces[wsId].colFr`) and restore it on switch. **Recommendation: persist per-workspace** (it's a Map you already own at main.js:35) so a user's custom column widths survive workspace flips; reset only when that workspace's own `n`/`cols` changes.

---

## 3. THE REFIT FEEDBACK LOOP — the existing guard is necessary but NOT sufficient

main.js:146-155 warns of `resize_pty → SIGWINCH → repaint → resize`. The existing guard is:

```js
if (hasTauri() && (s.term.rows !== s.lastRows || s.term.cols !== s.lastCols)) { ... invoke("resize_pty", ...) }
```

**This guard is necessary but NOT sufficient for a live drag.** A single drag sweeps across **many** cell boundaries — every few pixels, `fit()` would compute a new whole-cols/rows value, the guard would see a *changed* value, and fire `resize_pty`. The guard only dedups *identical consecutive* sizes; it does **not** rate-limit a monotonic sweep. A 300 ms drag could storm dozens of `resize_pty` IPC calls, each spawning a SIGWINCH and a TUI repaint — exactly the loop the comment fears, amplified.

### Prescription (the must-not-skip refit guard)

**During the drag, do NOT call `fit()` or `resize_pty` at all.** Mutate **only** the CSS template (`gridTemplateColumns` / `gridTemplateRows`). This is pure visual reflow — cheap, no IPC.

**`overflow: hidden` on the pane (already present, styles.css:243) letterboxes the xterm mid-drag** — the terminal keeps its old cell grid and is clipped/padded by `--bg` (= terminal background, so the slack is invisible). This is safe and correct: nothing reflows the TUI until release.

**On `pointerup` (drag end): fire exactly ONE refit pass** — reuse the existing rAF-guarded fit loop from `relayout()` (or call `relayout()` itself, which already iterates visible panes and calls `fitSession`). The existing `lastRows/lastCols` guard then suppresses any pane whose whole-cell size didn't actually change. **Net `resize_pty` calls per drag: at most one per pane whose cols/rows changed — never a storm.**

**If live reflow is desired** (terminal text reflows as you drag, not just on release): rAF-throttle **`fit()` only** — coalesce mousemoves into a single `requestAnimationFrame` that calls `fit()` on the dragged column's panes — but **`resize_pty` stays gated to `pointerup`.** Rationale: `fit()` is local (recomputes cols/rows + reflows the xterm buffer, no IPC); `resize_pty` crosses the IPC boundary and triggers SIGWINCH. The IPC/SIGWINCH side is the loop risk, so it is the side you gate. **Recommendation: ship release-only first** (simplest, zero loop risk, letterbox is invisible); add rAF-`fit()`-only live reflow as a polish pass if the letterbox feels laggy.

**Never call `fit()` or `resize_pty` per-`mousemove`.**

---

## 4. ACTIVE-PANE COLLISION — pointer capture + stopPropagation + z-order

The conflict: `mount.addEventListener("mousedown", () => setActivePane(id))` (main.js:114). A divider drag that starts near/over a pane must NOT (a) flip the active pane, (b) get swallowed by xterm's own mouse handling, or (c) start a text selection in the terminal.

### Prescription

On the **handle element's** `pointerdown`:

```js
handle.addEventListener("pointerdown", (e) => {
  e.preventDefault();           // stop xterm text-selection + native drag
  e.stopPropagation();          // stop bubbling to mount's mousedown → setActivePane
  handle.setPointerCapture(e.pointerId); // route ALL subsequent move/up to the handle,
                                         // even when the pointer is over an xterm pane
  document.body.classList.add("at-resizing"); // global user-select:none + cursor lock
  // ... record start x/y + start fr snapshot
});
```

- **`setPointerCapture`** is the load-bearing piece: once captured, `pointermove`/`pointerup` fire on the **handle**, not on whatever pane sits under the cursor. Without it, the moment the pointer crosses into an xterm pane, the terminal eats the events (selection, focus) and the drag breaks. Capture also means you don't need a `document`-level mousemove listener with manual hit-testing.
- **`stopPropagation` + `preventDefault`** on `pointerdown` block the bubble to `mount`'s `mousedown` (so `setActivePane` does NOT fire from a drag) and block xterm's selection start.
- **Z-order / DOM position:** the overlay layer sits **above** the panes (`z-index` above `.term-pane`) AND above the active outline. The active outline is `outline-offset: -2px` (styles.css:250) — it's drawn *inside* the pane border, so a handle centered on the `gap: 6px` seam sits clear of it, but to be safe give the handle an explicit `z-index` higher than the pane. Handles only need pointer-events on the thin handle rects; the rest of the overlay is `pointer-events: none` so clicks pass through to panes (preserving `setActivePane` on a normal pane click).
- **`user-select: none`** for the drag duration (via the `.at-resizing` body class) so a slipped capture can't paint a selection across the app chrome. Remove it on `pointerup` / `lostpointercapture`.
- **Release on `lostpointercapture` too**, not just `pointerup` — if capture is lost (window blur, Esc), you still tear down cleanly and run the one refit.

---

## 5. XTERM SPECIFICS

- **FitAddon mid-drag thrash:** `.fit()` measures the container, computes whole cols/rows, and reflows the xterm buffer. Calling it per-mousemove thrashes layout + buffer reflow. **Mitigation: don't call it mid-drag (§3).** Release-only fit = zero thrash. If live, rAF-coalesce to ≤1 fit/frame.
- **Renderer:** the app loads **only FitAddon** — no `@xterm/addon-webgl` or `addon-canvas` is imported. So the **default DOM renderer** is in use. The DOM renderer is the *slowest* per-cell but the *most tolerant* of rapid resize (no GL context to thrash, no canvas reallocation). This actually **favors release-only refit** even more — and it means you do NOT inherit the known WebGL "resize → texture realloc → flicker" hazard. If a WebGL/canvas addon is ever added, the release-only gate becomes even more important (GL context churn on rapid resize is a real flicker/crash source).
- **Sub-cell widths / fr-vs-cells mismatch:** xterm snaps to **whole** rows/cols, so a pane will almost never fill its fr track exactly — there's a few-px slack on the right/bottom. **Mitigation: do not fight it.** The pane background is `--bg`, which equals the terminal background (`TERM_THEME.background = _cssVar("--bg")`, main.js:76), so the slack is **invisible**. Measure handle positions from rendered geometry (§2), not from fr math, and the slack never causes a handle to drift off the visual seam.
- **Min cols/rows clamp vs `min-height: 200px`:** `min-height: 200px` (styles.css:242) is a per-pane **height** floor — it stops a *row* from collapsing, but does **nothing** for *column* width. A column drag can squeeze a pane to near-zero width, where xterm computes 1-2 cols (unusable, and `fit()` may even throw or produce `cols: 0`). **Mitigation: clamp the drag in px to a column floor.** Pick a floor that maps to a usable min (e.g. ~`8 * charWidth + padding`, or a flat `min-track: 160px`). Enforce it in the `pointermove` math: never let a track's px width drop below the floor (clamp the delta, don't just clamp the fr). Likewise add a `rowFr` floor if you ship row resize, mirroring the existing 200px intent.

---

## 6. EDGE CASES (each collapses onto the §2 spine: regenerate handles on `relayout`, reset fr on structural change)

| Edge case | Risk | Mitigation |
|---|---|---|
| **cols-sel change mid-resized-state** (main.js:2680 sets `gridCols`, calls `relayout`) | New `cols` ≠ old fr-array length → mis-rendered template; handles point at dead seams | On any `cols` change, **reset `colFr` to `Array(cols).fill(1)`** before rebuilding the template + handles. cols-sel already routes through `relayout()`, so hook the reset there keyed on "cols changed." |
| **Workspace switch** (panes hidden but alive — D7; `relayout` scoped to `activeWs`) | Different workspace = different `n`/`cols`; shared host template is stale; handles measure hidden (display:none) panes → `offsetWidth` 0 | `relayout()` already re-runs on switch. **Persist fr per-workspace** (`workspaces[wsId].colFr`, §2) and restore; rebuild handles from the *now-visible* panes only (filter `inActive`, which `relayout` already computes). Never measure a `display:none` pane. |
| **Pane add/remove changes column count** (`createPane`/`closeWorkspace` → `relayout`, main.js:1023/1055/1354) | `n` changes → `ceil(sqrt(n))` changes `cols` → fr array length wrong; handle count wrong | Same reset rule: on `n` or `cols` change, reset that workspace's fr arrays + regenerate handles. The `requestAnimationFrame` fit pass in `relayout` already defers measurement to post-layout — rebuild handles **inside that rAF** so geometry is final. |
| **Broadcast mode** (`#terminal.broadcast`, outline `--need`, styles.css:338-343) | Broadcast outline is `outline-offset: -2px` on every tile; handle could overlap the amber outline | Same z-order fix as the active outline (§4): handle on the gap seam, `z-index` above panes. Broadcast changes only outline color, not geometry — no special handling beyond not letting the handle's own color clash (use `--line`/`--line-strong`, neutral, §7). |
| **Active outline over a handle** (`outline-offset:-2px`, styles.css:250) | Outline drawn inside pane border; a fat handle could cover or be covered by it | Handle centered on `gap: 6px` seam (between panes, outside any pane's outline box); `z-index` above. The −2px inset keeps the outline well clear of the 6px seam. |
| **Window-resize debounce** (120 ms, main.js:2662) | Window resize refits panes after 120 ms but does **not** rebuild handles → handles stranded at old px positions for ≥120 ms, then jump | The debounced handler currently only calls `fitSession`. **Add a handle-reposition call to it** (or have it call `relayout()` / a shared `repositionHandles()`). fr arrays are unit-relative (`fr`), so they **survive** a window resize unchanged — only the *px positions* of handles need recompute. Don't reset fr on window resize (that would discard the user's custom widths). |
| **Grid SCROLL drifts handles** (`#terminal.grid { overflow:auto }`, styles.css:240; `#terminal { position:relative }`, styles.css:235) | The absolute overlay is positioned against `#terminal`'s padding box and does **NOT** scroll with the grid content. When the grid scrolls, panes move under a stationary overlay → every handle drifts off its seam. **Reachable in normal use:** implicit rows floored at `min-height:200px`, so ≥3 rows (≥600px) exceeds the host on a normal window and triggers the vertical scrollbar. `relayout()` does NOT fire on scroll, so the §2 spine alone does not cover this | **Add a `scroll` listener on `#terminal` that calls `repositionHandles()`** — px-only recompute, fr arrays unchanged (same shape as the window-resize fix). Throttle with rAF if needed. This is the more *frequent* trigger than window-resize; do not skip it. |
| **RTL / zoom / HiDPI** | px math from `getBoundingClientRect` is layout-px (zoom-correct, HiDPI-correct). RTL flips column order | Measure with `getBoundingClientRect()` (already CSS-px, zoom/DPI safe). For RTL, derive boundaries from measured pane rects (order-agnostic) rather than assuming left-to-right index math. App is LTR today; measuring-not-computing makes it RTL-safe for free. |
| **Touch / trackpad** | `mousedown`/`mousemove` miss touch; trackpad momentum scroll could fight | Use **Pointer Events** (`pointerdown/move/up` + `setPointerCapture`) — they unify mouse/touch/pen (the app already uses this pattern for the mic, main.js:2266-2268). `touch-action: none` on the handle to stop the browser hijacking the gesture for scroll/zoom. |

---

## 7. STYLING / A11Y

- **Hit area vs visual width:** the `gap` is only **6px** (styles.css:240) — too thin to grab reliably. **Decouple visual from hit:** render a 1-2px visual line centered in the seam, but give the handle a **≥8-10px hit area** (transparent padding straddling the gap, extending a few px into each neighbor pane via the overlay — fine, because the overlay is `pointer-events:none` except on the handle rects, so it doesn't steal pane clicks). This is the single biggest UX lever; a 6px-only target feels broken.
- **Cursor:** `cursor: col-resize` on column handles, `row-resize` on row handles. Lock the cursor globally during drag (`.at-resizing { cursor: col-resize; }` on `body`) so it doesn't flicker to text-cursor when the pointer crosses an xterm pane.
- **D27 tokens — NO new colors.** Idle handle: transparent or `--line`. Hover: `--line-strong` (subtle) — matches the existing hover idiom (`#grid-btn:hover { border-color: var(--accent) }` uses accent, but a *resize seam* should be quieter; `--line-strong` is the right weight). Active-drag: `--accent` is acceptable for a brief "armed" cue, consistent with the focus token (`--focus: var(--accent)`). Transition with the existing `--dur-base var(--ease-standard)` (already used on the broadcast outline, styles.css:341). **Do not introduce a hardcoded hex** (the codebase is strict about token-only color — see TERM_THEME sourcing from CSS vars).
- **Hover affordance:** brighten the seam to `--line-strong` on hover + show the resize cursor — gives a clear "this is grabbable" signal without a persistent heavy divider.
- **Keyboard resize / ARIA:** for a11y, give each handle `role="separator"`, `aria-orientation="vertical"|"horizontal"`, `tabindex="0"`, `aria-valuenow/min/max` (the fr percentage). Arrow keys nudge the adjacent fr values by a step (e.g. ±0.05fr) and run the same one-shot refit on keyup. This is a stretch goal — ship mouse/touch first, but reserve the `role="separator"` + `tabindex` so the DOM is a11y-shaped from day one. A "double-click handle → reset that track to equal fr" is a cheap, high-value affordance (reset = `colFr.fill(1)`).

---

## 8. RANKED PITFALLS (highest severity first) — each with concrete mitigation

1. **[HIGH] `resize_pty` storm during drag** (re-entrant SIGWINCH loop). The existing `lastRows/lastCols` guard does NOT stop a monotonic drag sweep. → **Gate `resize_pty` (and ideally `fit()`) to `pointerup`.** Mutate only CSS mid-drag; one refit on release; let the existing guard dedup. (§3)
2. **[HIGH] Drag swallowed / active-pane flipped** by `mount` mousedown + xterm selection. → **`pointerdown`: `preventDefault` + `stopPropagation` + `setPointerCapture`; overlay z-index above panes; `pointer-events:none` overlay except on handle rects.** (§4)
3. **[HIGH] Handles as in-flow grid items** corrupt `ceil(sqrt(n))` auto-flow. → **Absolute overlay, never grid children; measured from pane geometry; rebuilt at end of `relayout()`.** (§2)
4. **[HIGH] Stale fr array after structural change** (cols-sel / pane add-remove / workspace switch) → mis-rendered template. → **On `n`/`cols` change, reset fr arrays (or restore per-workspace) before rebuilding template + handles.** (§2, §6)
5. **[MED] Adding split-grid/Split.js** that doesn't fit (no gutter elements, no rows template, dynamic track count, no build step). → **Hand-roll. No dependency.** (§1)
6. **[MED] Column collapses to unusable width** — `min-height:200px` floors height only, not column width. → **Clamp the drag delta to a px column floor (~160px / ~8 cols).** (§5)
7. **[MED] Handles stranded after the 120ms window-resize debounce** (refit runs, handles don't move). → **Add `repositionHandles()` to the debounced handler; don't reset fr (px-only recompute).** (§6)
7b. **[MED] Grid scroll drifts handles off their seams** — absolute overlay over `#terminal` doesn't scroll with `overflow:auto` grid content; reachable at ≥3 rows (200px min-height each). `relayout()` doesn't fire on scroll. → **Add a rAF-throttled `scroll` listener on `#terminal` → `repositionHandles()` (px-only, fr unchanged).** (§6)
8. **[MED] FitAddon / renderer thrash on rapid resize** (and future WebGL flicker if a GL addon is added). → **Release-only `fit()`; if live, rAF-coalesce `fit()` only. Default DOM renderer is tolerant today.** (§5)
9. **[LOW] Sub-cell letterbox slack** (fr px ≠ whole-cell px). → **Ignore — pane bg = term bg, slack invisible. Measure handles from rendered geometry, not fr math.** (§5)
10. **[LOW] 6px gap is too thin to grab; cursor flicker over xterm.** → **Decoupled ≥8-10px hit area; global `col-resize`/`row-resize` cursor + `user-select:none` during drag.** (§7)
11. **[LOW] No keyboard / ARIA resize.** → **`role="separator"` + `tabindex` + arrow-nudge as a stretch goal; double-click-to-reset as a cheap win.** (§7)

---

## 9. MUST-NOT-SKIP GUARDS (the checklist)

1. **`resize_pty` gated to `pointerup`** — never per-mousemove. The lone hard correctness guard. (§3)
2. **`setPointerCapture` + `preventDefault` + `stopPropagation`** on handle `pointerdown` — or the drag fights xterm/`setActivePane`. (§4)
3. **Handles are an absolute overlay, regenerated at the end of `relayout()`** — never in-flow grid children. (§2)
4. **Reset (or restore-per-workspace) fr arrays whenever `n` or `cols` changes** — stale-length array = broken template. (§2, §6)
5. **Column-width px floor clamp** — `min-height:200px` does not protect column width. (§5)
6. **Add handle reposition to BOTH the 120ms window-resize debounce AND a `scroll` listener on `#terminal`** — the absolute overlay doesn't scroll with the `overflow:auto` grid; without the scroll listener handles drift off-seam the moment the grid scrolls (reachable at ≥3 rows). (§6)
7. **D27: token-only colors** (`--line` / `--line-strong` / `--accent`); no hardcoded hex. (§7)
8. **Pointer Events + `touch-action:none`** for trackpad/touch parity. (§6)

---

## 10. ONE-LINE VERDICT FOR THE IMPL-DESIGN AGENT

**Hand-roll a column-first (rows optional/phase-2) `fr`-array track adjuster: an absolute handle overlay rebuilt in `relayout()`, fr arrays persisted per-workspace and reset on `n`/`cols` change, drag mutates CSS only, ONE `fit()`+`resize_pty` refit on `pointerup` (reusing the existing `lastRows/lastCols` guard), `setPointerCapture`+`stopPropagation` to beat the `mount` mousedown, px-floor clamp for min column width, D27 tokens only. Do NOT add split-grid/Split.js — they assume gutter elements + a static templated track structure this auto-flow grid does not have; the library is more invasive than hand-rolling and does nothing for the refit/relayout integration, which is the actually-hard part.**
