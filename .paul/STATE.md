# Agent Teams — STATE

## Current Position

Milestone: v0.1 — MVP — ✅ COMPLETE (kills pain #1: blocked-state blindness)
Phase: 02 — Supervisor + Queue — ✅ COMPLETE (live-verified). Milestone v0.1 done.
Plan: 02-01 ✅ supervisor · 02-02 ✅ Tauri+xterm · 02-03 ✅ queue/modal/hotkey · 02-04 ✅ live-verify + grid/preset/tiles
Status: MVP SHIPPED. App builds + runs; claude TUI renders live (user-confirmed); grid/preset/per-tile/cleanup landed. PR #47 open (clean branch off origin/main). Loop closed.
Last activity: 2026-06-02 — Phase 02 UNIFY; milestone v0.1 complete; PR #47; stale worktrees swept

Progress:
- Milestone v0.1: [██████████] 100% (Spike ✅, Spine ✅, Supervisor+Queue ✅)
- Phase 02 (Supervisor + Queue): [██████████] 100%

## Loop Position

```
PLAN ──▶ APPLY ──▶ UNIFY
  ✓        ✓        ✓     [Phase 02 closed — MILESTONE v0.1 COMPLETE]
```
Phase 00 Spike ✓ · Phase 01 Spine ✓ · Phase 02 Supervisor+Queue ✓ — all loops closed.
PR: https://github.com/jtmilan/memory/pull/47 (head `feat/agent-teams`, base main).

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

Last session: 2026-06-02
Stopped at: Phase 01 (Spine) COMPLETE — adapter shipped, loop closed (SUMMARY written)
Next action: `/paul:plan` Phase 02 (Supervisor + Queue). Phase commit offered, pending user go-ahead.
Resume file: .paul/phases/01-spine/01-01-SUMMARY.md
Resume context: core/state-adapter/ + core/hooks/SIGNALS.md; Phase 02 opens B5 (reattach) + Tauri confirm

## Notes

- Flat→scaffold transition: this project ran Phase 00 (spike) as a flat PRD+SUMMARY loop, then graduated to full `.paul/` at Phase 01 (user choice). The flat `SUMMARY.md` at project root IS the Phase 00 summary — not migrated, referenced in place.
- Spike artifacts in `/tmp/at-spike/` are EPHEMERAL — Task 2 of Plan 01-01 ports `state.sh` into `core/hooks/` before they're reaped.
