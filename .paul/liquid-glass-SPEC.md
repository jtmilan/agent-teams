# Liquid Glass Skin — Authoritative DESIGN SPEC

**Status:** SHARED CONTRACT. Implementers follow this verbatim.
**Target repo:** `/Users/jeffrymilan/agent-teams-lg`
**Files touched:** `app/src/styles.css` (append one skin block), `app/src/main.js` (2 edits).
**Do NOT touch:** anything else, and never the `nothing` default or any component base rule.

Verified ground truth (line numbers are current at spec time):
- Tokens `:root` — `styles.css:1-88`.
- Skin engine header comment — `styles.css:90-104`. Existing skin blocks: aurora `109-150`, atelier `155-191`, phosphor `195-232`, precision `236-275`. `.skin-tile` helper `281-286`.
- `SKINS` array — `main.js:106`. `computeTermTheme` — `main.js:95-100`. `setSkin` — `main.js:147-177`. Settings skin picker — `main.js:7014-7046` (`SKIN_TILES` array `7023-7029`).

---

## 0. Design intent (one paragraph)

Liquid Glass = **aurora's translucent color-mix surfaces + REAL `backdrop-filter` blur + specular edge lighting + layered depth shadows**, applied to CHROME ONLY. Read aurora (`styles.css:109-150`) first — it is the nearest existing skin: deep indigo base, radial-gradient glows placed BEHIND `#terminal`, translucent `bg-hover`/`selected`, and a lit-up `--glow-accent`. Liquid Glass keeps aurora's palette bones but (a) makes chrome surfaces genuinely see-through with a hardware blur, (b) adds Apple "Liquid Glass" material physics — an adaptive semi-opaque tint, a specular inset top-highlight, a rim/edge light border, and a layered depth shadow — and (c) keeps the terminal 100% opaque and readable. This is a **tinted** glass, never Apple's rejected "clear" glass: the tint is what buys us WCAG-AA over both the OLED base and worst-case content behind a floating panel.

---

## A. GLASS TOKEN ADDITIONS

