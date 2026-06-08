# Delegation UX — P0 BACKEND implementation plan (P0.1, P0.2, P0.4)

Surgical Rust-only plan for the three backend P0 changes from `SYNTHESIS.md` §P0. Every
snippet is grounded in the canonical tree (NOT `.agent-teams-worktrees/*`). The frontend
work (P0.2 completion *card*, P0.3 clickable-result listener) is OUT of scope here — this
doc lands ONLY the Rust side: the verdict-bearing digest (P0.1), the run-level emit (P0.2),
and the `parent_id` drop + env auto-fill (P0.4).

**Files touched:**
- `app/src-tauri/src/lib.rs` — P0.1 (digest), P0.2 (emit), and the return-type rethread.
- `agent-teams-mcp/src/phase_b/mutations.rs` — P0.4 (drop field + adjust builder sig).
- `agent-teams-mcp/src/main.rs` — P0.4 (read `$AGENT_TEAMS_PANE_ID`, hard-error if absent).

**Gating ground truth (verified):**
- `Emitter` is already in scope: `app/src-tauri/src/lib.rs:34` → `use tauri::{Emitter, Manager};`.
- `BridgeVerdict` / `bridge_verdict` / `route_synthesis` are **NOT** behind `cfg(delegate-live)`
  (Bridge shares them — `lib.rs:1737`, `:1768`, `:1966`). So a gated `delegate_synthesize`
  may freely return `BridgeVerdict`; the type is always compiled.
- `delegate_controller` (`:3580`), `delegate_synthesize` (`:3735`), `spawn_headless_worker`
  (`:3386`), `retire_headless_worker` (`:3491`) are all `#[cfg(feature = "delegate-live")]`.
  Everything in P0.1 and P0.2 lives INSIDE those functions → stays gated by construction.
  **No new code is added to the default build by P0.1/P0.2.**
- The `team_delegate` `#[tool]` method lives in the `#[cfg(feature = "phase-b-mutations")]`
  impl block (`agent-teams-mcp/src/main.rs:248-250`), so the P0.4 verify uses that feature.

---

## P0.1 — Verdict in the digest + stop hard-coding `final.md`

### The defect
`delegate_synthesize` (`lib.rs:3735`) computes the verdict at `:3783`
(`let verdict = bridge_verdict(test_outcome.verdict, &truth);`) and the written path at `:3811`
(`route_synthesis` returns `final.md` on Pass / `final.HELD.md` on Hold|Reject) — but it
**returns only the `PathBuf`** (`-> Result<PathBuf, String>`). The controller's digest
(`say_back` at `lib.rs:3716`) is therefore **byte-identical** for Pass vs Hold:
`"[delegate] N worker(s) done — synthesized doc: <path>"`. The verdict word — the most
trust-relevant fact the feature produces — never reaches the human or the parent agent.

### The fix
Thread the **already-computed** verdict out of `delegate_synthesize` alongside the path, then
name BOTH the verdict and the REAL path in the digest. Do NOT recompute `bridge_verdict` — it
is computed once at `:3783`; returning it is free and keeps the single-source gate.

#### Edit 1a — change `delegate_synthesize`'s return type and tail

`app/src-tauri/src/lib.rs:3733-3735` (signature + doc tail):

CURRENT:
```rust
/// the security-critical ground-truth logic cannot drift between the two callers. Returns the
/// WRITTEN path (`final.md` on Pass, `final.HELD.md` on Hold/Reject — digest whatever returns).
#[cfg(feature = "delegate-live")]
fn delegate_synthesize(state: &AppState, dirp: &Path, goal: &str) -> Result<PathBuf, String> {
```

PROPOSED:
```rust
/// the security-critical ground-truth logic cannot drift between the two callers. Returns the
/// deterministic `BridgeVerdict` (computed once, here — never recomputed by the caller) PAIRED
/// with the WRITTEN path (`final.md` on Pass, `final.HELD.md` on Hold/Reject) so the controller
/// can name the verdict in its digest AND in the run-level completion event.
#[cfg(feature = "delegate-live")]
fn delegate_synthesize(
    state: &AppState,
    dirp: &Path,
    goal: &str,
) -> Result<(BridgeVerdict, PathBuf), String> {
```

