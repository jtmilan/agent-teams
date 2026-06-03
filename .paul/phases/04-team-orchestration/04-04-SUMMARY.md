---
phase: 04-team-orchestration
plan: 04
subsystem: orchestration
tags: [cursor, claude, resume, session, harness, tauri, worktree]

requires:
  - phase: 04-team-orchestration (04-02)
    provides: frontend-owned session ids + resume plumbing (D19–D21)
provides:
  - cursor↔claude conversation resume parity (GUI-verified)
  - per-pane harness persistence (mixed workspaces reopen correctly)
  - reopen safety net (missing session → fresh start, never errors)
affects: [05-scheduler, any future per-pane harness/session work]

tech-stack:
  added: []
  patterns: ["per-pane harness array in at_workspaces", "on-disk session-existence gating before resume"]

key-files:
  created: []
  modified:
    - app/src/main.js (harnesses[] persist/restore + reopen)
    - app/src-tauri/src/lib.rs (cursor_chat_exists, claude_session_exists, safety-net gating)
    - core/supervisor/src/lib.rs (reverted cursor session_args → --continue)

key-decisions:
  - "D31: cursor resume mechanism = correct per-pane harness + cursor-agent --continue + on-disk safety net (NOT create-chat dictated id — empty chats are unresumable)"
  - "D32: reopen safety net is strictly additive — both downgrades ARE the existing fresh-create arg paths"

patterns-established:
  - "Persist per-pane harness (harnesses[]) alongside sessionIds[]; reopen spawns each pane with its own harness"
  - "Gate resume on on-disk session existence (claude .jsonl / cursor md5(cwd) chat dir) before --resume/--continue"

duration: ~1 session
started: 2026-06-03
completed: 2026-06-03
---

# Phase 04 Plan 04: Cursor session resume — Summary

**Cursor↔claude conversation resume parity achieved — but NOT via the planned create-chat mechanism (reverted); via per-pane harness persistence + `cursor-agent --continue` + a reopen safety net. GUI-verified end-to-end; shipped to main `611fa9a`.**

## Objective (restated)

Make cursor panes resume their prior conversation on reopen, matching claude. The planned approach (04-04-PLAN): mint a cursor chat id via `cursor-agent create-chat`, persist it, `--resume <id>` on reopen.

## What actually happened (plan → actual)

The planned mechanism **failed in the GUI and was reverted.** Root-cause chain discovered during APPLY:

