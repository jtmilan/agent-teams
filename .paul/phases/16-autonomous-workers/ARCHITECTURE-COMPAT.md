# Architecture-Compatibility & Integration Design — Autonomous Agents → Workers

**Verifier:** pane `ws19178x0-p1` · **2026-06-06** · against `HEAD = 78bef8e` (= `main` repo, branch `fix/bridge-orchestrate`; `main` tip = `ff8e844`, HEAD ahead).
**Verdict: PRD §7 reuse map is SOUND.** Every cited substrate symbol exists and matches its claimed semantics. Line numbers have drifted (PRD written against an earlier commit); **one citation is genuinely wrong** (`bridge_new_run`). The three load-bearing constraints and both §14 ground-truth corrections are confirmed against real code. The four net-new pieces are confirmed ABSENT (correctly net-new).

---

## 1. §7 reuse-map verification (symbol-by-symbol)

All locations read from `app/src-tauri/src/lib.rs` and `core/supervisor/src/lib.rs` at HEAD `78bef8e`. SocketRequest/Response live in `core/mcp/src/lib.rs` (PRD did not say where).

| §7 cited symbol | PRD line | Real location | Verdict |
|---|---|---|---|
| `orchestrate_sync` | lib.rs:1018 | lib.rs:**1042** | ✅ exists, semantics match, line **+24** |
| `bridge_synthesize` | lib.rs:1457 | lib.rs:**1487** | ✅ exists, **+30** |
| `bridge_new_run` | lib.rs:1407 | lib.rs:**1076** | ⚠️ **exists but citation WRONG** — see note below |
| manifest `{"panes":[…]}` | lib.rs:1407 | `bridge_write_manifest` lib.rs:**1429–1431** | ✅ shape exact (`serde_json::json!({ "panes": panes })`); written by `bridge_write_manifest`, **not** `bridge_new_run` |
| `bridge_ready` sentinel | lib.rs:1419 | fn **1450**; `"## BOUNDARIES"` at **1468** | ✅ sentinel confirmed |
| `run_claude_capture` | lib.rs:1331 | lib.rs:**1348** | ✅ exists, **+17** |
| `Supervisor::spawn` | core/supervisor:255 | core/supervisor:**255** | ✅ **EXACT** |
| `add_worktree` | core/supervisor:140 | core/supervisor:**140** | ✅ **EXACT** |
| `freshen_worktree` | core/supervisor:365 | core/supervisor:**365** | ✅ **EXACT** |
| `handle_socket_request` | lib.rs:2314 | lib.rs:**2344** | ✅ exists, **+30** |
| `mutation_gate` | lib.rs:2103 | lib.rs:**2133** | ✅ exists, **+30** |
| `peer_allowed` | lib.rs:2098 | lib.rs:**2128** | ✅ exists, **+30** |
| `write_to_pane` | lib.rs:757 | lib.rs:**757** | ✅ **EXACT** |
| `normalize_input` | lib.rs:2080 | lib.rs:**2110** | ✅ exists, **+30** |
| `max_concurrent` cap (default 3) | lib.rs:3158 | `Mutex::new(3)` lib.rs:**3188** | ✅ default **3** confirmed, **+30** |
| `socket_orchestrate` over live panes only | lib.rs:2232/2235 | fn **2262**; `live_pane_ctxs(&st)` at **2264** | ✅ exists, **+30** |

**Drift pattern (not error):** symbols at/below line ~757 and all of `core/supervisor` match EXACTLY; everything from ~968 onward drifted **+17 to +30**, consistent with ~30 lines inserted in the 968–2080 region after the PRD was written. Symbol names + semantics all hold.

**The one true citation miss — `bridge_new_run` @ 1407:**
- `bridge_new_run` is at lib.rs:**1076** (creates the run dir), far from 1407 — not drift.
- The manifest is written by a **separate** function `bridge_write_manifest` (lib.rs:1429), body `serde_json::json!({ "panes": panes })`.
- Line **1407 itself** is inside `bridge_synthesize`'s prompt-builder (the "AUTHORITATIVE TEST RESULTS" text).
- **So:** the PRD conflated three things under one number. The *capability* (a run dir + a `{"panes":[…]}` manifest) is real; the *symbol→line* citation is wrong and must not be trusted for navigation. Use `bridge_new_run`=1076, `bridge_write_manifest`=1429.

---

## 2. Three load-bearing constraints — all CONFIRMED

