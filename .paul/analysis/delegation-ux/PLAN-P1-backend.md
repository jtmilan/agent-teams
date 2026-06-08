# PLAN — P1 BACKEND (Rust): make `team_delegate` callable + safe-feeling

*Scope: the Rust side of SYNTHESIS P1 items 5–8. Every snippet is ground-truthed (file:line as of
`fix/bridge-orchestrate` HEAD). The frontend (HTML/JS) is a sibling plan; this file specifies only the
Tauri commands, the supervisor injection, registration, and the security analysis the UI must honor.*

Companion docs read for this plan: `SYNTHESIS.md` (roadmap), `E-model.md` (triple-gate + honest copy),
`A-invocation.md` (fork-`openBridge` design).

---

## 0. The spine — one always-compiled getter the whole P1 UI hangs on

**The cfg problem the task flagged (Tauri `#[command]`s can't be `cfg`'d out of `generate_handler!`
cleanly) is avoided entirely: keep EVERY new command always-compiled, and let the FRONTEND gate
visibility off a runtime bool.** `cfg!(feature = "delegate-live")` evaluates to a plain `bool` *inside
the `app` crate* (where the feature is defined — `app/src-tauri/Cargo.toml:34`), so a getter can report
build-time gate state to the webview with no conditional frontend compilation.

This getter is also the read-side P1.7 needs (there is `mcp_http_status` for HTTP — lib.rs:776 — but
**nothing** reports the delegate gates today).

### NEW command `delegate_gate_status` (always compiled; NOT `#[cfg(unix)]`)

`allow_mutations` / `autonomy_ceiling` are platform-agnostic config fields (unlike the HTTP listener,
which is why `mcp_http_*` are `#[cfg(unix)]`). So this command has **no** cfg attribute.

Insert after `mcp_http_reveal_token` (lib.rs:825), or anywhere in the command region:

```rust
/// Delegate triple-gate state for the Delegations panel / arming UI (P1.7 read-side).
/// Mirrors `mcp_http_status` (lib.rs:776) but for the autonomous-workers gates. `delegate_live`
/// is the BUILD gate — `cfg!` is a runtime bool here because the feature is defined in THIS
/// crate's Cargo.toml; the frontend uses it to show/disable the Delegate button + arming control
/// (no conditional frontend compilation). All three OFF ⇒ a fresh install structurally cannot
/// delegate; this command only REPORTS, it never flips a gate.
#[tauri::command]
fn delegate_gate_status(state: tauri::State<AppState>) -> serde_json::Value {
    let cfg = read_mcp_config(&state.state_root);
    serde_json::json!({
        "allow_mutations": cfg.allow_mutations,
        "autonomy_ceiling": cfg.autonomy_ceiling,
        "delegate_live": cfg!(feature = "delegate-live"),
    })
}
```

Why this shape: `read_mcp_config` (core/mcp/src/lib.rs:545) already fails SAFE (absent/malformed ⇒
all-OFF default), so a missing config reports the locked-down state, never fails open. `McpConfig`
fields are `allow_mutations: bool`, `http_enabled: bool`, `autonomy_ceiling: u8` (core/mcp:510-527).

---

## P1.5 — NEW `#[tauri::command] delegate(...)` (fork of the Bridge `invoke("orchestrate")` path)

### Ground truth
- `socket_delegate(app, parent_id, goal, max_workers, depth) -> SocketResponse` — lib.rs:3294. It is
  **NOT** `#[cfg]`-gated: the default build compiles it and it returns `DELEGATE_UNAVAILABLE`
  (lib.rs:3347-3355); only the live spawn BODY is `#[cfg(feature = "delegate-live")]` (lib.rs:3315).
- It runs `delegate_precheck` (autonomy → depth → goal → parent), then `delegate_admit` clamps workers,
  then (live build) claims the in-flight slot + spawns `delegate_controller` detached, fast-acking
  `SocketData::Delegate { run_id, workers }` (lib.rs:3344-3345).
- **Signature note:** it takes `&tauri::AppHandle`, NOT `tauri::State` — the detached controller needs
  an owned `AppHandle` to `.clone()`. So the new command takes `app: tauri::AppHandle`.
