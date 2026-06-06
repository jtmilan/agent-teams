# 10-01 — Queue rail motion (keyed reconcile + FLIP + two-phase exit)

**Phase:** 10 UI aesthetics (first concrete slice of the 4-step aesthetics arc — taste-design → design-md → ui-ux-pro-max → anime.js; this slice = the queue-motion subset of steps 3+4).
**Base:** main `09fdf59` (v0.5.0). Worktree `~/Personal/agent-teams-queuemotion-wt`, branch `feat/queue-motion`.
**Inputs:** scout recon `bridge/2026-06-06-080708/final.md` (PASS, but mapped stale wip `4bd3e18` — specifics re-anchored on main by the verify agent); prototype `prototype/ui-aesthetics-demo.html` + README (the proven portable technique).

## Objective

Upgrade the signature "who needs you" `#queue` rail from today's hard 1-second `ul.replaceChildren()` snap to smooth **enter / exit / reorder** motion — WITHOUT changing what the queue means (Rust-owned rank, amber `--need` signal, `.qrow` shape, click→setActive). Aesthetic-only; zero behavioral/data change.

## The change (renderRail, main.js:576)

Replace the full-rebuild loop with a **keyed reconcile**:
- `nodeById: Map<paneId, <li>>` — the keys renderRail lacks today.
- Each render: build the SAME `rows = [...queue, ...extra]` set (ranked queue ∪ synthetic "starting" rows — do NOT drop extras), then:
  1. **MEASURE** first `getBoundingClientRect().top` of persisting nodes.
  2. **MUTATE:** exits (id gone) → two-phase `.closing` (pin out of flow + fade, remove in onComplete + delete from map); reused (id stays) → `updateRow()` in place (re-apply `.needs`/`.active`, `►` mark, qmeta — so a flip-to-needs lights amber); new (id added) → build + `.entering`; `insertBefore` to match `nextIds` order.
  3. **MEASURE** last; **INVERT** (`translateY(old-new)`, no transition) + **PLAY** to 0 (FLIP).
- Empty-state row preserved (`"No agents yet — ⌘N to start one."`).
- `li.onclick = () => setActive(r.id)` preserved.

## Acceptance criteria

- **AC1** New "needs you" pane → row ENTERS (fade+slide, staggered); resolved pane → row EXITS (two-phase fade, no layout yank); rank change → survivors FLIP to new slot (DOM nodes reused, not rebuilt).
- **AC2** A same-data render (1s poll with no change) and an active-only render (click→setActive) produce ZERO motion — only the `.active` class swaps. (Idempotent reconcile; the hard one.)
- **AC3** amber `--need` stays load-bearing — `.needs`/`.mark` re-applied every tick; flip-to-needs pulses `--need`. Never decorated away.
- **AC4** Ranking stays Rust-owned — render consumes `list_queue` order as-is; no client re-rank/sort.
- **AC5** `prefers-reduced-motion: reduce` → reconcile still runs (correct final DOM) but INSTANT — no FLIP/fade/pulse. Mirrored via `matchMedia`.
- **AC6** No node leak — exited ids removed from `nodeById`; all other renderRail callers still correct.
- **AC7** Other rail callers unaffected (renderWorkspaces/Scheduler/Board are separate renderers; out of scope but must not regress).
- **AC8** Gates: `node --check` clean; vitest unaffected (+ a pure reconcile-plan unit test if a clean seam exists); app builds; operator GUI-verify.

## Tasks

1. Vendor the animation: decide anime.js (vendor UMD under `app/src/vendor/`, the established pattern) vs Web Animations API (zero-dep, built-in) — pick per the figure-out agents' rec (lean WAAPI if it covers FLIP+fade+stagger with no dep; else vendor anime.js + `matchMedia` reduced-motion mirror).
2. `styles.css`: `#queue { position: relative }` (so `.closing` absolute pin resolves against the rail) + `.qrow.entering` / `.qrow.closing` rules.
3. `main.js renderRail`: keyed reconcile + FLIP + two-phase exit + `updateRow()` + enter; idempotent on same-data/active-only.
4. (if anime.js) `index.html`: `<script src="vendor/anime…">` + confirm no CSP block.
5. Tests + build + install → operator GUI-verify.

## Risks

- **R1 (highest):** renderRail called synchronously on click/setActive → motion-on-click. Mitigate: reconcile only animates insert/remove/move; same-order render = class swap only (AC2). Enumerate ALL renderRail callers first.
- **R2:** node leak / stale nodeById across whole-workspace close. Mitigate: prune on exit + on empty.
- **R3:** FLIP jank with `overflow-y:auto` scroll on #queue. Mitigate: pin exits out of flow (not collapse); test with a scrolled rail.
- **R4:** Tauri CSP blocks an external/inline script (if anime.js). Mitigate: vendor local + verify CSP; WAAPI sidesteps entirely.

## Loop
PLAN ✓ → APPLY ✓ → UNIFY ✓  (operator GUI-verified 2026-06-06; `10-01-SUMMARY.md`; D61; PR #118)
