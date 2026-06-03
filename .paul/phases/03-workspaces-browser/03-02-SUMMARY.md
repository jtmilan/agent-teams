---
phase: 03-workspaces-browser
plan: 02
subsystem: ui
tags: [tauri, iframe, screencapture, preview, browser, csp]

requires:
  - phase: 03-workspaces-browser
    provides: workspace grid host, relayout()
  - phase: 02-supervisor-queue
    provides: Tauri command registry, generate_handler!
provides:
  - right-side Browser pane (iframe preview of localhost / any URL)
  - tabs + recents + URL normalization
  - region Capture → temp file → Preview markup (annotate before paste)
  - open_external escape hatch for X-Frame-Options sites
affects: [v1 HUD, v2 in-window editor]

tech-stack:
  added: []
  patterns:
    - "iframe lives in our DOM (inherits grid/resize/z-index); CSP=null frames localhost"
    - "blocking screencapture runs on async command + spawn_blocking (no UI freeze)"
    - "macOS binaries spawned via std::process -> no new Tauri capability"

key-files:
  created: []
  modified:
    - app/src/main.js
    - app/src/index.html
    - app/src/styles.css
    - app/src-tauri/src/lib.rs

key-decisions:
  - "Browser = iframe + open_external escape hatch (advisor)"
  - "Capture = macOS screencapture spawned from Rust (no new capability)"
  - "capture_region is async + spawn_blocking so the -i crosshair can't freeze the webview"
  - "Capture changed clipboard-direct -> temp file + Preview markup (user request during verify)"

patterns-established:
  - "URL normalize: localhost/bare host:port -> http, else https"
  - "toggle pane -> relayout() so terminals refit to the resized #main"

duration: ~75min (incl. live verify)
started: 2026-06-02T16:10:00Z
completed: 2026-06-02T17:40:00Z
---

# Phase 03 Plan 02: Browser Pane + Capture Summary

**Right-side Browser pane that frames any localhost/URL in an in-DOM iframe (tabs, recents, URL bar, open-in-OS-browser), plus a region Capture that saves to a temp PNG and opens Preview for markup before pasting into an agent.**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~75 min (incl. live verify) |
| Files modified | 4 (main.js, index.html, styles.css, lib.rs) |
| New Tauri commands | 2 (`capture_region`, `open_external`) |
| New capability | 0 (process spawn needs no ACL — confirmed by clean build) |

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: ⌘B + topbar 🌐 Browser toggle the pane; relayout refits terminals | Pass | Live-verified |
| AC-2: iframe frames a real localhost dev app | Pass | `localhost:5173` rendered the Archon UI live |
| AC-3: Tabs + recents (seeded) + URL normalize | Pass | `localhost:8799` → `http://localhost:8799/`; recents 5173/3000 |
| AC-4: ↗ open_external for X-Frame-Options sites | Pass | Command built + registered; spawns `open <url>` |
| AC-5: 📷 Capture → annotate → paste | Pass | After Screen Recording grant; now region → temp PNG → Preview markup → ⌘A ⌘C → paste |
| AC-6: cargo build app ✓; core tests green | Pass | cargo build ✓; `core/` 10 tests pass |
| AC-7: No new Tauri capability needed | Pass | Clean build with unchanged capabilities/default.json |

## Accomplishments

- `#browser` aside as the third flex child (`#rail | #main | #browser`), iframe `sandbox="allow-same-origin allow-scripts allow-forms allow-popups"`; CSP `null` frames localhost freely.
- Two dependency-free Rust commands: `capture_region` (async + `spawn_blocking`) and `open_external`.
- Live-verified the iframe framing a running dev server, plus Capture end-to-end once macOS Screen Recording was granted.

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src/index.html` | Modified | `#browser` aside (header/url bar/tabs/recents/iframe), topbar Browser button |
| `app/src/styles.css` | Modified | browser column, url bar, tab strip, recents, toast |
| `app/src/main.js` | Modified | tabs/recents/navigate/normalize, toggleBrowser+relayout, ⌘B, doCapture/openExternal |
| `app/src-tauri/src/lib.rs` | Modified | `capture_region` (→ temp PNG → Preview), `open_external`, registration |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| iframe in our DOM + ↗ escape hatch | Inherits grid/resize; ↗ handles X-Frame-Options refusals | No webview/window juggling |
| async capture_region + spawn_blocking | `-i` blocks until drag done; main thread would freeze | Webview stays responsive during capture |
| Capture → Preview markup (not clipboard) | User wanted to draw/highlight before pasting | screencapture `-i <file>` then `open -a Preview`; returns path |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Scope change (verify-driven) | 1 | Capture: clipboard-direct → temp file + Preview markup |
| Environment findings | 2 | macOS Screen Recording perm required; stale duplicate .app bundle |

- **Capture markup** (commit `865fc4d`): plan shipped `screencapture -i -c -x` (region→clipboard). User asked to annotate first → now saves a temp PNG and opens Preview; the exact floating-thumbnail Markup editor can't be force-opened from the CLI, so Preview is the deterministic equivalent.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| Capture failed: "could not create image from rect" | macOS Screen Recording not granted to the dev process (Cursor). Granted → works. |
| Wrong window observed | `open -b com.jeffrymilan.agentteams` launched a stale release `.app` from a different checkout (`~/Memory/apps/agent-teams`). Killed it; relaunched the dev build from `~/agent-teams`. |

## Next Phase Readiness

**Ready:** Browser preview + Capture-to-markup support the "see the UI issue → hand it to an agent" loop; iframe pattern reusable for v2 in-window surfaces.
**Concerns:** Stale `~/Memory/apps/agent-teams` checkout shares the bundle id — avoid `open -b`. Capture markup ends in Preview (manual ⌘A ⌘C copy) rather than auto-clipboard.
**Blockers:** None.

---
*Phase: 03-workspaces-browser, Plan: 02*
*Completed: 2026-06-02*