- `SocketResponse` / `SocketData` both `derive(Serialize, Deserialize)` (core/mcp:399,424);
  `SocketData::Delegate { run_id: String, workers: u32 }` (core/mcp:411).

### THE PARENT-ID DECISION — frontend passes `activeId` (the PANE), not `activeWs`
`socket_delegate` looks `parent_id` up in `st.sups` (lib.rs:3306) and `st.meta` (lib.rs:3628) — both
keyed by **pane id**. In the frontend, `activeWs` is a *workspace group* (`main.js:39-40`,
`wsId -> {paneIds:[…]}`); the **active pane** is `activeId` (`main.js:36`, set at `main.js:203/219/1520`).

**Resolve frontend-side, pass the value down.** The backend has NO notion of "the active pane" — that
is pure webview state (`activeId`). So:
- the command takes `parent_id: String` as an arg; the JS passes `invoke("delegate", { parentId: activeId, … })`.
- the JS Delegate button is **disabled when `activeId == null`** (companion frontend plan), so the
  command is never called with an empty parent. If it is, `socket_delegate`'s own
  `delegate_precheck` returns `UNKNOWN_WORKSPACE` (lib.rs:3270-3274) — a friendly structured refusal,
  not a panic. (This mirrors Bridge reading `activeWs` JS-side; delegate reads `activeId` JS-side.)

### ★ SECURITY FIX (BLOCKER) — the command MUST re-check `allow_mutations`
`socket_delegate` does **NOT** check `allow_mutations`. That gate lives ONLY in
`handle_socket_request` (lib.rs:3191-3200), which runs BEFORE `socket_delegate` on the **socket** path
(agents / `trigger-delegate.py`). The new `#[command] delegate` calls `socket_delegate` **directly**,
bypassing `handle_socket_request` — exactly like Bridge's `invoke("orchestrate")` bypasses it. The doc
at lib.rs:3244-3246 confirms: *"`allow_mutations` is already enforced by `handle_socket_request` before
this is reached, so it is NOT re-checked here."*

**Consequence if we don't re-check:** on a `delegate-live` build with `autonomy_ceiling>=1` but
`allow_mutations=false`, the GUI button would SPAWN WORKERS while the agent/socket `team_delegate`
path correctly REFUSES (`MUTATIONS_DISABLED`). The "triple gate" collapses to a double gate on the
button path, and P1.7's arming UI would present `allow_mutations` as load-bearing when it isn't on the
path the button uses. **Incoherent + security-relevant.**

**Resolution (recommended): the command mirrors the lib.rs:3191-3200 gate before calling
`socket_delegate`,** so the GUI path enforces the IDENTICAL triple gate as the socket path. This is the
choice that keeps P1.7 honest (allow_mutations really is a delegate gate on every path).

> Rejected alternative: "the human-present GUI may drop `allow_mutations` (that gate is for
> out-of-process agents)." Defensible in the abstract, but it would make P1.7's arming UI lie about the
> gate set, and it diverges the two delegate entrypoints. Do NOT take it without an explicit decision
> record; this plan assumes the re-check.

### Proposed command (insert near `socket_delegate`, after lib.rs:3356; always compiled)

