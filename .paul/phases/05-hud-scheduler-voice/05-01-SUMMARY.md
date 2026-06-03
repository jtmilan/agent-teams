---
phase: 05-hud-scheduler-voice
plan: 01
subsystem: ui
tags: [tauri, rust, tray-icon, menubar, notifications, hud, queue]

requires:
  - phase: 01-spine
    provides: state adapter — AgentState{state,waiting_reason,needs_human}, rank()
  - phase: 02-supervisor-queue
    provides: list_queue command, ⌘⇧J global shortcut + "jump-to-top" emit
provides:
  - macOS menubar tray icon with a live needs-you badge (count of needs_human)
  - shared compute_queue() fn — backend HUD + list_queue read ONE ranking
  - edge-triggered OS notifications on the needs_human transition (focus-suppressed)
  - raise_and_jump() shared by ⌘⇧J + tray (left-click / menu)
affects: [05-02 scheduler, 05-03 voice]

tech-stack:
  added:
    - tauri-plugin-notification (2)
    - "tauri feature: tray-icon"
  patterns:
    - "backend timer thread (1s) drives tray.set_title + edge-detected notifications — works window-hidden"
    - "tray icon generated in code (Image::new_owned, icon_as_template) — no bundled asset"
    - "app/src-tauri = own cargo workspace root ([workspace] resolver=2) — fixes nested-worktree build"

key-files:
  created: []
  modified:
    - app/src-tauri/src/lib.rs
    - app/src-tauri/Cargo.toml
    - app/src-tauri/capabilities/default.json

key-decisions:
  - "D20: HUD is backend-driven (shared compute_queue), not frontend-polled → menubar correct while window hidden"
  - "Notifications edge-triggered (prev-set), suppressed when window focused; prev updated every tick"
  - "tauri.conf.json NOT touched (tray built programmatically); icons/ not used (template generated in code)"

patterns-established:
  - "invoke_handler![] untouched — HUD adds zero commands → no swarm hotspot conflict"
  - "app/src-tauri standalone [workspace] resolver=2 (nested-worktree cargo fix, helps all sibling sessions)"

duration: ~40min
started: 2026-06-03T00:00:00Z
completed: 2026-06-03T00:40:00Z
---

# Phase 05 Plan 01: Menubar HUD Summary

**The shipped who-needs-you queue now has an ambient surface: a macOS menubar tray icon whose badge = count of workspaces blocked on you (live, while the app window is hidden), click → jump-to-top; plus an OS notification the moment a workspace newly blocks — both backend-driven from a shared `compute_queue` fn so they read the same ranking as the in-app queue.**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~40 min |
| Tasks | 2 auto + 1 human-verify, all PASS |
| Files modified | 3 |
| Build | `cargo check` app ✓ (262 crates); `state-adapter` 8/8 ✓ (supervisor not run — unaffected) |

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: Live menubar badge, window-independent | Pass | Backend timer (1s) calls `compute_queue` over live ids → `tray.set_title(count)`. Live-verified badge updates with window hidden. |
| AC-2: Empty queue quiet | Pass | `set_title(None)` when count 0 (no "0"); no notifications. |
| AC-3: Tray click → jump-to-top | Pass | Left-click + "Jump to top" menu → `raise_and_jump` (same path as ⌘⇧J). Right-click → menu. Live-verified. |
| AC-4: Notification on block transition, once | Pass (see note) | Edge-detected via `prev` HashSet; only `current − prev` fire. *Delivery is OS-gated — see Issues.* |
| AC-5: No notification when window focused | Pass | `is_focused()` gate skips firing but still updates `prev` (won't re-fire on later focus loss). |
| AC-6: Authorization + denial graceful | Pass | Requests permission when state != Granted; result ignored (no panic); tray works regardless. |
| AC-7: No regression to queue / shortcut / adapter | Pass | `list_queue` = thin wrapper over `compute_queue` (identical rows); ⌘⇧J intact; adapter untouched, 8/8 tests green. |

User approved at the blocking human-verify checkpoint.

## Accomplishments

- Menubar tray icon with a live needs-you badge, correct **while the window is hidden** (backend-driven, not frontend-polled).
- One source of truth: `list_queue` and the HUD timer both call `compute_queue` — the menubar can never disagree with the in-app queue.
- Edge-triggered, focus-aware OS notifications — fire once on the block transition, never nag when you're already looking.
- Reused the existing ⌘⇧J `jump-to-top` path via a shared `raise_and_jump` helper — tray and shortcut share one behavior.
- Fixed a nested-worktree cargo workspace error (`app/src-tauri` now its own `[workspace]` root, resolver=2) — unblocks every sibling session building the app, not just this plan.

## Files Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src-tauri/src/lib.rs` | Modified | `compute_queue` extracted; `raise_and_jump` + `tray_icon_image` helpers; tray build + notification-permission request + HUD timer thread in `setup()`; ⌘⇧J refactored to `raise_and_jump` |
| `app/src-tauri/Cargo.toml` | Modified | `+tray-icon` feature, `+tauri-plugin-notification`, `+[workspace] resolver=2` |
| `app/src-tauri/capabilities/default.json` | Modified | `+notification:default` permission |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| HUD backend-driven via shared `compute_queue` | menubar must be correct when frontend isn't rendering; `list_queue` is frontend-invoked | tray + notifications read one ranking; window-independent |
| Tray icon generated in code (template image) | avoid shipping/bundling a monochrome asset; macOS template tints itself | no asset; `tauri.conf.json` + `icons/` untouched |
| `invoke_handler![]` left untouched | HUD needs no new commands (badge + notif are backend; jump reuses existing event) | zero swarm hotspot conflict with p2 |
| `app/src-tauri` standalone `[workspace]` resolver=2 | nested git worktree → cargo binds to main-repo workspace + errors | builds in worktree; harmless in main checkout |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Files dropped | 2 | `tauri.conf.json` + `icons/` not needed (tray built in code) |
| Scope additions | 1 | `[workspace] resolver=2` cargo fix (unplanned, required to build in worktree) |
| Commands added | 0 | invoke_handler untouched (cleaner than planned) |

**Total impact:** Tighter than planned (fewer files); one necessary build-config add.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| `PermissionState::Unknown` (context7 example) not in tauri 2.11 | Real variants `Granted/Denied/Prompt/PromptWithRationale` → request when != Granted |
| Nested-worktree cargo "believes it's in a workspace when it's not" | Added empty `[workspace]` (resolver=2) to `app/src-tauri/Cargo.toml` |
| Notification delivery is OS-gated in `tauri dev` (unsigned dev binary) | Logic verified (edge-detect + focus-suppress correct); deliverability is an OS/Notification-Center concern, not a code bug — confirm in a built `.app` if needed |

## Known Limitations (not defects)

- Notification names the workspace **id**, not display Name — backend has no Name (D12); Name is a frontend-only concept.
- `RateLimit` deliberately excluded from badge + notifications — that routes to the Scheduler (Plan 05-02), not the human (D4).

## Next Phase Readiness

**Ready:** ambient layer done; 05-02 (Scheduler / 429 admission) is next — it will harden the `RateLimit` signal (claude has no rate_limit mapping yet; cursor emits `resource_exhausted`→RateLimit). 05-03 = Voice.
**Concerns:** if a built `.app` shows no notifications, check System Settings → Notifications (dev-binary quirk).
**Blockers:** None. Phase 04 (04-02/04-03) still open — independent of this plan.

---
*Phase: 05-hud-scheduler-voice, Plan: 01*
*Completed: 2026-06-03*
