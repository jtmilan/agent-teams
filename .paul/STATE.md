# Agent Teams — STATE

## Current Position

Milestone: v0.1 — MVP (kills pain #1: blocked-state blindness)
Phase: 02 — Supervisor + Queue — BUILD COMPLETE, pending live verify (goal D12)
Plan: 02-01 ✅ PTY supervisor · 02-02 ✅ Tauri shell + xterm · 02-03 ✅ queue rail + modal + ⌘⇧J
Status: MVP packaged. Blank-terminal bug FIXED (e52dd84): diagnosed via headless probe (backend captures claude ✓) + in-browser test (xterm renders claude's bytes ✓) → real cause was a resize/SIGWINCH feedback loop + reset-on-select churn. Now per-workspace terminals + dedup'd resize. Release "Agent Teams.app" rebuilt. Pending: user relaunch + answer claude's trust prompt.
Last activity: 2026-06-02 — terminal renders live (user-confirmed) + grid view (cf34a4d) + setup preset (N terminals) / per-tile close / auto-folder+recents / worktree cleanup-on-close (9b0932f). Branch feat/agent-teams-mvp.

Progress:
- Milestone v0.1: [█████████░] ~95% (Spike ✅, Spine ✅, Supervisor ✅, Tauri MVP ✅; final live verify pending)
- Phase 02 (Supervisor + Queue): [█████████░] ~95% (built; human-verify to close)

## Loop Position

```
PLAN ──▶ APPLY ──▶ UNIFY
  ○        ○        ○     [Phase 02 — ready for /paul:plan]
```
Phase 01 (Spine) closed: PLAN ✓ → APPLY ✓ → UNIFY ✓ (`.paul/phases/01-spine/01-01-SUMMARY.md`).

Prior loop: Phase 00 Spike — PLAN ✓ → APPLY ✓ → UNIFY ✓ (closed; `SUMMARY.md` at project root).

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
