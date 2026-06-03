# PAUL Session Handoff

**Session:** 2026-06-02 → 2026-06-03
**Phase:** 04 — Team Orchestration (Plan 04-01 closed; 1/3)
**Context:** Built & shipped Phase 03 (Workspaces + Browser/Capture) end-to-end, then opened Phase 04 and closed Plan 04-01 (worktree scoping + faster create). All on branch `feat/agent-teams-workspaces-browser` (10 commits, not merged).

---

## Session Accomplishments

**Phase 03 — Workspaces + Browser/Capture (full loop, closed):**
- Workspaces: flat PTY tiles → named **Workspaces** (two-section sidebar, create-N + Name, group close, dormant reopen, click-to-focus) — `af3d49d`.
- Right-side **Browser** pane (in-DOM iframe localhost preview, tabs/recents, ↗ open-in-OS) + region **Capture** — `8d511a9`.
- Verify-driven fixes: click-to-focus (`setActivePane`), per-agent **harness picker** on `+`, **Capture → Preview markup** (was clipboard) — `865fc4d`.
- UNIFY + phase transition: 2 SUMMARYs, PROJECT/ROADMAP evolved, **milestone v1 opened**.
- Live-verified by user ("all good").

**Between-phase polish:**
- ⇉ **Broadcast** sync-input (⌘⇧I): type once → all panes in the active workspace — `90571ca`.
- **Orphan-worktree sweep on startup** + `add_worktree` empty-dir cleanup — `871e0eb`.
- **Cleaned ~1.5 GB** of orphan vault-copy worktrees from `~/Memory` (16 worktrees + `agent-teams/*` branches across agent-teams + trust-ride-hailing).

**Phase 04 — Team Orchestration opened; Plan 04-01 closed:**
- Redefined Phase 04 = Team Orchestration (3 plans); HUD/Scheduler/Voice → Phase 05.
- **04-01 shipped** (`90ac3f7`): git-root-aware **cone sparse-checkout** worktrees (subfolder targets materialize only that subtree, no 137 MB vault copies; agent cwd = subfolder); `Worktree{cwd,root,git_root,branch}` threaded through meta + sweep registry; faster create (last-used defaults, Enter-submit, ⚡ Quick Create).
- core **11 tests** (incl. new `worktree_subfolder_is_sparse`), app builds clean, live-verified ("approved"). SUMMARY written, loop closed.

---

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| D12: Workspace = frontend grouping of PTY panes | No backend rename churn | pane-id stays machine-safe; Name is display-only |
| D13: Browser = in-DOM iframe + `open_external` escape hatch | inherits grid/resize; ↗ handles X-Frame-Options | no window juggling |
| D14: Capture = `screencapture` → temp file → **Preview markup** | user wanted to annotate/draw before pasting (was clipboard-direct) | needs macOS Screen Recording perm |
| Per-row `+` → harness picker | user wanted per-agent harness (claude/cursor/bash), not silent clone | `spawnPane` takes harness override |
| Phase 04 = Team Orchestration; HUD/Scheduler/Voice → Phase 05 | user redefined the roadmap priority | ROADMAP updated |
| D15: Worktree scoping = git-root detect + cone sparse-checkout | git worktrees are repo-level; sparse is the only way to scope to a subtree | subfolder targets stay small; worktree root at `<git_root>/.agent-teams-worktrees/<id>` |

---

## Gap Analysis with Decisions

### Persistent / resumable sessions
**Status:** PLANNED (Plan 04-02 — next)
**Notes:** PTYs die on app restart; claude is spawned plain (no `--resume`), so conversation/context + in-session settings are lost — only workspace defs persist (dormant reopen = fresh session). Want grids to resume their prior claude session.
**Reference:** `@core/supervisor/src/lib.rs` (Harness::command), `@app/src-tauri/src/lib.rs`

### Agent-to-agent orchestrator ("bridge")
**Status:** PLANNED (Plan 04-03 — headline)
**Notes:** Talk to one orchestrator agent → it synthesizes + decomposes instruction → dispatches per-pane tasks to claude/cursor via `send_input`, reading pane state to coordinate. Broadcast is the dumb primitive; this is the smart layer. Needs a dispatch protocol (orchestrator emits machine-readable assignments the app parses + routes).

### needs_human amber dot (Phase 03)
**Status:** DEFER — logic present, not exercised end-to-end
**Notes:** `renderWorkspaces` lights amber on `needs_human`; never triggered an actual approval during verify (claude's folder-trust prompt isn't a hook-deferred needs_human).

### Empty badge-0 workspace row
**Status:** INTENTIONAL (cosmetic) — closing the LAST pane via per-tile ✕ leaves a badge-0 row until group-✕; filtered from persistence, self-corrects on restart.

---

## Open Questions

1. **Next plan: 04-02 (persistence) or 04-03 (orchestrator)?** User was mid-choice ([1] 04-02 / [2] 04-03 / [3] pause) and chose to handoff. Recommend 04-02 first (orchestrator coordination is more useful when sessions persist), but user is most excited about 04-03.
2. **Merge / PR the branch?** 10 commits on `feat/agent-teams-workspaces-browser`, base `main`, no PR yet.

---

## Reference Files for Next Session

```
@.paul/STATE.md
@.paul/ROADMAP.md
@.paul/PROJECT.md
@.paul/phases/04-team-orchestration/04-01-SUMMARY.md
@.paul/phases/04-team-orchestration/04-01-PLAN.md
@core/supervisor/src/lib.rs      # add_worktree (sparse), Harness::command (→ --resume for 04-02)
@app/src-tauri/src/lib.rs        # spawn/close/sweep, worktree registry
@app/src/main.js                 # workspaces model, broadcast, quickCreate
```

---

## Prioritized Next Actions

| Priority | Action | Effort |
|----------|--------|--------|
| 1 | `/paul:plan` 04-02 (persistent/resumable sessions — `claude --resume <session_id>` on reopen) | M |
| 2 | `/paul:plan` 04-03 (agent-to-agent orchestrator — dispatch protocol + bridge) | L (headline; needs decision checkpoint for protocol) |
| 3 | Open a PR for the branch (10 commits) | S |
| 4 | Live-verify needs_human amber dot (trigger a real approval) | S |

---

## Gotchas / Environment

- **Capture** needs macOS **Screen Recording** permission (granted to Cursor this session; app is its child).
- **Do NOT `open -b com.jeffrymilan.agentteams`** — a stale release `.app` at `~/Memory/apps/agent-teams` (different checkout) shares the bundle id and launches instead of the dev build. Raise the dev window by Cmd+Tab.
- **Point workspaces at standalone repos** (e.g. `~/agent-teams`) or accept the sparse-scoped subtree; avoid pointing at a giant repo root unless intended.
- Can't drive/screenshot the native Tauri window via osascript (Accessibility denied); Screen Recording was granted so `screencapture` works for observation.

---

## State Summary

**Current:** Phase 04 (Team Orchestration), Plan 04-01 ✅ closed, loop at PLAN→APPLY→UNIFY ✓✓✓. Phase 04 = 1/3.
**Next:** `/paul:plan` 04-02 (or 04-03 if prioritizing the orchestrator).
**Resume:** `/paul:resume` then read this handoff.

---

*Handoff created: 2026-06-03*
