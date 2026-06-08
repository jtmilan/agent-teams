# Delegation UX — Lens A: Invocation Design

*How delegation should be CALLED, parallel to Bridge. Ground-truthed against the repo;
file:line cites are load-bearing.*

## 1. How Bridge is invoked today (the human flow, verified)

Bridge is a toolbar button → modal → goal → preview → dispatch loop:

- **Trigger:** `#bridge-btn` in the toolbar (`app/src/index.html:69`, title *"Bridge — one
  goal → a tailored task per pane (⌘⇧O)"`*) → `openBridge()` (`main.js:2234`, wired
  `main.js:2665`).
- **Modal:** lists every live pane with an optional per-pane focus/role input
  (`main.js:2241-2266`), one `#br-goal` textarea (`index.html:148`).
- **Preview:** `Synthesize` → `invoke("orchestrate", {panes, goal, repo})`
  (`main.js:2308`) returns `{two_wave, tasks}`; the per-pane tasks render read-only
  (`main.js:2315-2330`). This is the D23 dispatch:false preview — *see the mapping
  before you commit.*
- **Dispatch:** `Dispatch →` fans each task to **its existing pane**, appends the fan-in
  write-protocol, polls `bridge_ready`, auto-synthesizes `final.md` (`main.js:2351+`).

So Bridge's invocation grammar is **toolbar → goal → preview → confirm**, operating over
**panes the human already opened**.

## 2. How delegation is invoked today (verified)

Two raw surfaces exist; **neither is a friendly trigger**:

1. **MCP tool `team_delegate`** — registered as a real `#[tool]` under
   `--features phase-b-mutations` (`agent-teams-mcp/src/main.rs:357-382`) with a strong
   description string. Args (`DelegateArgs`, `phase_b/mutations.rs:194-207`):
   `parent_id` (**required**), `goal` (required), `max_workers?` (default 3, clamped to
   `cap-1`), `depth?` (default 1, `>1` ⇒ `DEPTH_EXCEEDED`). Dials
   `SocketRequest::Delegate` (`mutations.rs:273-281`) → app `socket_delegate`
   (`lib.rs:3280`) → detached `delegate_controller` (`lib.rs:3580`).
2. **`scripts/trigger-delegate.py`** — dials the UDS socket directly with a `delegate` op
   line; `--list` shows gates + live panes so a human can pick a `parent_id`.

The only in-app delegation surface is the **Delegations panel** (`#delegations-btn`,
`index.html:70`; `renderDelegations` `main.js:3358`) — but it is **watch-only**: it
ingests `delegate-worker-log` / `delegate-worker-status` events and auto-opens on first
event (`dgMaybeAutoOpen` `main.js:3448`). **There is no in-app TRIGGER.** The
"Delegate N workers" button described in `AUTONOMOUS-WORKERS-MVP.md:82` is
**prototype-only** (`prototype/autonomous-workers/index.html`) — the shipped app has no
such control. The doc overclaims; treat the human trigger as net-new.

## 3. The `parent_id` self-identification question (the hinge — RESOLVED)

The MVP doc says the agent "knows [its pane id] from its session env"
(`mutations.rs:190`). **Verified true:** `Supervisor::spawn` injects
`AGENT_TEAMS_PANE_ID = spec.id` into every pane's env
(`core/supervisor/src/lib.rs:629`). And the sidecar **already reads it** — `memory.rs:114`
and `task.rs:120` auto-stamp the caller pane from `$AGENT_TEAMS_PANE_ID` server-side, with
no agent-supplied arg, *as the documented provenance floor*.

