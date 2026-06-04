---
type: release
release: v0.3.0
gates_on: 06-01 SSOT rewrite (D37) AND 05-04 live mic→whisper (D36) both CODE-landed on main
base: main @ v0.2.0 (`0c868e5`) — the milestone-v1 release boundary
autonomous: false
files_modified:
  - app/src-tauri/tauri.conf.json
  - app/src-tauri/Cargo.toml
  - app/package.json
  - app/src-tauri/Cargo.lock
key_decisions:
  - "First bundle to ship the whisper-cli sidecar + ggml-tiny.en model (v0.2 explicitly deferred this — RELEASE-v0.2-PLAN §SCOPE)"
  - "Executes the existing D17 pattern (unsigned ad-hoc arm64 .dmg, private GitHub Release) — no NEW decision"
---

<objective>
## Goal
Cut **v0.3.0** — the first **v2 (Protocol + surfaces)** checkpoint. It packages two already-
merged code changes: **06-01** (D37, projection SSOT — app imports `agent_teams_core::{QueueRow,
compute_queue}`) and **05-04** (D36, live mic→whisper dictation feeding the 05-03 Voice Reply
field). Bump the 3 version manifests + `Cargo.lock` 0.2.0 → 0.3.0, build the unsigned arm64
`.dmg` **including the whisper-cli sidecar + the fetched-at-build ggml-tiny.en model** (the first
release to carry them), open a version-bump PR (direct main push is blocked), merge, tag `v0.3.0`
on main, publish a private GitHub Release with the dmg.

## Purpose
v0.2.0 marked milestone v1 (BridgeMind UX) complete with `say`-based voice but **no whisper, no
model** (the bundle was kept lean — RELEASE-v0.2-PLAN §SCOPE / boundaries). v0.3 ships the live
dictation half (05-04) plus the queue-projection dedup (06-01), the first two v2 increments that
are user-installable. A minor cut (0.2.0 → 0.3.0) is the clean boundary before the heavier,
security-sensitive **06-02 Phase B** lands. No source changes ship here beyond the version bump —
this release packages what already merged.

## Output
- 4 files bumped to 0.3.0 (3 manifests + lock).
- `Agent Teams_0.3.0_aarch64.dmg` (unsigned, ad-hoc, arm64 — D17) **carrying whisper-cli + ggml-tiny.en**.
- Tag `v0.3.0` on main + a GitHub Release (private repo) carrying the dmg.
- `.paul/RELEASE-v0.3-SUMMARY.md`.
</objective>

<context>
## Project Context
@.paul/PROJECT.md
@.paul/ROADMAP.md
@.paul/STATE.md

## Release process precedent (the pattern this repeats)
# v0.1.x/v0.2.0 cut: bundle.targets=[app,dmg]; unsigned ad-hoc arm64; xattr de-quarantine;
# tag + `gh release create` on a PRIVATE repo. Bundled-hooks + PATH-injection already in.
@.paul/RELEASE-v0.2-PLAN.md      # the immediately-prior cut; v0.2 DEFERRED whisper to "05-04's release" — that is THIS release
@.paul/RELEASE-v0.2-SUMMARY.md

## The two changes this packages (the hard gate)
@.paul/phases/06-mcp-context-router/06-01-PLAN.md   # D37 SSOT rewrite — pure dedup, byte-identical ranked output
@.paul/phases/05-hud-scheduler-voice/05-04-PLAN.md  # D36 mic capture (cpal) + whisper-cli externalBin + ggml-tiny.en fetched at build

## Workflow gotchas (from the handoffs)
# - `gh` needs `env -u GITHUB_TOKEN` (bad token in env; keyring works) — see [[gh-github-token-quirk]].
# - Direct push to main is BLOCKED → version bump goes via PR, then tag the merge commit.
# - `gh pr merge` can land only the FIRST commit if later pushes raced → ALWAYS verify
#   `git merge-base --is-ancestor <merge-sha> origin/main` after the PR merges (STATE.md note; PR #11 saga).
# - Build = `bun tauri build` (in app/); unsigned arm64 .dmg; `xattr -dr com.apple.quarantine` on the .app.
</context>

<acceptance_criteria>

## AC-1: Both gated changes are actually on main before the cut
```gherkin
Given v0.3 packages 06-01 + 05-04
When the release is prepared
Then BOTH are merged to main as CODE (not plan-only): 06-01 SSOT (app imports agent_teams_core,
  the app-local QueueRow/compute_queue DELETED) AND 05-04 (mic capture + whisper-cli externalBin +
  ggml-tiny.en fetched at build); workspace-wide `cargo test` is green on main and `node --check`
  passes — else the release STOPS
```

## AC-2: Version is consistent across all 4 files
```gherkin
Given the bump
When the manifests are edited
Then app/src-tauri/tauri.conf.json, app/src-tauri/Cargo.toml, app/package.json all read "0.3.0"
  and Cargo.lock's agent-teams package entry is regenerated to 0.3.0 (via a build, NOT hand-edited),
  with no stray 0.2.0 left anywhere in tracked files
```

