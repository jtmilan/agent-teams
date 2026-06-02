---
phase: 02-supervisor-queue
plan: 04
subsystem: ui
tags: [verification, bugfix, grid, preset, tiles, worktree-cleanup, pr]
provides:
  - live-verified terminal rendering (blank-bug root-caused + fixed)
  - tiled grid view (⌘G) + per-tile maximize/close + column selector
  - setup preset (1/2/4/6/9 terminals, auto folder + recents)
  - close_workspace (kill PTY + remove worktree); stale-state clear on startup
  - PR #47 (clean branch off origin/main)
completed: 2026-06-02
---

# Phase 02 Plan 04: Live Verification + Grid/Preset Polish

**After the initial 02-01/02/03 build, live user testing surfaced a blank-terminal bug; root-caused it methodically (headless probe proved backend capture; in-browser test proved xterm render) to a resize/SIGWINCH feedback loop + missing `TERM` + stale ghost sessions. Fixed all three, then added the BridgeMind-style surface the user asked for: tiled grid, setup preset, per-tile controls, worktree cleanup. Opened PR #47.**

## What was reconciled (plan vs actual)

The 3 planned plans (supervisor, Tauri shell, queue/modal/hotkey) all shipped. **Significant additional scope** was driven by live verification + user feedback — recorded here honestly rather than retro-fitted into the original plans.

## Verification-driven fixes

| Symptom | Root cause (how found) | Fix | Commit |
|---|---|---|---|
| Terminal blank / unresizing | PTY fixed at 30×100, never synced to xterm; no `TERM` | `TERM=xterm-256color`, `resize_pty` cmd, fit-sync | `0d43a6d` |
| Still blank on select | ResizeObserver + unconditional resize → SIGWINCH feedback loop; reset-on-select churned sync-update frames | per-workspace xterm (no reset/replay), dedup resize, drop ResizeObserver | `e52dd84` |
| Ghost sessions, unresponsive | `list_queue` scanned ALL on-disk event files (incl. dead prior runs) | wipe state dir on startup + filter queue to live registry | `3c8b38a` |

**Diagnostic method:** headless probe (`examples/probe_claude.rs`) proved the backend captured claude's real output (the trust prompt, 1435 bytes); an in-browser xterm test proved it rendered those exact bytes. That isolated the bug to the frontend pipeline — not capture or rendering.

## Feature additions (user-requested)

| Feature | Commit |
|---|---|
| OS-global ⌘⇧J (global-shortcut plugin) | `a2c7d37` |
| Tiled grid view (⌘G), auto N×N | `cf34a4d` |
| Setup preset (1/2/4/6/9 terminals), auto folder + recent chips | `9b0932f` |
| Per-tile close/maximize, `close_workspace` (PTY kill + worktree removal) | `9b0932f` |
| Per-tile maximize (⤢) + grid column selector | `16a80f7` |

## Verification

- 10 Rust tests green; release `Agent Teams.app` bundles.
- **Live (user-confirmed):** claude TUI renders in-app (Claude Code v2.1.160).
- **Headless (Playwright):** frontend renders + degrades gracefully; grid 2×2 tiles + headers/close verified; setup wizard (auto-folder + recents + count tiles) verified.

## Acceptance Criteria (Phase 02 overall)

| Criterion | Status |
|---|---|
| Spawn ≥3 concurrent pinned agent sessions in isolated worktrees | **Pass** (preset spawns N; each its own worktree) |
| Live PTY terminals you can type into | **Pass** (user-confirmed) |
| One ranked who-needs-you queue + jump hotkey | **Pass** (rail + ⌘⇧J in-app & OS-global) |
| Cursor support | **Pass** (harness=cursor; hook-driven) |

## Housekeeping
- Cleaned 11 stale worktrees + branches from earlier runs (one-time sweep; `close_workspace` prevents recurrence).
- PR #47 opened: clean `feat/agent-teams` branch off origin/main, only `apps/agent-teams`.

## Deviations / known follow-ons
- Drag-resize grid gutters deferred (column selector + maximize cover the practical need).
- Each agent in a git repo = its own worktree (isolation; each claude shows a trust prompt). Non-git folder = shared.
- v1/v2 (HUD, scheduler/429, voice, MCP, kanban) unchanged — post-MVP.

---
*Phase 02-supervisor-queue, Plan 04 (verification + polish) · 2026-06-02*
