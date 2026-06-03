# Agent Teams — STATE

## Current Position

Milestone: v1 — BridgeMind UX — 🟡 IN PROGRESS (Phase 03 ✅; Phase 04 Team Orchestration planning)
Phase: 04 — Team Orchestration — 🟡 IN PROGRESS (04-01 ✅ closed; 04-02 next)
Plan: 04-01 worktree-scope + fast-create ✅ CLOSED (90ac3f7) · 04-02 persistence/resume (plan next) · 04-03 orchestrator (headline)
Status: 04-01 loop CLOSED. **🚢 v0.1.1 RELEASED 2026-06-03 (Latest)** — patch fixing GUI-launch agent spawn (minimal PATH → claude/cursor ENOENT; now inject PATH). User-verified terminal spawns. v0.1.0 demoted.
Prior: **v0.1.0 RELEASED 2026-06-03** — tag v0.1.0 + GitHub Release (private repo) with arm64 .dmg. Release-readiness audit (1 blocker/7 warns/8 polish): blocker FIXED (hooks now bundled as app resources + staged at runtime; {{WRITER}} quoted for spaced paths), cleanups applied (mac-only targets, real Cargo metadata, root README+MIT LICENSE, stale ~/Memory sibling retired). core 11 tests pass; bundle verified end-to-end. Phase 04 = 3 plans; 1/3 done.
Last activity: 2026-06-03 — released v0.1.0 then v0.1.1 (GUI-PATH spawn fix); release UNIFY'd → .paul/RELEASE-v0.1.1-SUMMARY.md

Progress:
- Milestone v0.1: [██████████] 100% (Spike ✅, Spine ✅, Supervisor+Queue ✅) — SHIPPED
- Milestone v1: [████▱▱▱▱▱▱] ~40% (Phase 03 ✅; Phase 04 1/3; Phase 05 HUD/Scheduler/Voice later)
- Phase 04 (Team Orchestration): [███▱▱▱▱▱▱▱] ~33% — 04-01 ✅, 04-02/04-03 remain

## Loop Position

```
PLAN ──▶ APPLY ──▶ UNIFY
  ✓        ✓        ✓     [04-01 loop closed — ready to PLAN 04-02]
```
Phase 00 Spike ✓ · 01 Spine ✓ · 02 Supervisor+Queue ✓ (v0.1) · 03 Workspaces+Browser ✓ · 04 Team Orchestration 🟡 (1/3).
PR: #47 (v0.1, head `feat/agent-teams`). Phase 03 on branch `feat/agent-teams-workspaces-browser` — no PR yet.

### Git State
Branch: main (4c15661). Merges: PR #1 (Phase 03+04-01), PR #2 (release/v0.1.0 → dca35f8), PR #3 (fix/gui-path-spawn → 869ad20).
Tags: **v0.1.0** (dca35f8) · **v0.1.1** (869ad20, Latest) → GitHub Releases with arm64 .dmg. v0.1.0 demoted.
Key commits: 618bd63 (bundle hooks + polish) · 16674b0 (GUI PATH fix) · 4c15661 (lock+STATE).
Note: `gh` requires `env -u GITHUB_TOKEN` (bad GITHUB_TOKEN in env; keyring auth works once unset).

## Decisions

| # | Decision | Source |
|---|---|---|
| D1 | Hook-driven adapter (not headless-stream, not PTY-scrape) | spike |
| D2 | B1 overturned — cursor is hook-driven, zero scraping | spike |
| D3 | B3 = greenfield standalone (reference Vibeyard hooks, don't fork) | user |
| D4 | State struct `{state, waiting_reason∈approval\|question\|turn_end\|rate_limit, needs_human}` | spec (B4) |
| D5 | MVP harnesses = claude + cursor; codex later | spec |
| D6 | State files in app-support dir, never the repo | Tier-6 |
| D7 | B5 reattach = **within-session retention** (PTY in Rust core; survives in-app nav); cross-restart daemon → v1 | RESOLVED (goal 2026-06-02) |
| D8 | **Tauri** stack confirmed (Rust core + web UI + xterm.js) | LOCKED (goal 2026-06-02) |
| D12 | Goal: deliver MVP = Phase 02 (local working app); phases 03/04 (v1/v2) are post-MVP | goal 2026-06-02 |
| D9 | **`needs_human` = the hook's POLICY decision (defer non-allowlisted), NOT the event type** — `beforeShell` fires on every command; auto-allow ⇒ empty queue ⇒ no product | advisor 2026-06-02 |
| D10 | **Model A** (MVP): hook detects + defers → harness's native prompt → human answers in live PTY; **no app-side approval UI** (Model B) until Phase 02+ | advisor 2026-06-02 |
| D11 | Phase 01 build is **Rust** (`core/state-adapter`) — low-regret core under any UI framework; ratify at plan approval | this plan |
| D15 | **Worktree scoping = git-root detect + cone sparse-checkout** (subfolder targets materialize only that subtree); worktree root at `<git_root>/.agent-teams-worktrees/<id>` | Phase 04 / 04-01 |
| D16 | **Hooks ship as Tauri `bundle.resources` (map form → `$RESOURCE/hooks`), staged at runtime to a writable exec-bit-correct dir; `{{WRITER}}` quoted in templates** for spaced bundle paths. Packaged app no longer depends on the source tree. | v0.1.0 release |
| D17 | **First release = unsigned ad-hoc arm64 .dmg**, private GitHub Release; Gatekeeper via `xattr -dr com.apple.quarantine`. Signing/notarization (paid Apple Dev) deferred; universal/Intel deferred. | v0.1.0 release |
| D18 | **GUI launch loses shell PATH** → `Supervisor::spawn` injects a PATH (login-shell PATH + prepend /opt/homebrew/bin, /usr/local/bin, ~/.local/bin, ~/.cargo/bin) so claude/cursor resolve. Login-shell capture alone was insufficient here; the explicit prepend is load-bearing. | v0.1.1 fix |

## Session Continuity

Last session: 2026-06-03
Stopped at: 🚢 v0.1.1 RELEASED (Latest) — GUI-launch agent spawn fixed (PATH injection), user-verified. Release loop UNIFY'd → .paul/RELEASE-v0.1.1-SUMMARY.md. Release was an unplanned ship task atop closed 04-01; NO phase transition (Phase 04 still 1/3).
Next action: `/paul:plan` Phase 04 Plan 04-02 (persistent/resumable sessions — claude --resume on reopen)
Resume file: .paul/RELEASE-v0.1.1-SUMMARY.md (release) · .paul/phases/04-team-orchestration/04-01-SUMMARY.md (last plan)
Resume context: v0.1.1 shipped from main (4c15661). Phase 04 = Team Orchestration (3 plans); 04-01 ✅, next 04-02 persistence/resume, then 04-03 orchestrator (headline). Deferred (see RELEASE summary): signing/notarization, universal/Intel, state-writer python3 dep, needs_human amber dot, ~/Memory source bundle-id (latent), repo private. Gotchas: `gh` needs `env -u GITHUB_TOKEN`; arm64-only + unsigned (xattr). Phase 05 = HUD/Scheduler/Voice.

## Notes

- Flat→scaffold transition: this project ran Phase 00 (spike) as a flat PRD+SUMMARY loop, then graduated to full `.paul/` at Phase 01 (user choice). The flat `SUMMARY.md` at project root IS the Phase 00 summary — not migrated, referenced in place.
- Spike artifacts in `/tmp/at-spike/` are EPHEMERAL — Task 2 of Plan 01-01 ports `state.sh` into `core/hooks/` before they're reaped.
