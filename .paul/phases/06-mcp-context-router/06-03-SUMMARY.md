# 06-03 SUMMARY — MCP Context Router (the v2 headline) — APPLY'd, HELD

> **Scope:** the SMART layer on top of the 06-02 socket seam — drive the in-app team
> (`orchestrate` / broadcast / handoff) from an external MCP client over the SAME
> euid-gated, capability-gated Unix socket. **NOT** HTTP / Keychain (untouched beyond
> 06-02). **This branch (`feat/06-03-context-router`, off `2c7f783`) is HELD: it MUST
> get a human security review + a blocking GUI checkpoint before merge — never merged
> blind.** D44.

## What landed

### 0. Wire types extended (`core/mcp/src/lib.rs`) — the shared SSOT
- `SocketRequest` gained three Context-Router ops alongside the 06-02 `SendInput`/
  `Focus`: `Orchestrate{goal, dispatch}`, `Broadcast{text}`, `Handoff{from,to,instruction}`
  (snake_case `op` tag — wire form `{"op":"orchestrate","goal":..,"dispatch":..}` etc.).
- **GAP 1 — structured payload.** `SocketResponse` gained an optional, TYPED
  `data: Option<SocketData>`. `SocketData` is a `kind`-tagged enum:
  `Mapping{tasks:Vec<DispatchEntry>}` (the `dispatch:false` preview) and
  `Broadcast{sent:Vec<String>, skipped:Vec<String>}` (the fan-out result). A typed
  enum (NOT `Option<serde_json::Value>`) so `SocketResponse` keeps its `Eq`/`PartialEq`
  derives. `DispatchEntry{id,task}` is the core mirror of the app's private `Dispatch`
  so the sidecar can deserialize the preview without reaching into the app crate.
  `with_data()` builder; `ok()`/`err()` set `data:None`.
  **Backward-compatible:** `#[serde(default, skip_serializing_if = "Option::is_none")]`
  ⇒ a payload-less response serializes BYTE-FOR-BYTE as the 06-02 `{ok,code,detail}`
  (the 06-02 round-trip test passes unchanged), and an old reply with no `data` field
  still deserializes.
- **GAP 2 — per-op timeout SSOT.** `op_timeout(req) -> Duration` + `FAST_OP_TIMEOUT`
  (5s) + `ORCHESTRATE_TIMEOUT` (180s). `Orchestrate` ⇒ 180s (outlasts the D43 120s
  headless-claude kill-timeout + I/O margin); everything else ⇒ 5s. A pure fn both the
  app and the sidecar import, so the two sides can NEVER disagree on the budget.
- `SocketData`/`DispatchEntry` derive `schemars::JsonSchema` under the `schema` feature
  (same `cfg_attr` as `QueueRow`) so the sidecar's `RouterAck` outputSchema is buildable.

### 1. App-side handlers (`app/src-tauri/src/lib.rs`) — WRAP, never reimplement
- **`orchestrate_sync(panes, goal)` extracted** from the `#[tauri::command] orchestrate`
  = `build_orchestration_prompt` → `run_claude_capture(.., 120s)` (D43) → `parse_dispatch`.
  Both the webview command (now a thin `spawn_blocking` wrapper) AND the socket handler
  call THIS — **the ONE synthesizer** (AC-5). No second copy.
- The socket handler runs on the 06-02 dedicated std thread, so it calls
  `run_claude_capture` directly (no `block_on` hack). It rebuilds `PaneCtx` from the
  live `Supervisor` set (`live_pane_ctxs`): every id + its `harness` (`harness_wire_str`),
  `focus: None` (focus is request-only in the in-app Bridge, never persisted).
- `socket_orchestrate(app, goal, dispatch)`: synth → `dispatch_plan(dispatch, &mapping)`
  (the pure D23 decision: `false` ⇒ NO writes, return `SocketData::Mapping`; `true` ⇒
  loop through the gate). A `parse_dispatch` Err ⇒ structured `BAD_REQUEST` + ZERO writes
  (D23 fail-safe). Dispatch normalizes each task (one line + `\n`) and skips dead panes.
- `socket_broadcast(app, text)`: `normalize_input(text)` → send to EVERY live pane via
  the shared `send_to_panes` → `SocketData::Broadcast{sent, skipped}`. Same gate as
  `SendInput` (is_alive/D30, Model-A verbatim, never auto-approve).
- `socket_handoff(app, from, to, instruction)`: composes ONE deterministic line
  `[handoff from {from}] {instruction}`, normalizes, sends to `to` through the gate.
  ONE hop. (See "Handoff design" below — this is the only reading consistent with the
  control-char gate + the no-second-synthesizer rule.)
