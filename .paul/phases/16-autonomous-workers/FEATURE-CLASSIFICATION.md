# Autonomous Workers PRD — Feature Classification

**Pane:** `ws19178x0-p0` · **Date:** 2026-06-06 · **Base:** worktree HEAD `78bef8e`, main `ff8e844` (merge-base `ff8e844`)
**Inputs:** `bridge/autonomous-workers-prd/PRD.md` (v0.1, 2026-06-05) classified against the **verified-present** app substrate.

This document inventories every functionality the PRD proposes, classifies each into **must-have /
nice-to-have / not-good-or-conflicting**, and maps each against the EXISTING app feature it
reuses / extends / would conflict with. Every "EXISTING feature" reference below was read from code
in this worktree (symbol + line confirmed — see the VERIFIED table at the end), not from docs.

---

## TL;DR

- **The spine is real and small.** ~90% of the mechanism (the Bridge round-trip) already shipped.
  The net-new must-haves reduce to **one verb (`team_delegate`) + one socket variant
  (`SocketRequest::Delegate`) + one await-loop handler (`socket_delegate`) + spawn-first glue +
  the fairness sub-budget + caller-stamp safety floor.** Everything else is reuse, optimization, or v1.
- **No PRD-proposed feature is itself conflicting.** The PRD is internally consistent and the
  feature set is a clean superset over the existing verbs. The "not-good/conflicting" bucket is
  populated entirely by things the PRD **explicitly declares as non-goals** — i.e. the PRD already
  *rejected* them, correctly. They are listed here because the task asks them called out, not
  because the PRD proposes them.
- **`team_delegate` is the missing 4th Context Router verb.** `team_orchestrate` /
  `team_broadcast` / `team_handoff` are human-seat, target-existing-panes-only, one-shot/one-hop.
  `team_delegate` is the agent-seat version that **spawns its own panes** and **closes the loop**.
- **Confirmed absent (net-new, no collision):** there is no `Delegate` arm in `SocketRequest` and
  no `team_delegate` tool in the MCP sidecar today.

---

## 1. Inventory — every functionality the PRD proposes

