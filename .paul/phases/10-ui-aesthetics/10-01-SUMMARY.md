# 10-01 — Queue rail motion — SUMMARY

**Loop:** PLAN ✓ APPLY ✓ UNIFY ✓ · **D61** · base main `09fdf59` (v0.5.0) · branch `feat/queue-motion`.

## What was built

The signature "who needs you" `#queue` rail upgraded from a hard 1-second `ul.replaceChildren()` snap to smooth **enter / exit / reorder** motion. Aesthetic-only — no data/behavior change; ranking stays Rust-owned; amber `--need` stays load-bearing.

- **NEW `app/src/rail-core.js`** — PURE reconcile core (`reconcilePlan(prevIds, nextRows)` → `{enter,exit,reuse,move,nextIds}`, `railMeta(r)`); the wizard-core/presets-style testable split. **+ `rail-core.test.js` (10 tests).**
- **`main.js renderRail`** — keyed `nodeById` reconcile (reuse/insert/remove/move only what changed) + **FLIP** (measure→mutate→remeasure→invert→play via WAAPI `el.animate`) + two-phase **`.closing`** exit (pin out of flow → fade → remove, because `.hidden` is `display:none !important`) + staggered **enter** + one-shot amber **pulse** on flip-to-needs. **Resurrect guard** for re-enter-mid-exit. **Reduced-motion gate** (`matchMedia`): reconciles to the SAME final DOM, instant.
- **`styles.css`** — `#queue { position: relative }` (so `.closing` absolute pins to the rail) + `.qrow.closing` + `@keyframes need-pulse` / `.qrow.needs.pulse` (token-faithful via `color-mix(var(--need))`).

## Decisions

- **WAAPI, not anime.js** — zero-dependency, no vendoring, CSP-clean (`tauri.conf csp:null`). The 4-step scout plan named anime.js; for THIS slice the built-in API covers fade+FLIP+stagger at zero marginal cost. (D61)
- **Motion gated by the FLIP `dy<0.5` check, not caller discipline** — a no-change tick or an active-only change produces ZERO motion even if a stray synchronous `renderRail` caller exists. Robust by construction.
- **`wasNeeds` read BEFORE `updateRow`** re-applies `.needs` → no per-tick amber strobe.
- **No `fill:'forwards'` on FLIP/ENTER** — they end at natural layout; holding the animated value would corrupt the next tick's `getBoundingClientRect` (drift). EXIT keeps `fill:'forwards'` (node removed `onfinish`).

## Acceptance criteria

AC1 enter/exit/reorder motion ✓ (GUI-verified) · AC2 idempotent no-motion tick ✓ (FLIP dy-gate + unit test) · AC3 amber pulse load-bearing ✓ · AC4 Rust-owned rank, no client re-rank ✓ · AC5 reduced-motion = same DOM, instant ✓ · AC6 no node leak (exit prunes `nodeById`; resurrect guard) ✓ · AC7 other renderers unaffected ✓ · AC8 gates ✓.

## Verification

- `node --check` clean; **vitest 66** (presets 19 · wizard-core 37 · **rail-core 10 new**).
- **NOTE (honest):** vitest proves the **set-math ONLY** (which ids enter/exit/move + the meta string). The motion itself — FLIP geometry, fades, pulse, reduced-motion — is **GUI-verified only**. The prototype's proven run was anime.js; the shipped path is a WAAPI reimplementation. **Operator GUI-verified 2026-06-06** ("queue motion verified") in the packaged `/Applications` build (enter/exit/reorder + amber pulse + reduced-motion instant path).

## Process notes / lessons

- Two deep scout agents researched (`bridge/2026-06-06-080708`) — valid recon but mapped the **stale wip `4bd3e18`**; specifics (line counts/locations) re-anchored on main before building. Two more deep agents speced the reconcile + the animation/CSP. A standalone prototype (`prototype/ui-aesthetics-demo.html`) proved the technique first.
- **Worktree-cwd-trap bit the deploy:** `bash "$WT/scripts/install-app.sh"` by absolute path WITHOUT `cd`-ing into the worktree built the **cwd (main checkout, wip) tree** instead — dev-source pointer revealed it. Fix: `cd "$WT" && bash scripts/install-app.sh --build`. [[worktree-cwd-trap]]

## Deferred / out of scope

- Same keyed-reconcile pattern applies to `#workspaces` / `#scheduler` / the board — left for later slices.
- The broader 4-step aesthetics arc (taste-design, `DESIGN.md` formalization, ui-ux-pro-max) remains; this was the queue-motion subset.
