# Omnigent → Agent-Teams: Coordination Port Plan

**Author:** review pass (2 deep agents over `omnigent-ai/omnigent` @ HEAD, cloned 2026-06-17) + local map of `agent-teams`.
**Status:** Review + plan. **Build is NOT started** — gated on approval (it refactors the core `Bridge`).
**Length cap:** this doc ≤ ~450 lines by design. Evidence is `file:symbol`. Unverified items are tagged **[UNVERIFIED]**.

---

## 1. Goal

Understand how omnigent coordinates multiple agents, then port that coordination model into `agent-teams` — refactoring `Bridge` from a flat broadcast-and-fold peer model into an orchestrator → sub-agent model, and prove it end-to-end.

---

## ⚠️ 1a. RECONCILIATION (correction after reading existing repo design)

After the omnigent review I read this repo's own prior design work (`.paul/analysis/A2A-*`, `.paul/analysis/bridge-flywheel-connection/{SYNTHESIS,D-mcp-coordination,B-coordinator-merge,C-orchestration-roles}.md`, `core/roles`). **The naive "build a tree/inbox/courier into Bridge" framing in §5/§8 below is largely already designed here, more maturely, and is partly UNSAFE to build blindly. This section overrides §5/§8.**

**What this repo already has (so do NOT greenfield it):**
- **`team_delegate` (Phase 16, on `main` behind `delegate-live` + `autonomy_ceiling`, PR #124 open):** an agent spawns **fresh isolated workers** (scoped worktrees, detached fast-ack), fans out, fans in, writes ONE summary line back to the parent pane via the ranked queue. This is the SAME architecture as omnigent's `sys_session_send` (async handle → isolated child → result delivered async). **The user independently arrived at omnigent's spawn-tree model.**
- **A full phased build plan** in `SYNTHESIS.md` (P0→P5): extract `flywheel_tail` (one tail, two entry substrates), widen the `Dispatch` envelope (`role/harness/model/owns`), add `AgentRole::Tester`, an LLM **coordinator** (lens B) that reconciles git-visible conflicts in the integ tree (ground-truthed by marker-grep + the cargo arbiter, `integ_clean` RECOMPUTED never asserted), heterogeneous per-slice harness, and a load-bearing **structural push-denial** security gate.
- **`core/roles`** already defines `Coordinator/Builder/Scout/Reviewer` personas (SSOT).
- **Inter-harness coordination** already analyzed: live panes use MCP (`team_broadcast/handoff`, gated); headless workers CANNOT route MCP → a `coord-ledger.jsonl` file ledger (lens D).

**Locked security decisions my §5 plan would have violated (DO NOT touch without the user's gate):**
1. **Axis separation** — the bundled pane sidecar deliberately **REFUSES `phase-b-mutations`** (`build-mcp-sidecar.sh` guard). Memory/task writes are ungated/pane-safe; PTY mutations are operator-privileged/gated. My "MCP coordination tools any pane can call" idea breaks this.
2. **Model A** — humans author all cross-agent text. Do NOT enable panes to commandeer other panes (A2A Option A = REJECTED in `A2A-3`).
3. **Spawn fresh isolated workers, not peer messaging** — the chosen model (A2A Option D). depth pinned to **1** (no recursion) for MVP. omnigent's deeper tree is explicitly out of scope for v1.
4. **Triple-gate, off-by-default, per-press (not a daemon), trusted-repo, human-merge-only, structural worker push-denial.**

**How omnigent actually maps (validation + a few genuine technique imports):**
| omnigent mechanism | agent-teams equivalent | Verdict |
|---|---|---|
| `sys_session_send` async handle | `team_delegate` detached fast-ack (PR #124) | **already chosen** — finish Phase 16 |
| inbox result delivery | `write_to_pane` one-line + ranked queue (Model A) | already chosen |
| typed `sub_agents` in spec | `core/roles` + `Dispatch.role` (currently **dropped** by `parse_orchestration`) | **import: stop dropping `role`** (SYNTHESIS P0/§5.1) |
| "ask B to review A" courier | lens-B coordinator at merge + reviewer persona | different mechanism, same goal; turn-time review is a possible future add |
| parent/root tree, deep recursion | depth==1 guard | **declined for v1** (user's safety pin) |
| `Executor` ABC uniform seam | `core/supervisor` multi-harness spawn SSOT | already exists |

**Net:** omnigent is strong external **validation** that this repo's direction is right, plus a confirmation of one concrete near-term win (carry `role` through the envelope). It is **not** a reason to rewrite Bridge. The real build path is this repo's own `SYNTHESIS.md` ladder, starting at **P0** (safe, ships disarmed). See revised §8.

---

## 2. Omnigent — what it is

Open-source **AI-agent meta-harness** (Apache-2.0; authored by Databricks). One orchestration layer over Claude Code / Codex / Cursor / Pi / OpenAI-Agents / Antigravity / Databricks / custom YAML agents, in a shared multi-user, multi-device session.

**Architecture layers:** `CLI/REPL (cli.py, repl/_repl.py) → FastAPI server (server/app.py:956, ~20 routers under /v1) → runtime orchestrator (runtime/workflow.py) → harness executors (inner/*_executor.py) → OS/cloud sandbox → SQLAlchemy stores`.

**Headline features (evidence-backed):**
| Feature | How | Evidence |
|---|---|---|
| Any-harness / any-model | `Executor` ABC + per-harness adapter; `harness_override` per session | `runtime/executors/base.py:444`, `inner/claude_sdk_executor.py` |
| Device-following sessions | host daemon ⇄ server ⇄ runner over WS tunnels | `host/connect.py`, `server/routes/host_tunnel.py:120`, `runner_tunnel.py:267` |
| Real-time collab | share/co-drive/fork; Google-Docs presence | `server/presence.py`, permission grants `sessions.py:~12055` |
| Cloud + OS sandboxes | Modal/Daytona/Islo/E2B + bwrap(Linux)/Seatbelt(macOS) + L7 egress MITM | `onboarding/sandboxes/base.py:149`, `inner/bwrap_sandbox.py`, `inner/egress/proxy.py` |
| 3-level policy engine | session → agent → server stacking; ALLOW/DENY/ASK | `runtime/policies/engine.py:222`, `builder.py:151` |

**Notable / risks:** `sessions.py` is a 775KB / 47-endpoint god-file; `sandbox/` is a thin shim re-exporting `inner/` (in-progress migration, both paths live); egress proxy decrypts agent TLS in-process (powerful but a trust surface); CEL policies "degrade gracefully" (silently don't enforce) on Linux aarch64 / Intel macOS.

---

## 3. Coordination — how two agents correlate (the core question)

**Model: a persisted spawn TREE of `Conversation` rows, not a shared chat.**

- **Orchestrator** = an `AgentSpec` (`spec/types.py:1461`) that declares `sub_agents` (grant `tools.agents`) and/or sets `spawn: true` (`types.py:1503`, grants `sys_session_create`). Read tools (`sys_session_list/get_history/get_info`) are always on.
- **Tree pointers:** every sub-agent is a `Conversation` with `kind='sub_agent'`, `parent_conversation_id` (immediate spawner), `root_conversation_id` (top ancestor) — `entities/conversation.py:42/45`.
- **Authorization (strict subtree):** you may **DRIVE only direct children** (`parent_conversation_id == caller`) but **READ any conversation in your tree** (shared `root_conversation_id`). Cross-tree → `session_out_of_tree`.

**Spawn / address a sub-agent (named mode):**
```
LLM: sys_session_send(agent="reviewer", title="auth", args="<task>")
runner._dispatch_subagent_tool (tool_dispatch.py:899):
  1. _find_existing_child_session by composite title "reviewer:auth"
  2. if none → POST /v1/sessions {parent_session_id=caller, sub_agent_name="reviewer", title="reviewer:auth"} (reuses parent agent_id)
  3. register child→parent fan-out
  4. POST kickoff message to /v1/sessions/{child}/events  → starts child's turn
  5. RETURN async handle {task_id, kind:"sub_agent", status:"launching"} IMMEDIATELY
```
The send is **fire-and-async** — multiple `sys_session_send` in one response fan out concurrently. Same `(agent,title)` again = continue that child (full history retained); a busy child returns `sub_agent_busy`.

**Completion delivery (inbox, not polling, not blocking):** when a child turn hits terminal status, `app.py:_deliver_subagent_completion (3666)` does `inbox.put_nowait({type:"sub_agent", output, status})` onto the **parent's** per-session `asyncio.Queue` (`_session_inboxes`). Parent **auto-drains between iterations** (surfaced as `[System: task …]` user messages) or **pulls mid-turn** via `sys_read_inbox` (`async_inbox.py`).

**"Ask agent B to review agent A's work" — the orchestrator is a COURIER:**
```
orchestrator.sys_session_get_history(A)      # tree-scoped read (shared root)
orchestrator.sys_session_send(B, args=<A's extracted output>)
B's verdict → orchestrator's inbox → orchestrator re-dispatches
```
**Siblings never address each other directly.** All cross-agent info flows through the parent — single conduit, single audit point, isolated child contexts by default.

**Meta-harness seam (two layers):**
1. In-process: `Executor` ABC `from_spec()/run_turn()` → uniform event stream (`TextChunk/ToolCallRequested/TurnComplete`). Workflow consumes one stream, no per-backend branching. `executors/base.py:444`.
2. Process: `harnesses/__init__._HARNESS_MODULES (line 34)` maps harness name → module with `create_app()->FastAPI`; runner spawns one subprocess per conversation over a Unix socket speaking the Omnigent REST contract. Add a backend = registry entry + `create_app`.
3. **Native CLI mirroring:** Claude Code's own Task-tool sub-agents never call omnigent; a forwarder watches the parent's on-disk `subagents/*.meta.json` and `_persist_external_subagent_start (sessions.py:3948)` mints a mirror child `Conversation` so native + omnigent-spawned sub-agents appear uniformly in the tree.

**Open questions the reviewers could not fully trace** (do not treat as settled): exact `_drain_async_completions` call site in the runner turn loop; cross-runner child driving when a child's `runner_id` differs; `sys_session_create` `config_path` bundle-upload path.

---

## 4. Agent-Teams today vs the delta

**What agent-teams is:** macOS Tauri + Rust app running interactive agent CLIs (claude/cursor/codex/opencode/commandcode) as PTY panes. Cross-harness state is **hook-driven** → `core/state-adapter` normalizes to `{state, waiting_reason ∈ approval|question|turn_end|rate_limit, needs_human}`. Core crates: `daemon` (detached/reattach), `supervisor` (PTY), `state-adapter`, `agent-teams-mcp` (MCP server), `roles`, `task`, `memory`, `ringbuf`.

**Bridge today** (`app/src/bridge-chat-core.js`, `bridge-panes.js`, `bridge/<ts>/` artifacts): broadcast **ONE goal to N PEER panes**, single-repo (`allLivePanes` drops cross-repo panes), each pane works its own branch, Bridge **folds** the panes' commits → synthesizes `final.md` → optional "Open PR". `parseSpawn` reads "spin up 2 codex and 1 claude"; `classifyInput` → spawn vs goal.

**The delta (peer → tree):**
| Dimension | agent-teams (now) | omnigent | Port target |
|---|---|---|---|
| Topology | flat peers, broadcast | orchestrator → sub-agent tree | add parent/root to pane/session rows |
| Address a peer | none (broadcast all) | `sys_session_send(agent,title)` | MCP tool to spawn/continue a child pane |
| Result delivery | git-commit fold at end | per-session inbox queue (async) | inbox channel in `agent-teams-mcp` |
| B-reviews-A | not supported | orchestrator courier (get_history→send) | get-transcript + send MCP tools |
| Backend seam | per-harness hooks | `Executor` ABC + REST subprocess | keep hooks; add a uniform "drive child" trait |

**[UNVERIFIED]** I have read the Bridge JS + SUMMARY/PRD intent, but **not** deeply read `core/supervisor/src/lib.rs`, `core/state-adapter/*`, or `agent-teams-mcp/src/phase_b/socket.rs`. The plan below is design-level; the build's first task is to confirm these internals.

---

## 5. Port plan — orchestrator/sub-agent coordination onto Bridge

Port the **coordination model**, not the server/sandbox/cloud stack (those are omnigent's heavy Python infra and out of scope for a local Tauri app). Concretely:

**P1 — Spawn-tree data model.** Add `parent_pane_id` + `root_pane_id` to the pane/session record (Rust side, likely `core/task` or `agent-teams-mcp` session row). Authorization rule mirrors omnigent: drive only direct children, read any in-tree.

**P2 — MCP coordination tools** in `agent-teams-mcp` (so any harness pane can call them, matching omnigent's LLM-facing builtins):
- `team_session_send(agent_role, title, args)` — spawn-or-continue a child pane by `(role,title)`; fire-and-async; returns a handle.
- `team_session_get_history(pane_id)` — tree-scoped transcript read.
- `team_read_inbox()` — drain completion results.
- (these map 1:1 to omnigent `sys_session_send` / `sys_session_get_history` / `sys_read_inbox`.)

**P3 — Inbox channel.** Per-orchestrator-pane completion queue in `agent-teams-mcp` (`phase_b/socket.rs` already has a socket surface **[UNVERIFIED]**). On a child pane reaching `state=done` (the existing state-adapter already detects this), push `{type:"sub_agent", output, status}` to the parent's inbox. Reuse the hook-driven `done` signal rather than inventing a new terminal detector.

**P4 — Bridge refactor.** `bridge-chat-core.js` gains an **orchestrator mode** alongside today's broadcast mode:
- `classifyInput` extended: an orchestration goal routes to a designated orchestrator pane that itself calls `team_session_send` to fan work to typed sub-agents (e.g. `implementer`, `reviewer`).
- The existing **fold/synthesis** (`final.md`, `panes_with_commits`, REUNIFY) is **kept** — it becomes the integration step *after* the orchestrator's sub-agents finish, not the only coordination primitive.
- "Ask reviewer to check implementer's work" = orchestrator pane does `team_session_get_history(implementer)` → `team_session_send(reviewer, …)`. Courier model, same as omnigent.

**P5 — Backward compat.** Broadcast-and-fold stays the default for a plain goal; orchestrator mode is opt-in (a role marked `orchestrator`, or an explicit "coordinate" verb). No regression to the current PASS→PR flow.

**Refactor `Bridge`? Yes, additively** — extend, don't replace. The fold/PR tail is good and stays; we add the tree + inbox + courier above it.

---

## 6. End-to-end test plan

**Unit (fast, no agents):** extend `bridge-chat-core.test.js` + `bridge-panes.test.js` for orchestrator-mode reducer events (`child_spawned`, `inbox_result`, `review_dispatched`). Rust: unit-test the tree authorization (drive-direct-child / read-in-tree / reject cross-tree) and inbox put/drain in `agent-teams-mcp`.

**Integration (real PTYs):** mirror `core/supervisor/tests/mcp_e2e.rs` — spin 1 orchestrator + 2 sub-agent panes (claude + cursor), orchestrator calls `team_session_send` ×2, both run on branches, orchestrator pulls inbox, dispatches reviewer over implementer's transcript, then the existing fold produces `final.md` + offers PR.

**Acceptance (the user's "test it out e2e"):** one real goal in the running Tauri app → orchestrator coordinates 2 typed sub-agents → reviewer reviews implementer → integration folds → PR opened. Verify against PRD §9 MVP metrics (≥3 concurrent, <2s state latency, zero-missed transitions) **[UNVERIFIED — confirm these are still the live targets]**.

---

## 7. Constraints — do NOT

- **Do NOT** port omnigent's FastAPI server, SQLAlchemy stores, cloud-sandbox launchers, egress MITM proxy, or multi-device tunnels. Out of scope; agent-teams is a local Tauri app, not a hosted server.
- **Do NOT** replace the existing broadcast/fold/PR Bridge flow — extend it. Broadcast stays the default.
- **Do NOT** introduce a peer-to-peer channel between sub-agents. Keep omnigent's courier model (all cross-agent flow through the orchestrator) — it is the audit/isolation property worth copying.
- **Do NOT** commit to `main`, force-push, or auto-merge. Build on a feature branch; PRs only.
- **Do NOT** invent omnigent internals — the four reviewer open-questions (§3) are unconfirmed; verify in source before relying on them.
- **Do NOT** treat the [UNVERIFIED] agent-teams internals as known; task 1 of the build is to read `supervisor.rs` / `state-adapter` / `phase_b/socket.rs` and correct this plan.

---

## 8. Build phase — REVISED to this repo's own P0 (per §1a)

The naive greenfield split (invent tree+inbox+courier) is **withdrawn** — it duplicates Phase 16 and risks the locked security model. The correct, omnigent-validated, **safe** first increment is **`SYNTHESIS.md` P0** — pure refactor + envelope widening, no behavior change, ships disarmed:

**VERIFIED CURRENT STATE (anchors re-checked against live code per `SYNTHESIS.md` §12 — most of P0 is ALREADY DONE):**
1. ~~Commit the WIP~~ — **DONE.** Tracked tree is clean; the homogeneous-multiharness threading is committed.
2. ~~Widen `Dispatch` + stop dropping `role`~~ — **DONE.** `Dispatch` (`lib.rs:1483`) already carries `role/harness/model/owns` (all `#[serde(default)]`); `parse_orchestration` (`lib.rs:1665`) deserializes the full struct → role is carried, not dropped.
3. **`AgentRole::Tester`** (`SYNTHESIS.md` P1) — **DONE.** `core/roles/src/lib.rs:33`, `all()`→5 (`:50`), `len()==5` test (`:311`).
4. **Extract `flywheel_tail`** — **NOT DONE.** `delegate_controller` (`lib.rs:5180`) still folds inline (`assemble_integration_blocking` at `lib.rs:5449`). This is the one outstanding safe P0 item.
5. `route_harness(role,task)` — **NOT DONE**, but it is a P3 helper (only used by the gated heterogeneous-spawn path) → deferred.

**So the actual build = the single remaining safe item: extract `flywheel_tail`** (fold → inert COORDINATE slot → verdict → PR) from the inline controller tail, behavior byte-identical, plus surface `role` in the Bridge plan preview (additive UI). No arming, no security surface.
- **Acceptance:** `delegate_controller` + Bridge two-wave behave identically; `cargo test --workspace` + `app` `vitest run` green; the COORDINATE slot is a pure pass-through (ready for P2 to fill, gated).

**Proposed 2-agent split (4 total), branch `feat/omnigent-coordination`, worktree-isolated:**
- **Agent 3 (Rust):** widen `Dispatch` + un-drop `role` + thread `role` to dispatch; unit tests. Owns `app/src-tauri/src/lib.rs` + `core/*`.
- **Agent 4 (JS):** surface `role` in the Bridge preview/reducer (additive, no flow change) + vitest. Owns `app/src/*.js`.
- Agents read this repo's `SYNTHESIS.md` + `C-orchestration-roles.md` as binding spec (absolute paths) FIRST. I integrate + verify (`cargo test`, `vitest`, build) — never trust self-reported green.

**Explicitly deferred (gated, NOT in this build):** the LLM coordinator (P2), heterogeneous per-slice (P3), structural push-denial + token ledger (P4), and the arming extended-review (P5). Those carry the load-bearing security work and require the user's security gate per `SYNTHESIS.md` §9–§11 — not agent-built blindly.

**Decisions only the user can make** (from `SYNTHESIS.md` §11, surfaced): Scout pre-wave? v1 semantic-conflict = human vs bounded coordinator pass? `iter_cap`/token-budget numbers? per-harness vs flat budget? case-(a) headless-only first? coordinator-harness pin relaxation?