```rust
/// Human "Delegate" toolbar button → spawn ephemeral workers (P1.5). The webview reaches the backend
/// via `invoke()` (like Bridge → `orchestrate`); it does NOT dial the UDS socket — only out-of-process
/// clients (`trigger-delegate.py`) do. `parent_id` is the ACTIVE PANE id (`activeId`), which the
/// frontend already tracks; the button is disabled when there is no active pane.
///
/// SECURITY: re-checks `allow_mutations` HERE (mirroring handle_socket_request lib.rs:3191-3200) because
/// this path bypasses the socket handler — without it the GUI button would skip the capability gate the
/// agent/socket `team_delegate` path enforces. `socket_delegate` then applies the SECOND (autonomy) +
/// depth/goal/parent gates, and in a non-`delegate-live` build returns `DELEGATE_UNAVAILABLE`. The full
/// triple gate is preserved on this path.
#[tauri::command]
fn delegate(
    app: tauri::AppHandle,
    parent_id: String,
    goal: String,
    max_workers: Option<u32>,
    depth: Option<u32>,
) -> Result<serde_json::Value, String> {
    // FIRST gate (capability): identical to the socket handler's, since we don't pass through it.
    let allow = {
        let st = app.state::<AppState>();
        read_mcp_config(&st.state_root).allow_mutations
    };
    if mutation_gate(allow).is_err() {
        return Err("allow_mutations is false in mcp-config.json — arm delegation first".into());
    }
    // Defaults match the MCP DelegateArgs contract: max_workers default 3, depth fixed 1 (MVP).
    let resp = socket_delegate(&app, &parent_id, &goal, max_workers.unwrap_or(3), depth.unwrap_or(1));
    if resp.ok {
        // Surface {run_id, workers} for the panel's "delegation accepted" toast / dgRuns seed.
        match resp.data {
            Some(agent_teams_core::SocketData::Delegate { run_id, workers }) => {
                Ok(serde_json::json!({ "run_id": run_id, "workers": workers }))
            }
            _ => Ok(serde_json::json!({})),
        }
    } else {
        // Friendly rejection string the JS catch shows in #dg-error: e.g.
        // "DELEGATE_UNAVAILABLE: delegate controller is not built…" / "AUTONOMY_DISABLED: …".
        Err(format!("{}: {}", resp.code, resp.detail))
    }
}
```

Notes:
- `mutation_gate` (lib.rs:2943) + `read_mcp_config` + `agent_teams_core::SocketData` are all already in
  scope in lib.rs (the crate is aliased `agent_teams_core`; see lib.rs:3256/3313 usage).
- The default build returns `Err("DELEGATE_UNAVAILABLE: …")`; the frontend should ALSO hide/disable the
  button when `delegate_gate_status().delegate_live == false`, so a default build never fires it.
  Returning the friendly error is the belt; the gate-status disable is the suspenders.
- Args minimal (A-invocation rec 4): `goal` required; `max_workers`/`depth` optional + server-clamped
  inside `socket_delegate` (`delegate_admit`, depth>1 ⇒ `DEPTH_EXCEEDED`). The human never reasons about
  the fairness budget.

---

## P1.6 — NEW `#[tauri::command] delegate_stop()` (the loud kill-switch)

### Ground truth
- `AppState.delegate_cancel: Arc<AtomicBool>` (lib.rs:89), initialized `false` at startup (lib.rs:4754).
- The controller's `cancelled()` closure (lib.rs:3610-3614) is `delegate_cancel.load(SeqCst) ||
  autonomy_ceiling < 1`. It is checked at **every phase boundary**: before spawn (3644), during spawn
  (3687), each settle-loop tick (3710, cadence `DELEGATE_POLL_SECS = 3`, lib.rs:3389), and before
  synthesis (3722). On a `true`, the controller `return`s → `DelegateGuard::drop` (lib.rs:3558) kills
  every `claude -p` child + sweeps worktrees + releases the in-flight slot + clears the flag.
- **Per project memory the cancel flag is INERT today** — NOTHING sets it `true`. Only
  `autonomy_ceiling → 0` halts a run (the OR-arm of `cancelled()`). This command is the missing setter.

### The command sets ONLY the flag — it must NOT also kill children
`DelegateGuard` is the SINGLE owner of worker/worktree cleanup (RAII, all exit paths incl. panic). If
this command also reached into `headless_workers` to kill children, it would RACE the guard (double-kill
/ double-sweep / lock contention with `retire_headless_worker`). So the command does exactly one atomic
store; the controller + guard do the rest. This is the design the existing `cancelled()` plumbing was
built for.

### Honest mechanism (put in the panel's button copy so the UI doesn't lie)
Set flag → controller sees it at the next phase boundary / settle tick (≤ `DELEGATE_POLL_SECS` = 3s) →
returns → `DelegateGuard` kills children + sweeps worktrees. **Limitation to state plainly:** an
in-flight `orchestrate_sync` (the ~120s split, lib.rs:3672) and the synthesis `claude` capture
(lib.rs:3729) have **no mid-call cancel check** — a stop pressed mid-orchestrate/mid-synthesis takes
effect only when that call returns and the next `cancelled()` boundary is reached. It is a "stop at the
next safe point," not an instant SIGKILL of the orchestrator subprocess. (The workers themselves are
killed promptly once the controller returns.)

### Proposed command (insert after `delegate`, always compiled)

```rust
/// "Stop all workers" — the loud, always-reachable kill-switch (P1.6 / FR-14). Sets the shared
/// `delegate_cancel` flag the detached controller checks at each phase boundary (lib.rs:3610). On the
/// next check it returns and its RAII `DelegateGuard` kills every `claude -p` child + sweeps worktrees +
/// releases the in-flight slot. We set ONLY the flag here: `DelegateGuard` is the single owner of
/// cleanup, so racing it with a direct child-kill would double-sweep. No-op if nothing is running (the
/// flag is cleared by the guard on the next run's start, lib.rs:3335). Always compiled: in a default
/// build no controller exists, so the flag is simply never observed.
#[tauri::command]
fn delegate_stop(state: tauri::State<AppState>) -> Result<(), String> {
    state
        .delegate_cancel
        .store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}