- `send_to_panes` is the ONE fan-out helper (Broadcast + dispatched Orchestrate),
  partitioning ids into `sent`/`skipped` via `write_to_pane` — dead/unknown panes are
  reported, NEVER silently dropped.
- Routed in `handle_socket_request`'s match AFTER the existing authoritative capability
  gate, so all 3 inherit `MUTATIONS_DISABLED`-when-off for free.
- **GAP 2 in `serve_socket_conn`:** the REQUEST READ still uses `FAST_OP_TIMEOUT` (5s) —
  a peer must send a valid request line within 5s even for a slow op (a wedged peer on
  a fast op is never unbounded). ONLY after a valid request parses does it re-set the
  read/write window to `op_timeout(&req)` — so only a parsed, valid `Orchestrate` opens
  the long (180s) window.

### 2. Sidecar tools (`agent-teams-mcp/src/{main.rs, phase_b/{socket,mutations}.rs}`)
- `socket::dial_op` = `dial_with_timeout(.., op_timeout(req))` (the per-op SSOT). The
  06-02 `dial` is now a thin alias for `dial_op` (fast ops unchanged).
- `mutations`: `OrchestrateArgs{goal, dispatch=false}` / `BroadcastArgs{text}` /
  `HandoffArgs{from,to,instruction}`; `RouterAck{ok, detail, data: Option<SocketData>}`
  (object-rooted); `map_router_reply` preserves the `data` payload (ok ⇒ ack-with-data;
  non-OK ⇒ `Rejected(code)` — never a silent vanish; transport fail ⇒ `AppNotRunning`).
- `team_orchestrate` / `team_broadcast` / `team_handoff` registered as `#[tool]`s in the
  SAME cfg-gated `mutation_tool_router` impl as 06-02's tools, dispatched via the new
  `run_router_op` (gate → resolve path → `spawn_blocking(dial_op)` → map). `dispatch`
  defaults FALSE (preview-first, `#[serde(default)]`).
- Capability gate re-checked sidecar-side (UX) AND app-side (load-bearing). `get_info`
  instructions append the 3 tools only when the feature is on.

## Handoff design (the constraint decides it)
`normalize_input` REJECTS all control chars (06-02 security review A.4), and `from`'s
actual pane output is raw terminal text full of ANSI escapes + interior newlines — so
it CANNOT be relayed through the gate. "No second synthesizer / one relay hop" forbids
LLM-summarizing it. Therefore handoff composes ONE deterministic line where the
operator's `instruction` carries the payload and `from` is recorded as provenance. This
is the only reading consistent with every hard constraint. Flagged for the reviewer.

## How the two 06-02-review gaps were solved
| Gap | Solution |
|---|---|
| `SocketResponse` flat `{ok,code,detail}` can't carry data | Optional typed `data: Option<SocketData>` (enum `Mapping`/`Broadcast`), `skip_serializing_if` ⇒ 06-02 wire byte-identical + existing tests/handlers untouched. Typed (not `Value`) to keep `Eq`. |
| 5s socket timeouts vs 120s D43 synthesis (~24× too early) | `op_timeout(req)` SSOT: `Orchestrate`=180s on BOTH the app conn (re-set AFTER parse) + sidecar `dial_op`; fast ops stay 5s. A wedged peer on a fast op stays bounded (the 5s request-read cap fires before the op-window widens). |

## Security posture (UNCHANGED from 06-02 — 06-03 RIDES on it)
- New ops go through the SAME `handle_socket_request` euid-checked, 0600, peer-cred path.
- Capability gate fail-closed; the 3 tools are rejected `MUTATIONS_DISABLED` when
  `allow_mutations=false` (the DEFAULT) and ABSENT from the default (no-feature) binary.
- Model A: Broadcast/Handoff deliver operator text verbatim after `normalize_input` (no
  queue read, no "y"/"yes" branch); Orchestrate's preview-then-dispatch (D23) means no
  blind fan-out. `allow_mutations` was NOT enabled anywhere (tests, shipped config).

## UNVERIFIED — needs the human security review + GUI checkpoint
- **Live MCP-client run** (Cursor/Claude Desktop): broadcast lands in every live pane;
  `team_orchestrate{dispatch:false}` returns a sane mapping + dispatches NOTHING, then
  `{dispatch:true}` delivers each task; handoff lands on the target pane. **Not claimed.**
- **Real foreign-euid reject** (needs a second uid) — inherited 06-02 UNVERIFIED.
- The serial listener blocks other socket conns for up to 180s during a synthesis op
  (euid-gated, same trust boundary as the in-app Bridge) — a reviewed trade-off, flagged.

## Deviations / limitations the reviewer MUST know
- **`main.js` untouched.** The plan listed it as a possibly-modified file; 06-03 is
  MCP-client-driven and adds NO in-app UI surface, so `main.js` is UNTOUCHED
  (`node --check` still green). No frontend change was needed or made.
