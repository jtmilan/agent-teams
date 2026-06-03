# Agent Teams — STATE

## Current Position

Milestone: v1 — BridgeMind UX — 🟡 IN PROGRESS (Phase 03 ✅; Phase 04 Team Orchestration planning)
Phase: 04 — Team Orchestration — 🟡 IN PROGRESS (04-01 ✅ closed; 04-02 next)
Plan: 04-01 worktree-scope + fast-create ✅ CLOSED (90ac3f7) · 04-02 persistence/resume (plan next) · 04-03 orchestrator (headline)
Status: 04-01 loop CLOSED (PLAN✓ APPLY✓ UNIFY✓), live-verified. SUMMARY written. core 11 tests pass; app builds clean. Branch feat/agent-teams-workspaces-browser (10 commits); not merged. Phase 04 = 3 plans; 1/3 done (NOT a phase transition yet).
Last activity: 2026-06-03 — Phase 04 / 04-01 UNIFY complete (scoped sparse worktrees + faster create)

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
Last commit: docs(agent-teams) Phase 03 UNIFY (branch tip) · Branch: feat/agent-teams-workspaces-browser
Feature branches merged: none (Phase 03 not yet merged to main)
Phase 03 commits: af3d49d (workspaces) · 8d511a9 (browser+capture) · 865fc4d (verify-fixes) · 7f6cd25 (state) · + UNIFY docs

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

## Session Continuity

Last session: 2026-06-03
Stopped at: Phase 04 / 04-01 loop CLOSED (worktree scoping + faster create), live-verified
Next action: `/paul:plan` Phase 04 Plan 04-02 (persistent/resumable sessions — claude --resume on reopen)
Resume file: .paul/phases/04-team-orchestration/04-01-SUMMARY.md
Resume context: Phase 04 = Team Orchestration (3 plans). 04-01 ✅ (scoped sparse worktrees + fast create, commit 90ac3f7). Next: 04-02 persistence/resume, then 04-03 agent-to-agent orchestrator (headline). Cleaned 1.5GB orphan worktrees from ~/Memory earlier. Capture needs Screen Recording perm; don't `open -b` (stale ~/Memory/apps/agent-teams bundle). Branch feat/agent-teams-workspaces-browser, 10 commits, not merged. Phase 05 = HUD/Scheduler/Voice.

## Notes

- Flat→scaffold transition: this project ran Phase 00 (spike) as a flat PRD+SUMMARY loop, then graduated to full `.paul/` at Phase 01 (user choice). The flat `SUMMARY.md` at project root IS the Phase 00 summary — not migrated, referenced in place.
- Spike artifacts in `/tmp/at-spike/` are EPHEMERAL — Task 2 of Plan 01-01 ports `state.sh` into `core/hooks/` before they're reaped.
