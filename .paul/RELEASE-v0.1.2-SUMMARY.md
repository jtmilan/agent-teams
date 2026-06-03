# Release v0.1.2 — first-class UI + Bridge fan-in

**Status:** 🚢 **RELEASED 2026-06-03** — tag `v0.1.2`, arm64 `.dmg` on the GitHub Release (Latest). Cut from main HEAD `4370265` (merge #8). PRs #6 (design system) + #7 (D/E/F + bump) + #8 (Bridge fan-in) all merged.
**Theme:** first-class visual polish of the desktop UI **plus** the Bridge round-trip (fan-in). Patch bump 0.1.1 → 0.1.2 (#8 fan-in folded in at release time rather than a separate v0.1.3).

**Verification basis:** Rust workspace builds clean (release profile, 37s); app crate tests 6 pass; `node --check` OK; Bridge fan-in synth proven end-to-end vs real claude. Interactive GUI items (entrance animations, error/needs-human dots, full fan-in round-trip incl. agents writing their files) are behavioral/temporal — verified by the user at release, not by the headless gate.

> Version choice: **0.1.2 (patch)** follows the project's v0.1.0→v0.1.1 cadence and reflects "polish, no new feature." The combined visual overhaul is large, so **v0.2.0 (minor) is a defensible alternative** — decide at release time; if chosen, re-bump the 3 app manifests before tagging.

## What ships (two PRs bundled)

### PR #6 — `feat/agent-teams-ui-aesthetics` (design system)
- Centralized **CSS design-token system**: surfaces (base/panel/elevated/overlay) + elevation ladder & shadows, border/text/accent ramps, semantic colors (success/need/danger/warning/info), 4pt spacing, radius scale, type scale + line-heights, motion tokens.
- **Accessibility**: 2 computed WCAG-AA fixes (`--muted` 4.21→5.9:1; dark ink on accent buttons 3.22→6.9:1); global `:focus-visible` ring; `prefers-reduced-motion`.
- **Icons**: inline Lucide SVG sprite replacing color emoji; crosshair for Bridge.
- **State language**: `WS_PALETTE` → identity-only ramp (workspace dot can't be mistaken for status); active-row accent bar; queue height priority; mono ID labels.
- Bridge feature (Plan 04-03) absorbed into the new tokenized/iconified style.

### PR #7 — `feat/agent-teams-ui-polish` (held lanes D/E/F)
- **D** — `renderRail` "all clear" empty-state when no agents; `renderWorkspaces` dot now shows **error → red** (precedence: dormant→muted, needs→amber, error→red, else identity).
- **E** — CSS **entrance animations** (overlay fade, card rise, browser-pane slide) that replay on display-flip. Entrance-only (`.hidden` removes the element instantly, so exit can't animate); killed under reduced-motion.
- **F** — xterm terminal theme + font now read from CSS tokens (`--bg`/`--fg`/`--font-mono`) at boot, so the terminal surface can't drift from the design tokens.

### PR #8 — `feat/agent-teams-bridge-fanin` (Bridge round-trip)
- **Fan-in** — the Bridge was fan-OUT only (D24 deferred fan-in to v2). Now: dispatch tells each agent to write its result to `<run-dir>/<pane>.md`; a new "Synthesize Results →" step reads them, runs headless claude, writes `<run-dir>/final.md`, opens it. Run persists across modal close (localStorage). New commands `bridge_new_run` + `bridge_synthesize`; +1 unit test.
- **Known follow-up (NOT in v0.1.2):** `send_input` has no liveness check → dispatch to a dead pane (failed `claude --resume`) vanishes silently, and dead panes don't surface as `error` so the new red dot never lights. Gate send_input on `is_alive` + surface "N panes dead, skipped".

## Release gate (MUST pass before tag/build/publish)
This release is double-gated and both gates are outside the headless toolchain:
1. **Merges** — PR #6 **and** the polish PR merged to `main`. Tag/build must come from merged `main`, not the unmerged branches.
2. **One real `bun tauri dev` GUI pass** — clears everything the static gate can't:
   - **E** (animations are temporal — a static frame won't show them)
   - **F** (xterm only paints in a live terminal)
   - **`needs_human` amber dot** — deferred/unexercised end-to-end since Phase 03; trigger a real approval and confirm the queue + dot light.
   - This pass is consistent with the project's own GUI-verify-before-merge discipline (the Phase 04 gate the audit flagged as unrecorded).

## Cut steps (post-merge, after the GUI pass)
1. `git checkout main && git pull` (with PRs merged).
2. Confirm manifests at 0.1.2 (or re-bump to 0.2.0 if chosen). `cargo check -p app` to sync `Cargo.lock`.
3. `bun tauri build` → arm64 `.dmg` (unsigned ad-hoc per D17).
4. `git tag v0.1.2` + push.
5. `gh release create v0.1.2` (private repo) with the `.dmg`; mark Latest, demote v0.1.1.

## Deferred / known limitations (carried)
Code signing/notarization, universal/Intel build, `state-writer.sh` python3 dep, latent `~/Memory/apps/agent-teams` bundle-id collision, repo private. (Carried from v0.1.1 — RELEASE-v0.1.1-SUMMARY.)

## Gates passed in CI/headless this round
`node --check app/src/main.js` OK · no color emoji / no raw hex outside `:root` · sprite refs = symbols · headless-Chrome render confirms the SHELL (icons, tokens, layout, Bridge button). Rust workspace builds clean; app crate tests 6 pass; Bridge fan-in synth proven end-to-end vs real claude. Correction: D's empty-state/dot are JS-driven (renderRail runs only under a live Tauri poll) so they verify in the live app, NOT headless — confirmed in the `bun tauri dev` run (screenshot in session).

---

## Reconciliation (UNIFY — 2026-06-03)

**Track:** UNPLANNED ship task — there is no PLAN.md for the UI overhaul or Bridge fan-in (no UI/aesthetics phase exists in PAUL). Same shape as v0.1.1; **this RELEASE-SUMMARY is the loop-closure doc**, and there is **NO phase transition** (Phase 05 remains 1/3 — 05-01 done, 05-02/05-03 remain).

**Intent vs delivered:**
| Intent (user request) | Delivered |
|---|---|
| "Improve UI/colors, make it first-class" | Design-token system + elevation + a11y + Lucide icons (#6); empty-state/error-dot/animations/xterm-theme polish (#7) — Pass |
| Bridge "doesn't synthesize results into a final PRD" | Fan-in round-trip: agents → `<run-dir>/<pane>.md` → synthesized `final.md` (#8) — Pass |
| "Make a new release" | v0.1.2 tagged + arm64 .dmg published (Latest), cut from merged main — Pass |

**Decisions recorded:** D27 (design-token system + identity-only palette), D28 (a11y baseline), D29 (Bridge fan-in / file-convention, extends D24), D30 (KNOWN BUG — dead-pane dispatch, deferred). See STATE.md.

**Cut steps (this doc, above):** all executed — main synced, manifests at 0.1.2, `cargo check`/lock synced, `bun tauri build` → dmg, tag pushed, `gh release create` done.

**Verification honesty:** build + tests + fan-in synth verified mechanically. Interactive GUI items (entrance animations, error/needs-human dots lighting, full fan-in round-trip incl. agents writing their files) are temporal/behavioral — the user's call at release, not provable headless.

**Skill audit:** no `.paul/SPECIAL-FLOWS.md` → skipped. `paul.json`: not present (pre-v1.1) → skipped.

**Next:** `/paul:plan` 05-02 Scheduler — or fix D30 (dead-pane dispatch) first if Bridge reliability is the priority.