- **The preview is ADVISORY, not binding (stateless-socket limitation).**
  `socket_orchestrate` runs `orchestrate_sync` fresh on every call, so
  `team_orchestrate{dispatch:false}` previews mapping M1 and a later
  `team_orchestrate{dispatch:true}` RE-SYNTHESIZES (headless claude is
  non-deterministic) and dispatches a possibly-different M2 — the host does NOT
  approve the exact tasks that get sent. This is faithful to the literal plan
  ("dispatch:true loops the mapping through write_to_pane" within that one call) and
  FORCED by the 3-tool, stateless-socket scope: the `dispatch:true` variant carries
  no mapping to replay, and there is no `team_dispatch{mapping}` tool (the plan's AC-2
  names it only as an alternative). D23's "never blind fan-out" still holds —
  `dispatch:false` writes nothing, and `dispatch:true` is a SEPARATE confirmed call —
  but the binding-preview guarantee would need a 4th `team_dispatch{mapping}` tool (or
  a server-side mapping cache), which is OUT OF SCOPE here. **Flagged for the security
  review:** if binding preview is required, that is the follow-up.
- **Capability-gate test coverage.** The 3 ops route through the SAME authoritative
  gate at the top of `handle_socket_request` (app, load-bearing) and the same
  `read_mcp_config` check in `run_router_op` (sidecar, UX) as 06-02's tools — both
  default-OFF and covered by the existing `mutation_gate_blocks_when_off` /
  `config_default_is_locked_down_so_the_handler_denies` (app) +
  `mcp_config_defaults_to_mutations_off_and_fails_safe` (core) tests. The 06-03
  additions assert the routing/payload/timeout/preview behavior; the gate MECHANISM is
  shared and already unit-tested (same depth as 06-02, which also did not unit-test
  `run_mutation`'s gate directly — the live gate is part of the human security review).

## Verify (all GREEN)
- `cargo test -p agent-teams-core` → 15 passed
- `cargo test -p agent-teams-mcp --features phase-b-mutations` → 14 passed
- `cargo test --manifest-path app/src-tauri/Cargo.toml --no-fail-fast` → 41 lib + 6 + 5
  = 52 (1 ignored)
- `cargo build -p agent-teams-mcp` (default, no feature) → compiles; `strings` confirms
  `team_orchestrate`/`team_broadcast`/`team_handoff` (and 06-02's) ABSENT
- clippy clean on all new code (only the PRE-EXISTING `compute_queue` map_or at
  `core/mcp/src/lib.rs:109` warns — out of scope per 06-02)
- `node --check app/src/main.js` → OK (untouched)

---

## Post-merge correction — the router bug this verification MISSED (commit `cb999a3`)

The gates above were **all green yet the entire Phase-B mutation tool surface was DEAD.** The `#[tool_handler]` on `impl ServerHandler for TeamServer` (`agent-teams-mcp/src/main.rs:370`) had **no `router` arg** → rmcp-macros 1.7 defaulted it to `Self::tool_router()` (the **read-only BASE** router) for `list_tools`/`call_tool`, while `new()` merged the mutation router into the **instance field** `self.tool_router`. Net: all 5 mutation tools (`team_send_input`/`team_focus_workspace`/`team_orchestrate`/`team_broadcast`/`team_handoff`) were written to `self.tool_router` but **never served** — advertised in `get_info`, **ABSENT from `tools/list`**, uncallable even with the feature on + `allow_mutations:true`.

**Why every check above passed anyway:** the Rust unit tests exercise the handler functions directly (not the rmcp tool registry), and the `strings`-grep finds the tool names in `get_info`/instructions (not in the served `tools/list`). **Neither can see macro-level registration.**

**Fix:** `#[tool_handler(router = self.tool_router)]` → serves from the merged instance field. **Verify trick (the only check that catches this):** pipe `initialize` + `notifications/initialized` + `tools/list` JSON-RPC to a built `--release --features phase-b-mutations` binary over stdio and parse `result.tools[].name` → **8 tools (was 3).**

**Live end-to-end gate PASSED (the plan's blocking GUI checkpoint):** the operator drove the real MCP client (Claude Code + Cursor) against the running app with `allow_mutations:true` — `team_get_queue` (link ✓, 3 panes), `team_handoff p0→p1` (delivered ✓), gate-false → `MUTATIONS_DISABLED` ✓ → restored true ✓. The whole client→socket→app→pane mutation surface works end-to-end. See [[mcp-tool-handler-router-bug]].

**Merged:** PR #58 → main `abe1939` (loop closed PLAN ✓ APPLY ✓ UNIFY ✓; D44). Phase 06 = 3/3 COMPLETE.
