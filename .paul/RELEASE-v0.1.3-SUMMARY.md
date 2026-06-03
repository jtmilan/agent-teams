# Release v0.1.3 — Bridge output in the workspace folder

**Status:** 🚢 **RELEASED 2026-06-03** — tag `v0.1.3`, arm64 `.dmg` on the GitHub Release (Latest). Patch atop v0.1.2; cut from main HEAD `8001b07`. Unplanned ship task (cf. v0.1.1/v0.1.2) — this summary is the closure doc, no phase transition (Phase 05 still 1/3).

## Changed
- **Bridge fan-in output → `<workspace folder>/bridge/<timestamp>/`** (final.md + each agent's `<pane>.md`), was buried in `~/Library/Application Support/agent-teams-bridge`. Now findable + shows in `git status`; **not** gitignored (it's a real artifact). Falls back to App Support if the workspace has no folder or it isn't writable. Run label sanitized backend-side (alnum/`-`/`_`, no `/`/`.` → no `..` traversal). (#9 — commit `963d667`; `bridge_new_run(repo,label)` + `sanitize_run_label`)

## Verified
`cargo test` app crate **7 pass** (incl. sanitizer + traversal guard); `node --check` OK; release build clean (37s); dmg bundled. Behavioral (agents writing into `<repo>/bridge/...`) verifies in a live run.

## Carried / deferred
- All v0.1.2 limitations (signing/notarization, universal/Intel, repo private — see RELEASE-v0.1.2-SUMMARY).
- **D30** — dead-pane dispatch: `send_input` has no `is_alive` gate; dispatch to a dead pane vanishes silently + dead panes don't surface as `error`. Still open (not in v0.1.3).

## Cut steps (done)
bump 3 app manifests + Cargo.lock (0.1.2→0.1.3) → `cargo check -p app` → `bun tauri build` (arm64 dmg) → `git tag v0.1.3` + push → `gh release create v0.1.3` (Latest, dmg).
