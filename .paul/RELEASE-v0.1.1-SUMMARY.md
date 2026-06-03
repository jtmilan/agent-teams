---
phase: release (spans 00–04)
plan: none (unplanned ship task atop closed 04-01)
subsystem: infra, packaging, release
tags: [tauri, bundle-resources, gatekeeper, dmg, macos, PATH, github-release]

provides:
  - v0.1.0 first release (tag + GitHub Release, arm64 .dmg)
  - v0.1.1 patch (GUI-launch agent spawn fix)
  - bundled hooks (packaged app no longer depends on the source tree)
affects: [05-hud-scheduler-voice, any future release, distribution/signing work]

tech-stack:
  added: [tauri bundle.resources (map form), MIT LICENSE]
  patterns: [resolve-from-bundle-then-stage, login-shell PATH recovery + explicit prepend, quote injected paths]

key-files:
  created: [README.md, LICENSE, .paul/RELEASE-v0.1.1-SUMMARY.md]
  modified: [app/src-tauri/tauri.conf.json, app/src-tauri/src/lib.rs, core/supervisor/src/lib.rs, core/hooks/*.tmpl.json]

key-decisions:
  - "D16: hooks ship as bundle.resources, staged at runtime, {{WRITER}} quoted"
  - "D17: first release = unsigned ad-hoc arm64 dmg, private GitHub Release"
  - "D18: GUI loses shell PATH → Supervisor::spawn injects PATH (prepend is load-bearing)"

duration: ~1 session (2026-06-03)
started: 2026-06-03
completed: 2026-06-03
---

# Release Summary: Agent Teams v0.1.0 → v0.1.1

**Cut the first public release of Agent Teams (macOS / Apple Silicon, Tauri v2) — gated on a 5-dimension release-readiness audit, then patched the one defect that survived to a real install: GUI-launched agent spawn.**

> **Track note:** This was an *unplanned* release task, not a numbered PAUL plan. There is no `RELEASE-PLAN.md`; reconciliation below is against the implicit release goal + the audit findings, not formal AC. Phase 04 (Team Orchestration) remains **1/3** — this summary does **not** count toward phase completion and triggers **no** phase transition.

## Release Goals — Result

| Goal | Status | Evidence |
|------|--------|----------|
| App builds a distributable macOS bundle | ✅ Pass | `.app` (8.9M) + `Agent Teams_0.1.1_aarch64.dmg` |
| Packaged app works off the build machine | ✅ Pass | hooks bundled + staged; resolver verified via direct + `open` launch |
| Agents actually spawn from the installed app | ✅ Pass | PATH injection resolves claude + cursor-agent; **user-verified terminal spawns** |
| Tagged + published | ✅ Pass | tags `v0.1.0`, `v0.1.1` (Latest); GitHub Releases with dmg |
| No secrets / scaffold junk shipped | ✅ Pass | audit: 78 tracked files clean; placeholders replaced |

## Release-Readiness Audit (5-dimension fan-out, adversarially verified)

| Dimension | Verdict |
|-----------|---------|
| Secrets | Clean — no keys/env/paths in tracked files |
| Version/metadata | Consistent 0.1.0; placeholder Cargo metadata (fixed) |
| Repo hygiene | Clean; missing LICENSE + root README (added) |
| Code soundness | **1 blocker: hooks not bundled** (fixed); mac-only shellouts under `targets:"all"` (narrowed) |
| Distribution | Unsigned dmg (documented); stale ~/Memory bundle-id collision (artifact retired) |

Counts: **1 blocker / 7 warns / 8 polish.** Blocker + 4 user-chosen cleanups landed in v0.1.0; spawn defect found post-release → v0.1.1.

## What Shipped

### v0.1.0 — first release (PR #2 → `dca35f8`, tag `v0.1.0`)
- **Hooks bundled** (D16): `core/hooks/{state-writer.sh,*.tmpl.json}` → `tauri.conf.json` `bundle.resources` (map form → `$RESOURCE/hooks`, avoids `_up_` mangling). `resolve_hooks_dir(app)` resolves env override → bundled resource (staged to a writable, exec-bit-correct sibling of `state_root`) → dev fallback. `AppState` built inside `.setup()`. `{{WRITER}}` quoted in templates for spaced bundle paths.
- **Cleanups:** `bundle.targets` `"all"` → `["app","dmg"]`; real Cargo `description`/`authors`; root `README.md` + MIT `LICENSE`; fixed stale `cd apps/…` in `app/README.md`. Stale `~/Memory/apps/agent-teams` built `.app` removed + LaunchServices refreshed (tracked source untouched).

### v0.1.1 — GUI spawn fix (PR #3 → `869ad20`, tag `v0.1.1`, Latest)
- **PATH injection** (D18): GUI apps launched from Finder/Dock get a minimal PATH → `claude`/`cursor-agent` ENOENT → spawn failed, no terminal. `harness_path()` builds a usable PATH once (login-shell PATH + always-prepend `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`, `~/.cargo/bin`); `Supervisor::spawn` sets it. Login-shell capture alone was insufficient here — **explicit prepend is load-bearing**.

## Commits / PRs / Tags

| Item | Ref |
|------|-----|
| Release fix + polish | `618bd63` |
| v0.1.0 merge | PR #2 → `dca35f8` |
| STATE (v0.1.0) | `8b8dba4` |
| GUI PATH fix | `16674b0` |
| v0.1.1 merge | PR #3 → `869ad20` |
| lock + STATE (v0.1.1) | `4c15661` |
| Tags | `v0.1.0`, `v0.1.1` |

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src-tauri/tauri.conf.json` | Modified | bundle.resources (hooks), targets→[app,dmg], version 0.1.1 |
| `app/src-tauri/src/lib.rs` | Modified | resolve_hooks_dir + stage_hooks, AppState in setup, hooks_dir log |
| `core/supervisor/src/lib.rs` | Modified | harness_path() + PATH injection on spawn |
| `core/supervisor/tests/pty.rs` | Modified | new test `spawn_injects_dev_path` |
| `core/hooks/claude-hooks.tmpl.json` | Modified | quote `{{WRITER}}` |
| `core/hooks/cursor-hooks.tmpl.json` | Modified | quote `{{WRITER}}` |
| `app/src-tauri/Cargo.toml` | Modified | real description/authors, version 0.1.1 |
| `app/package.json` | Modified | version 0.1.1 |
| `app/README.md` | Modified | fix stale clone path |
| `README.md` | Created | project landing page |
| `LICENSE` | Created | MIT |
| `.gitignore` | Modified | ignore `.claude/scheduled_tasks.lock` |
| `app/src-tauri/Cargo.lock` | Modified | version bump |

## Verification

- **core: 12 tests pass** (11 + new `spawn_injects_dev_path`); app builds clean.
- **Hooks:** launched bundled app (direct binary + `open`) → `hooks_dir` resolves to the **staged bundle** path (not dev fallback); staged dir has 3 files, writer `-rwxr-xr-x`. Inject+execute proven through a **spaced** bundle-like path (writer ran, exit 0, event logged).
- **PATH:** both `claude` (`/opt/homebrew/bin`) and `cursor-agent` (`~/.local/bin`) resolve under a minimal base PATH via the injected PATH; **user confirmed** a terminal spawns in the 0.1.1 app.
- dmg matches the tag (no build between final compile and release).

## Deferred / Known Limitations

| Item | Status |
|------|--------|
| Code signing + notarization (Developer ID, hardenedRuntime) | Deferred — needs paid Apple Dev acct; unsigned + `xattr` workaround for now |
| Universal / Intel build | Deferred — arm64-only dmg; `--target universal-apple-darwin` if needed |
| `~/Memory/apps/agent-teams` *source* still carries the same bundle id | Latent — a rebuild THERE re-creates the collision; tracked source left untouched |
| `state-writer.sh` shells out to `python3` (absent on bare macOS) | Backlog — degrades gracefully (exit 0; timestamp/cursor-allowlist no-op) |
| `needs_human` amber dot not exercised end-to-end | Carried from Phase 03 |
| Repo is **private** | Release downloadable only by owner/collaborators — intent decision |

## Next

PAUL loop unaffected: Phase 04 is **1/3** (04-01 closed). Next action: `/paul:plan` **04-02** (persistent/resumable sessions). 04-03 = agent-to-agent orchestrator (headline).

---
*Release artifact — not a phase plan. Completed: 2026-06-03*