## AC-3: A distributable arm64 dmg is produced WITH the whisper sidecar + model
```gherkin
Given a clean `bun tauri build`
When the bundle is created
Then `Agent Teams_0.3.0_aarch64.dmg` exists under target/release/bundle/dmg, the .app launches
  (xattr-dequarantined), agents spawn (PATH injection, D18), AND the bundle contains whisper-cli
  (externalBin) + ggml-tiny.en (fetched at build, NOT committed to git); first-run pre-warms the
  model once; the dmg is correspondingly larger than v0.2 (model is ~74 MB)
```

## AC-4: Tagged + published, dmg matches the tag
```gherkin
Given the version-bump PR merged to main
When the release is published
Then tag v0.3.0 points at the merge commit, a GitHub Release (private repo) is created with the
  dmg attached, and the dmg was built from exactly that commit (no build drift between final
  compile and release)
```

</acceptance_criteria>

<tasks>

<task type="checkpoint:gate" gate="blocking">
  <what>Confirm 06-01 AND 05-04 are CODE-merged on main before any bump.</what>
  <check>
    - `git -C <main> log --oneline | grep -iE '06-01|SSOT|D37'` shows the 06-01 SSOT merge, and
      `rg "struct QueueRow" app/src-tauri/src/lib.rs` returns NOTHING on main (app-local copy gone,
      confirming the dedup landed — 06-01 AC-1).
    - `git -C <main> log --oneline | grep -iE '05-04|whisper|dictation|D36'` shows the 05-04 merge;
      `grep -i externalBin app/src-tauri/tauri.conf.json` shows whisper-cli; `git ls-files | rg ggml`
      is EMPTY (model fetched, not committed — 05-04 AC-5).
    - `cargo test --manifest-path app/src-tauri/Cargo.toml` AND the workspace crates green on main;
      `node --check app/src/main.js` OK.
    - If EITHER 06-01 or 05-04 is plan-only / unmerged → STOP; this release is premature. (05-04 is
      gated behind 06-01 — both touch lib.rs — so confirm 06-01 first, then 05-04 on top of it.)
  </check>
  <resume-signal>Confirm "06-01 + 05-04 both on main" to proceed, or land them first.</resume-signal>
</task>

<task type="auto">
  <name>Task 1: Bump the 3 manifests + regenerate the lock</name>
  <files>app/src-tauri/tauri.conf.json, app/src-tauri/Cargo.toml, app/package.json, app/src-tauri/Cargo.lock</files>
  <action>
    - `app/src-tauri/tauri.conf.json`: `"version": "0.2.0"` → `"0.3.0"`.
    - `app/src-tauri/Cargo.toml`: `version = "0.2.0"` → `"0.3.0"` (the [package] line).
    - `app/package.json`: `"version": "0.2.0"` → `"0.3.0"`.
    - `app/src-tauri/Cargo.lock`: do NOT hand-edit — run `cargo build` (or the tauri build in Task 2)
      so cargo regenerates the `agent-teams` package version to 0.3.0; commit the lock delta.
    - Avoid: missing one manifest (grep `0\.2\.0` after — zero hits in tracked files except, if any,
      a legitimately-pinned dependency version that is not the app version); hand-editing the lock.
  </action>
  <verify>`rg -n "0\.2\.0" app/src-tauri/tauri.conf.json app/src-tauri/Cargo.toml app/package.json` → no app-version hits; `grep -A1 'name = "agent-teams"' app/src-tauri/Cargo.lock` shows 0.3.0.</verify>
  <done>AC-2 satisfied.</done>
</task>

<task type="auto">
  <name>Task 2: Build the unsigned arm64 dmg (now WITH the whisper sidecar + model)</name>
  <files>(build only — no source edits)</files>
  <action>
    - In `app/`: `bun tauri build`. Produces `target/release/bundle/macos/Agent Teams.app` +
      `target/release/bundle/dmg/Agent Teams_0.3.0_aarch64.dmg` (bundle.targets=[app,dmg], D17).
    - **NEW vs v0.2:** the 05-04 build step FETCHES `ggml-tiny.en.bin` (~74 MB, NOT committed) and
      bundles `whisper-cli` as an externalBin. Confirm both are present in the produced .app before
      packaging — this is the first release that carries them.
    - De-quarantine for local smoke: `xattr -dr com.apple.quarantine "…/Agent Teams.app"` (covers the
      .app AND, per 05-04 / D17, the unsigned externalBin sidecar — `install-app.sh` already extends
      the de-quarantine to the sidecar).
    - Avoid: signing/notarization (deferred — unsigned + xattr is the path); shipping a dmg whose
      whisper sidecar is missing/quarantined (would crash dictation on a clean install).
  </action>
  <verify>The dmg exists and is named with `0.3.0_aarch64`; opening the .app launches; create a workspace → agent spawns (PATH injection, D18). Bundle includes whisper-cli + ggml-tiny.en; `git ls-files | rg ggml` empty (model not tracked); bundle size jumps ~74 MB vs v0.2 (the model).</verify>
  <done>AC-3 satisfied.</done>
