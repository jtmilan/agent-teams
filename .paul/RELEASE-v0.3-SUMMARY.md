---
type: release
release: v0.3.0
status: shipped
date: 2026-06-04
tag: v0.3.0
cut_from: main @ e863ec6
---

# RELEASE v0.3.0 — Live mic dictation

**Shipped 2026-06-04.** Tag `v0.3.0` (Latest) + GitHub Release (private repo) carrying `Agent Teams_0.3.0_aarch64.dmg` (71 MB — first bundle to carry the whisper-cli sidecar + the ggml-tiny.en STT model). Executes **D17** (unsigned ad-hoc arm64 .dmg) — plus one in-scope fix (model resource declaration, see Deviations).

## What this marks
**First installable v2 increment** + completes the live-dictation half of the Voice surface:
- **05-04 live mic dictation (D36, PR #52)** — push-to-talk: hold the mic, speak a reply to the top agent in the queue, transcribe **locally** (cpal capture → afconvert → bundled `whisper-cli` running `ggml-tiny.en`) into the Voice Reply field. **Audio never leaves the Mac.**
- **05-04 fix (PR #55)** — bundle `ggml-tiny.en.bin` as a Tauri resource so dictation works on a GUI launch.

Also carried in this line since v0.2.0 (merged earlier this cycle, not gating the cut):
- **07-05** kill-timeout on the headless claude synthesizer (D43, PR #47)
- **07-03** fresh-from-main worktree primitive (D41, backend, inert — PR #50)
- **06-01** SSOT projection + live-registry writer (PR #42, v2 groundwork; GUI-verified)
- hooks: dropped the hard python3 dep in `state-writer.sh` (PR #48)
- updater: `apply_update` re-signs with the stable identity (PR #49)

## Steps executed
1. Merged **#52** (05-04 mic) → main `ba783a0`; verified whisper-cli binary + externalBin + dictation code landed.
2. **Rebuilt #54** (v0.3 bump) on post-#52 main — the original bump branch's `Cargo.lock` predated #52 and lacked cpal/hound; force-pushed a clean bump (4 files: 3 manifests + lock, app→0.3.0, cpal/hound retained). Merged → `2adabb1`.
3. `bun tauri build` → bundle. **Install-time check caught the model gap:** `resolve_whisper_model` (lib.rs:1665) resolves the model only via `AGENT_TEAMS_WHISPER_MODEL` (dead on a GUI launch — launchd drops shell env) or the bundled resource `models/ggml-tiny.en.bin` — but `tauri.conf.json` never declared the model as a resource → dictation degraded to typed-only.
4. **Fix PR #55** — added `"models/ggml-tiny.en.bin": "models/ggml-tiny.en.bin"` to `bundle.resources`. Merged → main `e863ec6` (the tag-inclusive commit).
5. Fetched `ggml-tiny.en.bin` (74 MB, gitignored), **rebuilt** → verified `Contents/Resources/models/ggml-tiny.en.bin` (74 MB) + `Contents/MacOS/whisper-cli` (3.1 MB) in the bundle; dmg 72 MB.
6. Installed to /Applications; **user smoke PASSED** — push-to-talk → transcript landed in the reply field.
7. Tagged `v0.3.0` at `e863ec6`; `env -u GITHUB_TOKEN gh release create v0.3.0` + dmg → published Latest.
8. `git merge-base --is-ancestor` confirmed all merges (#52/#54/#55) on origin/main; nothing stranded.

## Acceptance criteria
- **AC-1** gated changes on main before cut — ✅ 05-04 mic (PR #52) merged as CODE; 06-01 SSOT already on main from the prior wave; `cargo test` (app manifest) + `node --check` green.
- **AC-2** version consistent across 4 files — ✅ manifests + lock all 0.3.0; cpal/hound retained in the lock; no stray 0.2.0.
- **AC-3** distributable arm64 dmg WITH whisper sidecar + model — ✅ `Agent Teams_0.3.0_aarch64.dmg` (72 MB local / 71 MB asset); whisper-cli + ggml-tiny.en bundled; model NOT in git.
- **AC-4** tagged + published, dmg matches the tag — ✅ tag `v0.3.0` → `e863ec6`; the dmg was built from exactly that commit (post-#55 sync); Release Latest with the dmg asset.

## Deviations from plan
- **NOT a pure version-bump.** RELEASE-v0.3-PLAN §SCOPE said "no source changed — version bump + packaging only." Reality: the model-resource gap (a latent 05-04 bug, not a release error) forced **fix PR #55** (one config line). This is completing 05-04, not scope creep — the .gitignore comment, the resolver doc-comment, and 05-04 AC-5 all state the model is "bundled as a Tauri resource"; what shipped in #52 was an incomplete impl. Tag moved to the fix-inclusive commit `e863ec6` (NOT the bump merge `2adabb1`, whose tree can't build a working mic).
- **#54 rebuilt, not merged as-authored** — its pre-#52 `Cargo.lock` would have reverted the mic deps; force-pushed onto post-#52 main first.

## Deferred / follow-ups
- **`beforeBuildCommand` guard** — a build step running `fetch-whisper-model.sh` would prevent a model-less build from recurring. Not folded into #55 to keep the release build deterministic + network-decoupled. Recommended follow-up.
- **Slimmer dmg via runtime model download** — a future v0.3.x could fetch the model on first run instead of bundling 74 MB. New code → not v0.3.
- **#53 (06-02 MCP Phase B socket) HELD** — excluded per plan §DO-NOT; security-review + GUI gated (the `send_input`→`write_to_pane` refactor is a regression surface; foreign-euid reject + unconditional socket bind unverified). Its own review before landing.

## Signing note
The /Applications install fell back to **ad-hoc** signing (no "Agent Teams Dev" identity present) → mic TCC grant resets on each rebuild. `bash scripts/gen-signing-cert.sh` once would pin a stable identity so the grant survives updates (D-c3 path). Cosmetic for a single-user dev box; not release-blocking.
