# Agent Teams — ROADMAP

Derived from PRD §11 (pains → phases) + post-spike decomposition. The whole product sequences onto **one state-adapter spine**.

## Milestone v0.1 — MVP (kills pain #1: blocked-state blindness)

| Phase | Name | Delivers | Status |
|---|---|---|---|
| **00** | Spike | spike-gate: is cursor blocked-state reliably detectable? → **PASSED** (hook-driven; B1 overturned) | ✅ Complete (`SUMMARY.md`) |
| **01** | **Spine** | cross-harness **state adapter** — per-workspace hooks (claude+cursor) → state-writer → file-watcher → normalized `{state, waiting_reason, needs_human}` + ranking. The hard 80%; stack-agnostic; headless-provable. | ✅ **Complete** 2026-06-02 (1/1 plan; 8 tests; AC-6 live) |
| **02** | Supervisor + Queue | PTY supervisor + worktree (02-01) · Tauri shell + xterm (02-02) · ranked Queue + modal + ⌘⇧J (02-03) · live-verify + grid/preset/per-tile/cleanup (02-04). | ✅ **Complete** 2026-06-02 — live-verified (claude TUI renders); PR #47 |

**Progress:** milestone v0.1 — ✅ **100% COMPLETE** (Spike ✅, Spine ✅, Supervisor+Queue ✅). MVP shipped; PR #47 open. Next = v1 (HUD / scheduler / voice) when desired.

**v0.1 done =** ≥3 concurrent pinned sessions, isolated worktrees, blocked-state surfaces <2s in one ranked queue across claude+cursor.

## Later milestones (not v0.1 — hold the line)

| Milestone | Theme | Highlights (all reuse the adapter) |
|---|---|---|
| **v1** | Ambient + admission | HUD menubar/notifications · BYO Scheduler (pain #4, 429 admission) · multi-pane view · **BridgeVoice-style voice** (speak the answer to top-of-queue) |
| **v2** | Protocol + surfaces | **BridgeMCP-style MCP layer** = Context Router (broadcast/handoff/relay; adapter-as-MCP-resource) · kanban board view · in-window editor |

**Discipline (PRD §12):** most v1/v2 items are *parity* (Vibeyard/Vibe Kanban already do them) — the ranked Queue + Cursor support is the pitch. Voice is the one worth pulling earliest (it amplifies the "an agent needs you" loop). Don't adopt the full BridgeMind surface day one = rebuilding Vibeyard and losing the wedge.

## Phase dependencies

```
00 Spike ✅ ──▶ 01 Spine ──▶ 02 Supervisor+Queue ──▶ [v0.1 MVP] ──▶ v1 ──▶ v2
                  (adapter)     (B5 + Tauri here)
```
Phase 01 (adapter) is independent of B5/Tauri — those bite at Phase 02.
