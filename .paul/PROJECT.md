# Agent Teams — PROJECT

> Derived from `PRD.md` (the full product spec) + post-spike locked decisions. PRD remains the source of truth for product detail; this file is the PAUL-facing distillation.

## Value proposition

A local macOS app that runs a **team of interactive coding agents** — each workspace pinned to a harness (Claude Code / Cursor / Codex) + model — and surfaces **one ranked queue of which agent needs you right now.** Kills the "alt-tab hunting for the stalled session" tax. Attention is the bottleneck; this manages it.

**The wedge (the only durable asset):** a cross-harness **state adapter** that normalizes every session to `{state, waiting_reason, needs_human}`. Queue / HUD / Scheduler are three views of that one signal. Build the spine once; everything rides it.

## Differentiation

- vs tmux/Warp/iTerm — they move bytes, have **zero model of agent state**.
- vs Cursor/single-agent IDEs — single agent, not a *team* manager.
- vs **Vibeyard** (the real incumbent, already on this machine) — un-owned ground: **(a) Cursor support** (Vibeyard backs claude/codex/gemini, not cursor) + **(b) one aggregated, ranked cross-session queue** (Vibeyard shows per-tab dots, never a single inbox).

## Core requirements

- Run ≥3 concurrent agent sessions, each pinned harness+model, isolated git worktrees.
- Time-to-notice a blocked agent: alt-tab hunting → **<2s** (Queue + global hotkey).
- Zero missed blocks across claude + cursor (codex later); cursor detected as reliably as claude.

## Constraints & locked decisions

| # | Decision | Status | Rationale |
|---|---|---|---|
| D1 | **Hook-driven** state adapter — NOT headless-stream, NOT PTY-scrape | LOCKED (spike) | spike proved cursor *and* claude fire hooks in the CLI; no fragile scraper |
| D2 | **B1 overturned** — cursor is hook-driven, zero scraping | LOCKED (spike) | `.cursor/hooks.json` honored in CLI; `/tmp/at-spike/.state.log` evidence |
| D3 | **B3 = greenfield standalone** (not a Vibeyard fork) | LOCKED (user) | own interactive-terminal tool; *reference* Vibeyard's MIT hook configs, don't rebuild kanban/editor |
| D4 | **B4 state struct** `{state ∈ idle\|working\|waiting\|done\|error, waiting_reason ∈ approval\|question\|turn_end\|rate_limit, needs_human}` | LOCKED (spec) | queue ranks `needs_human`: approval > question > turn_end; `rate_limit` → scheduler, NOT you; claude `Stop` = turn-done ≠ blocked |
| D5 | MVP harnesses = **claude + cursor**; codex later | LOCKED | both rich-hook; codex weak (only `notify`) |
| D6 | State files live in **app-support dir**, never the repo | LOCKED (Tier-6) | `~/Library/Application Support/agent-teams/<id>/` — don't pollute git diff |
| D7 | **B5 reattach** (detached daemon vs tab-switch retention) | OPEN | shapes the PTY supervisor (Phase 2), NOT the adapter (Phase 1) — decide at Phase 2 plan |
| D8 | **Tauri** stack (Rust core + web UI) | RECOMMENDED, confirm at Phase 2 | Rust core (PTY/worktree/file-watch) is low-regret across UI frameworks; UI shell deferred |
| D9 | `needs_human` = the hook's POLICY decision (defer), NOT the event type | LOCKED (Phase 01) | `beforeShell` fires on every command; auto-allow ⇒ empty queue ⇒ no product |
| D10 | **Model A** — hook detects + defers → harness native prompt → human answers in live PTY; no app approval UI in MVP | LOCKED (Phase 01) | no app-side Model-B UI until Phase 02+ |
| D11 | Phase-01 core in **Rust** (`core/state-adapter`, dependency-free) | SHIPPED (Phase 01) | offline-testable; UI framework still open (D8) |
| D12 | **Workspace = frontend grouping** of per-PTY panes (no backend rename churn) | LOCKED (Phase 03) | wsId→paneIds map in the UI; pane id stays machine-safe (git branch), Name is display-only |
| D13 | **Browser preview = in-DOM iframe + `open_external` escape hatch** | LOCKED (Phase 03) | inherits grid/resize/z-index; CSP=null frames localhost; ↗ handles X-Frame-Options refusals |
| D14 | **Capture = macOS `screencapture` → temp file → Preview markup** | LOCKED (Phase 03) | annotate before paste; spawned via std::process (no new Tauri capability); needs Screen Recording perm |

## Validated (shipped & proven)

- ✅ **Cross-harness state adapter (the wedge)** — Phase 01. Hook-driven, claude+cursor, `{state, waiting_reason, needs_human}` + ranked queue. Block-signal verified from primary sources (Vibeyard `PermissionRequest`→input; cursor defer). 8 tests, AC-6 live-approved. Contract: `core/hooks/SIGNALS.md`.
- ✅ **No false-positive queue** — routine (allowlisted) commands stay `working`; only deferred commands raise `needs_human`. Confirmed live.
- ✅ **MVP app (Phase 02)** — Tauri desktop app: PTY supervisor + worktree isolation, live per-workspace terminals (claude TUI renders, user-confirmed), ranked queue, in-app + OS-global ⌘⇧J, **setup preset (N terminals) + tiled grid + per-tile maximize/close**, worktree cleanup-on-close. Milestone **v0.1 complete**. PR #47.
- ✅ **Workspaces + Browser/Capture (Phase 03 — v1 BridgeMind UX start)** — flat tiles consolidated into named **Workspaces** (two-section sidebar, create-with-N-agents + Name, per-row add-agent **harness picker**, group close, dormant reopen, click-to-focus); right-side **Browser** pane (in-DOM iframe frames `localhost`, tabs/recents, ↗ open-in-OS); region **Capture** → temp PNG → Preview markup → paste into an agent. Live-verified (user "all good"). 3 commits on `feat/agent-teams-workspaces-browser`.

## What's explicitly NOT this project

- Not a harness/inference reseller — it *orchestrates* existing harnesses (claude/cursor/codex CLIs on the user's own subscriptions).
- Not a Vibeyard extension (D3).
- Not (MVP) HUD/menubar, BYO-Scheduler/429-admission, voice, MCP Context Router, kanban, in-window editor — all roadmap (see ROADMAP.md).

## Reuse from sibling `apps/bridgespace`

~10% (B2, accepted): harness names + worktree-naming pattern. The interactive PTY supervisor + hook-driven adapter are **net-new** (the hard part). bridgespace is one-shot/approval-bypassed → never pauses → nothing to detect.

## Prior loop (spike)

Spike-gate PASSED 2026-06-02 — see `SUMMARY.md` (flat, at project root). Architecture proven build-ready; remaining work is build + spec, not existential.

---
*Last updated: 2026-06-02 after Phase 03 — v1 (BridgeMind UX) started: Workspaces + Browser/Capture shipped & live-verified (branch `feat/agent-teams-workspaces-browser`).*
