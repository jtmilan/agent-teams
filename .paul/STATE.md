# Agent Teams — STATE

## Current Position

Milestone: v1 — BridgeMind UX — 🟡 IN PROGRESS (Phase 03 ✅; Phase 04 Team Orchestration planning)
Phase: 04 — Team Orchestration — 🟡 PLANNING (04-01 created, awaiting approval)
Plan: 04-01 worktree-scope + fast-create (created) · 04-02 persistence/resume (next) · 04-03 orchestrator (headline, next)
Status: Phase 03 CLOSED + live-verified. Phase 04 opened (user redefined it = Team Orchestration; HUD/Scheduler/Voice → Phase 05). 04-01 PLAN written. Branch feat/agent-teams-workspaces-browser (8 commits incl. broadcast); not merged.
Last activity: 2026-06-03 — Phase 04 PLAN 04-01 created (worktree scoping + faster create); cleaned 1.5GB orphan worktrees from ~/Memory

Progress:
- Milestone v0.1: [██████████] 100% (Spike ✅, Spine ✅, Supervisor+Queue ✅) — SHIPPED
- Milestone v1: [███▱▱▱▱▱▱▱] ~30% (Phase 03 ✅; Phase 04 planning; Phase 05 HUD/Scheduler/Voice later)
- Phase 04 (Team Orchestration): [▱▱▱▱▱▱▱▱▱▱] 0% — 04-01 planned, 0/3 plans applied

## Loop Position

```
PLAN ──▶ APPLY ──▶ UNIFY
  ✓        ○        ○     [Phase 04 / Plan 04-01 created, awaiting approval]
```
Phase 00 Spike ✓ · 01 Spine ✓ · 02 Supervisor+Queue ✓ (v0.1) · 03 Workspaces+Browser ✓ · 04 Team Orchestration 🟡 PLAN.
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

## Session Continuity

Last session: 2026-06-03
Stopped at: Phase 04 PLAN 04-01 created (worktree scoping + faster create), awaiting approval
Next action: review + `/paul:apply .paul/phases/04-team-orchestration/04-01-PLAN.md`
Resume file: .paul/phases/04-team-orchestration/04-01-PLAN.md
Resume context: Phase 04 = Team Orchestration (3 plans: 04-01 worktree-scope+create, 04-02 persistence/resume, 04-03 agent-to-agent orchestrator). 04-01 fixes the full-repo-worktree bloat via git-root detection + sparse-checkout (subfolder targets) and faster create (defaults + Enter + Quick Create). Cleaned 1.5GB of orphan vault-copy worktrees from ~/Memory. Capture needs Screen Recording perm; don't `open -b` (stale ~/Memory/apps/agent-teams bundle). Broadcast (⌘⇧I) shipped. Point workspaces at standalone repos, not vault subdirs, until 04-01 lands.

## Notes

- Flat→scaffold transition: this project ran Phase 00 (spike) as a flat PRD+SUMMARY loop, then graduated to full `.paul/` at Phase 01 (user choice). The flat `SUMMARY.md` at project root IS the Phase 00 summary — not migrated, referenced in place.
- Spike artifacts in `/tmp/at-spike/` are EPHEMERAL — Task 2 of Plan 01-01 ports `state.sh` into `core/hooks/` before they're reaped.