`app/src-tauri/src/lib.rs:3815-3816` (the final two statements of the fn body):

CURRENT:
```rust
    std::fs::write(&write_path, &body).map_err(|e| e.to_string())?;
    Ok(write_path)
}
```

PROPOSED:
```rust
    std::fs::write(&write_path, &body).map_err(|e| e.to_string())?;
    Ok((verdict, write_path))
}
```

`verdict` is already bound at `:3783` and is `Copy` (`#[derive(Clone, Copy, …)]` at `:1737`),
so returning it after the `route_synthesis(verdict, …)` borrow at `:3811` is fine.

#### Edit 1b — verdict-bearing digest at the controller call site

`app/src-tauri/src/lib.rs:3715-3722` (the `match delegate_synthesize(...)` in `delegate_controller`):

CURRENT:
```rust
    match delegate_synthesize(app.state::<AppState>().inner(), &dirp, goal) {
        Ok(path) => say_back(&format!(
            "[delegate] {} worker(s) done — synthesized doc: {}",
            dispatched_ids.len(),
            path.to_string_lossy()
        )),
        Err(e) => say_back(&format!("[delegate] synthesis failed: {e}")),
    }
    // `_guard` drops here → kills+sweeps the workers + releases the in-flight slot.
```

PROPOSED (this block ALSO carries P0.2 — the emit; see §P0.2):
```rust
    match delegate_synthesize(app.state::<AppState>().inner(), &dirp, goal) {
        Ok((verdict, path)) => {
            // Human/agent-legible verdict WORD + the REAL path (final.md on Pass,
            // final.HELD.md on Hold/Reject) — never the old byte-identical Pass-vs-Hold line.
            let label = match verdict {
                BridgeVerdict::Pass => "PASS",
                BridgeVerdict::Hold => "HOLD",
                BridgeVerdict::Reject => "REJECT",
            };
            let digest = format!(
                "[delegate] {} worker(s) — {} · {}",
                dispatched_ids.len(),
                label,
                path.to_string_lossy()
            );
            // P0.2: run-level completion event (verdict computed ONCE in delegate_synthesize).
            let _ = app.emit(
                "delegate-run-result",
                serde_json::json!({
                    "run_id": run_id,
                    "verdict": verdict.as_str(),
                    "path": path.to_string_lossy(),
                    "digest": digest,
                }),
            );
            say_back(&digest);
        }
        Err(e) => say_back(&format!("[delegate] synthesis failed: {e}")),
    }
    // `_guard` drops here → kills+sweeps the workers + releases the in-flight slot.
```

**Format-string rationale:**
- Pass → `"[delegate] 3 worker(s) — PASS · /…/bridge/<run>/final.md"`.
- Hold → `"[delegate] 3 worker(s) — HOLD · /…/bridge/<run>/final.HELD.md"`.
- Reject → `"[delegate] 3 worker(s) — REJECT · /…/bridge/<run>/final.HELD.md"`.

The `·` (U+00B7 MIDDLE DOT) survives `normalize_input` (`lib.rs:2906`): that filter rejects
only interior newlines and `char::is_control()` — `·` is punctuation, not a control char, so
`say_back` (`:3602`, which calls `normalize_input`) passes it through to the parent PTY
unchanged. It also matches the separator the SYNTHESIS doc proposes (§5). If a future reviewer
prefers ASCII, swap `·` for ` - ` — purely cosmetic, no behavioral effect.

**Why an inline `label` instead of a method:** the uppercase digest label is built inline (a
local `match`) rather than as a `BridgeVerdict` method, to avoid adding an always-compiled
method whose only caller is gated code (would trip `dead_code` in the default build). The
event payload reuses the EXISTING `BridgeVerdict::as_str()` (`:1746`, returns lowercase
`"pass"`/`"hold"`/`"reject"`) for the stable wire form — that method already exists and is
used by the synthesis prompt, so it is never dead.

**Gating:** entirely inside `delegate_controller` / `delegate_synthesize`, both
`#[cfg(feature = "delegate-live")]`. Default build unchanged.

---

## P0.2 — Run-level `delegate-run-result` completion event