```

Confirmed it halts a run: the flag is re-read on every settle tick (lib.rs:3710) and every other phase
boundary; `socket_delegate` clears it under the in-flight claim before a new run (lib.rs:3335) and the
guard clears it on exit (lib.rs:3577-3578), so a stale `true` can never wedge the next delegation.

---

## P1.7 — NEW gate setters + the security analysis (mirror `mcp_http_set_enabled`)

### The precedent (exact code), lib.rs:794-809
```rust
#[cfg(unix)]
#[tauri::command]
fn mcp_http_set_enabled(state: tauri::State<AppState>, enabled: bool) -> Result<(), String> {
    let mut cfg: McpConfig = read_mcp_config(&state.state_root);   // read-modify-write the WHOLE struct
    cfg.http_enabled = enabled;                                    // so the OTHER gates survive untouched
    let path = mcp_config_path(&state.state_root)
        .ok_or_else(|| "state_root has no parent for mcp-config.json".to_string())?;
    let body = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    if enabled { ensure_http_token(&state.state_root).map_err(|e| e.to_string())?; }
    Ok(())
}
```
`mcp_config_path` (core/mcp:260) = `<state_root>/../mcp-config.json`. Read-modify-write preserving the
sibling fields is the load-bearing pattern (so flipping autonomy doesn't clobber `allow_mutations`).

### ── SECURITY ANALYSIS: blast radius + what to expose ──

**`allow_mutations` is NOT delegation-specific.** It is checked FIRST in `handle_socket_request`
(lib.rs:3191-3200) and gates **every** Phase-B mutation tool on the socket/agent path — `team_send_input`
(routes the human's reply to a live PTY), `team_focus_workspace`, and the Context Router trio
`team_orchestrate` / `team_broadcast` / `team_handoff` (all under that one gate). Flipping
`allow_mutations` from a control labeled "Delegate" therefore has blast radius FAR beyond delegation: it
arms every agent-side mutation tool for out-of-process callers.

**`autonomy_ceiling` IS delegation-specific.** Its only readers are `delegate_precheck` (lib.rs:3254)
and the controller's `cancelled()` OR-arm (lib.rs:3613). Writing it affects delegation ONLY.

**Recommendation (maps to the task's (a)/(b)/(c)):**

- **(a) The arming dial writes `autonomy_ceiling` (0↔1), the delegation-specific gate.** That is the
  honest "arm autonomous delegation" control — it changes exactly what its label claims.
  `allow_mutations`, IF surfaced at all, is a **separate** control with explicit blast-radius copy
  ("also lets agents send input / focus / orchestrate over MCP — not just delegate"). Do **not** fold
  `allow_mutations` into a one-click "Arm delegation" toggle.
  - Honesty tie-in to P1.5: surfacing `allow_mutations` on this UI is only coherent BECAUSE the P1.5
    command re-checks it (★ above). If that re-check is dropped, `allow_mutations` must NOT appear as a
    gate for the button.

- **(b) Gate the arming UI behind `delegate-live`** via `delegate_gate_status().delegate_live` (§0): on
  a default build, show the triple-gate state **read-only** with a "rebuild with `--features
  delegate-live` after the security review" note — do NOT offer the live arming control, since arming
  autonomy on a binary with no controller is meaningless friction. The SETTERS stay always-compiled
  (config writes are harmless without the controller); the FRONTEND hides the arming action when
  `delegate_live == false`. `delegate-live` remains the HARD gate (a default build cannot spawn a
  worker no matter what the config says — `socket_delegate` returns `DELEGATE_UNAVAILABLE`).

- **(c) Require an explicit confirm + show the honest trust copy** on arm. Copy (E-model §5, verbatim
  intent — NEVER the word "sandbox"; `cargo` = arbitrary exec per worker-capability-model.md):
  > "N ephemeral workers in throwaway git worktrees, swept when done. Workers run your repo's
  > build/tests — only delegate in a repo you trust."
  This copy is frontend; the backend's job is just the honest setter + the gate-status read.

### Setters — NOT `#[cfg(unix)]` (the platform-agnostic correction)
The HTTP setter is `#[cfg(unix)]` only because the listener + 0600 token are unix. `allow_mutations` and
`autonomy_ceiling` are plain config fields — **drop the cfg**. Insert after `mcp_http_reveal_token`
(lib.rs:825):

