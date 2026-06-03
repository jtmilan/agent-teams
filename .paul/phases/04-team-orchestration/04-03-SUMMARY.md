---
phase: 04-team-orchestration
plan: 03
subsystem: api
tags: [orchestrator, claude-print, json-output, dispatch, tauri, bridge]

requires:
  - phase: 04-team-orchestration/04-02
    provides: per-pane session model; --no-session-persistence awareness (don't pollute resumes)
  - phase: 03-workspaces-browser
    provides: per-pane send_input, broadcast primitive, workspace/pane model
provides:
  - orchestrate(panes, goal) backend — headless claude synthesizes per-pane tasks
  - fail-safe two-layer parser (envelope.result → [{id,task}], known-id filter)
  - Bridge UI — goal → per-pane focus → synthesize → read-only preview → dispatch

tech-stack:
  added: []
  patterns:
    - "synthesizer = headless `claude -p --output-format json --no-session-persistence` (HOME cwd, injected PATH, stdin nulled)"
    - "two-layer parse: claude envelope JSON → .result string → inner [{id,task}] array"
    - "preview-then-dispatch: backend returns the mapping, frontend dispatches per-pane via send_input"

key-files:
  created: []
  modified:
    - core/supervisor/src/lib.rs
    - app/src-tauri/src/lib.rs
    - app/src/main.js
    - app/src/index.html
    - app/src/styles.css

key-decisions:
  - "D22: orchestrator synthesizer = headless claude -p json (session-less); broadcast stays the dumb primitive"
  - "D23: preview-then-dispatch (read-only preview, user confirms) — never auto-dispatch; fail-safe parse dispatches nothing on error"
  - "D24: per-pane focus is request-only (no data-model role); synthesis is claude-only, cursor panes only RECEIVE"

patterns-established:
  - "build_orchestration_prompt + parse_dispatch are pure, unit-tested (clean/fenced/prose/unknown-id/unparseable)"
  - "dispatch reuses the proven send_input + '\\n' path (same as create-flow seed prompt)"

duration: ~70min (incl. multi-session collision recovery)
started: 2026-06-03T08:25:00Z
completed: 2026-06-03T09:35:00Z
---

# Phase 04 Plan 03: Agent-to-Agent Orchestrator (Bridge) Summary

**Talk to ONE Bridge — a single goal — and a headless claude synthesizes a tailored task per pane; a read-only preview, then each task dispatches to its own pane. Broadcast (⇉) stays the dumb same-to-all primitive; the Bridge is the smart split-the-work layer. Synthesizer mechanic proven headlessly before plumbing.**

## Performance

| Metric | Value |
|--------|-------|
| Duration | ~70 min (incl. ~20 min recovering a multi-session worktree collision) |
| Tasks | 3 + headless pre-verification |
| Files modified | 5 |
| Tests | core 17 + app 5 (orchestrate) pass; cargo check + node --check green |

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: Synthesize per-pane tasks | Pass (headless) + Pending GUI | `claude -p --output-format json` probe returned one tailored task per pane; preview render is GUI |
| AC-2: Dispatch to own pane | Pass (logic) + Pending GUI | dispatchBridge → send_input per id; reuses proven per-pane path |
| AC-3: Fail-safe (no garbage dispatch) | Pass | `parse_failsafe_is_err` covers unparseable / no-array / zero-match / empty-task → Err; UI dispatches nothing |
| AC-4: Session-less, PATH, neutral cwd | Pass | `--no-session-persistence`, `$HOME` cwd, `supervisor::harness_path()`, `Stdio::null()` |
| AC-5: Broadcast untouched | Pass | broadcastTargets/grid/relayout/create unchanged; Bridge is a separate overlay |

## Verification Results

- **Headless synthesis probe (load-bearing proof):** `claude -p --output-format json "<orchestration prompt>"` → envelope `.result` = `[{"id":"ws1-p0","task":"…backend…"},{"id":"ws1-p1","task":"…frontend…"},{"id":"ws1-p2","task":"…tests…"}]` — distinct, role-aware tasks. Confirmed the two-layer parse shape and the stdin-3s gotcha (→ `Stdio::null()`).
- `cargo test` (core): **17 passed.** `cargo test` (app): **5 orchestrate tests passed** (prompt builder + 4 parse cases).
- `node --check app/src/main.js`: OK.

## What Was Built

| File | Change | Purpose |
|------|--------|---------|
| `core/supervisor/src/lib.rs` | Modified | `harness_path()` made `pub` (reused for the headless synthesizer spawn) |
| `app/src-tauri/src/lib.rs` | Modified | `orchestrate` command + pure `build_orchestration_prompt` + fail-safe `parse_dispatch` + 5 unit tests; registered in handler |
| `app/src/main.js` | Modified | Bridge: openBridge/synthesizeBridge/dispatchBridge/closeBridge; ⌘⇧O hotkey; per-pane focus rows; preview render; per-pane dispatch |
| `app/src/index.html` | Modified | ⌖ Bridge topbar button + Bridge overlay (goal, panes, preview, actions) |
| `app/src/styles.css` | Modified | Bridge button + overlay styling (reuses modal vars) |

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| D22: synthesizer = headless session-less claude | We already depend on claude; `-p --output-format json` gives clean structured output; `--no-session-persistence` protects 04-02 resumes | One claude call per orchestration (~$0.10, a deliberate action); no new deps |
| D23: preview-then-dispatch, fail-safe | Dispatching wrong tasks to N agents is disruptive; the user must see the plan; malformed output must never reach an agent | Read-only preview + explicit Dispatch; parse errors → "synthesis failed", zero dispatch |
| D24: focus request-only; claude-only synthesis | No per-pane role in the data model; adding one is out of scope. Focus inputs make synthesis smart without a model change | Cursor panes receive dispatched tasks but aren't the synthesizer |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Auto-fixed | 0 | — |
| Scope additions | 0 | Held to 3 tasks + the MVP boundaries |
| Process incident | 1 | **Multi-session worktree collision** (see below) — recovered, no work lost |

### Process incident — multi-session worktree collision
A concurrent sibling Claude session (on `perf-and-test-gates` / a p3 UI lane) shared the **main checkout** and ran `git checkout` on its HEAD mid-task, scattering my commits (one feature commit landed on the sibling's branch) and stranding uncommitted edits on `main`. **Recovery:** `git reflog` to locate the lost commit, fast-forwarded `feat/agent-teams-phase04` to it, `git diff` to rescue the stranded edits, cleaned the shared checkout, and moved all work to an **exclusive dedicated worktree** (`~/Personal/agent-teams-phase04-wt`) whose checked-out branch git locks against the siblings. No work lost. Recorded as a memory + STATE note so it doesn't recur.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| `claude -p` waited ~3s on stdin | Spawn with `Stdio::null()` |
| Sibling session switched the shared main-worktree branch under me | Dedicated exclusive worktree; reflog recovery (see incident) |

## Next Phase Readiness

**Ready:**
- Phase 04 (Team Orchestration) implementation complete: scoped worktrees (04-01) + resumable sessions (04-02) + Bridge orchestrator (04-03).

**Concerns / known limits (intentional):**
- **GUI-verify pending for 04-02 + 04-03** — resume-in-a-real-PTY and the full Bridge synth→preview→dispatch flow can only be confirmed by clicking the Tauri app (no headless driver). All buildable + mechanic verification is green. Consolidated GUI checklist below.
- Orchestrator is one-shot synthesize→dispatch; no multi-turn agent-to-agent relay (ROADMAP v2 Context Router/MCP).

**Blockers:** None.

## Consolidated GUI-verify checklist (Phase 04, pending user)
Relaunch: `cd app && export AGENT_TEAMS_HOOKS_DIR="$(cd ../core/hooks && pwd)" && bun run tauri dev`
1. **Resume (04-02):** create a claude workspace, tell it "codeword BANANA", quit+relaunch the app, click the dormant row to reopen → ask "codeword?" → **BANANA** (resumed, not blank).
2. **Bridge (04-03):** workspace with 2–3 panes → ⌖ Bridge (⌘⇧O) → set per-pane focus + a goal → Synthesize → preview shows a **different** task per pane → Dispatch → each pane receives ITS task.
3. **Fail-safe:** empty goal / offline → "synthesis failed", nothing dispatched.
4. **No regressions:** ⇉ Broadcast still fans the same keystrokes to all; create/close/grid unchanged; `git worktree list` clean after close.

---
*Phase: 04-team-orchestration, Plan: 03*
*Completed: 2026-06-03*
</content>