### Where
Inside the `Ok((verdict, path)) => { … }` arm shown in **Edit 1b** — AFTER the digest string
is built, BEFORE `say_back(&digest)`. This is the single point where the run has both its
verdict and its written path, and where the parent-pane digest is emitted, so the event and
the digest are guaranteed consistent (same `digest` string, same `path`).

### Payload (inline `json!`, matching the surrounding emit sites)
`{ run_id, verdict, path, digest }`:
- `run_id` — the run id (`&str` param of `delegate_controller`, `:3586`).
- `verdict` — `verdict.as_str()` → the STABLE lowercase wire form `"pass"|"hold"|"reject"`
  (the frontend maps this to a pill; see `BridgeVerdict::as_str` at `:1746`).
- `path` — `path.to_string_lossy()` → the REAL file (`final.md` or `final.HELD.md`), so the
  card's open-final link points at the file that actually exists (the P0.3 click target).
- `digest` — the same human line written to the pane, so the card and the pane never diverge.

### Why inline `serde_json::json!` and NOT a `#[derive(Serialize)]` struct
The task brief says "payload struct," but the three existing delegate emit sites all use inline
`serde_json::json!`:
- `lib.rs:3438` — `"delegate-worker-log"  { run_id, worker, line }`.
- `lib.rs:3480` — `"delegate-worker-status" { run_id, worker, status, repo }`.
- `lib.rs:3503` — `"delegate-worker-status" { worker, status }`.

Matching that style keeps the diff consistent AND sidesteps a real gating hazard: a dedicated
`#[derive(Serialize)] struct DelegateRunResult { … }` placed at module scope would be
`dead_code` in the default build (only gated code constructs it). Keeping the literal inside
the already-gated controller avoids needing to `#[cfg(feature = "delegate-live")]` a standalone
struct just to silence the warning. (If a struct is later wanted for the frontend contract, it
must itself be `#[cfg(feature = "delegate-live")]`.)

### Emitter in scope — confirmed
`app.emit(…)` resolves via `use tauri::{Emitter, Manager};` at `lib.rs:34` (the same import the
existing `app.emit`/`app2.emit` delegate sites rely on). No new `use` needed.

### Emit on `Ok` ONLY — including Hold/Reject
Hold and Reject return `Ok((verdict, path))` with a `final.HELD.md` path — those are exactly the
cases the completion card exists to surface, so the event MUST fire for them. The `Err(e)` arm
is a true synthesis FAILURE (no verdict was produced — e.g. empty doc, bad envelope); it keeps
its existing `say_back("[delegate] synthesis failed: …")` and emits NO `delegate-run-result`
(there is no verdict to report). The frontend completion listener is harmless in the default
build because the gated event never fires there.

**Gating:** the emit is inside `delegate_controller` (`#[cfg(feature = "delegate-live")]`).
Default build unchanged.

---

## P0.4 — Drop `parent_id` from `team_delegate`; auto-fill from `$AGENT_TEAMS_PANE_ID`

### The defect
`DelegateArgs` (`agent-teams-mcp/src/phase_b/mutations.rs:194-207`) forces `parent_id: String`
REQUIRED. `team_delegate` is the only caller-stamped tool still hand-passing the pane's own id
— the #1 error is an agent typo-ing its own id → silent `UNKNOWN_WORKSPACE` app-side
(`lib.rs:3258-3259`, "parent_id is not a live workspace"). Every other pane-scoped tool
auto-fills from `$AGENT_TEAMS_PANE_ID` (supervisor-injected at spawn).

### Precedent (quoted verbatim) — and why delegate DIVERGES from it
`agent-teams-mcp/src/memory.rs:113-117`:
```rust
fn writer_id() -> Option<String> {
    std::env::var("AGENT_TEAMS_PANE_ID")
        .ok()
        .filter(|s| !s.is_empty())
}
```
`agent-teams-mcp/src/task.rs:118-124`:
```rust
fn pane_actor() -> Actor {
    actor_from(
        std::env::var("AGENT_TEAMS_PANE_ID")
            .ok()
            .filter(|s| !s.is_empty()),
    )
}
```
Both precedents **tolerate** absence — `writer_id` returns `None` (store no provenance),
`pane_actor` maps to the `"unknown"` sentinel. **Delegate cannot tolerate it**: with no parent
pane there is nowhere to fan results in, so an absent/empty `$AGENT_TEAMS_PANE_ID` must be a
HARD, structured error (not a silent `None`/sentinel that would later surface as a confusing
`UNKNOWN_WORKSPACE` from the socket layer). So we mirror the env *read* exactly
(`.ok().filter(|s| !s.is_empty())`) but branch to `ErrorData::invalid_params` on `None` —
matching memory.rs's tool-layer rejection idiom (`memory.rs:124`, `:160`).

