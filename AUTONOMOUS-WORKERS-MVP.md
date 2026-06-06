# Autonomous Workers — MVP base

> A parent agent, mid-task, delegates independent slices to **invisible PTY workers**, which
> run autonomously, fan their results back in, and drop **one summary line** into the parent's
> terminal. Depth-1, no recursion, UDS-only, off by default. Built on the proven Bridge round-trip.

This doc answers the three questions the base was scoped to deliver.

---

## 1. What it looks like

Open `prototype/autonomous-workers/index.html` in a browser. Native Agent Teams chrome:

- **Left rail — "who needs you"** the shared ranked queue. Worker escalations surface here tagged
  `worker`, so you know a deferral came from an invisible PTY, not your parent pane.
- **Center — the parent pane** your normal terminal. Mid-task, you press **Delegate N workers**
  (N capped at `max_concurrent − 1`). A `state-dot` pulses while workers run. When they finish, a
  green **write-back line** animates into the terminal: *"◀ delegate: 3 lanes done; 1 conflict in
  registry_add — see bridge/<run>/final.md"*.
- **Right — invisible workers panel** (toggle to show/hide). Dashed "ghost" cards, one per worker,
  with live status (spawning → working → done / escalated / killed). Invisible = not in the
  Workspaces list while they run.
- **Kill-switch — "Stop all workers"** drops the autonomy ceiling to L0 and terminates agent
  workers; human panes are untouched.

The full interaction (delegate → spawn → escalate → resolve → fan-in → write-back → retire) is
demoable via the **Run full delegation** chip.

## 2. How it works

The whole feature is **one new verb + one controller** bolted onto machinery that already ships
(orchestrate → fan-out → synthesize → write-back). The spine:

```
team_delegate{goal, max_workers, depth=1}          ← you call this (MCP)
  → SocketRequest::Delegate{parent_id, goal, max_workers, depth}   ← UDS wire (euid-gated)
  → socket_delegate controller, on a DETACHED thread (fast-acks the socket; no listener wedge):
       1. gates: allow_mutations ✓  autonomy_ceiling≥1 ✓  depth==1 ✓  goal non-empty ✓  parent live ✓
       2. fairness admit: n = min(max_workers, max_concurrent−1, 3)   ← reserves a human slot
       3. bridge_new_run → manifest.json stamped {parent_id, depth, worker ids}
       4. spawn n invisible PTY workers FIRST (each its own git worktree)   ← spawn-first glue
       5. orchestrate_sync(goal, workers) → one tailored subtask per worker → send_to_panes
       6. workers run autonomously; a non-allowlisted action → defers to needs_human (the queue)
       7. poll bridge_ready until settled OR worker deadline (a hung worker times out, not wedges)
       8. bridge_synthesize → final.md  (git-ground-truthed, the ONE synthesizer)
       9. write_to_pane(parent_id, normalize_input(one-line digest))   ← exactly one \n-line back
      10. workers auto-retire; worktrees swept
```

**Safety model (default fail-closed):** three independent gates, all OFF by default —
`allow_mutations=false`, `autonomy_ceiling=0`, and the live spawn body compiled out behind the
`delegate-live` cargo feature pending security review. A fresh install can't delegate. Recursion
is structurally closed (`depth>1` ⇒ `DEPTH_EXCEEDED`); the `parent_id`/`depth` manifest stamp is
the forward-compat cycle guard for when recursion is eventually opened.

**Run the executable spec:** `prototype/autonomous-workers/engine.js` simulates this exact ordering
and `verify()` asserts it (spawn-before-orchestrate, synth-before-writeback, fairness, safety,
kill-switch, no-wedge). It's the contract the Rust controller is held to.

## 3. How I (the user) call it

Once the app is running and you've opted in (`mcp-config.json`: `allow_mutations:true`,
`autonomy_ceiling:1`), an MCP client calls the gated tool. **In the default build the call is
accepted by the gates but refused at the controller** with `DELEGATE_UNAVAILABLE` — the live spawn
body ships only when the app is rebuilt with `--features delegate-live`, *after* the P1 security
sign-off (`prototype/autonomous-workers/REVIEW-REQUEST.md`). Same call either way:

```jsonc
// MCP tool call (from your own agent / MCP client talking to agent-teams-mcp)
team_delegate {
  "parent_id":   "ws17237x1-p0",   // your own pane id (you supply it; the boundary stays honest)
  "goal":        "fix the worktree leak across supervisor + daemon, add a reaper",
  "max_workers": 3,                 // optional, default 3, clamped to cap−1
  "depth":       1                  // optional, default 1; >1 is rejected (no recursion in MVP)
}
// → {"ok":true, "code":"OK", "data":{"kind":"delegate","run_id":"...","workers":3}}
//   then, seconds-to-minutes later, ONE line appears in your pane:
//   "◀ delegate: merged 3 worker(s) → bridge/<run_id>/final.md"
```

Or, in the app UI: the **Delegate N workers** button on your parent pane (same call under the hood).

**Responses you can get back** (all structured `{ok,code,detail}`):
`OK` (+`data.run_id`, only in a `delegate-live` build) · `DELEGATE_UNAVAILABLE` (default build —
controller not compiled in) · `MUTATIONS_DISABLED` · `AUTONOMY_DISABLED` (ceiling L0) ·
`DEPTH_EXCEEDED` (depth>1) · `UNKNOWN_WORKSPACE` (bad/dead parent) · `BAD_REQUEST` (empty goal).

---

## Status of the base (honest)

| Lane | What | State |
|---|---|---|
| A | `core/mcp` wire contract (`SocketRequest::Delegate`, codes incl. `DELEGATE_UNAVAILABLE`, `SocketData::Delegate`, fairness/depth helpers, `autonomy_ceiling`) | built + unit-tested (28 pass) |
| B | `agent-teams-mcp` `team_delegate` dialer (gated by `allow_mutations`) | built (default + `phase-b-mutations`) |
| C | prototype (visual + executable sim, `verify()` 15/15) + this doc + review packet | shipped |
| D | `socket_delegate`: `Delegate` arm + pure gate logic (`delegate_precheck`, unit-tested) + fairness admit. **Default build REFUSES with `DELEGATE_UNAVAILABLE`** (no spawn). The detached fast-ack + write-back live body is an **untested scaffold behind the default-OFF `delegate-live` feature** | gated handler built + tested (app 55 pass, both builds compile); live body **SECURITY-REVIEW-PENDING (P1)** |

**Not done / deliberately deferred** (PRD §5 "out"): recursion (depth>1), the full L0–L3 autonomy
ladder UX, the read-only headless tier classifier, HTTP-transport autonomy, daemon/cross-restart,
promotion to a `core/task` store. The live controller is **not** verified by the green test run —
it must clear the P1 threat review (`REVIEW-REQUEST.md`) before the `delegate-live` flag is flipped.

See `.paul/analysis/delegate-mvp-contract.md` (frozen contract), `bridge/autonomous-workers-prd/PRD.md`
(full spec), `bridge/2026-06-06-151416/final.md` (feasibility synthesis).