</task>

<task type="checkpoint:human-verify" gate="blocking">
  <what-built>v0.3.0 bundle — smoke before tagging (whisper dictation is the new surface)</what-built>
  <how-to-verify>
    1. Install the new dmg (or `bash scripts/install-app.sh --build`) → launch the /Applications copy.
    2. Sanity the carried-over v1 surface: tray badge (HUD), Scheduler slots, **Voice "Speak & Send"**.
    3. **NEW (05-04):** drive an agent to a block → it's top-of-queue → hold push-to-talk, speak a
       reply → the transcript fills the Voice Reply field (~sub-second after pre-warm) → Speak & Send
       → audio plays + the reply injects + the agent unblocks. Confirm the whisper sidecar prompts
       for NO permission (file-only; the app owns the mic grant — D36).
    4. **Dedup (06-01):** the ranked queue + ⌘⇧J + tray badge behave EXACTLY as before; idle rows
       show "-" not "null" (the null-reason coalesce).
    5. Confirm version in About/menubar reads 0.3.0.
  </how-to-verify>
  <resume-signal>Type "approved" to tag + publish, or describe issues.</resume-signal>
</task>

<task type="auto">
  <name>Task 3: PR the bump, merge, tag, publish</name>
  <files>(git/gh only)</files>
  <action>
    - Branch the version bump (e.g. `release/v0.3.0`), open a PR (direct main push is blocked), merge it.
      Verify landed: `git merge-base --is-ancestor <merge-sha> origin/main` (STATE.md PR-merge gotcha).
    - Tag the merge commit: `git tag v0.3.0 <merge-sha>` && `git push origin v0.3.0`.
    - Publish: `env -u GITHUB_TOKEN gh release create v0.3.0 "…/Agent Teams_0.3.0_aarch64.dmg"
      --title "v0.3.0 — live voice dictation + queue-projection SSOT" --notes "<05-04 mic→whisper
      dictation into the Voice Reply field; 06-01 single-source queue projection (app + MCP both thin
      callers of agent_teams_core); first bundle with the whisper sidecar + ggml-tiny.en model>"`
      (private repo → downloadable by owner/collaborators only).
    - Build the dmg from EXACTLY the merge commit (no edits between compile and release) — AC-4.
    - Avoid: tagging before the PR merges; `gh` with GITHUB_TOKEN in env (use `env -u`).
  </action>
  <verify>`gh release view v0.3.0` shows the dmg asset; the tag resolves to the merge commit; the dmg sha matches the locally-built one.</verify>
  <done>AC-4 satisfied.</done>
</task>

</tasks>

<boundaries>
## DO NOT
- Cut v0.3 while 06-01 OR 05-04 is plan-only / unmerged (AC-1 gate is blocking).
- **Include 06-02 (MCP Phase B) in this release.** It is design + inert skeleton only, security-review
  gated; the live socket/auth/Keychain wiring must NOT ship from a Bridge pane unreviewed (handoff
  §Gap Analysis). v0.3 = 06-01 + 05-04 ONLY.
- Hand-edit Cargo.lock (regenerate via build).
- Sign/notarize (deferred); push directly to main (PR-only); use bare `gh` (env -u GITHUB_TOKEN).
- Edit any app/core SOURCE — this release is version bump + packaging only.

## SCOPE
- Version bump + arm64 unsigned dmg (now WITH whisper sidecar + model) + tag + GitHub Release. Nothing else.
- Executes the existing D17 pattern — introduces NO new product decision; the only new release fact is
  that this bundle is the first to carry the whisper-cli sidecar + the 74 MB ggml-tiny.en model.
</boundaries>

<verification>
- [ ] AC-1 gate: 06-01 (SSOT, app-local QueueRow gone) + 05-04 (whisper externalBin, model not committed) both CODE-merged; workspace `cargo test` + `node --check` green on main
- [ ] All 4 files at 0.3.0; zero stray app-version `0.2.0` in tracked files
- [ ] `Agent Teams_0.3.0_aarch64.dmg` built; .app launches; agents spawn; whisper-cli + ggml-tiny.en bundled (model NOT in git)
- [ ] Human smoke checkpoint approved (push-to-talk dictation end-to-end + dedup queue unchanged)
- [ ] Tag v0.3.0 on the merge commit; GitHub Release published with the dmg
- [ ] `git merge-base --is-ancestor` confirms the bump landed on origin/main
</verification>

<success_criteria>
- v0.3.0 tagged + released with an arm64 dmg, the first installable v2 increment (live dictation + SSOT dedup).
- Version consistent across all manifests + lock; dmg matches the tag; whisper sidecar + model ship correctly (model fetched, not committed).
- No source changed; no premature cut; 06-02 Phase B excluded pending security review.
</success_criteria>

<output>
After completion, create `.paul/RELEASE-v0.3-SUMMARY.md`.
</output>