```rust
/// Arm/disarm autonomous delegation by writing `autonomy_ceiling` (P1.7). The DELEGATION-SPECIFIC gate
/// (only `delegate_precheck` + the controller's `cancelled()` read it) — so this control changes exactly
/// what its "Arm autonomous delegation" label claims, nothing else. Read-modify-write the WHOLE McpConfig
/// (mirroring `mcp_http_set_enabled`, lib.rs:794) so `allow_mutations`/`http_enabled` survive untouched.
/// MVP: 0 = L0 (refused / suggest-only), >=1 = armed. Setting 0 on a LIVE run also halts it (the
/// controller's `cancelled()` OR-arm re-reads this each phase, lib.rs:3613) — a graceful second stop.
#[tauri::command]
fn delegate_set_autonomy(state: tauri::State<AppState>, ceiling: u8) -> Result<(), String> {
    let mut cfg: McpConfig = read_mcp_config(&state.state_root);
    cfg.autonomy_ceiling = ceiling;
    let path = mcp_config_path(&state.state_root)
        .ok_or_else(|| "state_root has no parent for mcp-config.json".to_string())?;
    let body = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(())
}

/// Set `allow_mutations` (P1.7). ⚠ BLAST RADIUS: this is NOT delegation-specific — it is the FIRST gate
/// in `handle_socket_request` (lib.rs:3191) and arms EVERY Phase-B mutation tool for out-of-process
/// callers (`team_send_input`/`team_focus_workspace`/`team_orchestrate`/`team_broadcast`/`team_handoff`),
/// not just delegate. Expose it as a SEPARATE control with explicit copy, never folded into a one-click
/// "Arm delegation". Read-modify-write preserves the sibling gates (mirrors `mcp_http_set_enabled`).
#[tauri::command]
fn set_allow_mutations(state: tauri::State<AppState>, allow: bool) -> Result<(), String> {
    let mut cfg: McpConfig = read_mcp_config(&state.state_root);
    cfg.allow_mutations = allow;
    let path = mcp_config_path(&state.state_root)
        .ok_or_else(|| "state_root has no parent for mcp-config.json".to_string())?;
    let body = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(())
}
```
`McpConfig` + `mcp_config_path` are already imported in lib.rs (used by `mcp_http_set_enabled`). The
getter is §0's `delegate_gate_status` (reports both fields + `delegate_live`); no per-field getters
needed (mirrors how `mcp_http_status` reports the whole HTTP surface in one call).

