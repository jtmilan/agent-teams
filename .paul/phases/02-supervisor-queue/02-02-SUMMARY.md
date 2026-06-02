---
phase: 02-supervisor-queue
plan: 02
subsystem: ui
tags: [tauri, xterm, webview, pty, vanilla]
requires:
  - phase: 02-supervisor-queue (01)
    provides: Supervisor (PTY spawn/write/snapshot/lifecycle)
provides:
  - Tauri v2 desktop shell (vanilla frontend, no framework)
  - backend commands over the Supervisor registry (spawn/send_input/read_output/list_workspaces/list_queue)
  - live PTY terminal via xterm.js (ESM-vendored, no bundler)
key-files:
  created: [app/src-tauri/src/lib.rs, app/src/index.html, app/src/main.js, app/src/styles.css, app/src/vendor/*]
key-decisions:
  - "create-tauri-app vanilla scaffold (known-good v2 baseline) + wired core crates by path"
  - "withGlobalTauri + ESM-vendored xterm → static frontend, zero bundler"
  - "app/ excluded from the cargo workspace (own build/target); path deps to core/*"
completed: 2026-06-02
---

# Phase 02 Plan 02: Tauri Shell + xterm Terminal

**A Tauri v2 desktop app whose Rust backend holds a registry of PTY Supervisors and exposes spawn/input/output/queue commands, with a vanilla xterm.js frontend that renders a live agent session you can type into. Builds clean (tauri 2.11.2 + supervisor + state-adapter) and boots via `tauri dev` (reached `Running target/debug/app`, no panic).**

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|---|---|---|
| AC-1: Tauri app builds | **Pass** | `cargo build` (debug) clean in 56s; `tauri dev` compiled + launched |
| AC-2: backend commands over supervisor | **Pass** | `spawn_workspace/send_input/read_output/list_workspaces/list_queue` compile + registered in `generate_handler!` |
| AC-3: live terminal wired | **Pass (build/boot)** | xterm renders; `term.onData → send_input`; 150ms poll of `read_output` appends deltas. Visual = 02-03 human-verify |

## Files
| File | Change | Purpose |
|---|---|---|
| `app/src-tauri/src/lib.rs` | Rewritten | AppState{Mutex<HashMap<id,Supervisor>>, hooks_dir, state_root} + 5 commands |
| `app/src-tauri/Cargo.toml` | Modified | + supervisor + state-adapter path deps |
| `Cargo.toml` (workspace) | Modified | `exclude = ["app"]` |
| `app/src/{index.html,main.js,styles.css}` | Rewritten | terminal UI (+ rail/modal/hotkey from 02-03) |
| `app/src/vendor/{xterm.mjs,xterm.css,addon-fit.mjs}` | Created | ESM-vendored xterm 6.0.0 |

## Deviations
- Frontend for 02-02 (terminal) and 02-03 (queue/modal/hotkey) built in one cohesive pass — see 02-03-SUMMARY.
- Custom Tauri commands assumed ACL-exempt (v2: app-defined commands are directly invokable; plugins need permissions) — confirm at human-verify if any command errors.

## Next
02-03 (folded in this pass): queue rail + new-workspace modal + ⌘⇧J. Then the MVP human-verify.

---
*Phase 02-supervisor-queue, Plan 02 · 2026-06-02*
