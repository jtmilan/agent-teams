# Agent Teams — STATE

## Current Position

Milestone: v1 — BridgeMind UX — 🟡 IN PROGRESS (Phase 03 ✅; Phase 04 Team Orchestration 2/3)
Phase: 04 — Team Orchestration — 🟡 IN PROGRESS (04-01 ✅; 04-02 ✅ closed; 04-03 orchestrator next)
Plan: 04-01 worktree-scope ✅ CLOSED (90ac3f7) · 04-02 persistence/resume ✅ CLOSED (feat/agent-teams-phase04) · 04-03 orchestrator (headline) — NEXT
Status: 04-02 loop CLOSED. Resumable sessions: reopen continues prior conversation (claude --resume <id> / cursor --continue). Resume mechanic PROVEN headlessly (BANANA round-trip incl. worktree delete+recreate). core 17 tests pass; cargo check + node --check green. **GUI-verify pending** (cannot click Tauri headlessly). Work on branch `feat/agent-teams-phase04` (off main 4c15661) — NOT yet PR'd; will PR at phase end. Prior: 🚢 v0.1.1 RELEASED 2026-06-03 (GUI-launch PATH fix, D18).
Prior: **v0.1.0 RELEASED 2026-06-03** — tag v0.1.0 + GitHub Release (private repo) with arm64 .dmg. Release-readiness audit (1 blocker/7 warns/8 polish): blocker FIXED (hooks now bundled as app resources + staged at runtime; {{WRITER}} quoted for spaced paths), cleanups applied (mac-only targets, real Cargo metadata, root README+MIT LICENSE, stale ~/Memory sibling retired). core 11 tests pass; bundle verified end-to-end. Phase 04 = 3 plans; 1/3 done.
Last activity: 2026-06-03 — cut first release v0.1.0 (PR #2 merged → main, tagged, GitHub Release)

Progress:
- Milestone v0.1: [██████████] 100% (Spike ✅, Spine ✅, Supervisor+Queue ✅) — SHIPPED
- Milestone v1: [█████▱▱▱▱▱] ~50% (Phase 03 ✅; Phase 04 2/3; Phase 05 HUD/Scheduler/Voice later)
- Phase 04 (Team Orchestration): [██████▱▱▱] ~67% — 04-01 ✅, 04-02 ✅, 04-03 (orchestrator) remains

## Loop Position

```
PLAN ──▶ APPLY ──▶ UNIFY
  ✓        ✓        ✓     [04-02 loop closed — ready to PLAN 04-03 orchestrator]
```
Phase 00 Spike ✓ · 01 Spine ✓ · 02 Supervisor+Queue ✓ (v0.1) · 03 Workspaces+Browser ✓ · 04 Team Orchestration 🟡 (2/3).
PR: #47 (v0.1, head `feat/agent-teams`). Phase 03 on branch `feat/agent-teams-workspaces-browser` — no PR yet. Phase 04 (04-02 onward) on `feat/agent-teams-phase04` — PR at phase end.

### Git State
Branch: main (dca35f8). Feature work merged via PR #1 (Phase 03+04-01) and PR #2 (release/v0.1.0).
Tag: **v0.1.0** (dca35f8) → GitHub Release with `Agent.Teams_0.1.0_aarch64.dmg`.
Release commit: 618bd63 release(v0.1.0): bundle hooks + first-release polish.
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
| D19 | **Resume is CONVERSATION-level, not full git-state persistence.** Harnesses persist transcripts cwd-path-keyed (`~/.claude/projects/`), surviving worktree delete. A CLEAN worktree still resets to committed git state on restart; the existing dirty-keep sweep preserves uncommitted files. Do not over-claim "persistence". | 04-02 |
| D20 | **Session id is frontend-owned + persisted in localStorage; backend stays stateless across restart** (state_root is wiped on startup, D7). Resume = a frontend-driven replay (pass stored id + resume flag), NOT a live-PTY reattach. | 04-02 |
| D21 | **claude resume = dictated `--session-id <uuid>` (create) + `--resume <uuid>` (reopen); cursor = `--continue`** (no settable id; resumes most-recent-in-cwd, 1:1 with the pane). `session_args()` is a pure, unit-tested arg-builder. Proven headless before plumbing (BANANA round-trip incl. worktree delete+recreate). | 04-02 |

## Session Continuity

Last session: 2026-06-03
Stopped at: 04-02 loop CLOSED (persistence/resume). On branch `feat/agent-teams-phase04` (off main 4c15661). 04-02 implemented + headless-verified + core 17 tests pass; GUI-verify pending. Goal: finish Phase 04 (04-03 orchestrator next) — do not stop.
Next action: `/paul:plan` Phase 04 Plan 04-03 (agent-to-agent orchestrator — the phase headline)
Resume file: .paul/phases/04-team-orchestration/04-02-SUMMARY.md
Resume context: Phase 04 work lives on `feat/agent-teams-phase04` (NOT p0/pool worktrees — main-worktree checkout to avoid the orphan-sweep yanking a pool dir mid-session). PR to main at PHASE END (after 04-03). 04-02 = resumable conversations (D19–D21). 04-03 = orchestrator: talk to one bridge → it synthesizes + dispatches per-pane tasks to claude/cursor (broadcast ⇉ is the dumb primitive; this is the smart layer). Two GUI-verify checklists pending (04-02 resume + 04-03 orchestrator) — consolidated at phase end for the user (cannot drive Tauri headlessly). Release gotchas still apply: arm64-only dmg; unsigned; `gh` needs `env -u GITHUB_TOKEN`.

## Notes

- Flat→scaffold transition: this project ran Phase 00 (spike) as a flat PRD+SUMMARY loop, then graduated to full `.paul/` at Phase 01 (user choice). The flat `SUMMARY.md` at project root IS the Phase 00 summary — not migrated, referenced in place.
- Spike artifacts in `/tmp/at-spike/` are EPHEMERAL — Task 2 of Plan 01-01 ports `state.sh` into `core/hooks/` before they're reaped.