1. **create-chat makes an EMPTY chat; `cursor-agent --resume <empty-chat-id>` is REJECTED** ("No conversation found"). So routing every cursor CREATE through create-chat→`--resume` broke **every new cursor pane** (confirmed: a fresh 5-pane cursor workspace erred on all 5). → **Reverted** (PR #11).

2. The user's *actual* recurring "cursor won't resume" symptom was a **separate, pre-existing bug**: **per-pane harness was never persisted.** `at_workspaces` stored only the workspace-level default; `reopenWorkspace()` respawned every pane with it. A mixed workspace (p0–p3 claude + p4 cursor) reopened the cursor pane as `claude --resume <uuid>` — an id claude never registered → red "No conversation found." → **Fixed:** persist `harnesses[]` per pane; reopen each pane with its own harness.

3. With the correct harness, plain `cursor-agent --continue` (D21's fallback) **does** resume the cwd-keyed chat — cursor stores chats at `~/.cursor/chats/<md5(absolute-cwd)>/<uuid>/`, and the worktree path is deterministic/stable across reopen. **GUI-verified:** typed in a cursor pane → quit → reopen → conversation content restored.

4. Added a **reopen safety net**: only resume if a session exists on disk, else start fresh — so a never-used pane (or an un-migratable pre-fix workspace) never shows a red error.

## Acceptance Criteria Results (vs original 04-04-PLAN)

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1 cursor reopen → `--resume <id>` | ❌ Reverted | create-chat ids are empty → unresumable. Superseded by `--continue` + correct harness. |
| AC-2 claude/bash arg-building unchanged | ✅ Pass | Revert restored; `session_args` 4/4 tests pass. |
| AC-3 create-chat output validated | ❌ Reverted | create-chat path removed entirely. |
| AC-4 minted id persisted | ❌ Reverted | Replaced by persisting per-pane harness + relying on cursor's own cwd-keyed store. |
| **AC-5 (GUI) cursor resume on reopen** | ✅ **Pass** | Achieved via harness fix + `--continue` (different mechanism). User-verified: claude p0–p3 resumed, cursor p4 restored its `say hi` exchange, zero red errors. |

**Goal met (AC-5); planned mechanism (AC-1/3/4) abandoned.**

## Files Modified

| File | Change | Purpose |
|------|--------|---------|
| `core/supervisor/src/lib.rs` | Reverted | cursor `session_args` back to `--continue` (was create-chat `--resume`) |
| `app/src/main.js` | Modified | `harnesses[]` persist/restore; `reopenWorkspace` spawns each pane with `ws.harnesses[i]` |
| `app/src-tauri/src/lib.rs` | Modified | `claude_session_exists` (globs `~/.claude/projects`), `cursor_chat_exists` (`md5(cwd)` via `/sbin/md5`), safety-net gating in `spawn_workspace` |
| `.paul/phases/04-team-orchestration/04-04-PLAN.md` | Deleted | removed by the revert (planned approach abandoned) |

## Commits / PRs

| Item | SHA | Notes |
|------|-----|-------|
| Revert 04-04 | `280fd7f` | PR #11 |
| Persist per-pane harness | `44e0603` | the real bugfix |
| Reopen safety net | `a1879f5` | strictly additive |
| PR #11 merge (revert only) | `9caf26a` | ⚠️ merged ONLY the first commit |
| PR #12 merge (the two fixes) | `611fa9a` | origin/main HEAD — full state |

## Verification

- supervisor `session_args` 4/4; app crate 8/8 (incl. `claude_session_exists_globs_all_project_dirs`); `node --check main.js` OK; `cargo check` clean.
- `/sbin/md5` confirmed in shipped binary (Rust, uncompressed).
- **GUI (user):** mixed workspace ws25346x0 — claude panes resumed, cursor p4 reopened as cursor and `--continue` restored conversation content; no red errors.

## Issues Encountered

| Issue | Resolution |
|-------|------------|
| Headless cursor verification impossible (every `cursor-agent -p` hangs, cloud unreachable in sandbox) | Relied on GUI verification by user; reasoned from the chat-store layout |
| `gh pr merge 11` merged only the first branch commit; harness fix + safety net stranded | Caught by verifying `git merge-base --is-ancestor <sha> origin/main` AFTER merge; re-landed via PR #12 |
| Direct `git push origin main` blocked by auto-mode classifier (PR-only workflow) | Routed the recovery through PR #12 |

## Deviations from Plan

| Type | Count | Impact |
|------|-------|--------|
| Reverted (planned approach) | 1 | create-chat→`--resume` abandoned |
| Scope additions | 2 | per-pane harness persistence + reopen safety net (the actual fixes) |
| Deferred | 0 | — |

## Decisions Made

| # | Decision | Rationale |
|---|----------|-----------|
| D31 | cursor resume = correct per-pane harness + `cursor-agent --continue` + on-disk safety net (NOT create-chat dictated id) | create-chat makes empty chats; `--resume` rejects empty → broke every new pane. cursor's own cwd-keyed store + `--continue` resumes a populated chat. |
| D32 | reopen safety net is strictly additive | both downgrades (claude `--session-id`, cursor no-flags) ARE the existing fresh-create paths → cannot introduce a new spawn-failure mode; touches only reopen-of-missing-session. |

## Next Phase Readiness

**Ready:** cursor + claude resume parity shipped on main. Per-pane harness + session-gating patterns available for future per-pane work.
**Concerns:** Pre-existing mixed workspaces saved before `harnesses[]` don't retro-heal (safety net keeps them error-free, just fresh). A leftover empty create-chat uuid dir hashing onto a cwd could still `--continue` exit-1 (low prob; not guarded).
**Blockers:** None.

Off-phase note: Phase 04 was already COMPLETE (3/3, merged PR #4). This 04-04 was a follow-up bugfix loop on the shipped product — **no phase transition** (cf. the release loops). D30 (dead-pane dispatch) remains deferred.

---
*Phase: 04-team-orchestration, Plan: 04*
*Completed: 2026-06-03*
