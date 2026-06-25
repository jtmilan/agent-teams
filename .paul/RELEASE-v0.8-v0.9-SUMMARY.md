# RELEASE v0.8.0 + v0.9.0 — Nothing OS redesign + themeable skins

**Session:** 2026-06-24 → 06-25 (ad-hoc, operator-driven UI work — NO formal PAUL PLAN; retro UNIFY).
**Loop:** (retro) APPLY ✓ · UNIFY ✓ — delivered-vs-intent below.
**Releases:** [v0.8.0 — Nothing OS redesign](https://github.com/jtmilan/agent-teams/releases/tag/v0.8.0) · [v0.9.0 — Themeable skins](https://github.com/jtmilan/agent-teams/releases/tag/v0.9.0). Both published with `AgentTeams-X-aarch64.zip` assets.

---

## Intent → Delivered

| Intent (operator ask, in order) | Delivered |
|---|---|
| Explore new UI aesthetics (superdesign + nothing-design as starting points), 5 agents | 5-direction parallel exploration (Nothing OS / Precision Dark / Aurora / Phosphor / Atelier) → mockups + montage; operator chose **Nothing OS** |
| Apply Nothing OS to the dev app, 10 agents for the full overhaul | `styles.css` de-branded end-to-end (1989 → 3704 lines) via **cascade-chunked** 10-agent fan-out + a hand-authored keystone `:root`; merged in cascade order; zero brand/gradient/glass left |
| Make it more beautiful, 5 agents | 5 additive polish layers (rail / topbar+terminal / modals / data surfaces / global) + **local font bundling** (CDN killed); 2 real defects fixed (floating checkboxes, P5 review status-as-bg) |
| Instrument readouts + recs, 5 agents | Scheduler segmented meter · pane status ticks · Doto run/bench durations · **session cost meter**; + UI/perf/feature recommendation reports (`.superdesign/recommendations/`) |
| Tier-1 pass, 5 agents | Terminal FOUT fix (system-mono `--font-term`) · **lazy WebGL** (~124KB off cold start) · unified red active-pane · ⌘⇧O/⌘⇧I kbd chips · session cost meter — 3 implementers + 2 adversarial reviewers (0 blocker/major) |
| Promote to stable | `Agent Teams.app` rebuilt + launched in Nothing OS |
| Merge the in-flight PRs, then PR the redesign | Merged #223/#224/#225/#226; split Nothing into **#227** (skin) + **#228** (companion); cut **v0.8.0** |
| Build Tier-2 skins, then merge + release | 4 explored directions as `html[data-skin]` token sets + skin engine + Settings picker → **#230** → cut **v0.9.0** |

---

## What shipped (code)
- **styles.css** (3704→4034 w/ skins): Nothing `:root` + 6 appended polish/instrument/skin layers; `html[data-skin="aurora|atelier|phosphor|precision"]` token blocks + per-skin flourishes.
- **main.js**: WS_PALETTE→greys; instrument readouts; `sessionCostUsd()` cost meter; perf (`--font-term`, lazy `WebglAddon`); skin engine (`computeTermTheme`/`resolveBootSkin`/`setSkin`) + Settings picker.
- **index.html**: local fonts (CDN removed); kbd chips; pre-paint skin bootstrap.
- **vendor/fonts/**: 25 woff2 (Nothing 11 + alt-skin 14) bundled locally.

## Decisions
| Decision | Why |
|---|---|
| Token-driven de-brand (every component `var(--*)`) | Made **skins a cheap token swap** later — the architecture paid for itself in one release |
| Each change via PR (no direct main push) | Auto-mode classifier blocked direct main pushes; rerouted every bump through a PR (the session's consistent pattern) |
| Local font bundling | Offline-proof desktop app; no CDN runtime dependency |
| Skins = token recolor+refont + scoped flourishes | Full structural mockup effects (glass/scanlines/glow) live only inside `html[data-skin]` blocks; default Nothing untouched |
| Stash local + checkout main for release builds | Reuses the incremental `target/` → fast release builds; local entangled tree preserved in a stash |

## Verification
- `cargo`/`node --check` green each build; `styles.css` brand/backdrop sweep = 0; braces balanced.
- Rendered + eyeballed every surface (shell · modals · all 5 skins) via local headless Chrome over http; live native captures on dev + stable.
- Adversarial reviewers on the two riskiest passes (Tier-1 perf, skin terminal-retheme): **0 blocker/major**.

## Deferred / open (this session)
- **Tier-2:** Mission Control status bar · Command Palette ⌘K · macOS menubar tray (`.superdesign/recommendations/SHORTLIST.md`).
- **Tier-3 perf:** `<link rel=preload>` boot fonts · `pollQueue` 3→1 IPC + pause on `document.hidden` · keyed-reconcile `renderHistory`/`bcRender`.
- **synth-progress** rode along in #228 (interleaved in shared files, ~39 lines; flagged in the PR).
- Local working tree is **stashed** on `chore/install-app-testing-sandbox` ("pre-v0.9.0-build entangled tree") — recoverable, mostly redundant now.
- Pre-existing unmerged work (NOT this session): unified-engine P1–P6/P9, P10 InsForge — see the prior STATE blocks.

*Retro recorded 2026-06-24 via /paul:unify (post-hoc — no prior PLAN). Companion handoff: `.paul/HANDOFF-2026-06-24-nothing-os-redesign.md`.*