**C1 — spawn-FIRST is mandatory. ✅** `orchestrate_sync` (lib.rs:1042) hard-Errs on an empty pane set:
```rust
if panes.is_empty() { return Err("no panes to orchestrate".into()); }
```
and dispatches only to `known` ids (`parse_dispatch(&raw, &known)`, where `known` = the passed pane set). The socket entry `socket_orchestrate` (lib.rs:2262) feeds it `live_pane_ctxs(&st)` and Errs `"no live panes to orchestrate"` when empty. **Dispatch-before-spawn writes nothing** — workers MUST exist before synthesis. The PRD constraint is correct and is the spine's ordering invariant.

**C2 — PTY for mutating, headless only for read-only. ✅** `Supervisor::spawn` (core/supervisor:255) builds a real PTY: `native_pty_system().openpty(PtySize{…})` → `pair.slave.spawn_command(cmd)`. By contrast `run_claude_capture` (lib.rs:1348) is headless: `Command::new("claude")` with `["-p","--output-format","json","--no-session-persistence"]`. A headless `-p` worker has **no interactive channel to defer an approval** — it would silently break Model A. PRD constraint correct: PTY-default, headless only when provably read-only.

**C3 — push the close-loop as ONE escaped line. ✅** `normalize_input` (lib.rs:2110) strips one trailing newline then **rejects any interior `\n`/`\r`** (`"interior newline rejected (input must be a single line)"`) **and** every control char, returning `"{trimmed}\n"`. A multi-line worker blob cannot pass — so the controller must write a single digest line and let the parent PULL `final.md` from disk. PRD constraint correct.

---

## 3. §14 ground-truth corrections — both CONFIRMED

**G1 — `core/task` does NOT exist. ✅** `Cargo.toml` `members = ["core/state-adapter", "core/supervisor", "core/mcp", "agent-teams-mcp", "core/daemon", "core/ringbuf"]` — **6 crates, no `core/task`.** Matches PRD §14 exactly. The DAG/persistence substrate is the Bridge `manifest.json`; `core/task` is a future home only.

**G2 — `core/daemon` & `core/ringbuf` are stubs. ✅** Both are 3-line doc-comment-only files (`//! stub — … Empty so the workspace member compiles.`); no `fn`, no runtime. The spine controller is therefore **in-app** (Tauri backend); the daemon is a future migration target only. Matches PRD §14.

> **Lane note:** I do NOT action the PRD's embedded `STATE.md` fix — that is the synthesizer/operator's call, out of this verification's scope.

---

## 4. Net-new pieces — confirmed ABSENT, with integration design

Grep for `Delegate|team_delegate|socket_delegate|parent_id|depth` in `lib.rs` + `agent-teams-mcp/src/*.rs` returned **empty** → all four are genuinely net-new.

### 4.1 `SocketRequest::Delegate` (wire type) — lives in `core/mcp/src/lib.rs:291`
The enum is `#[serde(tag = "op", rename_all = "snake_case")]` with variants `SendInput | Focus | Orchestrate | Broadcast | Handoff`. Add:
```rust
/// Agent-initiated fan-out: spawn ≤max_workers invisible PTY workers, run the
/// Bridge round-trip with no human at the hop, write ONE line back to parent_id.
Delegate { parent_id: String, goal: String, max_workers: usize, depth: u32 },
```
Serializes as `{"op":"delegate","parent_id":…,"goal":…,"max_workers":…,"depth":…}`. **Design choice:** put it in `core/mcp` (the shared wire crate), not `lib.rs` — both the app handler and the sidecar dialer must agree on the shape. Backward-compatible: adding a tagged variant doesn't touch the existing five.

