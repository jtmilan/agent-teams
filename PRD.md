---
title: "Agent Teams — PRD (MVP)"
type: prd
context: personal
status: spike-gated (red-team RETHINK 2026-06-02)
created: 2026-06-02
related: [[bridgespace-orchestrator]]
tags: [agent-teams, macos, multi-harness, tauri, prd, agentic-engineering, bridgemind, bridgememory, voice, mcp]
source: "problem-first interview + 11-agent ideate→develop→multi-judge-panel synthesis (2026-06-02); feature parity scan vs BridgeMind (docs.bridgemind.ai)"
---

# Agent Teams — Product Requirements (MVP)

> ⚠️ **Historical planning doc — NOT shipped-state.** This is the original 2026-06-02 MVP PRD; the product has since shipped far beyond it (flywheel, delegate, daemon, six harnesses, MCP sidecars). For current, actually-shipped features see [`README.md`](README.md); for build/test state see `.github/workflows/ci.yml`. Kept for planning history.

## 0. One-liner

A local macOS app that runs a **team of interactive coding agents** — each workspace pinned to a harness (Claude Code / Cursor / Codex) and model — and surfaces **one ranked queue of which agent needs you right now**, so you stop alt-tab hunting for the session that stalled on an approval.

## ⚠ Red-Team Verdict (2026-06-02) — RETHINK, spike-gated

Adversarial 4-lens red-team (`wf_1ab85ab1-4e8`, 33 findings / 24 critical-high). **Do not build as written.** Five blockers:

- **B1 — net-new value collapses to *live Cursor* blocked-state detection**, the one component §10 itself calls fragile. §9 "zero missed blocks" directly contradicts §10 "accept per-release breakage." **FR-3 (interactive PTY you type into) ⊥ FR-4 (machine-readable state):** structured output exists *only* in headless `-p`/`exec` mode — interactive = TUI with no event channel.
- **B2 — "reuse bridgespace" is FALSE for the hard 80%.** Its adapters run one-shot with approvals *bypassed* (`--dangerously-skip-permissions` / `--force` / `--bypass`), so they never pause → nothing to detect. The interactive PTY supervisor is net-new (~10% reuse: harness names + worktree naming).
- **B3 (rethink driver) — you already run Vibeyard** (hooks blocked-state for claude/codex, reattach, kanban — MIT, installed on this machine). A ~20-line Stop/Notification notifier covers pain #1 for claude/codex *today*. Greenfield rebuilds the copyable parity; **build-vs-fork was never decided.**
- **B4 — state enum self-contradictory:** `question` is ranked (FR-5) but not emitted (§4); 429/rate-limit shouldn't rank as "blocked" (needs the scheduler, not you); claude `Stop` = turn-done, NOT blocked (use `Notification`/`PermissionRequest`). Needs a struct: `state + waiting_reason + needs_human`.
- **B5 — reattach as scoped dies on app quit** (SIGHUP kills all agents); real durability needs a detached daemon — which is exactly what pain #3 (context loss) demands and §10 defers.

**THE ONE GATE:** *Can blocked-state be reliably detected in a **live, interactive Cursor TUI**?* If no → there's no wedge over the Vibeyard you already run → **don't build.** Full report: task `wdsetmdca`.

