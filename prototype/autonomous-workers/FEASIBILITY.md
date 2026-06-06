# Autonomous Workers prototype — fidelity & feasibility

**Scope:** `prototype/autonomous-workers/engine.js` + `index.html` simulate PRD
[`bridge/autonomous-workers-prd/PRD.md`](../../bridge/autonomous-workers-prd/PRD.md) §5 spine and §10
success metrics. Grounded against p1 brief
[`.paul/analysis/autonomous-agents-workers.md`](../../.paul/analysis/autonomous-agents-workers.md).

## Fidelity (what the sim reproduces)

| PRD / p1 anchor | Prototype behavior |
|-----------------|-------------------|
| §5 spine: `bridge_new_run` → spawn-FIRST → `orchestrate_sync` → `send_to_panes` → poll `bridge_ready` → `bridge_synthesize` → one `write_to_pane` line | `team_delegate()` emits ordered phases/events; spawn loop runs before mock orchestrate; `verify()` asserts event order |
| `## BOUNDARIES` completion sentinel (lib.rs `bridge_ready`) | Worker reports append sentinel; `_bridgeReady()` treats `complete` only when sentinel present |
| `normalize_input` one-line close (FR-6) | `normalizeInput()` rejects interior newlines/controls; parent gets single line + `\n` |
| manifest `parent_id` + `depth` (§7) | `manifest.json` artifact includes both; depth pinned to 1 |
| FR-7 fairness: workers ≤ `cap−1`, human preempt | `_clampWorkerSpawn()` + `humanSpawn()` preempt event; `verify()` checks clamp and cap-full human admit |
| FR-11 safety hold: non-allowlisted → `needs_human` | `deferWorkerAction()` queues disallowed actions (e.g. `git_push`) |
| FR-14 kill-switch: ceiling L0, kill Agent only | `killSwitch()` sets `autonomyCeiling` L0, marks agent workers dead, leaves human panes |
| FR-4 no-wedge: timeout still fan-in | Hung worker (`sim.workers[].hang`) times out in poll; synthesize + parent line still run |
| p1 spawn-FIRST constraint | Orchestrate mock errors on zero workers; tests fail if spawn skipped |
| p1 PUSH one escaped line | `parent:line` event carries normalized digest, not raw multi-line worker bytes |

## Gaps (honest limits)

- **No real PTY / Tauri / MCP** — workers are in-memory records, not `Supervisor::spawn`.
- **No git ground-truth** — `bridge_synthesize` is string concat, not `gather_pane_truth` + headless claude.
- **Autonomy ladder L0–L3** — only ceiling + L0 refuse on delegate; no L1 approve queue UX.
- **Read-only headless tier** — not modeled (PTY-only path in spine).
- **Worktree sweep / registry reaper** — `worker:retired` event only.
- **Sibling p1/p2 HTML** — not present in this worktree; this pane owns engine + minimal animator.

## Feasibility verdict

**Spine is feasible on existing substrate** as p1 argues: the sim exercises the same *ordering*
and *contracts* the Rust handler must implement (`SocketRequest::Delegate` + spawn-first glue).
**MVP fairness + safety floor** (FR-7, FR-11) are small admission-policy and queue additions on
`AppState`, not a new service.

**Risk unchanged from PRD §11:** real `orchestrate_sync` latency/cost and synth timeout (D43 120s)
are not felt in the browser sim; load-test in integration.

Run the automated §10 checks via node (the `index.html` in this folder is a separate visual demo
with its own embedded engine — it does NOT load `engine.js` or expose `verify()`):

```
node -e 'const {DelegateEngine}=require("./engine.js"); new DelegateEngine().verify({fast:true}).then(r=>console.log("PASS:",r.pass))'
```
Verified: **PASS true, 15/15** invariants.