### 4.2 `socket_delegate` handler (controller-loop body) — `app/src-tauri/src/lib.rs`
New `match` arm in `handle_socket_request` (lib.rs:2344), peer beside `Orchestrate => socket_orchestrate(...)`:
```
SocketRequest::Delegate{ parent_id, goal, max_workers, depth } => socket_delegate(app, &parent_id, &goal, max_workers, depth)
```
`socket_delegate` body runs the existing sequence **in this exact order** (the spine):
1. `bridge_new_run(repo, label)` (1076) → run dir.
2. **spawn `max_workers.min(cap-1)` PTY workers FIRST** via `Supervisor::spawn` (core/supervisor:255) into scoped `.agent-teams-worktrees/<id>` (`add_worktree` core/supervisor:140), hooks injected — collect their ids. *(C1: must precede step 3.)*
3. `bridge_write_manifest(dir, worker_ids)` (1429) — **extended** with `parent_id`+`depth` (§4.4).
4. `orchestrate_sync(&worker_pane_ctxs, &goal)` (1042) over the NEW ids → per-worker `{id,task}`.
5. `send_to_panes(...)` (lib.rs:2241) — one tailored subtask each, gated `write_to_pane`.
6. poll `bridge_ready(state, dir)` (1450) until every `PaneReady` is `complete || dead`, bounded by a **hard per-run timeout** (mirror `SYNTH_DEADLINE_SECS=180`/`ORCH_DEADLINE_SECS=120`).
7. `bridge_synthesize(state, dir, goal)` (1487) → `final.md` with git ground-truth (`gather_pane_truth`).
8. `normalize_input`(one digest line)+`write_to_pane(&st, parent_id, …)` (757) back to parent; dead parent → D30 `is_alive` gate drops+logs.
9. retire workers (`Supervisor::kill` + worktree sweep).

Mutation gate is **already enforced upstream** — `handle_socket_request` checks `mutation_gate(allow)` before the `match`, so `Delegate` inherits the `allow_mutations` + euid/UDS gate for free.

### 4.3 `team_delegate` dialer (MCP sidecar) — `agent-teams-mcp/src/main.rs`
Add to the **`mutation_tool_router`** impl (the `#[tool_router(router = mutation_tool_router)]` block, beside `team_orchestrate`/`team_broadcast`/`team_handoff`). Thin: serialize `SocketRequest::Delegate{…}` → one line over the UDS (`SOCKET_FILE = "agent-teams-mcp.sock"`) → return the `SocketResponse`. The merged-router wiring already works (`#[tool_handler(router = self.tool_router)]` at main.rs:370 — the fix that makes mutation tools reachable). **UDS-only** in MVP (FR-10): do NOT expose on the HTTP transport.

### 4.4 manifest `parent_id` + `depth` fields
Current manifest = `{"panes":[…]}` (`bridge_write_manifest`, lib.rs:1431). Extend to `{"panes":[…], "parent_id":"…", "depth":N}`. **Compatibility:** `bridge_ready` (1450) and `bridge_synthesize` (1498) both read only `v.get("panes")` — adding sibling keys is non-breaking for every existing reader. This is the forward-compatible DAG seam the PRD names (the recursion/cycle guard in v1 reads `parent_id`/`depth` *before* spawn).

---

## 5. Reused-verbatim contract surface (what the spine leans on, exact)

```
core/mcp/src/lib.rs:291  pub enum SocketRequest  #[serde(tag="op", rename_all="snake_case")]  { SendInput{id,text} | Focus{id} | Orchestrate{goal,dispatch} | Broadcast{text} | Handoff{from,to,instruction} }
core/mcp/src/lib.rs:369  pub enum SocketData { Mapping{tasks:Vec<DispatchEntry>} | Broadcast{sent:Vec<String>,skipped:Vec<String>} }
core/mcp/src/lib.rs:389  pub struct SocketResponse { ok:bool, code:String, detail:String, data:Option<SocketData> }  + ::ok/::err/::with_data
core/mcp/src/lib.rs:420  mod response_code { OK, DEAD_PANE, UNKNOWN_WORKSPACE, FORBIDDEN, MUTATIONS_DISABLED, BAD_REQUEST }
core/mcp/src/lib.rs:235  SOCKET_FILE="agent-teams-mcp.sock"  :239 MCP_CONFIG_FILE="mcp-config.json"
lib.rs:1042  fn orchestrate_sync(panes:&[PaneCtx], goal:&str) -> Result<Vec<Dispatch>,String>
lib.rs:1487  async fn bridge_synthesize(state:State<AppState>, dir:String, goal:String) -> Result<String,String>
lib.rs:1450  fn bridge_ready(state:State<AppState>, dir:String) -> Vec<PaneReady{id,bytes,complete,dead}>   (sentinel "## BOUNDARIES")
lib.rs:1076  fn bridge_new_run(repo:Option<String>, label:String) -> Result<String,String>
lib.rs:1429  fn bridge_write_manifest(dir:String, panes:Vec<String>) -> Result<(),String>
lib.rs:757   fn write_to_pane(state:&AppState, id:&str, data:&[u8]) -> Result<(),String>
lib.rs:2110  fn normalize_input(text:&str) -> Result<String,&'static str>
lib.rs:2128  fn peer_allowed(peer_euid:u32, our_euid:u32) -> bool
lib.rs:2133  fn mutation_gate(allow_mutations:bool) -> Result<(),()>
lib.rs:2344  fn handle_socket_request(app:&AppHandle, req:SocketRequest) -> SocketResponse
lib.rs:2262  fn socket_orchestrate(app:&AppHandle, goal:&str, dispatch:bool) -> SocketResponse
lib.rs:1348  fn run_claude_capture(prompt:&str, deadline:Duration, model:Option<&str>) -> Result<String,String>
lib.rs:1032  const ORCH_MODEL="claude-haiku-4-5"  :1034 ORCH_DEADLINE_SECS=120  :1481 SYNTH_DEADLINE_SECS=180
core/supervisor/src/lib.rs:255  pub fn spawn(spec:&WorkspaceSpec, hooks_dir:&Path, state_root:&Path) -> io::Result<Self>  (native_pty_system openpty)
core/supervisor/src/lib.rs:140  pub fn add_worktree(selected:&Path, id:&str) -> io::Result<Worktree>
core/supervisor/src/lib.rs:365  pub fn freshen_worktree(wt:&Worktree, target:&str) -> io::Result<()>
core/supervisor/src/lib.rs:345  pub fn is_alive(&mut self) -> bool   :349 pub fn kill(&mut self)
```

