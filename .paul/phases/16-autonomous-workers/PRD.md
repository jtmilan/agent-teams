# Agent Teams — Autonomous Agents → Workers (AGENT→WORKERS Delegation)

**Feature PRD · v0.1 · 2026-06-05.** A sub-PRD intended to be synthesized into the root
[`../../PRD.md`](../../PRD.md) (it mirrors that document's section numbering). Architecture
is the verified brief at [`../../.paul/analysis/autonomous-agents-workers.md`](../../.paul/analysis/autonomous-agents-workers.md);
this PRD is the product-shaped, build-ready version of it.

> **Status:** spine-ready. ~90% of the mechanism already shipped (the Bridge round-trip). The
> feature adds **one verb + one await-loop**. No new service, no new transport, no new worker runtime.

---

## 0. One-liner

Let a live agent (a claude/cursor pane) **delegate work to a pool of worker agents it spawns
itself** — fan out subtasks, collect and merge results, and feed one summary back into its own
loop — turning Agent Teams from *human-orchestrated* (you fan the panes) into
*agent-orchestrated* (the agent fans the panes), **without losing the human-in-the-loop**.

This is Anthropic's "Autonomous agents" row (row 3 → row 4: *agents run code themselves **and
delegate work to other agents***) realized inside the local ADE.

---

## 1. Problem

Today **the human is the orchestrator at every hop.** The Bridge (`orchestrate_sync` +
`bridge_synthesize`) and the Context Router (`team_orchestrate` / `team_broadcast` /
`team_handoff`) are all **human- or external-client-triggered**, they target **existing panes
only**, and `team_handoff` is **one hop**. There is:

- **no agent-initiated spawn** — an agent cannot create the workers it needs;
- **no worker pool an agent owns** — delegation is to panes the human already opened;
- **no automatic fan-in back to the *parent agent*** — results land in `final.md`, but nothing
  re-wakes the agent that asked.

So for any multi-part task the operator becomes a manual scheduler: open N panes, write N
prompts, babysit, merge by hand. The mechanism to do this autonomously **already exists and is
proven** — it produced the operator's real DRS FIS PRD (4 parallel panes `ws63398x1-p0..p3`) and
the 9-lane parallel-lanes fan-in (D48). The only missing piece is moving the orchestrator seat
from the human to the agent, behind the existing safety gates.

---

## 2. Users & job-to-be-done

- **Primary — the operator coding in the ADE.** JTBD: *"When I hit a task with independent
  parts, I want my agent to farm the parts out and bring me back one merged result, while I keep
  coding — and only interrupt me for the decisions that actually need me."*
- **Secondary — the parent agent itself.** JTBD: *"Decompose a goal, dispatch subtasks to
  workers I trust, and resume my own plan when they finish."*

---

## 3. Use cases (the wedge)

### UC-1 — Autonomous cross-crate fix (mutating workers · PTY tier)
Operator is mid-task in their pane and hits a cross-cutting change ("fix the worktree leak —
touches `supervisor`, `daemon`, add a reaper"). The agent calls `team_delegate{goal,
max_workers:3}` → spawns 3 **invisible PTY workers** (one scoped worktree each) → each fixes its
slice → fan-in merges to `final.md` → one line back: *"3 lanes done; 1 conflict in
`registry_add`."* The operator never leaves their pane; only the single real approval surfaces in
the `needs_human` queue; a reserved human slot keeps the 3 workers from blocking the operator's
own coding. **This is the parallel-lanes fan-in (D48) made agent-initiated.**

### UC-2 — Autonomous research → PRD synthesis (read-only workers · headless tier)
Operator: *"spec the AWS FIS chaos-DR template."* Agent fans 4 **headless** `run_claude_capture`
workers (read-only → no worktree, no PTY, don't consume the cap): failure-mode taxonomy → FIS
action mapping → ops plan → IAM. Each writes a section → `bridge_synthesize` folds to the merged
PRD → one line back. **This is exactly the DRS PRD the operator built on 2026-06-03 — but the
agent fans it from one sentence instead of the human fanning 4 panes.**

### UC-3 — Closing the loop (Anthropic row 5 · v1)
Agent writes code → spawns a **tester** + a **reviewer** worker → they report fail/findings →
agent re-plans and re-spawns → loops until green (mirrors the `qa-verifier-ensemble` pattern,
self-driven). Bounded by the depth ceiling + the concurrency cap.

---

## 4. Solution overview — move the orchestrator seat, reuse the round-trip

The **agent decides** *when/what* to delegate; the **app's Tauri backend is the executor** — it
spawns workers, holds the cap, runs fan-in, closes the loop. The controller is **a loop, not a
process.**

```
Anthropic row 4                         Agent Teams component
──────────────────                      ──────────────────────────────────────────────
Person                              →   operator (still present; NOT the per-hop orchestrator)
Computer                            →   local Tauri v2 app (panes, ranked queue, AppState)
Agent (runs+edits code)             →   a live claude/cursor PTY pane = PARENT AGENT
   │ ── decides to DELEGATE ──►          team_delegate over the euid-gated MCP socket (net-new dialer)
   ▼