| # | Proposed functionality | PRD ref | Net-new vs reuse |
|---|---|---|---|
| F1 | `team_delegate{goal, max_workers, depth}` MCP dialer, `allow_mutations`-gated | FR-1, §6, Appendix | **net-new** thin dialer |
| F2 | `SocketRequest::Delegate{parent_id,goal,max_workers,depth}` + `socket_delegate` handler (the controller *loop*) | §4, §5, FR-1 | **net-new** controller-loop body |
| F3 | **Spawn-FIRST** N invisible PTY workers (`Supervisor::spawn` into scoped `.agent-teams-worktrees/<id>`, hooks injected) **before** synthesis | FR-2, §7 constraint 1 | net-new **glue** over existing `Supervisor::spawn`/`add_worktree` |
| F4 | Subtasks via the **existing** `orchestrate_sync` over the *new* worker ids, dispatched by `send_to_panes` | FR-3 | **reused verbatim** |
| F5 | Completion detection via **existing** `bridge_ready` (`## BOUNDARIES` sentinel + dead-pane) | FR-4 | reused |
| F6 | Per-run **hard timeout** (mirror D43 120s synth kill) bounding a hung worker | FR-4, risk #6 | net-new (small) |
| F7 | Fan-in/merge via the **existing** `bridge_synthesize` → `final.md` with git ground-truth (`gather_pane_truth`); **no worker self-reports Done** | FR-5 | **reused verbatim** (the ONE synthesizer) |
| F8 | Write-back: **one** `normalize_input`-escaped summary line to parent via `write_to_pane`; parent PULLs full `final.md` | FR-6, §7 constraint 3 | net-new glue over existing `write_to_pane`/`normalize_input` |
| F9 | Fairness: worker sub-budget ≤ `cap − 1`, **reserve ≥1 human slot**, human spawns preempt | FR-7, §8, risk #1 | **net-new** (the literal UC-1 fix) |
| F10 | Worker auto-retire (worktree swept via `registry_add` reaper) after fan-in | FR-8, risk #7 | reused sweep + net-new trigger |
| F11 | Same-gate safety: every agent action takes the human path (`handle_socket_request`→`mutation_gate`→`write_to_pane`) **+ a Governor check**; caller stamped `Human` vs `Agent(origin)` at accept | FR-9, §8 inv.1 | net-new (caller-stamp + Governor) over reused gate |
| F12 | **UDS-only** autonomy in MVP (shared-Bearer HTTP can't distinguish Human/Agent) | FR-10, risk #4 | reused constraint (existing euid-gated UDS) |
| F13 | Non-allowlisted worker action **defers to harness's native prompt** + surfaces in `needs_human` queue (Model A preserved → mutating workers are PTY, not headless) | FR-11, §7 constraint 2 | **reused** (`needs_human` queue) + net-new policy |
| F14 | `parent_id` + `depth` reserved in `manifest.json` (the DAG/cycle-guard seam) | §5, §7 | net-new manifest fields |
| F15 | **Recursion** — a worker calls `team_delegate` at `depth+1`, depth-ceiling + ancestor-cycle guard enforced **before spawn** | FR-12, risk #3 | **net-new** (v1) |
| F16 | **Autonomy ladder** L0 suggest / L1 dispatch-on-approve / L2 auto-within-budget / L3 full-auto; global `autonomy_ceiling` (default L0); no self-promotion | FR-13, §8 inv.2 | net-new; L0/L1 lean on existing D23 `dispatch:false` preview + `needs_human` |
| F17 | **Kill-switch** — ceiling→L0 + `Supervisor::kill()` all `Agent(origin)` workers, human panes untouched | FR-14, §8 inv.3, §9 | net-new policy over existing `Supervisor::kill` |
| F18 | **Read-only tier classifier** — provably read-only subtasks run headless `run_claude_capture` (no worktree/PTY, don't consume cap); PTY for anything mutating | §5, §6 reuse-map, §13 | net-new optimization over existing `run_claude_capture` |
| F19 | Per-task budget/step/time caps debit before each action, force escalation on exhaustion | §8 inv.3 | net-new (v1, budget ledger) |
| F20 | UX: invisible worker panes (not in localStorage list); "delegated N workers" affordance; inline one-line write-back; "show workers" toggle; visible "stop all workers" control | §9 | net-new UX (mostly v1 nicety) |

---

## 2. Classification

### 2a. MUST-HAVE (the irreducible row3→row4 spine + the safety floor the PRD says ship-in-MVP)

| Feature | Maps to EXISTING feature | Relationship | Why must-have |
|---|---|---|---|
| **F1** `team_delegate` dialer | Context Router (`team_orchestrate`/`broadcast`/`handoff`), `allow_mutations` gate | **extends** (4th verb, agent-seat) | The one verb that moves the orchestrator seat from human to agent. Without it nothing is agent-initiated. |
| **F2** `Delegate` variant + `socket_delegate` handler | `handle_socket_request` dispatch (`SendInput`/`Orchestrate`/`Broadcast`/`Handoff`) | **extends** (new arm) | The await-loop *is* the feature ("a loop, not a process"). |
| **F3** spawn-FIRST PTY workers | `Supervisor::spawn` + `add_worktree`/`freshen_worktree` | **extends** (new ordering glue) | **Load-bearing:** `orchestrate_sync` splits over *existing* pane ids and fail-safe-Errs on zero matches — dispatch-before-spawn writes nothing. Ordering is mandatory, not stylistic. |
| **F4** subtasks via `orchestrate_sync`+`send_to_panes` | Bridge `orchestrate_sync` (the ONE synthesizer) | **reuse verbatim** | Reuse, not rebuild — see conflict C1. |
| **F5** completion via `bridge_ready` | `bridge_ready` (`## BOUNDARIES` sentinel + dead-pane) | **reuse verbatim** | — |
| **F6** per-run hard timeout | D43 120s synth-kill pattern | **extends** | Success metric "No-wedge" depends on it; a hung worker must not wedge the run. |
| **F7** fan-in via `bridge_synthesize` + git ground-truth | Bridge `bridge_synthesize` / `gather_pane_truth` | **reuse verbatim** | The proven fan-in; **no worker self-reports Done** (conflict C1). |
| **F8** one normalized write-back line | `write_to_pane` + `normalize_input` | **extends** (new caller) | **Load-bearing:** raw multi-line worker bytes trip the D38 second-line auto-confirm guard; PUSH one escaped line, parent PULLs `final.md`. |
| **F9** fairness sub-budget + human-slot reserve + preempt | `max_concurrent` cap (default 3) + admission tick (D33) | **extends** | PRD is emphatic: **ship in MVP, do NOT defer** (risk #1). The cap alone causes the literal UC-1 failure — agent fills cap, human queues behind robots. |
| **F11** same-gate + caller-stamp + Governor | `mutation_gate` + `peer_allowed` + `handle_socket_request` | **extends** (stamp + Governor stacked after gate) | Safety floor: an agent can never reach a write the human couldn't; the stamp is what later powers the kill-switch and HTTP exclusion. |
| **F12** UDS-only autonomy | existing euid-gated UDS socket | **reuse constraint** | Cheapest correct boundary today (see conflict C4). |
| **F13** worker-defers-to-`needs_human` + PTY-for-mutating | `needs_human` ranked queue (state-adapter rank: needs_human-first) | **reuse** queue + net-new policy | Safety metric "Safety hold". Keeps Model A intact — the existing queue *is* the approval surface. |
| **F14** `parent_id`+`depth` manifest fields | Bridge `manifest.json` (`bridge_new_run`) | **extends** (2 fields) | The forward-compatible DAG seam; reserve now even though recursion is deferred. |

### 2b. NICE-TO-HAVE (safe optimizations / deferred slices the spine works without)

| Feature | Maps to EXISTING feature | Relationship | Why nice-to-have |
|---|---|---|---|
| **F10** worker auto-retire reaper | `registry_add` orphan-sweep | reuse + trigger | Disk hygiene; the spine functions (leakier) without it. Cheap, recommend MVP. |
| **F18** read-only tier classifier | `run_claude_capture` (headless capture) | extends (optimization) | PRD itself: *"a safe optimization; PTY-default is correct without it."* Mis-tiering a mutating task to headless **silently breaks Model A** (no way to defer) — so PTY-default is the safe baseline and the classifier is the speed-up. |
| **F15** recursion (depth>1) | `manifest.json` DAG (F14 seam) | extends (v1) | Explicitly **out** of MVP. Spine is depth-1 single delegation. |
| **F16-L2/L3** auto-within-budget / full-auto + `autonomy_ceiling` | D23 `dispatch:false` preview + `needs_human` | extends (v1) | L0/L1 are near-free on the existing preview+queue; L2/L3 + budget ledger are v1. Default ceiling L0. |
| **F17** kill-switch | `Supervisor::kill` + caller-stamp (F11) | extends (v1 policy/UI) | The `kill` primitive exists; the *operator-facing* "stop all workers" control + ceiling-drop is v1. The kill *capability* must exist once `Agent(origin)` workers can spawn. |
| **F19** per-task budget/step/time ledger | (none — net-new) | new (v1) | Part of the full governor; not spine. |
| **F20** invisible-worker UX (toggle, "delegated N" affordance) | localStorage workspace list / pane rendering | extends (UI) | Polish. Invisible-by-default is a sensible default; the toggle + affordance are v1 niceties. |

### 2c. NOT-GOOD / CONFLICTING — rejected by the PRD, correctly (would conflict *if added*)

> None of these is a thing the PRD proposes building. Each is a non-goal the PRD explicitly
> excludes; they are catalogued here (per the task) as the design boundaries that protect the
> existing app. Adding any would conflict with a shipped feature.

See §3 for the full conflict write-ups (C1–C5).

---

## 3. Direct conflicts (called out)

**C1 — A second synthesizer ↔ the ONE `orchestrate_sync`/`bridge_synthesize` round-trip.**
There is exactly one synthesizer in the app. The PRD reuses it verbatim and forbids a second
(*"a second synthesizer (there is exactly one)"* — §5 non-goals). The concrete conflict surface is
**worker self-reports**: if a worker were allowed to declare its own "Done"/merge its own result,
that bypasses `gather_pane_truth` git ground-truth (FR-5) and re-introduces the known
synthesis-laundering failure mode (synthesizer trusts self-reports with no git/test truth). **Rule:
fan-in stays git-ground-truthed; workers never self-merge.**

**C2 — App-side approval UI ↔ Model A + the `needs_human` ranked queue.**
Model A = workers defer to the harness's *native* prompt; escalations land in the **existing**
ranked `needs_human` inbox and the operator answers in place. Building an app-side approval
modal/UI would **duplicate and race** the queue that already ranks `needs_human`-first, and would
break the "one ranked inbox, never a hidden race" invariant (§8 inv.2). PRD non-goal: *"an app-side
approval UI (Model A stays)."* **Rule: the queue is the approval surface; no parallel approval UI.**

**C3 — Cloud worker sandboxes ↔ local repo/worktree + same-app HITL.**
Workers are real `Supervisor::spawn` PTY panes in local `.agent-teams-worktrees/<id>` with hooks
injected, sharing the operator's `needs_human` queue. A cloud sandbox breaks the local-worktree fan-in
(git ground-truth lives on the local FS) and the same-app human-in-the-loop. PRD non-goal: *"cloud
worker sandboxes (breaks the local repo/worktree + same-app HITL model)."* **Rule: workers are local panes.**

**C4 — HTTP-transport autonomy ↔ the shared-Bearer transport (can't distinguish Human from Agent).**
The caller-stamp (F11, `Human` vs `Agent(origin)`) is what makes the kill-switch and the
agent-only policy enforceable. The v0.4.x loopback-HTTP+Bearer transport authenticates a *token*,
not a *principal* — it cannot tell a human caller from an agent caller on a shared Bearer. So
agent autonomy must stay **UDS-only** until per-principal tokens exist (FR-10, risk #4). Enabling
autonomy over the current HTTP transport would let a spoofed caller evade the kill-switch. **Rule:
UDS-only until per-principal HTTP tokens.**

**C5 — Headless mutating workers ↔ Model A (defer-to-prompt).**
A headless `run_claude_capture` worker that hits an approval gate **has no PTY to defer into** →
it silently dies or bypasses the gate, breaking Model A. Therefore **anything mutating must be a
PTY worker**; headless is reserved for *provably read-only* subtasks (this is exactly why F18's
classifier defaults to PTY when unsure). PRD §7 constraint 2. **Rule: PTY for mutating, headless only when provably read-only.**

---

## 4. Mapping summary — proposed feature → existing feature

| Existing app feature | Reused by | Extended by | Conflict guard |
|---|---|---|---|
| Bridge `orchestrate_sync` / `bridge_synthesize` round-trip | F4, F5, F7 (verbatim) | — | C1 (no 2nd synthesizer; no self-report merge) |
| Context Router `team_orchestrate`/`broadcast`/`handoff` | (pattern) | F1 `team_delegate` = agent-seat 4th verb | — (superset, no collision; `Delegate` arm absent today) |
| `needs_human` ranked queue (state-adapter, needs_human-first) | F13, F16-L1 | F20 (worker tag) | C2 (no parallel approval UI) |
| `mutation_gate` / `peer_allowed` / euid-UDS | F11, F12 | F11 (caller-stamp + Governor) | C4 (UDS-only; HTTP can't stamp principal) |
| `max_concurrent` cap (default 3) + admission tick | F9 | F9 (sub-budget + preempt) | (cap alone → starvation; F9 mandatory) |
| `Supervisor::spawn`/`add_worktree`/`kill`/`is_alive` | F3, F17 | F3 (spawn-first glue), F17 (kill-switch) | C3 (local panes, not cloud); C5 (PTY for mutating) |
| `write_to_pane` / `normalize_input` | F8 | F8 (one-line write-back caller) | (D38 multi-line auto-confirm guard) |
| `run_claude_capture` (headless) | F18 | F18 (tier classifier) | C5 (read-only only) |
| Bridge `manifest.json` / `bridge_new_run` | F14 | F14 (`parent_id`+`depth`) | — |
| `bridge_ready` (`## BOUNDARIES` + dead-pane) | F5 | F6 (hard timeout) | — |

---

## 5. Verification evidence (read from code in worktree `78bef8e`)

| Claim | Command (abbrev) | Result |
|---|---|---|
| `orchestrate_sync` present | `grep -n 'fn orchestrate_sync' app/src-tauri/src/lib.rs` | `1042` (PRD cites 1018 — line drift, symbol present) |
| `bridge_synthesize` present | `grep -n 'async fn bridge_synthesize'` | `1487` (PRD cites 1457 — drift) |
| `bridge_new_run` / `bridge_ready` / `run_claude_capture` | grep lib.rs | `1076` / `1450` / `1348` |
| `handle_socket_request` / `mutation_gate` / `peer_allowed` | grep lib.rs | `2344` / `2133` / `2128` |
| `write_to_pane` / `normalize_input` / `socket_orchestrate` | grep lib.rs | `757` / `2110` / `2262` |
| `max_concurrent` cap default 3 | grep lib.rs | `max_concurrent: Mutex::new(3)` @3188 |
| SocketRequest variants = SendInput/Orchestrate/Broadcast/Handoff; **NO `Delegate`** | grep enum arms lib.rs | confirmed — Delegate **absent** |
| Context Router MCP tools = `team_send_input`/`team_focus_workspace`/`team_orchestrate`/`team_broadcast`/`team_handoff`; **NO `team_delegate`** | grep agent-teams-mcp/src | confirmed — `team_delegate` **absent** |
| `needs_human` ranked first | grep core/state-adapter/src/lib.rs | `rank`: `sb.needs_human.cmp(&sa.needs_human)` true-first @162 |
| `allow_mutations` gate | grep agent-teams-mcp/src | present (`MUTATIONS_DISABLED`) |
| Supervisor primitives | grep core/supervisor/src/lib.rs | `spawn`@255 `add_worktree`@140 `freshen_worktree`@365 `is_alive`@345 `kill`@349 |
| §14 ground-truth: 6 crates, NO `core/task` | `grep members Cargo.toml`; `test -d core/task` | members=`state-adapter,supervisor,mcp,agent-teams-mcp,daemon,ringbuf`; `core/task` **ABSENT** |
| §14 ground-truth: daemon stub | grep `todo!()` core/daemon | `core/daemon/src/lib.rs:3` `todo!()` stub |
| L0 preview substrate | grep agent-teams-mcp mutations.rs | `team_orchestrate` `dispatch` defaults FALSE (D23 preview-first) |

**Not verified:** runtime behavior (static symbol presence only — no app run); sibling worktrees /
in-flight PRs that may already add a `Delegate` arm (could not see across other panes' branches);
exact PRD-cited line numbers (drift confirmed, symbols present).