> Minimal alternative if you want ONE arming command: expose only `delegate_set_autonomy` now and DEFER
> `set_allow_mutations` to a separate "Advanced / agent mutation" settings surface. Recommended for this
> slice — it ships the honest delegation dial without putting the high-blast-radius toggle one click from
> "Delegate." `delegate_gate_status` still REPORTS `allow_mutations` so the panel shows the full gate row.

---

## P1.8 — when-to-delegate nudge: the smallest HONEST injection point

### The roadmap's stated vector does NOT exist — correction
SYNTHESIS:35-38 / A-invocation:96-99 say "injected `CLAUDE.md` / SessionStart reminder." Ground truth:
- **No `CLAUDE.md` is staged anywhere.** `inject` writes `.claude/settings.local.json` (hooks) +
  `mcp.json` + the role persona; there is no CLAUDE.md template (`core/hooks/` has
  `claude-hooks.tmpl.json`, `claude-mcp.tmpl.json`, `cursor-*`, `state-writer.sh` — no `*CLAUDE*md`).
- **The SessionStart hook is NOT a context-injection channel** — `claude-hooks.tmpl.json:3` runs
  `state-writer.sh claude SessionStart {{WSID}}` (event LOGGING to the state dir); it does not emit
  `additionalContext`/`hookSpecificOutput`, so it can't carry a nudge without re-architecting the writer.

**This plan corrects those docs:** the only EXISTING context-injection channel for claude is
`--append-system-prompt` (core/supervisor/src/lib.rs:608-616, via `roles::role_args`).

### ★ VERIFIED CLI FACT — `claude` `--append-system-prompt` is LAST-WINS, not concatenate
Empirically tested with `claude` 2.1.168 (this machine):
```
claude -p --append-system-prompt "Rule A: start with ZEBRA." \
          --append-system-prompt "Rule B: end with GIRAFFE." --max-turns 1 "say hi"
→ "Hi. Me Claude.\n\nGIRAFFE"     # only the LAST flag (Rule B) applied; Rule A silently dropped
```
**So two `--append-system-prompt` flags do NOT both take effect — the last wins.** The naive design
(append a SECOND `--append-system-prompt` after the role block at lib.rs:612-616) would therefore
**silently clobber the 17-01 role persona** for any role'd claude pane — a regression in a shipped
feature. The plan MUST emit a SINGLE `--append-system-prompt` carrying BOTH payloads when a role is set.

### The injection point: ONE combined `--append-system-prompt` (persona + nudge), replacing the role block
Constraints baked in:
- **`!spec.is_worker`** — do NOT nudge delegate workers to delegate. The MVP rejects depth>1
  (`delegate_depth_ok`, no recursion); a worker has no sidecar anyway (lib.rs:528) so the tool isn't even
  present. (Also: headless delegate workers are spawned via `Command::new("claude")` at lib.rs:3414, NOT
  through `Supervisor::spawn`, so they structurally never reach this code — the `!spec.is_worker` guard
  is correct defensive coverage for any PTY-spawned worker.)
- **Claude-only** — `--append-system-prompt` is a claude flag; cursor/codex/commandcode have no
  equivalent CLI system-prompt channel (cursor uses a rule FILE; codex/commandcode are state-blind). The
  nudge reaches CLAUDE panes only. (Acceptable: claude is the harness the delegate controller itself
  spawns, and the primary agent harness.)
- **Honest phrasing for the unarmed case** — `team_delegate` is ABSENT until the triple gate is on, so
  the nudge says "when available," never asserts the tool exists.
- **Preserve the role persona** — when a role is set, the single flag's payload is `persona + "\n\n" +
  nudge` (persona FIRST so the role framing leads). When no role is set, the payload is the nudge alone.

### Proposed change — core/supervisor/src/lib.rs, REPLACING the role block (lib.rs:612-616)

Current:
```rust
        if let Some(role) = spec.role {
            for arg in roles::role_args(matches!(spec.harness, Harness::Claude), role) {
                cmd.arg(arg);
            }
        }