**▶ Spike recon UPDATE (2026-06-02) — B1 largely OVERTURNED.** Empirically, `cursor-agent` is **not** hookless: it ships a full hook lifecycle (`~/.cursor/hooks.json`) incl. **`stop`** (agent loop ends → awaiting you) and **`beforeShellExecution` / `beforeMCPExecution` / `preToolUse`** approval gates (return allow/deny/ask). So interactive blocked-state is **hook-driven, not PTY-scrape-driven**, for cursor *and* claude — the "fragile, perishable scraper" premise is false. Headless confirmation: clean state exists only headless (claude is bidirectional `stream-json` in+out; cursor/codex structured output is `--print`/`exec`-only) — but the **interactive** path doesn't need it because hooks cover it. **Remaining (smaller) gate:** confirm cursor's hooks fire in **CLI-interactive** mode (docs describe IDE Cmd+K/Agent-Chat; the global `hooks.json` + the user's RTK `preToolUse` hook strongly imply the CLI honors them). codex is the weak one (only `notify` = turn-end + approval policy; no rich hook set). **B3 (build-vs-fork) is now STRONGER, not weaker:** since cursor = a hooks-wiring job (not a scraper), adding a Cursor provider to the already-installed Vibeyard is very feasible — greenfield must justify itself on grounds other than "cursor is hard."

**✅ SPIKE RESULT (2026-06-02) — core architecture PROVEN.** Ran `cursor-agent --print --trust` against a project-local `.cursor/hooks.json`. Hooks fired *in the CLI* with structured JSON: **`sessionStart`** (conversation_id/model), **`beforeShellExecution`** ×2 (carrying the `command` = the approval gate / "needs-you" signal), **`afterShellExecution`**. The hook returned `{"permission":"allow"}` and the agent proceeded → **hook-as-approver works** (detect *and* respond). ⇒ the cross-harness state adapter is **hook-driven and real for cursor — zero scraping. B1 fully overturned.** Caveats (both minor): the run then hit cursor `resource_exhausted` (a real rate limit → **pain #4 is real**), so `stop` didn't fire (run *errored* vs completed) — re-confirm `stop` on a clean finish + in true interactive (PTY) mode. **Verdict flips: spike-gate PASSED → architecture is build-ready (hook-driven). Remaining decisions are spec (state struct B4, reattach/daemon B5, worktree cleanup) + strategy (build-vs-fork B3), not existential.** Spike artifacts: `/tmp/at-spike/`.

Sections below are the pre-red-team draft, kept for reference — not yet revised.

## 1. Problem

Running N agent CLIs in N terminal tabs makes **you** the scheduler. Terminals and multiplexers (tmux, Warp) move bytes; they have **zero model of agent state**. So when five agents are working, you manually alt-tab hunting for which one stalled waiting on an approval, a question, or finished. Attention is the bottleneck, and it's unmanaged.

Four real pains (ranked; **MVP kills #1**, the rest are the roadmap):
1. **Blocked-state blindness** — you don't know *which* agent is waiting on you without looking at each. ← **MVP**
2. **Model/harness control** — no clean way to pick & pin which harness+model each session runs.
3. **Context loss** — sessions die / scatter; no durable reattach.
4. **Cost / rate limits** — firing N sessions eats 429s with no admission control.

## 2. Users & job-to-be-done

- **Primary (v1):** the author — a power-user running multiple coding agents daily. Built for one operator first.
- **Architected to distribute** to other multi-agent devs later (clean harness-adapter boundary, no personal hardcoding). *(assumption — flagged; not an MVP goal.)*
- **JTBD:** "When I have several agents working at once, help me instantly know which one needs me and jump straight to it, without babysitting each tab."

## 3. The wedge & differentiation

**Wedge: cross-harness *blocked-state* detection — know which agent needs you without looking.**

- vs **tmux / Warp / iTerm:** structurally impossible — they have no concept of "blocked." (panel: the one thing terminals can't do.)
- vs **Cursor / single-agent IDEs:** single agent, resold inference; not a *team* manager.
- vs **Vibeyard** (the *real* incumbent — already on this machine): it ships PTY-wrapping, hooks-driven state, swarm, kanban, reattach, worktree-awareness. **Un-owned ground:**
  - **(a) Cursor support** — Vibeyard backs Claude/Codex/Gemini, *not* Cursor.
  - **(b) one aggregated, prioritized cross-session queue** — Vibeyard shows per-tab dots, never a single ranked inbox.
- **Greenfield, standalone** — does not extend Vibeyard.

## 4. Solution overview — build the spine once

The architecture key (panel's non-obvious combination): the top three directions are **three views of one signal**. Build the **cross-harness state-normalization adapter** once; everything rides it.

```
            ┌─────────────────────────────────────────────┐
            │  Cross-harness STATE ADAPTER (the spine)      │
            │  normalizes every session to one enum:        │
            │  idle │ working │ blocked(approval/question)  │
            │       │ done │ error                          │
            └───▲────────────▲───────────────▲──────────────┘
       claude hooks    codex hooks      cursor PTY-scrape
       (Stop/Notif)    (events)         (no hooks → scrape prompt)
                 │            │               │
        ┌────────┴────────────┴───────────────┴───────┐
   MVP  │  QUEUE  — ranks `blocked` items → one inbox   │
   v1   │  HUD    — surfaces same signal in menubar     │
   v1   │  SCHED  — reacts to throttle/429 strings      │
            (Queue ships first; HUD + Scheduler reuse the adapter)
```

The adapter is the **only durable asset** and the thing no competitor has generalized across Claude + Cursor + Codex.

## 5. MVP scope

**In (v0 / MVP):**
- **Workspaces:** create a workspace → pick **harness** (claude / cursor / codex) + **model** (per-harness list; reuse [[bridgespace-orchestrator]]'s registry + model-pinning), pick a repo, give an initial task/prompt.
- **Isolation:** each workspace runs in its **own git worktree** (reuse bridgespace's worktree pattern) so the team can't stomp itself.
- **Interactive sessions:** each workspace is a live PTY session of the harness CLI (not one-shot) — you can type into it.
- **The state adapter:** normalize each session → `idle│working│blocked│done│error`.
  - claude: wire Stop/Notification **hooks** → state file.
  - codex: **events/hooks** → state file.
  - cursor: **PTY-scrape** the approval-waiting prompt (no hook surface) — the moat *and* the maintenance liability.
- **The Queue:** one prioritized inbox of workspaces needing attention — rank `blocked > question > idle`, tie-broken by wait time. Click-to-focus; **global hotkey → jump to top-of-queue**.
- **Reattach-in-place:** durable sessions survive navigation within the app (cross-app-restart persistence = stretch; see Risks).

**Out (later):**
- HUD menubar + OS notifications → **v1**.
- BYO Scheduler / 429 admission control → **v1** (pain #4).
- Context Router (broadcast / handoff / relay) → **v2** (rejects the interactive premise; keep warm).
- Session-resume registry, worktree-as-headline → **dropped as headlines**, demoted to invisible primitives.
- Multi-user / cloud / distribution polish.

## 6. Functional requirements (MVP)

- **FR-1 Workspace create:** modal to select harness + model + repo + initial prompt; spawns a worktree + PTY session.
- **FR-2 Harness/model pinning:** model list per harness; pinned model recorded & shown (reuse bridgespace `*`=confirmed / `?`=unpinned provenance).
- **FR-3 Live session:** render the PTY (xterm.js); user can type; output streams.
- **FR-4 State detection:** per-harness detector emits `idle│working│blocked│done│error` to a per-workspace status file the app watches.
- **FR-5 Queue view:** a ranked list of non-idle workspaces; `blocked` first, then `question`, tie-break by wait time; live-updates.
- **FR-6 Focus actions:** click a queue item → focus its session; **global hotkey** → focus current top-of-queue.
- **FR-7 Worktree isolation:** each workspace = `git worktree add` on a per-workspace branch.
- **FR-8 Reattach:** re-selecting a workspace returns to its live session without restarting the agent.

## 7. UX (MVP)

- **Left rail:** the **Queue** (ranked, with state dots) on top; full workspace list below.
- **Main pane:** the selected workspace's live terminal session.
- **New-workspace modal:** harness picker → model picker → repo/worktree → initial prompt.
- **Global hotkey** (e.g. ⌘⇧J): jump to the agent at the top of the queue — the "who needs me" reflex.

## 8. Tech stack — recommend **Tauri**

| Option | Pros | Cons | Verdict |
|---|---|---|---|
| **Tauri (Rust core + web UI)** | small binary; Rust ideal for PTY/process supervision + file-watching; native menubar later (HUD v1); xterm.js for terminals | two-language | **Recommended** |
| Electron | fast web UI, xterm.js | heavy, weaker process/PTY story, big binary | no |
| SwiftUI native | most native macOS feel | reinvent terminal UI; harder cross-harness glue; no web reuse | no (consider for HUD polish later) |

Rust core: PTY spawn/supervise (`portable-pty`), git worktrees, per-harness state detectors, file-watch. Web frontend: workspace list, Queue, xterm.js sessions. **Reuse the bridgespace harness registry** (one CLI line per harness, model pinning, worktree isolation) as the launch layer.

## 9. Success metrics (MVP)

- Run **≥3 concurrent** agent sessions, each pinned harness+model, isolated worktrees.
- **Time-to-notice a blocked agent:** from "alt-tab hunting" → **<2s** (Queue surfaces it; hotkey jumps).
- **Zero missed blocks:** every approval-wait across all three harnesses appears in the queue (measured against a golden-transcript fixture set).
- Cursor blocked-state detected as reliably as claude/codex (the differentiator).

## 10. Risks & mitigations

| Risk | Mitigation |
|---|---|
| **Cursor blocked-state = PTY-scrape, no hooks → fragile across CLI versions** | pin detectors per CLI version; **golden-transcript CI fixtures**; accept per-release upkeep as the cost of the wedge |
| claude/codex hook injection into spawned sessions | inject a generated hooks config per workspace pointing at the app's state-writer |
| Reattach across **app restart** (PTY death) | MVP: persist within-session only; cross-restart needs a detached session daemon (tmux-style) — **stretch**, flag explicitly, don't promise |
| Vibeyard overlap (does most of this already) | differentiate hard on **Cursor + one ranked queue**; don't out-feature, out-focus |
| Scope creep into HUD/Scheduler | hard MVP line: Queue-on-adapter only; HUD/Scheduler are v1 |

## 11. Roadmap (pains → phases)

- **Spine (wk0):** the cross-harness state adapter (the hard 80%).
- **MVP:** Queue on the adapter + worktree + reattach + **Cursor support** (kills pain #1).
- **v1:** HUD (menubar/notifications) + BYO Scheduler (pain #4) + **multi-pane view** + **BridgeVoice-style voice** (speak the answer to the top-of-queue agent) — all reuse the adapter.
- **v2:** **Context Router (MCP)** — a *local* MCP server exposing the ranked queue + team state to your own MCP clients (Cursor/Claude Code/Codex), plus broadcast/handoff/relay primitives. Native-first; BridgeMCP-compat aliases are a demand-gated option, not the pitch. **Kanban + in-window editor stay deferred** (parity, blocked on a Task model). See §14 for the phased plan. **Gate: do not open the v2 line until milestone v1 is complete** (Phase 05 Scheduler + Voice remain).

## 12. BridgeMind-inspired features (parity & roadmap — NOT MVP)

[BridgeMind](https://docs.bridgemind.ai/docs) ships the broad workspace this PRD deliberately narrows. Fold its surface in **by phase** — but hold the line: **the ranked Queue + state adapter is the wedge; most of these are parity (Vibeyard / Vibe Kanban already do them), not the pitch.**

| BridgeMind feature | Maps to in Agent Teams | Phase | Moat note |
|---|---|---|---|
| **BridgeSpace** — multi-pane terminals | split view of ≥2 live sessions side by side | v1 | parity (tmux/Vibeyard do panes) — useful, not differentiating |
| **BridgeSpace** — task board (kanban) | alternate board view over workspaces | v2 | **parity** w/ Vibe Kanban / Vibeyard — an *alt view*, never the pitch; the ranked Queue stays primary. *(2026-06-04: reframed permanent-cut → gated default-NO behind Phase D — see §15.3)* |
| **BridgeSpace** — integrated code editor | edit diffs/files in-window | v2+ | heavy; parity; defer |
| **BridgeCode** — terminal-first multi-provider agent | — | n/a | this *is* a harness; Agent Teams orchestrates harnesses (incl. BridgeCode if it ships), doesn't rebuild one |
| **BridgeVoice** — on-device voice | **dictate the reply/approval to the top-of-queue blocked agent** | v1–v2 | **composes with the wedge** — "agent needs you → you *speak* the answer." On-device whisper. Genuine differentiator *because* it pairs with the Queue, not standalone |
| **BridgeMCP** — protocol layer | a **local** MCP server (`agent-teams-mcp`) exposing queue/workspaces/status read-only, then mutation + Context Router (broadcast/handoff/relay) — the deferred **Context Router**, realized. Rides the extracted `compute_queue`/`rank()` core; serves your *own* MCP clients | v2 | **Native interop is the value, not BridgeMind-compat.** BridgeMCP-shaped aliases are an optional shim (no persisted Task model → `create_task` unsupportable). Detailed plan: **§14**; BridgeMind-integration verdict + resolved decisions: **§15** *(2026-06-04: `create_task` reframed unsupportable → NEEDS-MODEL behind Phase-D gate; `update_task.status` stays INCOMPATIBLE)* |

**Discipline:** adopting BridgeMind's full surface (board + editor + panes + voice + MCP) on day one = rebuilding BridgeSpace/Vibeyard and *losing the wedge*. Sequence them all onto the **same state-adapter spine**; lead with the ranked Queue + Cursor support. Voice is the one worth pulling earlier — it amplifies the core "an agent needs you" loop.

## 13. Open questions / assumptions

- **[assumption]** Solo-operator MVP; distribution-ready but not a v1 goal. — confirm
- **[confirm]** Tauri as the stack. — confirm or override (Electron/SwiftUI)
- **[open]** Cross-app-restart session persistence in MVP, or within-session only? (drives whether we need a detached daemon now)
- **[open]** Timeframe — phased real product vs weekend MVP of just the Queue+adapter?
- **[open]** First harness to wire end-to-end: claude (hooks, easiest) then cursor (the differentiator) — confirm order.
- **[open]** BridgeMind features (§12): default keeps MVP = Queue-only, with voice/panes at v1 and board/MCP/editor at v2. Pull any forward? (Voice is the only one that *amplifies* the wedge rather than diluting it.)

## 14. Context Router (MCP) — phased plan (milestone v2)

Realizes the deferred Context Router (§4/§11/§12) as a **local MCP server** on the existing state-adapter spine. **Pitch:** expose *your* team state to *your* MCP clients — not BridgeMind interop. **Gate:** opens only after milestone v1 is complete (Phase 05 Scheduler + Voice). MCP is v2; the wedge ships first.

**Why it rides the spine (verified @ rev `4123dbd`).** `compute_queue` (`app/src-tauri/src/lib.rs:359`) is already a pure free function — no Tauri types — and ranking is single-source (`list_queue` + HUD both call `rank()`, `lib.rs:158/386`). Extraction = move a ~22-line fn + `QueueRow` into a new `agent_teams_core` crate. `state-adapter` stays zero-dep; serde/tokio/`rmcp` land only in the new crates.

**Two spine fixes Phase A must carry (not optional):**
- **Unify the reason projection.** `compute_queue` emits `turnend`/`ratelimit` via `format!("{:?}").to_lowercase()` (`lib.rs:373-377`) — off-spec vs the adapter binary (`turn_end`/`rate_limit`, `adapter.rs:155-156`) and the wire contract. Fix before any golden fixture. (Frontend impact is cosmetic — `main.js` renders the reason as free text, branches only on `needs_human`.)
- **Add `since`** to the shared row (`QueueRow` lacks it, `lib.rs:108`; `AgentState.since` exists, `state-adapter/lib.rs:74`) for wait-time/tie-break over MCP.

**Library:** `rmcp` (official Rust MCP SDK, tokio; pin current 1.x). Rust — not a TS/Python sidecar — because single-source-of-truth forbids a second `rank()`; `rmcp` keeps ranking in-process.

| Phase | Release | Delivers | Acceptance |
|---|---|---|---|
| **A — Read-only MCP** | v0.2/v0.3 | new `agent_teams_core` (extract + unify projection + add `since`); `agent-teams-mcp` stdio via `rmcp`; `team_get_queue`/`list_workspaces`/`get_workspace`; `workspace.json` at spawn | External Cursor sees same order as ⌘⇧J ≤2s; read path works app-down |
| **B — Mutations + auth** | v0.3 | net-new Unix-domain socket MCP→Tauri; `team_send_input`/`focus`; `mcp-config.json` + Settings UI; loopback HTTP (Origin/Host-validated); Keychain Bearer; `is_alive` + `\n`-rule gate | mutation hits correct *live* PTY; dead-pane write rejected; HTTP rejects bad Bearer |
| **C — Context Router** | v0.3 | `team_orchestrate`/`team_broadcast`/`team_handoff` wrapping the in-app Bridge backend; preview-then-dispatch preserved | handoff injects as one line+`\n` without corrupting PTY; orchestrate matches Tauri shape |

> ⚠ **Effort honesty:** Phase B is the real underestimate (**2–3wk**, not 1–2) — net-new socket + Keychain + loopback HTTP + mutation gate + Settings UI; no external IPC seam exists today. Phase A is **1–2wk** including the tokio+rmcp+new-crate scaffolding (the *reads* are thin; the *process* is not).

**Cut / deferred.** Kanban (parity per §12; blocked on a Task model) — **cut** *(2026-06-04 reframed → gated default-NO behind Phase-D two-trigger gate, not permanent-cut; see §15.3)*. BridgeMCP-compat aliases / `teams.json` / cloud export — **deferred, demand-gated** (build only if a real BridgeMind user appears).

**Invariants (must hold).** Single-source ranking (one `rank()`); read path app-independent off `events.jsonl`, mutations route over IPC to the running app (live `Supervisor`s exist only in Tauri `AppState`); `state-adapter` stays zero-dep; all durable files are **siblings of `state_root`** (startup wipes it, `lib.rs:753`); Model A — MCP notifies/routes, **never auto-approves** (D9-D10); `send_input` is one line + single trailing newline.

**Supporting infra: Session Run Log.** Durable `runs.jsonl` (sibling of `state_root`) built **with the Phase 05-02 Scheduler** as its first consumer (`loginId`/`queuedMs`/`throttledCount`); also serves session-history (pain #3) and later MCP. Not on the approval path → no wedge risk. Effort S. *(final.md framed it as a hard scheduler prerequisite — it isn't: in-memory admission suffices for one app session since `state_root` is wiped on restart. It earns its slot as a 3-consumer enabler, not a blocker.)*

**Open product decisions (see `.paul/analysis/context-router-mcp.md` §7):** (1) accept gating MCP behind milestone v1? (2) cut BridgeMCP-compat entirely vs defer? (3) stdio-only + euid forever, or HTTP+Bearer at all? (4) ship the `turnend`→`turn_end` fix standalone now? (5) Watch Wall companion now or hold?

## 15. BridgeMind Integration — GO-NARROW verdict (folded 2026-06-04)

Re-synthesis of two research panes (`ws20786x0-p0` BridgeMemory research + integration PRD; `ws20786x0-p1` 5-lane feasibility), assembled in `ws20786x0-p2`. **Status: proposed resolution — pending operator ratification; merging this PR is the acceptance act.** Source: `bridge/2026-06-04-220719/final.md`. This section **extends** §12/§14 — it does not replace the wedge. **Verdict: GO-NARROW** — ship narrow, local-first, queue-primary; default-NO on a persisted Task/Agent store; never cloud.

**Build truth (machine-verified @ `b001b40`).** Integration target green: `cargo test --manifest-path app/src-tauri/Cargo.toml` → **54 passed / 0 failed / 1 ignored** + smoke 6/6 + qe 5/5, SUCCESS. The inert Phase-B MCP surface and the run-bridge fold pipeline exist `[VERIFIED]`. BridgeMemory product facts are `[CLAIMED]` (vendor pages; product unrun; **8 of 12 memory tools unknown**).

### 15.1 Track verdicts (corrected sequencing)

> Sequencing correction vs the raw synthesis: ship the **`[VERIFIED]`** Context Router **before** the **`[CLAIMED]`** memory store — the roadmap must not lead with its least-verified surface.
>
> ⚠ **Two calls here go beyond *both* research panes** (assembler judgment, flagged for explicit operator sign-off): **(a)** sequencing the Context Router ahead of memory; **(b)** cutting BridgeMemory P1 to the 4-tool store and dropping the force-graph UI. The panels recommended building memory *first* and a fuller 12-tool surface — these two are not panel conclusions.

| Track | Decision | Note |
|---|---|---|
| Native Context Router (§14 A/B/C) + PR #62 review | **Ship FIRST** | `[VERIFIED]` surface; this *is* the MCP value |
| `agent_teams_developer_guide` MCP prompt | **Ship** (Phase A patch) | trivial rmcp add; no `prompts/list` today |
| BridgeMemory — **4-tool headless note store** | **Ship** (ungated file I/O) | `create_memory` / `search_memories` / `find_backlinks` / `suggest_connections` + minimal CRUD reads |
| BridgeMemory — force-graph UI + 12-tool parity | **CUT from P1** | Obsidian/Basic-Memory parity maps to no named pain; overlaps the operator's own `~/Memory` + graphify stack |
| BridgeMCP persisted Project/Task/Agent (Phase D) | **Default NO** | two-trigger gate; `update_task.status` INCOMPATIBLE with computed `rank()` |
| Task *reads* (P3) | **Behind the Phase-D gate, not "soon"** | a read store with no writer = the second SSOT minus the door |
| Compat tool aliases | **Demand-gated / never** | native names only now |
| Cloud / hosted / credits | **Never** | local-first is the differentiator |

### 15.2 Proposed resolutions — the six open decisions (from final.md §12)

> Recommended calls below; **none is settled until the operator ratifies** (PR merge = acceptance).

| # | Decision | Proposed resolution | Decisive reason |
|---|---|---|---|
| 1 | GO-NARROW / Phase D | **Accept; hold P3 too** | P3 read store is useless until P4 writes it → it *is* the second SSOT, minus the door |
| 2 | Memory hub placement | **Out-of-tree canonical (App-Support sibling, repo-keyed); optional in-repo mirror later** | forced by per-pane *sparse* worktrees; survives the `state_root` wipe |
| 3 | Compat aliases | **Native names only; demand-gate** | `list_agents ≔ list_workspaces` is a semantic lie (workspace = ephemeral PTY, not a persona) |
| 4 | `create_agent` | **Decoupled persona config** | live `Supervisor`s exist only in Tauri `AppState`; an MCP spawn breaks the app-independent read path |
| 5 | Fold into PRD.md | **Yes — this section; deltas surfaced (§15.3)** | matches the repo `docs(unify)` convention |
| 6 | Full 12-tool manifest | **Define our own minimal superset; descope** | vendor docs 404 / product unrunnable; local-first → no wire to match; "12" is a marketing number |

### 15.3 Deltas vs canonical (surfaced, not laundered)

- **Kanban: "cut" (§12/§14) → "gated, default-NO behind a two-trigger Phase D."** Functionally still not built; reframed from permanent-cut to gated-cut. No board ships without (named BridgeMind user **+** explicit SSOT acceptance).
- **`create_task`: "unsupportable" (§12) → "NEEDS-MODEL"** — buildable via the durable store, but gated under Phase D. **`update_task.status` stays INCOMPATIBLE** (status is computed by `rank()`, never client-written — the AC7 invariant).
- **NEW (not vetted by the original §12/§14 panel):** a BridgeMemory **4-tool headless note store** as a near-term ungated add, targeting pain #3 (context loss). **Proposed** 2026-06-04 (assembler call beyond both panels); pending operator ratification.
- **Correction to research §8:** "out-of-tree is the *only* way to share across panes" is **false** — `bridge_new_run` (`app/src-tauri/src/lib.rs`) already shares an in-repo dir via an absolute path into the main checkout. The real constraint is "not inside a per-pane *sparse* worktree." An in-repo mirror is a legitimate option, not an impossibility.
- **2026-07-02 delta — Phase 14 superseded the "gated, default-NO" kanban call above.** Phase 14 shipped the persisted task store (`core/task`), **UNGATED** MCP task tools (`task_create` / `task_get` / `task_list` / `task_transition` — local file I/O, no app required, no `allow_mutations` gate), and the in-app kanban board (Tier-B CRUD). The **AC7 `rank()` invariant survived intact** by construction rather than by gating: `Task` carries **no `status`/`state` field at all**. What agents move is a separate *workflow lifecycle* (`created → assigned → doing → review → done`), advanced only along a legal transition graph via an **append-only per-task transition log** (`append_transition` — no read-modify-write, so N concurrent appenders never clobber), and scope-gated to a pane's own tasks; the board *column* stays operator-owned (an explicit override wins over the lifecycle-derived default, `mcpEffectiveCol` in `app/src/kanban-core.js`). The machine agent-state (`Working` / `Idle` / `needs_human`) remains owned solely by `rank()` in `core/state-adapter` — no lifecycle value is derived from it and nothing client-writes it, so `update_task.status` as originally feared was never built.

### 15.4 Roadmap insert (sequences under §14, after milestone v1)

| Phase | Delivers | Gate | Effort |
|---|---|---|---|
| Now | `agent_teams_developer_guide` MCP prompt | None | S |
| §14 A/B/C + PR #62 | Context Router hardening + loopback-HTTP merge | Security review | L |
| Mem-1 | `core/memory` + 4 ungated note tools (inert-first, mirrors the verified Phase-B pattern) | None (file I/O) | M |
| Mem-2 | Memory graph view (`get_memory_graph`) | None | M |
| D (default-NO) | persisted Task/Agent store + reads + mutations + Kanban | **Security review + two-trigger gate** | L |
| Never | cloud Streamable-HTTP parity | — | — |

**Invariants carried (from §14).** Single-source `rank()`; durable files are siblings of `state_root` (startup wipes it); Model A (MCP notifies/routes, **never auto-approves**); `core/memory` concurrency = file-per-note + atomic-rename + last-writer-wins (specify before coding — no upstream conflict model to copy); the memory store directory stays **separate** from the `bridge/<run-id>/` fold directory.

Sources: `bridge/2026-06-04-220719/final.md`; research panes `.agent-teams-worktrees/ws20786x0-p{0,1}`.

---

*Drafted 2026-06-02 from a problem-first interview + an 11-agent ideate→develop→multi-judge-panel synthesis (3 independent diverse-lens judges, deterministic vote tally — single-synthesizer bias removed). Panel run: `wf_b192453a-727`. §14 added 2026-06-03 from a 9-agent validate→critique→synthesize→verify analysis of the bridge-synthesized Context-Router PRD (`bridge/2026-06-03-121731/final.md`); full grounding in `.paul/analysis/context-router-mcp.md`.*
