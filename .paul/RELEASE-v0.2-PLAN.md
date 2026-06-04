---
type: release
release: v0.2.0
gates_on: 05-03 BridgeVoice (D35) landed on main → milestone v1 complete
base: main @ 5561046 (post PR #22)
autonomous: false
files_modified:
  - app/src-tauri/tauri.conf.json
  - app/src-tauri/Cargo.toml
  - app/package.json
  - app/src-tauri/Cargo.lock
key_decisions:
  - "Executes D17 (unsigned ad-hoc arm64 .dmg, private GitHub Release) — no NEW decision"
---

<objective>
## Goal
Cut **v0.2.0** — the release that marks **milestone v1 (BridgeMind UX) complete**:
HUD (05-01) + Scheduler (05-02) + **Voice (05-03)** all landed. Bump the 3 version
manifests + `Cargo.lock` 0.1.4 → 0.2.0, build the unsigned arm64 `.dmg`, open a
version-bump PR (direct main push is blocked), merge, tag `v0.2.0` on main, publish
a GitHub Release with the dmg.

## Purpose
v0.1.x shipped the MVP (pain #1). v1 adds the ambient + admission + voice layer. A
minor-version cut (0.1.x → 0.2.0) signals "v1 milestone done" and is the clean
checkpoint before v2 (MCP / Context Router) work begins. No code change ships in this
release beyond the version bump — it packages what already merged.

## Output
- 4 files bumped to 0.2.0 (3 manifests + lock).
- `Agent Teams_0.2.0_aarch64.dmg` (unsigned, ad-hoc, arm64 — D17).
- Tag `v0.2.0` on main + a GitHub Release (private repo) carrying the dmg.
- `.paul/RELEASE-v0.2-SUMMARY.md`.
</objective>

<context>
## Project Context
@.paul/PROJECT.md
@.paul/ROADMAP.md
@.paul/STATE.md

## Release process precedent (the pattern this repeats)
# v0.1.0/v0.1.1 cut: bundle.targets=[app,dmg]; unsigned ad-hoc arm64; xattr de-quarantine;
# tag + `gh release create` on a PRIVATE repo. Bundled-hooks + PATH-injection are already in.
@.paul/RELEASE-v0.1.1-SUMMARY.md

## Hard gate (do NOT cut early)
# This release REQUIRES 05-03 BridgeVoice (D35) APPLY'd + merged to main. As of base
# 5561046, 05-03 is PLANNED (PR #21 = plan only). v0.2 cannot be tagged until the
# voice CODE lands and milestone v1 is genuinely complete. If 05-03 is still plan-only,
# STOP — this release is not ready.

## Workflow gotchas (from the handoff)
# - `gh` needs `env -u GITHUB_TOKEN` (bad token in env; keyring works) — see [[gh-github-token-quirk]].
# - Direct push to main is BLOCKED → version bump goes via PR, then tag the merge commit.
# - Verify `git merge-base --is-ancestor <sha> origin/main` after the PR merges.
# - Build = `bun tauri build` (in app/); unsigned arm64 .dmg; `xattr -dr com.apple.quarantine` on the .app.
</context>

<acceptance_criteria>

## AC-1: Milestone v1 is actually complete before the cut
```gherkin
Given v0.2 marks "v1 done"
When the release is prepared
Then 05-01 (HUD), 05-02 (Scheduler), AND 05-03 (Voice) are all merged to main as CODE
  (not plan-only), and the ROADMAP shows Phase 05 at 3/3 — else the release STOPS
```

## AC-2: Version is consistent across all 4 files
```gherkin
Given the bump
When the manifests are edited
Then app/src-tauri/tauri.conf.json, app/src-tauri/Cargo.toml, app/package.json all read
  "0.2.0" and Cargo.lock's agent-teams package entry is regenerated to 0.2.0 (via a build,
  not hand-edited), with no stray 0.1.4 left anywhere
```

## AC-3: A distributable arm64 dmg is produced
```gherkin
Given a clean `bun tauri build`
When the bundle is created
Then `Agent Teams_0.2.0_aarch64.dmg` exists under target/release/bundle/dmg, the .app
  launches (xattr-dequarantined), and agents spawn (PATH injection intact, D18)
```

## AC-4: Tagged + published, dmg matches the tag
```gherkin
Given the version-bump PR merged to main
When the release is published
Then tag v0.2.0 points at the merge commit, a GitHub Release (private repo) is created
  with the dmg attached, and the dmg was built from exactly that commit (no build drift
  between final compile and release)
```

</acceptance_criteria>

<tasks>

<task type="checkpoint:gate" gate="blocking">
  <what>Confirm milestone v1 complete on main before any bump.</what>
  <check>
    `git -C <main> log --oneline | grep 05-03` shows a 05-03 CODE merge (speak + inject), not just
    the plan PR (#21). ROADMAP Phase 05 = 3/3. `cargo test -p app` green on main (incl. the new
    `say_args` tests from 05-03). If 05-03 is plan-only → STOP; this release is premature.
  </check>
  <resume-signal>Confirm "v1 complete" to proceed, or land 05-03 first.</resume-signal>
</task>

<task type="auto">
  <name>Task 1: Bump the 3 manifests + regenerate the lock</name>
  <files>app/src-tauri/tauri.conf.json, app/src-tauri/Cargo.toml, app/package.json, app/src-tauri/Cargo.lock</files>
  <action>
    - `app/src-tauri/tauri.conf.json`: `"version": "0.1.4"` → `"0.2.0"`.
    - `app/src-tauri/Cargo.toml`: `version = "0.1.4"` → `"0.2.0"` (the [package] line, ~:13 on main).
    - `app/package.json`: `"version": "0.1.4"` → `"0.2.0"`.
    - `app/src-tauri/Cargo.lock`: do NOT hand-edit — run `cargo build` (or the tauri build in Task 2)
      so cargo regenerates the `agent-teams` package version to 0.2.0; commit the lock delta.
    - Avoid: missing one manifest (grep `0\.1\.4` after — must be zero hits in tracked files);
      hand-editing the lock (regenerate it).
  </action>
  <verify>`rg -n "0\.1\.4" app/src-tauri/tauri.conf.json app/src-tauri/Cargo.toml app/package.json` → no hits; `grep -A1 'name = "agent-teams"' app/src-tauri/Cargo.lock` shows 0.2.0.</verify>
  <done>AC-2 satisfied.</done>
</task>

<task type="auto">
  <name>Task 2: Build the unsigned arm64 dmg</name>
  <files>(build only — no source edits)</files>
  <action>
    - In `app/`: `bun tauri build`. Produces `target/release/bundle/macos/Agent Teams.app` +
      `target/release/bundle/dmg/Agent Teams_0.2.0_aarch64.dmg` (bundle.targets=[app,dmg], D17).
    - De-quarantine for local smoke: `xattr -dr com.apple.quarantine "…/Agent Teams.app"`.
    - NOTE: v0.2 ships ONLY what 05-03 added (`say`-based voice — no whisper, no model). The
      whisper-cli sidecar + the 74MB ggml model bundle do NOT land here — they arrive with **05-04**
      (a later release). Keep v0.2's bundle lean.
    - Avoid: signing/notarization (deferred — needs paid Apple Dev acct; unsigned + xattr is the path).
  </action>
  <verify>The dmg exists and is named with 0.2.0_aarch64; opening the .app launches; create a workspace → agent spawns (PATH injection, D18). bundle size ~ in line with v0.1.4 (no model bloat).</verify>
  <done>AC-3 satisfied.</done>
</task>

<task type="checkpoint:human-verify" gate="blocking">
  <what-built>v0.2.0 bundle — smoke before tagging</what-built>
  <how-to-verify>
    1. Install the new dmg (or `bash scripts/install-app.sh --build`) → launch the /Applications copy.
    2. Sanity the v1 surface: tray badge (HUD), Scheduler slots + run-now, **Voice "Speak & Send"**
       on a blocked agent (audio plays + the reply injects + agent unblocks).
    3. Confirm version in About/menubar reads 0.2.0.
  </how-to-verify>
  <resume-signal>Type "approved" to tag + publish, or describe issues.</resume-signal>
</task>

<task type="auto">
  <name>Task 3: PR the bump, merge, tag, publish</name>
  <files>(git/gh only)</files>
  <action>
    - Branch the version bump (e.g. `release/v0.2.0`), open a PR (direct main push is blocked),
      merge it. Verify landed: `git merge-base --is-ancestor <merge-sha> origin/main`.
    - Tag the merge commit: `git tag v0.2.0 <merge-sha>` && `git push origin v0.2.0`.
    - Publish: `env -u GITHUB_TOKEN gh release create v0.2.0 "…/Agent Teams_0.2.0_aarch64.dmg"
      --title "v0.2.0 — milestone v1 (BridgeMind UX) complete" --notes "<HUD + Scheduler + Voice; …>"`
      (private repo → downloadable by owner/collaborators only).
    - Build the dmg from EXACTLY the merge commit (no edits between compile and release) — AC-4.
    - Avoid: tagging before the PR merges; `gh` with GITHUB_TOKEN in env (use `env -u`).
  </action>
  <verify>`gh release view v0.2.0` shows the dmg asset; the tag resolves to the merge commit; the dmg sha matches the locally-built one.</verify>
  <done>AC-4 satisfied.</done>
</task>

</tasks>

<boundaries>
## DO NOT
- Cut v0.2 while 05-03 is plan-only (AC-1 gate is blocking).
- Hand-edit Cargo.lock (regenerate via build).
- Ship the whisper sidecar / 74MB model here (that's 05-04's release cost).
- Sign/notarize (deferred); push directly to main (PR-only); use bare `gh` (env -u GITHUB_TOKEN).
- Edit any app/core SOURCE — this release is version bump + packaging only.

## SCOPE
- Version bump + arm64 unsigned dmg + tag + GitHub Release. Nothing else.
- Executes the existing D17 pattern — introduces NO new decision.
</boundaries>

<verification>
- [ ] AC-1 gate: 05-01+05-02+05-03 all CODE-merged; ROADMAP Phase 05 = 3/3
- [ ] All 4 files at 0.2.0; zero `0.1.4` left in tracked files
- [ ] `Agent Teams_0.2.0_aarch64.dmg` built; .app launches; agents spawn
- [ ] Human smoke checkpoint approved (HUD + Scheduler + Voice)
- [ ] Tag v0.2.0 on the merge commit; GitHub Release published with the dmg
- [ ] `git merge-base --is-ancestor` confirms the bump landed on origin/main
</verification>

<success_criteria>
- v0.2.0 tagged + released with an arm64 dmg, marking milestone v1 complete.
- Version consistent across all manifests + lock; dmg matches the tag.
- No source changed; no premature cut; v2 (MCP) work can begin against a clean release boundary.
</success_criteria>

<output>
After completion, create `.paul/RELEASE-v0.2-SUMMARY.md`.
</output>