### Edit 4a — drop the field from `DelegateArgs`

`agent-teams-mcp/src/phase_b/mutations.rs:188-207`:

CURRENT:
```rust
/// Args for `team_delegate` (autonomous workers MVP, depth-1). The calling agent
/// supplies its OWN pane id as `parent_id` (it knows it from its session env) — the
/// sidecar does not guess, so the delegation boundary stays honest. `max_workers`
/// (default 3) is clamped app-side to the fairness budget (`cap-1`); `depth` (default
/// 1) is rejected app-side if >1 (no recursion in the MVP).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DelegateArgs {
    /// The CALLER's own workspace/pane id — results fan in here as one line.
    pub parent_id: String,
    /// The goal the invisible workers should autonomously pursue.
    pub goal: String,
    /// Number of invisible PTY workers to spawn (optional, default 3). Clamped
    /// app-side to `min(this, max_concurrent-1, 3)` so a human slot is always reserved.
    #[serde(default)]
    pub max_workers: Option<u32>,
    /// Delegation depth (optional, default 1). The MVP rejects depth>1 (no recursion).
    #[serde(default)]
    pub depth: Option<u32>,
}
```

PROPOSED:
```rust
/// Args for `team_delegate` (autonomous workers MVP, depth-1). The caller's own pane id
/// is NO LONGER an arg — the tool layer auto-fills it from `$AGENT_TEAMS_PANE_ID`
/// (supervisor-injected at spawn, the established `memory.rs`/`task.rs` pattern), so the
/// minimal call is `team_delegate{goal}` and an agent can no longer typo its own id into
/// a silent `UNKNOWN_WORKSPACE`. `max_workers` (default 3) is clamped app-side to the
/// fairness budget (`cap-1`); `depth` (default 1) is rejected app-side if >1 (no recursion).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DelegateArgs {
    /// The goal the invisible workers should autonomously pursue.
    pub goal: String,
    /// Number of invisible PTY workers to spawn (optional, default 3). Clamped
    /// app-side to `min(this, max_concurrent-1, 3)` so a human slot is always reserved.
    #[serde(default)]
    pub max_workers: Option<u32>,
    /// Delegation depth (optional, default 1). The MVP rejects depth>1 (no recursion).
    #[serde(default)]
    pub depth: Option<u32>,
}
```

### Edit 4b — adjust the (no-live-callers) request-builder so the crate still compiles

`mutations::team_delegate` (`mutations.rs:273-281`) reads `args.parent_id`, which no longer
exists. It has **no live callers** (verified: `grep -rn "mutations::team_delegate\|::team_delegate("`
across `agent-teams-mcp/src/` returns nothing but the `fn` definition; the live path is the
inline `#[tool]` method in `main.rs`). Keep it as a pure request-builder by taking `parent_id`
as an explicit param.

`agent-teams-mcp/src/phase_b/mutations.rs:266-281`:

CURRENT:
```rust
/// `team_delegate` (autonomous workers MVP). Dials [`SocketRequest::Delegate`]
/// `{parent_id,goal,max_workers,depth}`; the app's `socket_delegate` controller spawns
/// invisible PTY workers, fans their results in, and writes ONE line back to
/// `parent_id` — the socket reply is a FAST ack carrying `{run_id,workers}` (the real
/// work runs detached app-side), so this dials via the per-op timeout like the other
/// router ops. App-side double-gated: `allow_mutations` AND `autonomy_ceiling>=1`;
/// depth>1 ⇒ DEPTH_EXCEEDED. Defaults: `max_workers`=3, `depth`=1.
pub fn team_delegate(socket_path: &Path, args: DelegateArgs) -> Result<RouterAck, MutationError> {
    let req = SocketRequest::Delegate {
        parent_id: args.parent_id,
        goal: args.goal,
        max_workers: args.max_workers.unwrap_or(agent_teams_core::DELEGATE_MAX_WORKERS),
        depth: args.depth.unwrap_or(1),
    };
    map_router_reply(socket::dial_op(socket_path, &req))
}
```