All tokens below are declared **inside** `html[data-skin="liquid-glass"] { … }` in the `/* == LG:tokens == */` section. They RESTATE the full base token set (like every other skin — copy aurora's set as the starting palette) PLUS the new `--glass-*` and `--lg-*` tokens.

### A.1 Base token set (restate — palette bones from aurora, tuned darker for glass legibility)

```
--bg:#080a12; --panel:#0e1120; --elevated:#151a2e; --overlay:#1b2138;
--line:#2a3150; --line-strong:#3d4778; --hairline-hi:#4a5691;
--fg:#eef2fb; --fg-secondary:#b6c0dc; --muted:#8790ad; --disabled:#5a6280;
--display:#ffffff;
--accent:#5aa0ff; --accent-hover:#7db4ff; --accent-strong:#3d84f0; --on-accent:#04122b;
--accent-subtle:rgba(90,160,255,0.16);
--brand-1:#5aa0ff; --brand-2:#9d7bff; --brand-3:#57e0d0;
--grad-brand:linear-gradient(135deg,var(--brand-1) 0%,var(--brand-2) 100%);
--grad-brand-tri:linear-gradient(120deg,var(--brand-1) 0%,var(--brand-2) 52%,var(--brand-3) 100%);
--grad-brand-soft:linear-gradient(135deg,color-mix(in srgb,var(--brand-1) 22%,transparent),color-mix(in srgb,var(--brand-2) 18%,transparent));
--on-brand:#ffffff;
--glow-accent:0 0 0 1px color-mix(in srgb,var(--brand-1) 40%,transparent),0 8px 30px -8px color-mix(in srgb,var(--brand-2) 55%,transparent),inset 0 1px 0 rgba(255,255,255,.22);
--need:#f2b13d; --need-strong:#ffc766; --on-attention:#1a1205;
--success:#43d99b; --danger:#ff6b6b; --warning:#f2b13d; --info:#5aa0ff;
--bg-hover:rgba(70,86,140,.34); --selected:rgba(157,123,255,.16);
--attention-bg:rgba(242,177,61,.12); --attention-bg-hover:rgba(242,177,61,.18);
--scrim:rgba(6,8,16,.55);   /* lower alpha than nothing — the glass modal blur carries separation */
--focus:var(--display);
--font-ui:-apple-system,"SF Pro Text","Inter",system-ui,sans-serif;
--font-mono:"JetBrains Mono","SF Mono",Menlo,Monaco,monospace;
--font-display:"Sora",-apple-system,system-ui,sans-serif;
--fw-regular:400; --fw-medium:500; --fw-semibold:600;
```

**`--bg` stays near-black (`#080a12`).** This is the terminal background (`computeTermTheme` reads `--bg`). Keeping it near-black keeps the terminal opaque and readable; do NOT set `--bg` to a translucent or light value. The glass never uses `--bg` as its own fill — glass surfaces use the `--glass-*` tint tokens below.

### A.2 New `--glass-*` / `--lg-*` tokens (the material)

TINT FILLS — per surface tier. rgba over the OLED base, alphas chosen so text tokens (`--fg #eef2fb`, `--fg-secondary #b6c0dc`) and borders clear WCAG-AA even when worst-case bright content sits behind a floating panel:

```
/* Tint fills (tokenizable — used in `background`, NOT inside backdrop-filter) */
--glass-chrome:  rgba(18,23,42,0.72);   /* rail, topbar, pane-head, dock — docked chrome, high tint */
--glass-elevated:rgba(24,30,54,0.76);   /* menus, toast, HUD, dock cards — small floaters */
--glass-modal:   rgba(20,26,48,0.82);   /* modal-card, wizard — highest tint (floats over ANY content) */
--glass-overlay: rgba(12,16,30,0.86);   /* board/graph/diff full-surface overlays — near-opaque, cover the terminal */
--glass-input:   rgba(9,12,24,0.66);    /* inset fields (inputs, bc-input) — darker well */

/* Edge / specular lighting (tokenizable) */
--glass-rim:        rgba(255,255,255,0.14);  /* base border color for glass edges */
--glass-rim-strong: rgba(255,255,255,0.22);  /* top/hover edge */
--glass-specular:   rgba(255,255,255,0.28);  /* inset top-highlight line */
--glass-specular-soft: rgba(255,255,255,0.10);
--glass-inner-shade: rgba(0,0,0,0.30);       /* inset bottom shade — gives thickness */

/* Depth shadow ladder (tokenizable) — each = rim light + specular inset + drop shadow */
--glass-shadow-chrome: inset 0 1px 0 var(--glass-specular-soft), 0 1px 0 rgba(0,0,0,.35);
--glass-shadow-float:  inset 0 1px 0 var(--glass-specular), inset 0 -1px 0 var(--glass-inner-shade),
                       0 12px 34px -12px rgba(0,0,0,.66), 0 2px 8px -4px rgba(0,0,0,.5);
--glass-shadow-modal:  inset 0 1px 0 var(--glass-specular), inset 0 -1px 0 var(--glass-inner-shade),
                       0 28px 70px -18px rgba(0,0,0,.72), 0 6px 20px -10px rgba(0,0,0,.55);

/* Base-sheet shadow tokens (override so component base rules that read them get glass depth) */
--shadow-modal: var(--glass-shadow-modal);
--shadow-toast: var(--glass-shadow-float);
```

**HARD-CODED-LITERAL-ONLY values (WebKit constraint — see §C fallbacks & constraint #3):**
The blur/saturate radii passed to `-webkit-backdrop-filter` / `backdrop-filter` **must be literals**, never `var()`. WebKit ignores CSS custom properties inside `-webkit-backdrop-filter`. Do NOT create a `--glass-blur` token and reference it in a filter — it will silently no-op in WKWebView. The three approved literal recipes (use these exact strings; pick per tier):

```
Chrome tier (docked rail/topbar/pane-head/dock):   blur(20px) saturate(180%)
Float tier (menus/toast/HUD/modal/wizard):         blur(28px) saturate(200%)
Overlay tier (board/graph/diff — cover terminal):  blur(16px) saturate(160%)
```

Every blurred surface writes BOTH properties, literals only:
```
-webkit-backdrop-filter: blur(28px) saturate(200%);
        backdrop-filter: blur(28px) saturate(200%);
```

### A.3 WCAG-AA note (constraint #4)
- Body text `--fg #eef2fb` on `--glass-modal` composited over `#080a12` ≈ contrast > 12:1. Over worst-case bright content behind the panel, the 0.82 modal tint floor keeps effective luminance low enough that `--fg` clears 4.5:1 and `--fg-secondary #b6c0dc` clears 4.5:1 for normal text. `--muted #8790ad` is used ONLY for ≥small-caps mono labels (large-text 3:1) — keep it off body copy.
- Chrome tier tint floor 0.72 is the minimum; do not lower any alpha. If an implementer wants MORE transparency for aesthetics, they must re-verify AA — default answer is no.
- Borders use `--glass-rim*` (white with alpha) so edges stay visible over both dark and bright backdrops.

---

## B. PER-SURFACE TREATMENT TABLE

Rules go in the sections named in §C. Every selector below is **prefixed** `html[data-skin="liquid-glass"]`. Cited line ranges are where the surface's BASE rule lives (implementers layer on top; the skin block sits after line ~275 in the skins region OR appended at end — see §C.0).

### B.1 CHROME (section `/* == LG:chrome == */`)

| Surface | Selector(s) to target | Base @ | Glass recipe |
|---|---|---|---|
| Left rail | `#rail` | `306-309` / skin dup `1691` | `background:var(--glass-chrome)` + chrome-tier blur (both props, literals) + `border-right:1px solid var(--glass-rim)` + `box-shadow:var(--glass-shadow-chrome)`. Add `isolation:isolate`. |
| Rail headers | `#rail-head`, `#ws-head`, `#sched-head` | `310-318`,`332-340`,`422-430` | Sticky headers sit ON the rail glass → keep them transparent (`background:transparent`) so the rail blur shows through; strengthen bottom border to `var(--glass-rim)`. Do NOT double-blur (no glass-in-glass). |
| Queue rows | `.qrow` | `383-410` / skin dup `1732` | Idle: `background:var(--glass-input)` NO blur (rows are inside rail blur; glass-in-glass banned). `.qrow.active`: `background:color-mix(in srgb,var(--glass-elevated) 100%,transparent)` + `border-color:var(--glass-rim-strong)` + keep accent left-tick. `.qrow.needs`: keep `--need` border. `:hover`: `border-color:var(--glass-rim-strong)`. |
| Workspace rows | `.wsrow` + `.wsrow.active` | `352-382` | Same treatment as `.qrow` — NO blur, tint fill on active via `--glass-elevated`, rim border. |
| Topbar | `#topbar` | `461-468` / skin dup `1768` | `background:var(--glass-chrome)` + chrome-tier blur (both props) + `border-bottom:1px solid var(--glass-rim)` + `box-shadow:var(--glass-shadow-chrome)`. `isolation:isolate`. |
| Topbar buttons | `.topbar-actions .tbtn`, `.tbtn-primary`, `#grid-btn`, `#close-btn`, `.topbar-sel` | `472-488`,`2160-2199`,`2652-2695` | Buttons live ON topbar glass → NO own blur. Give them `background:var(--glass-input)` (subtle well) + `border-color:var(--glass-rim)`; `:hover` → `border-color:var(--glass-rim-strong)`. `.tbtn-primary` keeps its solid `--display` fill (it's the one opaque CTA — do not glass it). |
| Pane head (grid) | `#terminal.grid .pane-head`, `.pane-head` | `491`,`499-503` / skin dup `1812-1818` | `background:var(--glass-chrome)` + chrome-tier blur (both props) + `border-bottom:1px solid var(--glass-rim)`. This strip is chrome, NOT terminal — glass allowed. `isolation:isolate` on `.pane-head`. **Do not** blur `#terminal.grid .term-pane` itself (that wraps the canvas). |
| Pane state ticks | `.pane-head[data-state="…"] .ph-id::before` | `3876-3889` | No change to color mapping. Optionally add a soft glow to `working`/`needs-input` tick via `box-shadow:0 0 6px` of the tick color. Keep the existing pulse + reduced-motion guard. |
| Bridge dock | `#bridge-dock`, `#bc-head`, `#bc-composer` | `1598-1605`,`1633` / skin dup `1890-1895` | `#bridge-dock`: `background:var(--glass-chrome)` + chrome-tier blur (both props) + `border-left:1px solid var(--glass-rim)` + `box-shadow:var(--glass-shadow-chrome)` + `isolation:isolate`. `#bc-head`/`#bc-composer`: transparent, border → `var(--glass-rim)`. |
| Dock bubbles/cards | `.bc-turn.bridge`, `.bc-card` | `1614`,`1620` / skin dup `1892-1895` | These sit INSIDE dock glass → NO blur. `.bc-turn.bridge`/`.bc-card`: `background:var(--glass-input)` + `border:1px solid var(--glass-rim)` + `border-radius:var(--r-3)`. `.bc-turn.you`: keep solid `--accent` fill. |
| Dock input | `#bc-input` | `1636-1640` | `background:var(--glass-input)` + `border-color:var(--glass-rim)`; `:focus` → `border-color:var(--accent)`. NO blur. |

### B.2 OVERLAYS (section `/* == LG:overlays == */`)

| Surface | Selector(s) | Base @ | Glass recipe |
|---|---|---|---|
| Modal scrim | `#modal, #bridge, #delegate, #speak, #flywheel, #history, #loops` | `546-551` | These are the full-viewport scrim wrappers. Optionally add a light scrim blur: `backdrop-filter:blur(6px)` + `-webkit-…` (both literals) so the terminal behind softens. Keep `background:var(--scrim)` (already lowered alpha in tokens). This is the ONE place blur-behind-a-scrim is OK (single layer, static content). |
| Modal card | `.modal-card` (shared by all above + `#bridge`,`#delegate`,`#flywheel`,`#speak`) | `552-560` / skin dup `1840-1846` | THE hero glass. `background:var(--glass-modal)` + float-tier blur `blur(28px) saturate(200%)` (both props, literals) + `border:1px solid var(--glass-rim-strong)` + `border-top-color:var(--glass-specular)` (rim/specular edge) + `box-shadow:var(--glass-shadow-modal)` + `isolation:isolate`. Card entrance animation (`card-in`, base `1053`) is untouched. |
| Modal fields | `.modal-card input, .modal-card select, .modal-card textarea` | `566-572` | `background:var(--glass-input)` + `border-color:var(--glass-rim)`; `:focus` border → `var(--accent)`. NO blur (inside modal glass). |
| Board overlay | `#board-overlay`, `.board-col` | `1154-1158`,`1176-1180` / skin dup `1872` | `#board-overlay`: **overlay-tier** — `background:var(--glass-overlay)` + `blur(16px) saturate(160%)` (both props) + `isolation:isolate`. It covers the terminal (z-index 5) so near-opaque tint is correct. `.board-col`: NO blur, `background:var(--glass-input)` + `border:1px solid var(--glass-rim)`. `.board-head` border → `var(--glass-rim)`. |
| Graph overlay | `#graph-overlay`, `.graph-body` | `1219-1224`,`1246-1248` | Same as board: `#graph-overlay` overlay-tier glass. `.graph-body` stays a plain `background:var(--glass-overlay)`/dark canvas — the graph render needs a stable dark bg, NO blur under the SVG/canvas. |
| Diff overlay | `#diff-overlay`, `.diff-files`, `.diff-file-chip` | `1273-1289` / skin dup `1899` | `#diff-overlay` overlay-tier glass. `.diff-files` toolbar: transparent-ish `background:var(--glass-chrome)` NO extra blur, border → `var(--glass-rim)`. `.diff-file-chip`: `background:var(--glass-input)` + rim border. Diff BODY/code area stays OPAQUE dark (readability — treat like terminal content: no glass on the code pane). |
| Wizard | `#wizard`, `#wizard .modal-card.wiz-card` | `1341-1356` / skin dup `1854` | Scrim `#wizard`: same optional 6px scrim blur as modal wrappers. `.wiz-card` inherits `.modal-card` glass automatically (float-tier) — just keep its width/height overrides. No new blur needed beyond `.modal-card`'s. |
| Pane menu | `.ph-menu` | `2010-2016` | `background:var(--glass-elevated)` + float-tier blur `blur(28px) saturate(200%)` (both props) + `border:1px solid var(--glass-rim-strong)` + `border-top-color:var(--glass-specular)` + `box-shadow:var(--glass-shadow-float)` (base already reads `--shadow-modal`, overridden in tokens) + `isolation:isolate`. |
| Topbar More menu | `#topbar-more-menu` | reuses `.ph-menu` (`2200` note) | Inherits `.ph-menu` glass automatically — NO separate rule needed. Verify visually. |
| Toast | `#toast` | `771-778` | `background:var(--glass-elevated)` + float-tier blur (both props) + `border:1px solid var(--glass-rim)` + `border-top-color:var(--glass-specular)` + `box-shadow:var(--glass-shadow-float)` (base reads `--shadow-toast`, overridden). `isolation:isolate`. |
| Delegate HUD | `.dl-hud` | `2297-2306` | `background:var(--glass-elevated)` + float-tier blur (both props) + `border:1px solid var(--glass-rim)` + `border-top-color:var(--glass-specular)` + `box-shadow:var(--glass-shadow-float)`. `.dl-hud-fill` progress bar keeps `--accent`. `isolation:isolate`. |

### B.3 OPAQUE — NO GLASS EVER (constraint #2, list explicitly in section `/* == LG:chrome ==*/` header comment)

These stay fully opaque. **Never** put `backdrop-filter`, `-webkit-backdrop-filter`, or a translucent `background` on:
- `#terminal` (`489`) — the terminal viewport.
- `.term-pane` (`490`) and `#terminal.grid .term-pane` (`495-498`) — the pane wrapper that holds the xterm canvas; its `background:var(--bg)` (near-black) is load-bearing for text contrast.
- `.pane-term` (`492`) — the xterm mount.
- The xterm `<canvas>`/rows themselves (rendered by xterm, not CSS-reachable — do not attempt).
- The diff CODE body and `.graph-body` render canvas (see B.2 — dark opaque, no blur under render surfaces).

DO NOT add an aurora-style radial-glow `#terminal::before`. Liquid Glass keeps the terminal a clean opaque instrument; the glass drama lives entirely in chrome. (If a subtle behind-chrome ambiance is wanted, it goes on `body`/`#app`, never on `#terminal`.)

---

## C. SKIN BLOCK STRUCTURE (collision-free section ownership)

### C.0 Placement
Append ONE block: `html[data-skin="liquid-glass"] { … }` plus its scoped flourish/fallback rules. Put it in the skins region **after the `precision` block and before the `.skin-tile` helper** (i.e., insert at ~`styles.css:276`, shifting `.skin-tile` down) OR append at end of file — implementers agree on ONE location in the kickoff. Recommended: right after `precision` (keeps all skins contiguous). The `:root`-scoped token restatement goes in the `{ … }` selector body; the per-surface + flourish + fallback rules are SEPARATE `html[data-skin="liquid-glass"] <selector>` rules following it (exactly how aurora/phosphor place their flourish rules outside the token block).

### C.1 Section order (comment-delimited — each implementer owns exactly one)

```
/* ================= LIQUID GLASS SKIN ================= */

/* == LG:tokens == */
html[data-skin="liquid-glass"] {
  /* §A.1 full base token restatement + §A.2 --glass-*/--lg-* + --shadow-* overrides */
}

/* == LG:chrome (rail/topbar/pane-head/dock) == */
/* §B.1 rules. Header comment lists the B.3 OPAQUE exclusions. */

/* == LG:overlays (modals/board/graph/diff/wizard/menus/toast/hud) == */
/* §B.2 rules. */

/* == LG:polish (specular/depth/motion) == */
/* Cross-cutting finish: ::before specular highlight pseudo-elements if used,
   hover lift transitions, focus-ring tuning, the optional tick glow.
   Any WAAPI-free CSS lensing/sheen animation lives here (must be motion-guarded in fallbacks). */

/* == LG:fallbacks (reduced-transparency/@supports/reduced-motion) == */
/* §D fallback blocks. */
```

### C.2 What belongs where (ownership map)
- **LG:tokens** — ONLY the token declarations (§A). Nobody else declares tokens. One owner.
- **LG:chrome** — every rule in §B.1. Owner must also write the B.3 exclusion header comment.
- **LG:overlays** — every rule in §B.2.
- **LG:polish** — specular pseudo-elements, hover-lift, sheen. NO surface backgrounds (those belong to chrome/overlays). If polish needs a `::before`, scope it to the specific surface and set `pointer-events:none`.
- **LG:fallbacks** — §D. The `@media`/`@supports` blocks. This owner is the LAST merge and re-verifies AA.

Each section is contiguous and non-overlapping; two implementers editing different sections never touch the same lines.

---

## D. FALLBACKS (constraint #5) — belongs in `/* == LG:fallbacks == */`

All three are REQUIRED. Scope every selector `html[data-skin="liquid-glass"]`.

### D.1 Reduced transparency → near-opaque, blur off
```
@media (prefers-reduced-transparency: reduce) {
  html[data-skin="liquid-glass"] #rail,
  html[data-skin="liquid-glass"] #topbar,
  html[data-skin="liquid-glass"] .pane-head,
  html[data-skin="liquid-glass"] #bridge-dock,
  html[data-skin="liquid-glass"] .modal-card,
  html[data-skin="liquid-glass"] .ph-menu,
  html[data-skin="liquid-glass"] #toast,
  html[data-skin="liquid-glass"] .dl-hud,
  html[data-skin="liquid-glass"] #board-overlay,
  html[data-skin="liquid-glass"] #graph-overlay,
  html[data-skin="liquid-glass"] #diff-overlay {
    -webkit-backdrop-filter: none !important;
            backdrop-filter: none !important;
    background: #12172a !important;   /* near-opaque chrome */
  }
  html[data-skin="liquid-glass"] .modal-card { background: #171d33 !important; }
  html[data-skin="liquid-glass"] #board-overlay,
  html[data-skin="liquid-glass"] #graph-overlay,
  html[data-skin="liquid-glass"] #diff-overlay { background: #0c1120 !important; }
}
```

### D.2 No backdrop-filter support → opaque surfaces
```
@supports not ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))) {
  /* same selector list as D.1 → opaque `background` fallbacks, no filter. */
}
```
(WKWebView supports `-webkit-backdrop-filter`, so this branch mainly guards non-WebKit/`?skin=` testing in other browsers and older engines. Reuse D.1's opaque values.)

### D.3 Reduced motion → kill any lensing/sheen animation
```
@media (prefers-reduced-motion: reduce) {
  html[data-skin="liquid-glass"] * { /* any LG:polish sheen/lens keyframes */ animation: none !important; }
}
```
The app already guards existing keyframes globally; this only needs to cover NEW LG:polish animations. Do NOT animate `backdrop-filter` radius under any circumstance (constraint #6).

### D.4 Perf rules (constraint #6) — enforced across all sections
- **Cap simultaneous blur layers.** Blurred surfaces: rail, topbar, pane-head(s), dock, modal-card, ph-menu, toast, dl-hud, board/graph/diff overlays. In practice ≤4 are visible at once (rail+topbar+dock+one pane-head; or one modal over rail+topbar). Do NOT add blur to list rows, chips, buttons, cards — they sit inside an already-blurred parent (glass-in-glass banned).
- **No glass over animating content.** Never blur a surface whose backdrop is mid-animation (the terminal repaints constantly → that's the #1 reason the terminal is excluded).
- `isolation:isolate` on every top-level glass surface (rail, topbar, pane-head, dock, modal-card, ph-menu, toast, dl-hud, each overlay) — listed in §B. Add `contain:paint` where a surface has no overflowing children (toast, dl-hud, ph-menu).
- Prefer a static specular `::before` (opacity/transform only) over animating filters.

---

## E. main.js + SETTINGS CHANGES (exact)

### E.1 SKINS array — `main.js:106`
Add `"liquid-glass"` to the end:
```
const SKINS = ["nothing", "aurora", "atelier", "phosphor", "precision", "liquid-glass"];
```
This automatically enables `?skin=liquid-glass`, localStorage persistence, `resolveBootSkin`, `applySkinAttr`, and `setSkin` — all key off `SKINS`/`isValidSkin`. No other logic change needed there.

### E.2 Settings skin tile — `main.js:7023-7029` (`SKIN_TILES` array)
Add the display tuple:
```
const SKIN_TILES = [
  ["nothing", "Nothing"],
  ["aurora", "Aurora"],
  ["atelier", "Atelier"],
  ["phosphor", "Phosphor"],
  ["precision", "Precision"],
  ["liquid-glass", "Liquid Glass"],
];
```
The existing loop (`7031-7044`) builds the `.count-tile.skin-tile` button + wires `setSkin` + repaints the active marker — no further JS needed for basic function.

### E.3 Preview swatch (recommended, small)
The `.skin-tile .skin-swatch` helper (`styles.css:281-286`) reads `--swatch` (falls back to `--accent`) but the current loop (`7032-7036`) only sets `tile.textContent` — no swatch child is created. To show a per-skin accent dot, extend the loop to prepend a swatch span and set `--swatch` per skin. Minimal, additive; if implementers want to keep the JS change to the single-line `SKINS`+`SKIN_TILES` edits, the swatch is OPTIONAL and the tile still works (text-only). If added: liquid-glass swatch = `#5aa0ff` (its `--accent`). Set via `span.style.setProperty("--swatch", …)` from a small map, or `background: linear-gradient(135deg,#5aa0ff,#9d7bff)` to hint the glass gradient. Keep this change inside the existing loop; do not restructure `buildSettings`.

### E.4 computeTermTheme — NO CHANGE
`computeTermTheme` (`main.js:95-100`) reads `--bg`/`--fg`. Liquid Glass keeps `--bg:#080a12` (near-black) and `--fg:#eef2fb` — both opaque, high-contrast → the terminal stays readable and opaque with ZERO change to `computeTermTheme`. The live re-theme path in `setSkin` (`154-176`) already re-reads these on switch. **Explicitly: do not set `--bg` to a translucent/light value** (would blank/wash the terminal). This satisfies constraint #2 at the token level.

---

## F. ACCEPTANCE CRITERIA (how we verify)

1. **JS parses:** `node --check /Users/jeffrymilan/agent-teams-lg/app/src/main.js` exits 0.
2. **CSS sanity:** every `-webkit-backdrop-filter`/`backdrop-filter` in the LG block uses a LITERAL radius (grep the block for `backdrop-filter:\s*[^;]*var(` → must return ZERO matches). Every blurred surface has BOTH the `-webkit-` and unprefixed property (paired count matches).
3. **Renders in layout-audit harness:** load `?skin=liquid-glass`; the app paints with glass chrome, no console errors, **no overflow / no window-level horizontal scrollbar** at the standard audit widths. Rail/topbar/dock/modal show visible blur; pane-heads show glass; terminal shows opaque near-black.
4. **Terminal opaque:** confirm `#terminal`, `.term-pane`, `.pane-term` have NO `backdrop-filter` and no translucent background in computed styles under this skin. Text renders crisp on near-black.
5. **WCAG-AA spot-checks:** `--fg` on `.modal-card` glass ≥ 4.5:1; `--fg-secondary` body ≥ 4.5:1; mono labels (`--muted`) ≥ 3:1. Verify a modal floating over a bright terminal region still passes (the 0.82 modal tint floor holds).
6. **Reduced-transparency fallback:** with `prefers-reduced-transparency: reduce`, all listed surfaces go near-opaque, `backdrop-filter:none`, still AA. Same for the `@supports not(...)` branch in a non-WebKit browser.
7. **Reduced-motion:** with `prefers-reduced-motion: reduce`, any LG:polish sheen/lens animation is off; existing pulses already guarded.
8. **`nothing` default byte-unchanged:** `git diff` shows ONLY (a) the appended `html[data-skin="liquid-glass"]` region in `styles.css`, (b) the `SKINS` line, (c) the `SKIN_TILES` array (+ optional swatch loop lines) in `main.js`. No edit to `:root`, to any component base rule, or to the other four skin blocks. Diff each hunk to confirm additive-only.
9. **Live skin switch:** open Settings → click Liquid Glass → chrome re-skins to glass live, terminals re-theme (via existing `setSkin` path) and stay opaque; switching back to Nothing restores OLED black with no residue.

---

## G. Implementer kickoff checklist
1. Agree ONE insertion point for the block (recommend after `precision`, ~`styles.css:276`).
2. Token owner writes `/* == LG:tokens == */` FIRST (everyone depends on `--glass-*`).
3. Chrome + overlays owners work in parallel (disjoint sections).
4. Polish owner layers after chrome/overlays land.
5. Fallbacks owner merges LAST and runs §F acceptance.
6. main.js edits (§E.1/E.2, optional E.3) are a separate tiny patch — one owner.