---

## 6. Gaps & risks (integration-specific, beyond PRD §11)

| # | Gap / risk | Detail | Mitigation |
|---|---|---|---|
| A | **`SocketRequest` is in `core/mcp`, not `lib.rs`** | PRD §7 implies the variant is an `lib.rs` change; it is a shared-wire-crate change. Both app + sidecar recompile. | Land the `Delegate` variant in `core/mcp` first; app handler + sidecar dialer follow. |
| B | **No `worker`/`Agent(origin)` caller-stamp exists today** | `peer_allowed` only checks euid equality; there is no Human-vs-Agent provenance on the socket. FR-9 caller-stamp is fully net-new. | MVP: stamp at socket-accept (a field threaded through `handle_socket_request`); needed before the cap fairness (FR-7) can tell worker spawns from human spawns. |
| C | **`max_concurrent` cap has no sub-budget / preempt** | The cap is a single `Mutex<usize>`=3 (lib.rs:3188); admission is FIFO. FR-7 "reserve one human slot + human preempts" is net-new scheduling logic, not a config tweak. | Implement `worker_budget ≤ cap-1` + a human-priority admission path. **Do not defer** (PRD risk #1). |
| D | **`bridge_ready` is poll-only — no controller loop exists** | It returns a one-shot `Vec<PaneReady>`; nothing loops it to completion. The await-loop + per-run timeout is net-new (the "one await-loop"). | `socket_delegate` owns the loop; bound by a hard deadline (mirror 180s) so a hung worker can't wedge the serial socket accept loop. |
| E | **Socket serve loop is SERIAL with a fast read timeout** | `serve_socket_conn` sets `FAST_OP_TIMEOUT` then widens only for `Orchestrate`. A long `Delegate` await would either wedge the accept loop or need the same widened window. | `Delegate` must widen the per-op read/write window like `Orchestrate` does (lib.rs:2404 region), or run the controller detached from the accept thread. **This is the subtlest integration risk.** |
| F | **Worktree reaper / `registry_add` sweep is asserted, not located here** | FR-8 auto-retire relies on a sweep I did not pin to a line. | Verify the `registry_add` orphan-sweep path before relying on auto-retire; otherwise workers leak worktrees. |
| G | **Recursion guard reads manifest `parent_id`/`depth` that don't exist yet** | v1 FR-12 cycle/depth guard is unbuildable until §4.4 lands. | Reserve the fields in the MVP manifest now (PRD already says so) so v1 is additive. |

---

## 7. Bottom line

The PRD's "~90% already shipped; add one verb + one await-loop" claim is **architecturally accurate.** The reuse map points at real, correctly-understood code; the three constraints are real invariants enforced by that code; the §14 corrections match the tree. The genuine net-new surface is small and well-scoped: **one wire variant (`core/mcp`), one handler (`lib.rs`), one dialer (sidecar), two manifest fields** — plus the non-trivial-but-bounded scheduling work (caller-stamp B, cap sub-budget C, controller loop D, socket-window E) that the PRD's FRs already name. No architectural blocker found.
