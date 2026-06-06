# `team_delegate` MVP — FROZEN CONTRACT (coordinator spec)

Single source of truth for the 4 build lanes. **Lane A implements this verbatim; B and D
code against the names/types/codes below — do not invent variants.** Derived from
`bridge/autonomous-workers-prd/PRD.md` §5 + the feasibility synthesis
(`bridge/2026-06-06-151416/final.md`).

MVP scope = **depth-1, single delegation, no recursion, UDS-only.** Default-OFF, triple-gated.

---

## 1. Wire contract — `core/mcp/src/lib.rs` (Lane A, the SSOT both crates re-export)

### 1a. New `SocketRequest` arm

```rust
/// Autonomous delegation (MVP spine, depth=1, UDS-only). The app's `socket_delegate`
/// controller, run on a DETACHED thread so the serial accept loop is never wedged:
/// bridge_new_run → spawn `max_workers` invisible PTY workers FIRST → orchestrate_sync
/// (one subtask each) → fan-in (bridge_ready / bridge_synthesize) → write_to_pane ONE
/// normalized summary line of final.md back to `parent_id`. Workers auto-retire.
/// `parent_id`+`depth` are stamped into manifest.json (forward-compat recursion guard).
/// depth>1 is REJECTED in the MVP. Double-gated: `allow_mutations` AND `autonomy_ceiling>=1`.
Delegate { parent_id: String, goal: String, max_workers: u32, depth: u32 },
```

Wire form (snake_case tag, matches the existing arms):
`{"op":"delegate","parent_id":"ws..-p0","goal":"...","max_workers":3,"depth":1}`

### 1b. `op_timeout` — Delegate is **FAST**, not long

The controller is **detached + fire-and-forget**: the socket reply is an immediate ack
carrying the `run_id`; the real work (spawn → orchestrate → fan-in → write-back) runs on a
detached thread and its result lands in the **parent pane terminal**, not the socket reply.
Therefore Delegate must NOT take the long Orchestrate window — it returns in milliseconds:

```rust
pub fn op_timeout(req: &SocketRequest) -> std::time::Duration {
    match req {
        SocketRequest::Orchestrate { .. } => ORCHESTRATE_TIMEOUT,
        _ => FAST_OP_TIMEOUT,   // Delegate falls here — fast ack, no listener wedge
    }
}
```
(No code change needed if Delegate falls through the `_` arm — but add a test asserting
`op_timeout(Delegate) == FAST_OP_TIMEOUT` so the intent is pinned.)

### 1c. New `response_code`s

```rust
/// `autonomy_ceiling` is L0 (default) — autonomous delegation refused (suggest-only).
pub const AUTONOMY_DISABLED: &str = "AUTONOMY_DISABLED";
/// depth>1 requested — recursion is out of scope for the MVP (FR-12 deferred).
pub const DEPTH_EXCEEDED: &str = "DEPTH_EXCEEDED";
```
Reused as-is: `OK`, `MUTATIONS_DISABLED`, `BAD_REQUEST`, `UNKNOWN_WORKSPACE`, `DEAD_PANE`.

### 1d. New typed ack payload (`SocketData`)

```rust
/// `Delegate` accepted: the controller is running detached. `run_id` is the bridge
/// run dir name; `workers` is the admitted worker count after the fairness clamp.
Delegate { run_id: String, workers: u32 },
```
Wire: `{"kind":"delegate","run_id":"...","workers":3}`. A successful Delegate replies
`SocketResponse::ok("delegation accepted").with_data(SocketData::Delegate{..})`.

### 1e. Pure helpers (dep-free, unit-tested — the fairness + depth policy)

```rust
/// Hard ceiling on workers per delegation (PRD §5: max_workers ≤ 3).
pub const DELEGATE_MAX_WORKERS: u32 = 3;

/// FR-7 fairness sub-budget: workers may use at most `max_concurrent - 1` slots so at
/// least one slot is always reserved for a human-driven pane. Never returns 0.
pub fn delegate_worker_budget(max_concurrent: usize) -> usize {
    max_concurrent.saturating_sub(1).max(1)
}

/// Admitted worker count = min(requested, fairness budget, hard cap), floored at 1.
/// Mirrors the prototype `_clampWorkerSpawn` so sim and backend agree.
pub fn delegate_admit(requested: u32, max_concurrent: usize) -> u32 {
    let budget = delegate_worker_budget(max_concurrent) as u32;
    requested.min(budget).min(DELEGATE_MAX_WORKERS).max(1)
}

/// MVP pins depth=1 (no recursion). True only for depth==1.
pub fn delegate_depth_ok(depth: u32) -> bool { depth == 1 }
```

### 1f. `McpConfig` gains the autonomy gate (second gate, default-OFF)

```rust
pub struct McpConfig {
    #[serde(default)] pub allow_mutations: bool,
    #[serde(default)] pub http_enabled: bool,
    /// Autonomy ceiling: 0 = L0 (delegate refused / suggest-only, DEFAULT), >=1 permits
    /// `team_delegate` (FR-13 ladder; MVP only distinguishes 0 vs >=1). Default 0 ⇒ a
    /// fresh install fails closed on autonomy even if allow_mutations is on.
    #[serde(default)] pub autonomy_ceiling: u8,
}
```
Default impl stays explicit + auditable: `{ allow_mutations:false, http_enabled:false, autonomy_ceiling:0 }`.