**Implication (changes the headline recommendation):** `team_delegate` is the **only**
caller-stamped tool that still forces the agent to pass `parent_id` by hand
(`mutations.rs:197`, `main.js:362` *"you supply it"`). The cleanest invocation already has
precedent — **drop `parent_id` from the schema and auto-fill it from `$AGENT_TEAMS_PANE_ID`
exactly like memory/task do.** This is a tiny, in-pattern change, not a new subsystem, and
it removes the single most error-prone arg (an agent guessing/typo-ing its own id is a
silent `UNKNOWN_WORKSPACE`).

## 4. Compare to Claude Code's Task / subagent tool

Claude Code's `Task` tool is discoverable because it sits **in the tool list** and the
model gets **prompt-level guidance on when to reach for it** (description + a system
nudge). `team_delegate` already matches the first half: a registered tool with a clear
description (`main.rs:359-369`). The gaps vs. Task are (a) it is triple-gated OFF by
default, so it isn't even *in the list* on a stock build; (b) no when-to-use nudge reaches
the agent; (c) the residual `parent_id` arg has no analogue in Task (subagents don't make
the parent name itself). Closing (a)/(c) by config + the §3 auto-fill makes
`team_delegate` feel like Task: `team_delegate{goal}` and you're done.

## 5. The two surfaces

### (a) AGENT-facing — the primary, near-shippable path

The intuitive call is the *minimal* one:

```jsonc
// after §3 auto-fill — parent_id no longer agent-supplied
team_delegate { "goal": "fix the worktree leak across supervisor+daemon, add a reaper" }
// optional: "max_workers": 3, "depth": 1
// → {"ok":true,"data":{"run_id":"delegate-…","workers":3}}; minutes later ONE line lands
//   in this pane: "◀ delegate: merged 3 worker(s) → bridge/<run_id>/final.md"
```

Minimal args: **`goal` only** (everything else defaulted/clamped server-side). The agent
discovers it the same way it discovers any MCP tool — but only once the feature is on.

**The discovery problem (when does the agent reach for it?).** Buildable today via a
**hooks-injected nudge** in spawned panes: the supervisor already stages per-pane context;
add one line to the injected `CLAUDE.md` / a SessionStart system-reminder — *"You have
`team_delegate{goal}`. Reach for it when a task splits into ≥2 independent slices you'd
otherwise do serially (cross-crate fix → mutating workers; research/spec fan-out →
read-only). Results return as one line; you keep working."* Tie the *when* to the PRD
wedge: **UC-1** mutating cross-crate change, **UC-2** read-only research→PRD synthesis
(`PRD.md:57-71`). Without this nudge the agent has the tool but no trigger intuition.

### (b) HUMAN-facing — a "Delegate" entry next to Bridge

Yes, a human should be able to kick one off — and it is *easier* to wire than the agent
path, because the frontend already knows `activeWs`, so `parent_id` is **free** on this
path. The cleanest design is **"Bridge, but it spawns ephemeral workers instead of reusing
panes"** — reuse the exact `openBridge → synthesize-preview → dispatch` UX and swap the
backend verb:

```
┌─ Toolbar ────────────────────────────────────────────────┐
│  … ⊞ Grid  ⇉ Broadcast  🎙 Speak  ⌖ Bridge  ⑆ Delegate  📡 Delegations[•] │
└──────────────────────────────────────────────────────────┘
Delegate modal (mirrors Bridge):
  Goal:        [ spec the AWS FIS chaos-DR template …            ]
  Workers:     ( 2 ) [ 3 ] ( 4 )      Depth: 1 (fixed, MVP)
  Parent pane: <active pane>  ▸ workers run headless, not in the rail
  [ Cancel ]                              [ Delegate → ]
  └ on fire: Delegations panel auto-opens (already built, main.js:3448)
```

This is small and mostly assembled: a `#delegate-btn` + a thin modal that calls a
**new `#[tauri::command] delegate`** wrapping `socket_delegate(app, activeWs, goal, …)`
directly (the webview reaches the backend via `invoke()` like Bridge reaches
`orchestrate` — it does **not** dial the UDS socket; only out-of-process clients like
`trigger-delegate.py` do that). The reused piece is the `socket_delegate` *function* and
the detached controller it proves end-to-end, not the socket transport. Observability (the
live worker cards) **already exists**. Keep it visually distinct from Bridge — Bridge edits
*your* panes; Delegate spawns *throwaway* ones — so the human never confuses "fan my team"
with "spin up robots."

## 6. Works-today vs. needs-new-work

| Capability | State |
|---|---|
| `team_delegate` MCP tool registered + described | **works today** (under `phase-b-mutations`) |
| Agent supplies `goal`+`parent_id`; UDS dial; detached controller | **works today** (behind `delegate-live`) |
| `$AGENT_TEAMS_PANE_ID` injected into every pane | **works today** (`supervisor:629`) |
| Live observability (Delegations panel, auto-open) | **works today** (`main.js:3281+`) |
| Auto-fill `parent_id` from env (drop the arg) | **new, tiny** — copy `memory.rs:114` pattern into the `Delegate` dial |
| When-to-delegate nudge in spawned panes | **new, small** — one hooks-injected line |
| Human "Delegate" button + modal | **new, small** — fork `openBridge`; new `#[tauri::command] delegate` wraps `socket_delegate` with `parent_id=activeWs` |
| Feature on by default / lighter gating | **new, policy** — gated OFF until P1 security sign-off |

## Recommendations

1. **Drop `parent_id` from `team_delegate`; auto-fill from `$AGENT_TEAMS_PANE_ID`**
   server-side (the established `memory.rs`/`task.rs` pattern) — minimal call is
   `team_delegate{goal}`, mirroring Claude Code's `Task`.
2. **Inject a when-to-delegate nudge** into spawned panes (hooks `CLAUDE.md` /
   system-reminder) tied to UC-1 (mutating) vs UC-2 (read-only) — solves discovery.
3. **Add a human "Delegate" toolbar button + modal** forked from `openBridge`, calling a
   new `#[tauri::command] delegate` that wraps `socket_delegate` with `parent_id=activeWs`;
   reuse the existing Delegations panel for observability.
4. **Keep args minimal:** `goal` required; `max_workers` and `depth` optional and
   server-clamped — never make the human/agent reason about the fairness budget.
5. **Visually separate Delegate from Bridge** (spawns throwaway workers vs. edits your
   live panes) to prevent mental-model collision.
6. **Correct `AUTONOMOUS-WORKERS-MVP.md:82`** — the "Delegate N workers" button is
   prototype-only; the shipped app has watch-only Delegations.