PROPOSED:
```rust
/// `team_delegate` (autonomous workers MVP). Dials [`SocketRequest::Delegate`]
/// `{parent_id,goal,max_workers,depth}`; the app's `socket_delegate` controller spawns
/// invisible PTY workers, fans their results in, and writes ONE line back to
/// `parent_id` — the socket reply is a FAST ack carrying `{run_id,workers}` (the real
/// work runs detached app-side), so this dials via the per-op timeout like the other
/// router ops. App-side double-gated: `allow_mutations` AND `autonomy_ceiling>=1`;
/// depth>1 ⇒ DEPTH_EXCEEDED. Defaults: `max_workers`=3, `depth`=1. `parent_id` is now
/// resolved by the tool layer (`$AGENT_TEAMS_PANE_ID`) and passed in, not carried on args.
pub fn team_delegate(
    socket_path: &Path,
    parent_id: String,
    args: DelegateArgs,
) -> Result<RouterAck, MutationError> {
    let req = SocketRequest::Delegate {
        parent_id,
        goal: args.goal,
        max_workers: args.max_workers.unwrap_or(agent_teams_core::DELEGATE_MAX_WORKERS),
        depth: args.depth.unwrap_or(1),
    };
    map_router_reply(socket::dial_op(socket_path, &req))
}
```

> NOTE: `SocketRequest::Delegate` (`core/mcp/src/lib.rs:321`) keeps its `parent_id: String`
> field UNCHANGED — the socket wire contract and the app-side `socket_delegate` handler
> (`lib.rs:3222`, `:3280`) are untouched. The only change is WHERE the id comes from.

### Edit 4c — read the env var + hard-error in the live `#[tool]` path (`main.rs`)

`agent-teams-mcp/src/main.rs:371-382` (the `#[tool] team_delegate` method — this is the LIVE
path; it currently constructs `SocketRequest::Delegate` inline from `args.parent_id`):

CURRENT:
```rust
    async fn team_delegate(
        &self,
        Parameters(args): Parameters<phase_b::mutations::DelegateArgs>,
    ) -> Result<Json<phase_b::mutations::RouterAck>, ErrorData> {
        self.run_router_op(phase_b::socket::SocketRequest::Delegate {
            parent_id: args.parent_id,
            goal: args.goal,
            max_workers: args.max_workers.unwrap_or(agent_teams_core::DELEGATE_MAX_WORKERS),
            depth: args.depth.unwrap_or(1),
        })
        .await
    }
```

PROPOSED:
```rust
    async fn team_delegate(
        &self,
        Parameters(args): Parameters<phase_b::mutations::DelegateArgs>,
    ) -> Result<Json<phase_b::mutations::RouterAck>, ErrorData> {
        // Auto-fill the caller's pane id from `$AGENT_TEAMS_PANE_ID` (supervisor-injected at
        // spawn — the established memory.rs/task.rs pattern). UNLIKE those tolerant readers,
        // delegation has nowhere to fan results in without a parent pane, so an absent/empty
        // var is a HARD, structured rejection rather than a silent fallback.
        let parent_id = std::env::var("AGENT_TEAMS_PANE_ID")
            .ok()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ErrorData::invalid_params(
                    "team_delegate must run inside an Agent Teams pane \
                     ($AGENT_TEAMS_PANE_ID is unset) — it has no parent to fan results into"
                        .to_string(),
                    None,
                )
            })?;
        self.run_router_op(phase_b::socket::SocketRequest::Delegate {
            parent_id,
            goal: args.goal,
            max_workers: args.max_workers.unwrap_or(agent_teams_core::DELEGATE_MAX_WORKERS),
            depth: args.depth.unwrap_or(1),
        })
        .await
    }
```

`ErrorData::invalid_params(..)` is already the rejection idiom in this crate
(`memory.rs:124`, `:160`, `:263`) and `ErrorData` is already imported in `main.rs:39`. The
description string of the `#[tool]` (`main.rs:359-369`) should also drop the `parent_id is your
own pane id (you supply it).` sentence so the advertised schema matches; that is a doc-only edit
inside the same attribute (no behavioral effect) and can ride with Edit 4c.