```

Proposed — replace it with a single combined append for claude (so we never emit two
`--append-system-prompt` flags, which last-wins would clobber):
```rust
        // 17-01 role persona + P1.8 when-to-delegate nudge, composed into ONE --append-system-prompt.
        // claude's --append-system-prompt is LAST-WINS (verified: a second flag silently drops the
        // first), so the role persona and the nudge MUST share a single flag or one clobbers the other.
        // CLAUDE only (the sole harness with this CLI channel; cursor uses a rule file, codex/commandcode
        // are state-blind — handled below/elsewhere). The nudge is appended for NON-worker panes only
        // (workers must never recurse: depth>1 is rejected and a worker has no sidecar). Cursor's role
        // append path is unchanged (it never used --append-system-prompt; roles::role_args returns []).
        if matches!(spec.harness, Harness::Claude) {
            let persona = spec.role.map(roles::persona); // Option<&'static str>; None if no role pinned
            let mut payload = String::new();
            if let Some(p) = persona {
                payload.push_str(p);
            }
            if !spec.is_worker {
                if !payload.is_empty() {
                    payload.push_str("\n\n");
                }
                payload.push_str(DELEGATE_NUDGE);
            }
            if !payload.is_empty() {
                cmd.arg("--append-system-prompt");
                cmd.arg(payload);
            }
        } else if let Some(role) = spec.role {
            // Non-claude (cursor/bash): unchanged role path — role_args(false, _) returns [] (cursor's
            // persona is its rule file; bash is a no-op). The nudge has no CLI channel here, so skip it.
            for arg in roles::role_args(false, role) {
                cmd.arg(arg);
            }
        }
```
`roles::persona(role) -> &'static str` already exists (core/roles/src/lib.rs:79) and is what
`role_args` wraps; calling it directly lets us compose the payload. The non-claude `else` arm preserves
today's behavior exactly (it only ever produced `[]` for cursor/bash anyway, but keeping the call makes
the parity auditable and future-proofs a non-claude harness that grows a CLI persona channel).

Add the constant near the top of the supervisor module (sibling to other module consts):
```rust
/// The when-to-delegate discovery nudge appended to claude human panes (P1.8). Honest about the gate
/// ("when available" — the tool is absent until the triple gate is armed) and the UC trigger.
const DELEGATE_NUDGE: &str = "When the `team_delegate` MCP tool is available, reach for it the moment a \
task splits into 2 or more INDEPENDENT slices you would otherwise do serially (e.g. compare/audit/survey \
N things, or check M call-sites). Call it with just a goal — `team_delegate{goal}` — and keep working; \
results return as ONE summarized line. It spawns throwaway workers in isolated worktrees that are swept \
when done, so it fits judgment-not-the-diff fan-out, NOT sequential or dependent subtasks (do those \
inline).";
```

Why `--append-system-prompt` and not a new hook/file:
- It is the ONE injection channel that already exists and is already wired into the claude argv build —
  zero new templates, no `.git/info/exclude` plumbing, no SessionStart re-architecture.
- It is unit-testable in the DEFAULT build the same way `role_args` is (supervisor tests at lib.rs:972+
  assert argv contents). **Add tests asserting (and guarding the last-wins regression):**
  1. a claude **non-worker, no-role** spec's argv has EXACTLY ONE `--append-system-prompt` whose payload
     contains the nudge;
  2. a claude **non-worker, role'd** spec's argv has EXACTLY ONE `--append-system-prompt` whose payload
     contains BOTH the role persona AND the nudge (the regression guard — proves the role wasn't
     clobbered);
  3. a claude **worker** spec's argv's append payload (if any) contains the persona but NOT the nudge;
  4. a **cursor** role'd spec is unchanged (no `--append-system-prompt`).
  The existing role test (lib.rs:978) asserts a claude role spec yields a 2-elem
  `--append-system-prompt` vec with the persona LAST — under this change the persona is no longer the
  last element when a nudge follows, so **update that test** to assert the persona is CONTAINED in the
  single append payload (not that it is the terminal arg).
