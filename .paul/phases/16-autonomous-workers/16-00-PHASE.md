# Phase 16 — Autonomous Workers (`team_delegate`)

Unifies the autonomous-workers plan into the repo. The PRD + feasibility analysis previously
lived only as untracked `bridge/` artifacts; they are tracked here so the plan travels with the
code.

## Vision

A parent agent, mid-task, delegates independent slices to **invisible PTY workers** that run
autonomously, fan their results back in, and drop **one summary line** into the parent terminal.
The whole feature = **one new verb (`team_delegate`) + one controller (`socket_delegate`)** on top
of the proven Bridge round-trip (orchestrate → fan-out → synthesize → write-back). MVP is **depth-1,
no recursion, UDS-only, triple-gated default-off.**

## Documents (tracked)

| File | What |
|---|---|
| `PRD.md` | The product requirements (FR-1..14, autonomy ladder L0–L3, §5 MVP spine, §12 roadmap). |
| `FEATURE-CLASSIFICATION.md` | Must-have spine vs nice-to-have vs non-goals (analysis). |
| `ARCHITECTURE-COMPAT.md` | Compatibility of the spine with existing machinery (analysis). |
| `FEASIBILITY-SYNTHESIS.md` | The 4-pane Bridge feasibility synthesis (machine verdict: PASS; the gate this build executed against). |
| `../../analysis/delegate-mvp-contract.md` | The FROZEN Rust contract the build coded against. |
| `../../../AUTONOMOUS-WORKERS-MVP.md` | User-facing: what it looks like / how it works / how to call it. |
| `../../../prototype/autonomous-workers/` | Visual UX (`index.html`) + node-runnable spec (`engine.js`, `verify()` 15/15) + `REVIEW-REQUEST.md`. |

## MVP base — status (PR #124)

| Lane | Where | State |
|---|---|---|
| A — wire contract | `core/mcp/src/lib.rs` | `SocketRequest::Delegate` + `SocketData::Delegate` + codes (`AUTONOMY_DISABLED`/`DEPTH_EXCEEDED`/`DELEGATE_UNAVAILABLE`) + `delegate_admit`/`delegate_worker_budget`/`delegate_depth_ok` + `McpConfig.autonomy_ceiling` (default 0). **40 tests.** |
| B — dialer | `agent-teams-mcp` | `team_delegate` tool in the `allow_mutations`-gated router. **19 tests.** |
| C — prototype | `prototype/autonomous-workers/` | visual + executable spec (`verify()` 15/15). |
| D — controller | `app/src-tauri/src/lib.rs` | `socket_delegate`: pure `delegate_precheck` (unit-tested gate order) + fairness admit. **Default build REFUSES `DELEGATE_UNAVAILABLE`** (no spawn). Live spawn body = untested scaffold behind default-OFF `delegate-live` feature. **app 79 tests; both builds compile.** |

## Key design decision (D63)

The serial socket accept loop means a blocking `socket_delegate` would wedge `send_input`/`focus`
for the whole delegation (minutes). Resolved by running the controller on a **detached thread** and
**fast-acking** the socket `{run_id, workers}` — the result reaches the operator via the parent pane
terminal (`write_to_pane`), not the socket reply. So `op_timeout(Delegate)=FAST`; no wedge.

## Gates (3 independent, default-OFF — fail closed)

1. `allow_mutations=false` · 2. `autonomy_ceiling=0` → `AUTONOMY_DISABLED` · 3. `delegate-live`
feature OFF → live body compiled out → `DELEGATE_UNAVAILABLE`. Recursion structurally blocked
(`depth>1` → `DEPTH_EXCEEDED`).

## ⚠️ SECURITY-REVIEW GATE (before `delegate-live` flips on)

The live recursive self-spawning controller is the surface the feasibility study (#3) requires
reviewed. `prototype/autonomous-workers/REVIEW-REQUEST.md` is the P1 packet — 5 questions (wedge
model, fairness reservation `cap-1`, depth/cycle guard, `do_spawn` off-main-thread, resource
cleanup). Do NOT approve on a green test run alone; the default-build tests don't exercise the spawn
path.

## Roadmap (PRD §12): Spine → MVP → v1

- **Spine ✅ (this PR, gated):** `SocketRequest::Delegate` + `socket_delegate` gated handler +
  `team_delegate` dialer + spawn-first scaffold + `parent_id`/`depth` manifest fields.
- **MVP (next, after P1):** flip `delegate-live` → real spawn-first loop + fan-in + write-back;
  fairness sub-budget + human-preempt live; FR-11 allowlist→needs_human; completion timeout.
- **v1 (later):** recursion (depth>1) + full autonomy ladder L2/L3 + kill-switch fan-out +
  (later) `core/task` promotion. Each gated.
