# Autonomous Workers — prototype

The clickable + runnable face of the `team_delegate` feature. **Two SEPARATE, standalone
artifacts** (not one integrated app — each is self-contained, no build, no backend, and each
ships its own `delegateEngine`; they are not wired together):

| File | What it is | Run it |
|---|---|---|
| `index.html` | **Visual UX** — native Agent Teams chrome: shared "who needs you" queue, parent terminal, invisible-workers panel, worker stepper (≤ cap−1), delegate button, kill-switch, animated fan-in write-back line. Has its OWN embedded demo engine (animation-only; no `verify()`). | Open in any browser. Click **Delegate 3 workers** or the demo chips. |
| `engine.js` | **Executable spec** — a deterministic in-memory simulation of the whole spine (`team_delegate` → spawn-first → orchestrate → fan-in → one write-back line) with a `verify()` self-test that asserts the invariants the Rust backend must satisfy. Node module (`module.exports`). | `node -e 'const {DelegateEngine}=require("./engine.js"); new DelegateEngine().verify({fast:true}).then(r=>{console.log("PASS:",r.pass); r.results.forEach(x=>console.log((x.ok?"ok ":"XX ")+x.name))})'` |
| `FEASIBILITY.md` | Fidelity + honest-gaps table mapping each sim behavior to the PRD FR it stands in for. | Read. |

> The visual demo (`index.html`) and the executable spec (`engine.js`) are intentionally
> independent — the HTML embeds an animation engine for the click-through; `engine.js` is the
> node-runnable contract checker. There is no single page that does both.

## How the prototype maps to the real backend

The prototype is **not** wired to the app — it simulates. The mapping it demonstrates:

```
 UI delegate button / window.delegateEngine.team_delegate(...)
   → team_delegate{parent_id, goal, max_workers, depth}   (MCP sidecar dialer, Lane B)
   → SocketRequest::Delegate{...}                          (wire contract, Lane A)
   → socket_delegate controller (detached thread)          (app, Lane D — security-gated)
        bridge_new_run → spawn ≤3 invisible PTY workers FIRST
        → orchestrate_sync (one subtask each) → workers run
        → bridge_ready poll → bridge_synthesize → final.md
        → write_to_pane ONE normalized line back to parent_id
```

## What `engine.js verify()` pins (the backend contract)

`verify({fast:true})` runs the spine 6 ways and asserts:

- **spine ordering** — spawn happens *before* orchestrate; synthesize *before* the parent write-back line; `final.md` + `manifest.parent_id` exist; the parent gets exactly one `\n`-normalized line.
- **fairness (FR-7)** — admitted workers ≤ `cap−1`; a human spawn is admitted even when the cap is full (humans are never starved behind workers).
- **safety (FR-11)** — a worker attempting a non-allowlisted action (e.g. `git_push`) defers to `needs_human` instead of executing.
- **kill-switch (FR-14)** — drops autonomy to L0, kills *agent* workers only, leaves human panes running.
- **no-wedge (FR-4)** — a hung worker times out in the poll; synthesis + the parent line still happen (one slow worker can't stall the whole delegation).

These are the same orderings/contracts the Rust `socket_delegate` controller implements. See
`../../.paul/analysis/delegate-mvp-contract.md` for the frozen Rust contract and
`../../bridge/autonomous-workers-prd/PRD.md` §5 for the spine spec.