- Cost is ~1 short paragraph of system prompt per claude human pane — negligible, and it is the exact
  mechanism Claude Code uses to make its own `Task` tool discoverable (A-invocation §4).

> If a future slice wants the nudge on cursor too: write it into the cursor role/rule file path
> (`inject_cursor_role`, inject.rs:170) — out of scope here; claude is the honest minimal target.

---

## Ordered apply-list

1. **core/supervisor/src/lib.rs** — add the `DELEGATE_NUDGE` const + REPLACE the role block (lib.rs:612-616)
   with the single combined `--append-system-prompt` (persona + nudge) for claude — because claude's flag
   is LAST-WINS, a second flag would clobber the role persona (P1.8 ★). Add the 4 argv tests AND update
   the existing role test (lib.rs:978: persona is no longer the terminal arg — assert it's CONTAINED in
   the one append payload). *Independent of the app crate; land/verify first.*
2. **app/src-tauri/src/lib.rs** — add `delegate_gate_status` (P1.7 read-side / §0 spine).
3. **app/src-tauri/src/lib.rs** — add `delegate` command (P1.5) WITH the `allow_mutations` re-check (★).
4. **app/src-tauri/src/lib.rs** — add `delegate_stop` command (P1.6).
5. **app/src-tauri/src/lib.rs** — add `delegate_set_autonomy` (P1.7) and, if shipping it this slice,
   `set_allow_mutations` (otherwise defer per the minimal-alternative note).
6. **app/src-tauri/src/lib.rs** — register all new commands in `generate_handler!` (lib.rs:4958-5000),
   AFTER `mcp_http_reveal_token` (none are `#[cfg(unix)]`, so place them OUTSIDE that cfg cluster):
   ```rust
            mcp_http_reveal_token,
            // Phase-16 delegation UI (P1). Always compiled; the frontend gates visibility on
            // delegate_gate_status().delegate_live. socket_delegate self-refuses with
            // DELEGATE_UNAVAILABLE in a default build.
            delegate_gate_status,
            delegate,
            delegate_stop,
            delegate_set_autonomy,
            set_allow_mutations            // omit if deferring per P1.7 minimal-alternative
   ```
   (Note the trailing comma added to `mcp_http_reveal_token` — it is currently the last entry with no
   comma, lib.rs:4999.)
7. Frontend (companion plan): wire the Delegate button/modal (`invoke("delegate", {parentId: activeId,
   goal, maxWorkers})`), the "Stop all workers" button (`invoke("delegate_stop")`), and the arming UI
   (`delegate_gate_status` to read; `delegate_set_autonomy` to arm; honest no-"sandbox" copy; hide the
   arming action when `delegate_live == false`).

## Verify commands

```bash
# Rust — DEFAULT build (delegate-live OFF): the new commands compile + the gated body stays refusing.
cargo check --manifest-path app/src-tauri/Cargo.toml
# Rust — LIVE build: the controller + the command's live path compile together.
cargo check --manifest-path app/src-tauri/Cargo.toml --features delegate-live
# Supervisor unit tests (the P1.8 nudge test runs in the DEFAULT build — no app, no PTY).
# Package is named `supervisor` (core/supervisor/Cargo.toml:2), NOT agent-teams-supervisor.
cargo test -p supervisor
# Core gate/precheck tests still green (no McpConfig/socket contract drift).
# Package is `agent-teams-core` (core/mcp/Cargo.toml:2); the app aliases it as agent_teams_core.
cargo test -p agent-teams-core
# Full app-crate test pass (delegate_precheck order test lib.rs:6511 etc.).
cargo test --manifest-path app/src-tauri/Cargo.toml
cargo test --manifest-path app/src-tauri/Cargo.toml --features delegate-live

# Frontend (companion plan; listed so the backend PR's CI mirror is complete):
node --check app/src/main.js
npx vitest run            # if the JS unit suite is wired for the delegate modal
```

*Crate names verified against the workspace: app package = `app`, core/mcp package = `agent-teams-core`
(lib `agent_teams_core`), core/supervisor package = `supervisor`. The `--manifest-path app/src-tauri/Cargo.toml`
forms are unambiguous regardless.*
