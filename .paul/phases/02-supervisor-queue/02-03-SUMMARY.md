---
phase: 02-supervisor-queue
plan: 03
subsystem: ui
tags: [queue, ranked-inbox, modal, hotkey, xterm]
requires:
  - phase: 02-supervisor-queue (02)
    provides: Tauri shell + list_queue command (ranked states from the adapter)
provides:
  - ranked "who needs you" left rail (► marks needs_human; click to focus)
  - new-workspace modal (harness + repo + initial prompt → spawn)
  - ⌘⇧J jump-to-top-of-queue + ⌘N new + Esc; 1s queue poll
completed: 2026-06-02
---

# Phase 02 Plan 03: Queue UI + Modal + Hotkey

**The MVP's signature surface: a ranked left rail that polls `list_queue` (the adapter's `needs_human` ordering) and marks the agent that needs you with ►, a new-workspace modal that spawns a harness session in a worktree, and ⌘⇧J to jump straight to the top of the queue. This is the wedge — one ranked inbox of which agent needs you — wired to the live adapter.**

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|---|---|---|
| Ranked rail from adapter | **Pass (build/boot)** | `pollQueue` (1s) → `list_queue` → `renderRail`; needs_human rows get `.needs` + ► and sort first (server-side rank) |
| New-workspace modal | **Pass (build/boot)** | modal → `spawn_workspace(id,harness,repo)`; optional initial prompt sent as input |
| Jump-to-top hotkey | **Pass (build/boot)** | ⌘⇧J → `focusTop()` selects first needs_human (else first); ⌘N new; Esc closes |

Final visual + live-agent confirmation = the MVP human-verify checkpoint (below).

## Deviations
- Built together with 02-02 (one cohesive frontend) — no separate 02-03 PLAN file (folded). Logged here.
- **Global hotkey is in-app** (fires when the app is focused). OS-global summon (from any app) needs `tauri-plugin-global-shortcut` + a capability entry — deferred to v1 as a low-risk follow-on (avoided risking the MVP build). PRD §7 satisfied for in-app; OS-global noted.
- XSS-safe rail render (createElement + textContent, no innerHTML).

## Next Phase Readiness
**Ready:** the MVP app — spawn agents in worktrees, live xterm sessions, ranked queue, hotkey. Builds + boots.
**Concerns:** OS-global hotkey (v1); cursor rate_limit needs stderr tail (v1 scheduler); claude settings.local.json merge (not clobber) for non-fresh repos.
**Blockers:** None — pending the user's visual + live-agent verify.

---
*Phase 02-supervisor-queue, Plan 03 · 2026-06-02*