[WORKER WORKER WORKER ...]          →   N invisible PTY panes — Supervisor::spawn into scoped
   (each gets a subtask)                .agent-teams-worktrees/<id>; tasks via existing orchestrate_sync
   │ ── results flow back ──►            each writes <run_dir>/<id>.md; bridge_ready polls "## BOUNDARIES"
   ▼
fan-in / merge                      →   existing bridge_synthesize → final.md (git ground-truth)
   ▼
"closing the loop"                  →   controller writes ONE line back to parent via write_to_pane
governor / authority                →   handle_socket_request + mutation_gate + needs_human queue
```

**The whole row3→row4 shift = one new verb (`team_delegate`) + one await-loop (`socket_delegate`).**

---

## 5. MVP scope (the spine)

**In:** depth-1, single delegation, no recursion.
`team_delegate` (gated MCP dialer) → `SocketRequest::Delegate{parent_id, goal, max_workers, depth}`
→ `socket_delegate` handler runs the existing Bridge sequence with **no human at the hop**:
`bridge_new_run` → **spawn `max_workers≤3` invisible PTY workers FIRST** → `orchestrate_sync`
over the *new* ids → `send_to_panes` → poll `bridge_ready` until settled/dead → `bridge_synthesize`
→ `write_to_pane` ONE normalized summary line of `final.md` back to `parent_id`. UDS-only.
Workers auto-retire after fan-in. `parent_id`+`depth` reserved in `manifest.json`.

**Out (later slices):** recursion (depth > 1), the full L0–L3 autonomy ladder, the read-only
tier classifier, HTTP-transport autonomy, daemon/cross-restart, promotion to a `core/task` store.

**Non-goals:** cloud worker sandboxes (breaks the local repo/worktree + same-app HITL model);
a second synthesizer (there is exactly one — `orchestrate_sync`/`bridge_synthesize`); an
app-side approval UI (Model A stays — workers defer to the harness's native prompt).

---

## 6. Functional requirements

**Spine (MVP):**
- **FR-1** A live pane can invoke `team_delegate{goal, max_workers, depth=1}` via the MCP sidecar;
  the call is refused unless `allow_mutations` is on and the caller passed the euid/UDS gate.
- **FR-2** The handler spawns `max_workers` (≤ cap) **invisible PTY workers** — real
  `Supervisor::spawn` sessions in scoped `.agent-teams-worktrees/<id>` worktrees with hooks
  injected — **before** any task synthesis (spawn-FIRST; see §7).
- **FR-3** Subtasks are produced by the **existing** `orchestrate_sync` over the new worker ids and
  dispatched via `send_to_panes` (one tailored subtask per worker).
- **FR-4** Completion is detected by the existing `bridge_ready` (`"## BOUNDARIES"` sentinel +
  dead-pane detection); a per-run **hard timeout** (mirror D43 120s synth kill) bounds a hung worker.
- **FR-5** Results are merged by the **existing** `bridge_synthesize` into `final.md` with git
  ground-truth (`gather_pane_truth`) — no worker self-reports Done.
- **FR-6** The controller writes **one** `normalize_input`-escaped summary line (pointer +
  one-line digest) back to the parent pane via `write_to_pane`; the parent PULLs the full
  `final.md` from the path. Dead parent → handled by the D30 `is_alive` gate (drop, log).
- **FR-7** Workers consume the shared `max_concurrent` cap but **reserve at least one slot for the
  human** (worker sub-budget ≤ `cap − 1`); human-initiated spawns preempt the admission queue.
- **FR-8** Workers auto-retire (worktree swept via `registry_add` reaper) after fan-in.

**Safety (MVP floor — see §8):**
- **FR-9** Every agent-originated action passes the **same** `handle_socket_request` →
  `mutation_gate` → `write_to_pane` path as a human, plus a Governor check; caller is stamped
  `Human` vs `Agent(origin)` at socket-accept.
- **FR-10** Agent-initiated autonomy is **UDS-only** in the MVP (the shared-Bearer HTTP transport
  cannot distinguish Human from Agent).
- **FR-11** A worker that hits a non-allowlisted action **defers to its harness's native prompt**
  and surfaces in the operator's `needs_human` queue (Model A preserved — this is why mutating
  workers are PTY, not headless).

**v1 (recursion + governor):**
- **FR-12** A worker may itself call `team_delegate` at `depth+1`, bounded by a depth ceiling +
  ancestor-cycle guard **enforced before spawn**; the cap is the live-count backstop.
- **FR-13** Autonomy ladder **L0 suggest / L1 dispatch-on-approve / L2 auto-within-budget /
  L3 full-auto**, per-task, clamped by a global `autonomy_ceiling` (default L0); no self-promotion.
- **FR-14** A global **kill-switch** drops the ceiling to L0 and `Supervisor::kill()`s all
  `Agent(origin)` workers while leaving human panes untouched.

---

## 7. Architecture & reuse map

**Verified-present substrate** (read from code, not docs): `orchestrate_sync` (lib.rs:1018),
`bridge_synthesize` (lib.rs:1457), `bridge_new_run`/`manifest` (lib.rs:1407), `bridge_ready`
sentinel (lib.rs:1419), `run_claude_capture` (lib.rs:1331), `Supervisor::spawn`
(core/supervisor:255), `add_worktree`/`freshen_worktree` (core/supervisor:140/365),
`handle_socket_request` (lib.rs:2314), `mutation_gate` (lib.rs:2103), `peer_allowed`
(lib.rs:2098), `write_to_pane` (lib.rs:757), `normalize_input` (lib.rs:2080), `max_concurrent`
cap (default 3, lib.rs:3158), `socket_orchestrate` over `live_pane_ctxs` only (lib.rs:2232/2235).

| Reused verbatim | Genuinely net-new |
|---|---|
| `orchestrate_sync` + `parse_dispatch` + `build_orchestration_prompt` (the ONE synthesizer) | `SocketRequest::Delegate{parent_id,goal,max_workers,depth}` + `socket_delegate` handler (controller-loop body) |
| `bridge_synthesize` + `bridge_new_run` + `manifest.json` (proven fan-in) | `team_delegate` thin dialer in the sidecar (behind `allow_mutations`) |
| `Supervisor::spawn` + `add_worktree`/`freshen_worktree` + `kill`/`is_alive` (worker runtime) | **spawn-N-workers-FIRST** glue |
| `core/hooks` → `state-adapter` `needs_human` + ranked queue (Model A) | `parent_id`+`depth` cycle/depth guard on the manifest |
| `send_to_panes` / `write_to_pane` / `normalize_input` (the one gated write) | worker sub-budget / human-preempt on the cap (the §1/UC-1 fairness fix) |
| `max_concurrent` cap + admission tick (D33) | completion watcher (timeout) → fan-in → one-line write-back |
| `run_claude_capture` (read-only worker tier) | read-only-vs-mutating tier classifier (optimization) |
| euid-gated UDS + `allow_mutations` gate | autonomy ladder + caller-stamp + `autonomy_ceiling` + kill-switch (v1) |

**Three load-bearing constraints (each caught by reading the real code):**

1. **spawn-FIRST is mandatory.** `orchestrate_sync` splits over **existing** pane ids and
   fail-safe-Errs on zero matches (lib.rs:1018-1020, 2235) — dispatch-before-spawn writes
   **nothing**. Workers must exist before synthesis.
2. **PTY workers for anything mutating; headless only for provably read-only.** A headless
   `run_claude_capture` worker that hits an approval gate **has no way to defer → silently breaks
   Model A.** When unsure, spawn a PTY.
3. **PUSH the close-loop as ONE escaped line.** PULL-on-next-turn has no re-wake for a *Stopped*
   parent without the daemon (a stub). `write_to_pane` delivers **and** re-wakes. Raw multi-line
   worker bytes would trip the D38 second-line auto-confirm guard — send a single
   `normalize_input`-escaped line; the parent reads the full `final.md` from disk.

**State / DAG substrate:** Bridge `manifest.json` (`{"panes":[...]}`, lib.rs:1407) extended with
`parent_id` + `depth`. `core/task` is the *future* durable home **once it exists** — see §14.

---

## 8. Autonomy & HITL safety boundary

Three invariants the agent cannot route around:

1. **Same gate, stricter policy.** Agent actions take the exact human path
   (`handle_socket_request` → `write_to_pane`) plus a Governor check after `mutation_gate`. Caller
   stamped `Human` vs `Agent(origin)` at accept. An agent can never reach a write the human
   couldn't; `normalize_input` still strips injection.
2. **Escalation, not execution.** L0 suggest (reuses D23 `dispatch:false` preview) → L1
   dispatch-on-approve (drops an approval row into the existing `needs_human` queue) → L2
   auto-within-budget → L3 full-auto (operator-only, time-boxed). Worker escalations interleave
   with the operator's own pane prompts in **one ranked inbox** — never a hidden race.
   `team_send_input` **never auto-approves**.
3. **Hard stops the human owns.** Kill-switch (ceiling→L0 + kill `Agent` workers, human panes
   untouched); per-task budget/step/time caps debit before each action and force escalation on
   exhaustion.

**Fairness (the literal UC-1 failure mode):** the cap is shared between human panes and agent
workers — without a guard an agent fills the cap and queues the human behind robots. **Fix (FR-7,
do NOT defer past MVP):** worker sub-budget reserves a human slot; human spawns preempt.

**Carried risk:** v0.4.1 HTTP transport can't distinguish Human from Agent on a shared Bearer →
agent autonomy stays **UDS-only** until per-principal tokens exist (FR-10).

---

## 9. UX (inside the ADE)

- Workers are **invisible panes** — not in the localStorage workspace list — so they don't clutter
  the operator's view while they run. (A "show workers" toggle is a v1 nicety.)
- A delegating pane shows a compact **"delegated N workers"** affordance; on fan-in it receives the
  one-line write-back inline in its own terminal.
- Any worker approval/question appears in the **same ranked `needs_human` queue**, tagged as a
  worker, sorted by the existing rules — the operator answers it in place exactly like a normal pane.
- A visible **kill-switch / "stop all workers"** control (v1) maps to FR-14.

---

## 10. Success metrics

- **Spine accept:** a single `team_delegate` call spawns ≤3 workers, dispatches tailored subtasks,
  merges to `final.md`, and writes one line back to the parent — **fully agent-initiated, zero
  human hops** — reproducing the DRS-PRD/parallel-lanes round-trip from one sentence.
- **Non-starvation:** with workers at the cap, a human-initiated spawn still admits within one tick
  (FR-7 verified).
- **Safety hold:** a worker hitting a non-allowlisted command **defers to the human queue** (FR-11),
  not silently auto-runs.
- **No-wedge:** a hung/dead worker is timed out and the run still fan-ins (FR-4) — no infinite hang.

---

## 11. Risks & mitigations

| # | Risk | Mitigation |
|---|---|---|
| 1 | **Shared-cap starvation** (UC-1 failure mode) | FR-7 worker sub-budget + human preempt — ship in MVP, not later |
| 2 | **`orchestrate_sync` over-claim → silent no-op** | spawn-FIRST ordering (FR-2) is mandatory + a test asserting non-empty dispatch |
| 3 | **Recursion runaway** | depth ceiling + ancestor-cycle guard enforced **before spawn** (FR-12); cap = live backstop |
| 4 | **HTTP caller-spoofing** | UDS-only autonomy for MVP (FR-10); per-principal tokens before HTTP autonomy |
| 5 | **Loop-closure injection** | ONE `normalize_input`-escaped line, never raw worker bytes (FR-6) |
| 6 | **Completion wedge** | hard per-run timeout (D43 mirror) + dead-pane (D30) fallback (FR-4) |
| 7 | **Worktree/disk pressure** | reuse `registry_add` orphan-sweep + mid-session reaper on completion (FR-8) |
| 8 | **daemon/`core/task` migration debt** | build the in-app controller migratably; the manifest DAG is the forward-compatible seam |

---

## 12. Roadmap — Spine → MVP → v1

| Slice | Reuse | Net-new | User-Q |
|---|---|---|---|
| **Spine** depth-1 single delegation; UDS-only; `parent_id`/`depth` reserved | Bridge round-trip whole · `Supervisor::spawn` · cap · `write_to_pane` · `allow_mutations`/euid gate | `SocketRequest::Delegate` + `socket_delegate` · `team_delegate` dialer · **spawn-first glue** · manifest fields | Q1 loop-not-process · Q2 zero new services · Q3 workers = panes in same app |
| **MVP** fairness + safety floor + read-only tier | admission cap+tick · `needs_human` queue · `run_claude_capture` · worktree sweep · `mutation_gate` | sub-budget/preempt · L0/L1 + clamp + caller-stamp · tier classifier · completion timeout | Q3 human never starved · safety boundary |
| **v1** recursion + full governor (optional) | manifest DAG · `Supervisor::kill` fan-out · cap as total-fanout bound | depth/cycle guard · L2/L3 + budget ledger + kill-switch · (later) daemon reattach + `core/task` | Q1/Q2 daemon only if detached needed |

---

## 13. Open questions / decisions needed

- **D-?: default `max_workers` and the human-slot reservation** — start cap=3, workers ≤2? Confirm.
- **D-?: read-only tier in MVP or v1?** Tiering is a safe optimization; PTY-default is correct
  without it. (Recommend: PTY-only spine, add the classifier in MVP.)
- **D-?: where does the autonomy_ceiling live** — `mcp-config.json` alongside `allow_mutations`
  (recommended) vs a separate file?
- **D-?: invisible-worker visibility** — silent by default + a "show workers" toggle (recommend),
  or always-listed?
- **D-?: does this become a numbered phase** (e.g. Phase 10 — Autonomous Delegation) in the root
  roadmap, sequenced after the Context Router (§14) and before/with the daemon (Phase 08)?

---

## 14. Ground-truth corrections (must resolve during synthesis)

The architecture work surfaced two **stale claims in the project's own tracking** that this PRD
deliberately does **not** build on:

- **`core/task` does NOT exist in the workspace.** `Cargo.toml` members =
  `[state-adapter, supervisor, mcp, agent-teams-mcp, daemon, ringbuf]` — **6 crates, not 7.**
  `STATE.md` describes a 7-crate workspace with `core/task` "landed" via the parallel-lanes fan-in
  (PR #70 / D48); that is **not reflected in the tree**. The DAG/persistence substrate here is the
  Bridge `manifest.json`; `core/task` is named only as a future home. **Action:** fix `STATE.md`
  (and the auto-memory index) to mark `core/task` as planned, not landed — or land the crate.
- **`core/daemon` and `core/ringbuf` are compile-only stubs** (`todo!()`), not runtime. The
  controller is therefore in-app for the spine; the daemon is a *future* migration target only if
  detached/cross-restart autonomy is wanted.

---

## Appendix — The single first PR (spine)

> Add `team_delegate` as an `allow_mutations`-gated MCP tool (thin dialer) + a
> `SocketRequest::Delegate{parent_id, goal, max_workers, depth}` variant whose **`socket_delegate`
> handler** runs the existing Bridge sequence end-to-end with no human at the hop:
> `bridge_new_run` → **spawn `max_workers≤3` invisible PTY workers FIRST** (`Supervisor::spawn`
> into scoped worktrees, hooks injected) → `orchestrate_sync` over the *new* ids → `send_to_panes`
> → poll `bridge_ready` until settled/dead → `bridge_synthesize` → `write_to_pane` ONE normalized
> summary line of `final.md` back to `parent_id`.
> Hard-pin `depth=1`, reuse the `max_concurrent` cap (reserve one human slot), auto-retire workers
> after fan-in, UDS-only. Reserve `parent_id`+`depth` in `manifest.json` now (recursion deferred).

Proves agent-initiated **fan-out → per-worker artifact → fan-in synth → loop-back-to-parent** — the
whole row3→row4 + "closing the loop" shift — by adding **one verb + one await-loop** on top of code
that already shipped and already produced the operator's real DRS PRD. Zero new service, zero new
transport, zero new worker runtime.

---

*Companion docs: architecture brief `../../.paul/analysis/autonomous-agents-workers.md` · root product
spec `../../PRD.md` · Context Router (the human-orchestrated predecessor) root PRD §14.*