---

## 2. Sidecar dialer — `agent-teams-mcp` (Lane B)

Add `team_delegate` to the **mutation_tool_router** (the `allow_mutations`-gated impl),
mirroring `team_orchestrate`. It re-exports `SocketRequest` from `agent_teams_core` already
(`phase_b/socket.rs`) — adding the arm in Lane A flows here automatically.

- Args struct: `{ parent_id: String, goal: String, max_workers: Option<u32>, depth: Option<u32> }`
  - `max_workers` default 3, `depth` default 1.
  - `parent_id` is REQUIRED — the calling agent supplies its own workspace id (it knows it
    from its session env). The boundary stays honest: the sidecar does not guess.
- Builds `SocketRequest::Delegate { parent_id, goal, max_workers, depth }`, dials via the
  existing `run_router_op` path (NOT `run_mutation` — Delegate may carry typed `data`), maps
  the reply. Tool doc: "Spawn invisible PTY workers to autonomously pursue `goal`; results
  fan-in to your pane terminal as one line. Requires the app running AND allow_mutations=true
  AND autonomy_ceiling>=1. depth>1 rejected (no recursion in MVP)."

---

## 3. Controller — `app/src-tauri/src/lib.rs` (Lane D) — SECURITY-REVIEW-GATED

Add the arm to `handle_socket_request`:
```rust
SocketRequest::Delegate { parent_id, goal, max_workers, depth } =>
    socket_delegate(app, &parent_id, &goal, max_workers, depth),
```

`socket_delegate` does, IN ORDER (all gate checks BEFORE any spawn):
1. `allow_mutations` already checked at the top of `handle_socket_request` (inherited).
2. **autonomy gate**: `read_mcp_config(state_root).autonomy_ceiling >= 1` else `AUTONOMY_DISABLED`.
3. **depth gate**: `delegate_depth_ok(depth)` else `DEPTH_EXCEEDED` (cycle/recursion guard).
4. **goal gate**: non-empty else `BAD_REQUEST`.
5. **parent gate**: `parent_id` is a known live pane else `UNKNOWN_WORKSPACE`.
6. **fairness admit**: `n = delegate_admit(max_workers, *max_concurrent.lock())`.
7. Spawn a **DETACHED `std::thread`** with `app.clone()` (AppHandle: Clone+Send) running the
   controller body; return **immediately** with `ok().with_data(SocketData::Delegate{run_id, workers:n})`.

Controller body (the detached thread — **behind a default-OFF cargo feature `delegate-live`**):
- `#[cfg(feature = "delegate-live")]`: real path — `bridge_new_run(repo, label)` → stamp
  `manifest.json` with `parent_id`+`depth`+worker ids (extend `bridge_write_manifest` or write
  the extra fields alongside; readers only use `"panes"`) → spawn `n` invisible PTY workers via
  `do_spawn` (each its own worktree; mark invisible so they don't show in Workspaces) → build
  `PaneCtx` for them → `orchestrate_sync(&worker_panes, goal)` (the ONE synthesizer, sync, haiku,
  120s D43) → `send_to_panes` the per-worker subtasks → poll `bridge_ready`-equivalent until all
  settled OR an internal worker deadline elapses (timed-out workers recorded, NOT wedged) →
  synthesize `final.md` (reuse the bridge fan-in / `gather_pane_truth`+`run_claude_capture`
  primitives, NOT the async tauri command) → `normalize_input(one_line_digest)` →
  `write_to_pane(parent_id, line)` → mark workers retired / sweep worktrees.
- `#[cfg(not(feature = "delegate-live"))]`: the body is a no-op that logs
  `"[delegate] controller compiled out — pending security review"`. The DEFAULT build ships the
  gated handler (steps 1–7, all testable) but NOT the live spawn loop.

**Why the feature flag:** the live recursive-self-spawning socket op is the exact surface the
feasibility study (#3) + security review require sign-off on. Default build = contract + gates
+ fast-ack, all safe and testable. P1 reviews the body; flip the flag after sign-off.

Tests Lane D MUST add (no real spawn needed — they hit the gates):
- mutations off ⇒ `MUTATIONS_DISABLED`.
- autonomy_ceiling 0 ⇒ `AUTONOMY_DISABLED`.
- depth=2 ⇒ `DEPTH_EXCEEDED`.
- empty goal ⇒ `BAD_REQUEST`.
- unknown parent ⇒ `UNKNOWN_WORKSPACE`.
- (pure) `delegate_admit` clamp + `delegate_worker_budget` reserve-one — may live in core/mcp.

---

## 4. Threading / wedge note for the P1 security review

The accept loop is **serial** (`spawn_socket_listener`: `for conn in listener.incoming() {
serve_socket_conn(&app, stream) }` on one thread). `socket_orchestrate` already blocks it up to
180s. A blocking `socket_delegate` would block it for **minutes**. The frozen design avoids this
by running the controller **detached** and acking the socket **fast** — the result reaches the
operator via the parent pane terminal, not the socket reply. P1 must confirm: (a) detached-thread
+ fast-ack is acceptable (vs the PRD's "await-loop" wording); (b) the fairness sub-budget number
(`cap-1`, ≥1) and human-preempt; (c) depth/cycle guard sufficiency; (d) `do_spawn` is safe to call
off the main thread; (e) per-worker spawn caps + the internal fan-in deadline.
