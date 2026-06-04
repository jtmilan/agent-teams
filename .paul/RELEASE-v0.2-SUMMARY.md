---
type: release
release: v0.2.0
status: shipped
date: 2026-06-03
tag: v0.2.0
cut_from: main @ 0c868e5
---

# RELEASE v0.2.0 — BridgeMind UX (milestone v1 complete)

**Shipped 2026-06-03.** Tag `v0.2.0` (Latest) + GitHub Release (private repo) carrying `Agent Teams_0.2.0_aarch64.dmg`. Executes **D17** (unsigned ad-hoc arm64 .dmg) — no new decision, no code beyond the version bump.

## What this marks
**Milestone v1 — BridgeMind UX — complete.** The ambient + admission + voice layer over the v0.1 MVP:
- **05-01 HUD** (PR #5) — tray badge + OS notifications.
- **05-02 Scheduler** (PR #20, D33) — proactive admission cap + durable Session Run Log.
- **05-03 Voice** (PR #24, D35) — speak top-of-queue reply + inject to PTY; GUI-verified.

Also shipped this cycle (not gated by the milestone): dev self-updater (D34), MCP Phase-A read-only sidecar + live-registry/Phase-B scaffold (PR #22/#25 — v2 groundwork).

## Steps executed
1. Bumped `app/src-tauri/tauri.conf.json`, `app/src-tauri/Cargo.toml`, `app/package.json` 0.1.4 → 0.2.0; `Cargo.lock` regenerated via build (not hand-edited).
2. `bun tauri build` → unsigned ad-hoc arm64 `.dmg` (+ `.app`). Verified no stray `0.1.4`.
3. Version-bump PR #28 → merged to main `0c868e5` (direct push blocked); `git merge-base` guard ✓.
4. `gh release create v0.2.0 --target main` + dmg asset → tag created server-side, Release published Latest.

## Acceptance criteria
- **AC-1** milestone v1 actually complete before cut — ✅ 05-01/02/03 all merged as CODE, Phase 05 3/3.
- **AC-2** version consistent across 4 files — ✅ manifests + lock all 0.2.0, zero stray 0.1.4.
- **AC-3** distributable arm64 dmg — ✅ `Agent Teams_0.2.0_aarch64.dmg`.
- Tag + GitHub Release Latest — ✅.

## Install (D17)
1. Open the dmg, drag to /Applications.
2. `xattr -dr com.apple.quarantine "/Applications/Agent Teams.app"`
3. First Capture/Voice → grant Screen Recording / mic in System Settings, restart the app. (Dogfood dev installs auto-de-quarantine via the updater — D34.)

## Deferred (unchanged from v0.1.x)
Signing/notarization (paid Apple Dev); universal/Intel; the `state-writer.sh` python3 dep. Plus: ad-hoc re-sign churns the Screen-Recording TCC grant on every update — durable fix = a stable self-signed cert (noted, not done).

## Next
v2 (Phase 06): `/paul:apply` 06-01 (lib.rs→core/mcp SSOT rewrite, D37) → 06-02 (MCP Phase B, D38) → 05-04 (live mic, D36).