### Test sweep (no canonical-tree breakage)
`grep -rn "DelegateArgs {" agent-teams-mcp/src/` returns ONLY the struct definition
(`mutations.rs:195`) — there is NO `#[cfg(test)]` literal in the canonical tree constructing
`DelegateArgs { parent_id, .. }`, so dropping the field breaks no test. (The many
`.agent-teams-worktrees/*/…/mutations.rs` hits are detached worktrees, NOT part of this crate's
build — ignore them.)

**Gating:** the `team_delegate` `#[tool]` method sits in the
`#[cfg(feature = "phase-b-mutations")]` impl block (`main.rs:248-250`); `DelegateArgs` /
`mutations::team_delegate` compile under that same feature. No new gating; no default-build
behavior added (the MCP default build does not enable `phase-b-mutations`).

---

## Apply order (by dependency — P0.2 needs P0.1's verdict; P0.4 is independent)

P0.4 spans two crates plus a doc-string trim, so "smallest diff" is ambiguous — sequence by
dependency instead:

1. **P0.1 — Edit 1a** (`lib.rs:3733-3735` sig + `:3815-3816` tail): change
   `delegate_synthesize` to return `(BridgeVerdict, PathBuf)`. Smallest self-contained change;
   makes the verdict available.
2. **P0.1 + P0.2 — Edit 1b** (`lib.rs:3715-3722`): the new `Ok((verdict, path))` arm — builds
   the verdict-bearing digest AND emits `delegate-run-result`. (P0.2 cannot land before P0.1
   because it consumes the returned `verdict`.)
3. **P0.4 — Edit 4a** (`mutations.rs:188-207`): drop `parent_id` from `DelegateArgs`.
4. **P0.4 — Edit 4b** (`mutations.rs:266-281`): give `mutations::team_delegate` a `parent_id`
   param so the crate still compiles.
5. **P0.4 — Edit 4c** (`main.rs:371-382` + the `:359-369` description trim): read
   `$AGENT_TEAMS_PANE_ID`, hard-error if absent, pass it through.

---

## Verify (trust the cargo EXIT CODE, not stdout — rtk eats `cargo test` result lines)

```bash
# (A) DEFAULT app build — proves P0.1/P0.2 stay gated OUT (THE core constraint).
cargo check --manifest-path /Users/jeffrymilan/Personal/agent-teams/app/src-tauri/Cargo.toml

# (B) delegate-live build — proves the P0.1 return-type rethread + P0.2 emit compile ACTIVE.
cargo check --manifest-path /Users/jeffrymilan/Personal/agent-teams/app/src-tauri/Cargo.toml \
  --features delegate-live

# (C) MCP crate with the feature gating the team_delegate tool — proves P0.4
#     (dropped field + env auto-fill + builder sig) compiles and no test literal broke.
cargo check -p agent-teams-mcp --features phase-b-mutations --manifest-path \
  /Users/jeffrymilan/Personal/agent-teams/Cargo.toml

# Optional: run the MCP unit tests under that feature to confirm the sweep is clean.
cargo test -p agent-teams-mcp --features phase-b-mutations --manifest-path \
  /Users/jeffrymilan/Personal/agent-teams/Cargo.toml
```

Check each with `echo "exit=$?"` immediately after; a non-zero exit is the only authoritative
failure signal (the rtk hook is known to scramble cargo's printed result lines).

---

## What this plan deliberately does NOT touch
- **P0.3** (the `#[tauri::command]` to open `final.md` / `final.HELD.md`) — separate, can be
  always-compiled; not part of this backend doc per the task split.
- **Frontend** — the P0.2 completion *card* + the P0.3 click wiring + the `main.js:3403`
  hardcoded-`final.md` fix live in `app/src/main.js`; this doc is Rust-only. The new
  `delegate-run-result` event is the contract the card will consume (`{run_id, verdict, path,
  digest}`).
- **`SocketRequest::Delegate`** wire shape (`core/mcp/src/lib.rs:321`) and the app-side
  `socket_delegate` gate/handler (`lib.rs:3222`/`:3280`) — unchanged; P0.4 only moves where
  `parent_id` is sourced.
