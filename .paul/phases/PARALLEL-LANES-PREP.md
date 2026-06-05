# Parallel-Harness Lane Prep — Phase 08/09 remaining work

**Source:** workflow `parallel-lanes-prep` (5 agents — 3 lane drafters + source pre-check + adversarial disjointness audit), grounded in the actual codebase 2026-06-05.
**Verdict:** disjoint = **TRUE**, modulo the Lane 1 ∩ Lane 3 Cargo collision (pre-seed below).

---

## TL;DR — what to dispatch

| Lane | Branch | Files | Decision needed? | Dispatch now? |
|------|--------|-------|------------------|---------------|
| **1 — daemon-core** | `agent-teams/daemon-core` | NEW `core/daemon/*` (+1 line in root Cargo.toml) | No (launch-agnostic; plist/fork wiring stubbed `todo!()`) | ✅ YES |
| **2 — frontend-surfaces** | `agent-teams/frontend-surfaces` | `app/src-tauri/src/lib.rs`, `app/src/main.js`, `app/src/styles.css` | No | ✅ YES |
| **3 — task-model** | `agent-teams/task-model` | NEW `core/task/*` (+1 line in root Cargo.toml) | **option-b only** | ⛔ gate on D46=option-b |
| **4 — ring-buffer** | `agent-teams/ring-buffer` | NEW `core/ringbuf/*` (+1 line in root Cargo.toml) | No (invariant buffer; delta/subscription API stubbed) | ✅ YES |

- **option-a (alt-view MVP):** run **Lane 1 + Lane 2 + Lane 4**. Lanes 1 & 4 both add a member to root Cargo.toml → pre-seed (or one is the sole Cargo toucher if you skip the other).
- **option-b (full Task-gated arc):** add **Lane 3**. Lanes 1 + 3 + 4 all edit root `Cargo.toml` members + regen `Cargo.lock` → **do the pre-seed** (below) or fan-in flag-and-skips them and breaks the workspace.

| **5 — ranking-invariants** | `agent-teams/ranking-tests` | `core/state-adapter/src/lib.rs` (new `#[cfg(test)]` mod) | No | ✅ test-only, zero Cargo touch |
| **6 — security-fuzz** | `agent-teams/validator-fuzz` | `core/mcp/src/lib.rs` (append to existing `mod tests`@614) | No | ✅ test-only, zero Cargo touch |

**Ceiling note:** Lanes 1–4 are the new-capability lanes; Lanes 5–6 are SSOT test-hardening (the one honest fill beyond 4). Lane 5 = invariant/fuzz tests for the ranking + state machine (`rank`/`needs_human`/`normalize`); Lane 6 = security-property fuzz for the auth validators (constant-time bearer compare + anti-rebinding Origin/Host allowlist). Both add only `#[cfg(test)]` code to crates no other lane edits → disjoint. **Beyond 6 there is no clean parallelism** — CI is proven by running it not writing YAML; the sidecar HTTP dial's security property IS the deliverable (author it in the security pass, not blind). Idle harnesses past 6 is correct, not waste.

The two open decisions (launchd-vs-double-fork for daemon, option-a-vs-b for surfaces) do **not** block these lanes — Lane 1 stubs the launch surface; Lane 3 is the only one that needs option-b.

---

## Dispatch protocol (per lane = separate harness, own worktree)

1. Each lane runs in its OWN git worktree on its OWN branch (above) off the **same base commit** (current main `81a24b8`, or the pre-seed commit if option-b).
2. The harness builds only its owned files. Boundaries in each packet are HARD — a lane that edits outside its set corrupts the run.
3. On completion each lane commits its work (`git add -A && git commit -m 'lane:<name>'`) so the integrator can read it as a real commit.
4. Verify per lane: the packet names the exact `cargo test`/build command. **App crate is a workspace `exclude` → Lane 2 must use `cargo test --manifest-path app/src-tauri/Cargo.toml`, NOT `-p app`.**
5. GUI-verify (the alt-view board behaves, the diff viewer renders) is **yours** — Tauri can't be driven headlessly.

---

## PRE-SEED (option-b only — neutralizes the one collision)

If running Lane 3, before fanning out make ONE prerequisite commit on the shared base:

1. Create minimal **stub** crates so the workspace compiles with the members present:
   - `core/daemon/Cargo.toml` + `core/daemon/src/lib.rs` (empty `//! stub`)
   - `core/task/Cargo.toml` + `core/task/src/lib.rs` (empty `//! stub`)
2. Add BOTH `"core/daemon"` and `"core/task"` to `[workspace].members` in root `Cargo.toml` (+ both roster comment lines).
3. Run `cargo build` at root ONCE to regenerate `Cargo.lock` with both members.
4. Commit. **Branch all three lanes from THIS commit.**

Now each crate-lane only edits files *inside* its own crate dir (the stub it fills in) — root `Cargo.toml`/`Cargo.lock` are identical across all lane worktrees → nothing for the fan-in to collide on. (Without pre-seed: at fan-in manually union members to `["core/state-adapter","core/supervisor","core/mcp","agent-teams-mcp","core/daemon","core/task"]` and `cargo build` once to regen the lock — the auto fan-in will NOT do this.)

Under **option-a**, skip the pre-seed entirely — Lane 1 adds its own single member line, no other lane touches root Cargo.toml.

---

## Cleared by the audit (non-collisions, do not re-introduce as rules)

- `invoke_handler` macro (lib.rs:3368): only Lane 2 edits it (Lanes 1+3 defer all `#[tauri::command]` wiring). No 3-way collision.
- `app/src-tauri/Cargo.lock` + `Cargo.toml [dependencies]`: untouched (app consumes neither new crate this run).
- `README.md` crate table: doesn't track core crates by precedent — neither lane edits it.
- `scripts/install-app.sh` + `*.plist`: correctly in Lane 1's `excluded_files` only (launch wiring deferred).
- **No CI exists** (`.github/` absent) — zero CI files to touch for a new crate.

---

# LANE 1 — daemon-core  (branch `agent-teams/daemon-core`)

Domain: Rust systems / process-lifecycle skeleton (new crate, pure decision logic + trait surfaces, no PTY/socket I/O).

```
YOU ARE BUILDING ONLY a new `core/daemon` crate in the repo at /Users/jeffrymilan/Personal/agent-teams, on your own git worktree/branch `agent-teams/daemon-core`. This is the LAUNCH-AGNOSTIC skeleton of Phase 08 Sub-build 1 (the detached daemon that will eventually own the PTY-backed agent sessions). You are building the lifecycle DECISION LOGIC and the trait/placeholder SURFACES only — NO PTY ownership migration, NO socket server, NO streaming. Those are later sub-builds and are OUT of scope (see DEFERRED).

=== CONTEXT YOU CAN TRUST (already verified against the codebase; do not re-derive) ===
- The design PLAN is `.paul/phases/08-daemon/08-01-PLAN.md`. Read its <hard_problems> #2 (idle-shutdown), #5 (state_root wipe ownership), #7 (ring buffer), AC-4, and the "Sub-build 1" task for full intent. Key facts:
  - "Idle = ZERO LIVE PANES, NOT 'no GUI attached'." Quitting the GUI while an agent runs must NOT shut the daemon down. This is the core of AC-4 and your idle function.
  - The daemon-launch mechanism (launchd socket-activation vs self-detaching double-fork) is a BLOCKING decision checkpoint that is NOT yet resolved. It shapes ONLY the socket-init trait surface, not the lifecycle logic — which is exactly why you build the trait with both impls' socket-init bodies as `todo!()` and document the gate.
- Sibling-of-state_root path convention (you MUST mirror, NOT reinvent): `core/mcp/src/lib.rs` defines `registry_path(state_root) -> Option<PathBuf>` as `state_root.parent().map(|parent| parent.join(LIVE_REGISTRY_FILE))`, where `LIVE_REGISTRY_FILE = "agent-teams-live.json"`. Its test `registry_path_is_sibling_of_state_root` asserts `registry_path("/var/app/agent-teams") == Some("/var/app/agent-teams-live.json")` and `registry_path("/") == None`. The app-side helper `sibling_of_state_root` in `app/src-tauri/src/lib.rs:2774` follows the same `<parent>/<name>-<suffix>` shape. Existing siblings already in use: `agent-teams-live.json`, `agent-teams-mcp.sock`, `mcp-config.json`, `agent-teams-mcp-http.token`, `agent-teams-mcp-http.port`. Your NEW daemon run-state file must NOT collide — use `agent-teams-daemon.json`.
- `core/mcp` is the crate `agent-teams-core` (package name `agent-teams-core`, lib name `agent_teams_core`, located at `core/mcp/`). It already exposes `socket_path(state_root) -> Option<PathBuf>`, `registry_path`, and the serde types `LiveRegistry` / `LiveWorkspace`. You will REUSE these (see SSOT rule below) rather than redefining them.

=== SSOT RULE (the highest-risk item — read carefully) ===
- Add a Cargo PATH-DEPENDENCY on `agent-teams-core = { path = "../mcp" }` in your `core/daemon/Cargo.toml`. Adding this dependency is NOT "editing core/mcp" — you do NOT touch any file under `core/mcp/`. The exclusion forbids editing core/mcp source; it does NOT forbid depending on it. DO NOT dodge the dependency by copy-pasting or redefining `socket_path`/`registry_path`/`LiveRegistry`/`LiveWorkspace` — that silently violates the path SSOT the PLAN mandates ("the daemon adopts the SSOT; it does not invent a new location").
- Wherever your code references the mutation socket path (only the double-fork launch stub's doc/comment + an unimplemented body), refer to `agent_teams_core::socket_path(state_root)`. Do not hardcode the socket filename.
- The ONLY NEW path code you write is the daemon-run-state sibling helper (item 2). Mirror `registry_path`'s exact mechanic: a `pub const DAEMON_RUNSTATE_FILE: &str = "agent-teams-daemon.json";` and `pub fn daemon_runstate_path(state_root: &Path) -> Option<PathBuf> { state_root.parent().map(|p| p.join(DAEMON_RUNSTATE_FILE)) }`.

=== EXACT FILE LAYOUT under core/daemon/ ===
- `Cargo.toml` — package `name = "agent-teams-daemon"`, version `0.1.0`, edition `2021`. `[lib] name = "agent_teams_daemon"`, `path = "src/lib.rs"`. Add a `[[bin]] name = "agent-teams-daemon"`, `path = "src/main.rs"`. Dependencies: `agent-teams-core = { path = "../mcp" }`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"` (mirrors core/mcp's deps; needed for the run-state round-trip test). Add a short header comment explaining this is the Phase 08 Sub-build 1 launch-agnostic skeleton.
- `src/lib.rs` — crate root. `pub mod lifecycle; pub mod runstate; pub mod launch; pub mod sups;` plus a crate-level `//!` doc that states: this is the daemon DECISION-LOGIC + SURFACE skeleton; it owns NO PTY and NO socket; the launch mechanism is a blocking decision checkpoint so the socket-init surface is a deliberate stub; PTY/sups migration + socket inversion + streaming are later sub-builds.
- `src/main.rs` — a thin bin. `fn main()` is the decision-gated stub: it must NOT run a real daemon. Print/`eprintln!` a one-line message that the launch mechanism is unresolved (launchd-vs-double-fork checkpoint, see PLAN) and exit. Do NOT call any `todo!()` path. This bin exists only so the crate has a binary target and stays coherent; keep it ~10 lines.
- `src/lifecycle.rs` — the PURE idle-shutdown decision (item 1).
- `src/runstate.rs` — the sibling path helper + serde run-state struct (item 2).
- `src/launch.rs` — the `LaunchMechanism` trait + two stub impls (item 3).
- `src/sups.rs` — the empty `sups`-map placeholder type (item 4).

=== ITEM 1 — idle-shutdown decision (src/lifecycle.rs) — the AC-4 core ===
Write a PURE function. It must take ALL inputs as arguments — it must NOT call `Instant::now()`/`SystemTime::now()` internally, so the boundary is unit-testable with no `sleep`. Signature shape (adapt names but keep the contract):
  `pub fn idle_shutdown_decision(live_panes: usize, elapsed_idle: Duration, grace: Duration, gui_attached: bool) -> ShutdownDecision`
with `pub enum ShutdownDecision { HoldOpen, Shutdown }` (derive Debug, Clone, Copy, PartialEq, Eq).
Rules (this is AC-4 verbatim intent):
  - If `live_panes >= 1` => `HoldOpen`, ALWAYS, regardless of `gui_attached` and regardless of `elapsed_idle`. (Survive-app-quit-while-agents-run.)
  - Else (`live_panes == 0`): `Shutdown` iff `elapsed_idle >= grace`, otherwise `HoldOpen`.
  - `gui_attached` is a parameter that exists ONLY to prove it is NOT a shutdown trigger. It must never flip the decision when a pane is live, and (per the PLAN) it does not gate shutdown at all — idle keys on live-pane count only. Document this in a `//!`/doc comment so a reviewer sees the "idle = zero live panes, NOT no-GUI" invariant.
Tests in this module: `live_panes_block_shutdown_regardless_of_gui`, `zero_panes_after_grace_shuts_down`, `zero_panes_within_grace_holds`, `gui_attached_is_ignored_when_a_pane_is_live`. Test the boundary precisely: `elapsed == grace` => Shutdown, `elapsed == grace - 1ns` (or one second under) => HoldOpen.

=== ITEM 2 — daemon run-state sibling path + round-trip (src/runstate.rs) ===
- `pub const DAEMON_RUNSTATE_FILE: &str = "agent-teams-daemon.json";`
- `pub fn daemon_runstate_path(state_root: &Path) -> Option<PathBuf>` mirroring `registry_path` exactly (parent().map(join)). Doc-comment it as "sibling of state_root, like agent_teams_core::registry_path; the daemon's own durable run state lives BESIDE state_root because state_root is wiped on cold start (PLAN hard-problem #5)".
- A serde-able `pub struct DaemonRunState` (derive Debug, Clone, PartialEq, Eq, Serialize, Deserialize). Minimal honest fields for a skeleton, e.g.: `pub schema: u32`, `#[serde(default, skip_serializing_if = "Option::is_none")] pub daemon_pid: Option<u32>`, `#[serde(default, skip_serializing_if = "Option::is_none")] pub updated_at: Option<u64>`. Add a `pub const DAEMON_RUNSTATE_SCHEMA: u32 = 1;`. Use `#[serde(default)]` where appropriate so unknown/missing fields are tolerated (forward-compat), mirroring `LiveRegistry`. Provide a `pub fn write_runstate(state_root, &DaemonRunState)` and `pub fn read_runstate(state_root) -> Option<DaemonRunState>` pair (model on core/mcp `live_registry_write` / `read_registry`: write serializes to the sibling path; read returns None if absent/unreadable/malformed). Do NOT do any state_root wipe here — that ownership move is a later sub-build; just write/read the run-state file.
- Tests: `daemon_runstate_path_is_sibling_of_state_root` (assert the `/var/app/agent-teams` => `/var/app/agent-teams-daemon.json` mapping AND the `/` => None case — copy the structure of core/mcp's `registry_path_is_sibling_of_state_root`); `daemon_runstate_roundtrips` (write to a per-test scratch sibling path, read back, assert_eq; then write JSON with an extra unknown field and assert it still parses). For the scratch dir, copy core/mcp's test `Scratch` pattern (core/mcp/src/lib.rs:625): a unique temp root under `std::env::temp_dir()` keyed on `std::process::id()`, state dir NESTED at `<root>/state`, clean up on Drop.

=== ITEM 3 — LaunchMechanism trait + stub impls (src/launch.rs) ===
- `pub trait LaunchMechanism` with the socket-init surface as the DELIBERATE stub. Suggested shape:
    `fn name(&self) -> &'static str;`  (MAY be implemented — returns "launchd" / "double-fork")
    `fn acquire_listener(&self, state_root: &Path) -> std::io::Result<UnixListener>;`  (the STUB — `todo!()` in both impls)
  (Use `std::os::unix::net::UnixListener`; the project is macOS-only so plain unix is fine.)
- Two zero-field unit structs implementing it:
    `pub struct LaunchdSocketActivation;` — `acquire_listener` body is `todo!("launchd owns the bind via the plist SockPathName; the daemon ACCEPTS an inherited fd post-launch — decision-gated, see 08-01-PLAN checkpoint")`. `name()` returns "launchd".
    `pub struct DoubleFork;` — `acquire_listener` body is `todo!("double-fork+setsid case: the daemon binds agent_teams_core::socket_path(state_root) itself under KeepAlive — decision-gated, see 08-01-PLAN checkpoint")`. Reference `agent_teams_core::socket_path` in the doc/comment. `name()` returns "double-fork".
- WHY THIS IS STUBBED (module-level `//!` doc, in your own words): the launchd-vs-double-fork checkpoint in 08-01-PLAN is an UNRESOLVED blocking architecture decision. It shapes ONLY this socket-acquisition surface — under launchd socket-activation, launchd does the bind+0600 and the daemon accepts an inherited fd; under double-fork the daemon binds `socket_path()` itself. The LIFECYCLE logic (idle-shutdown, run-state) is identical either way, so it is fully implemented; only this trait body is gated. Implementing a real `acquire_listener` now would prematurely pick a winner and pull in the plist/install-flow work this lane excludes.
- CRITICAL: NO test may call `acquire_listener` (it would panic on `todo!()`). You MAY write a tiny test asserting `LaunchdSocketActivation.name() == "launchd"` and `DoubleFork.name() == "double-fork"` — but never touch the stubbed method.

=== ITEM 4 — empty sups placeholder (src/sups.rs) ===
- `pub struct SupsPlaceholder { ... }` wrapping an empty map keyed by workspace id. It must hold NO real supervisor and NO fd: do NOT add a dependency on the `supervisor` crate, do NOT import `supervisor::Supervisor`. Use a placeholder value type — e.g. a zero-field `pub struct PaneHandle;` or `HashMap<String, ()>`. Provide `pub fn new() -> Self` (+ `Default`), `pub fn len(&self) -> usize`, `pub fn is_empty(&self) -> bool`, and `pub fn insert(&mut self, id: String)`.
- Document that `.len()` is the LIVE-PANE COUNT that feeds `lifecycle::idle_shutdown_decision`, and that THIS is the seam Sub-build 2 later fills with real `Supervisor`s migrated out of the GUI's `AppState.sups` — but that migration (and the bounded ring buffer replacing the unbounded output `Vec<u8>`) is OUT of scope.
- Test `empty_sups_placeholder_starts_empty_and_len_feeds_idle`: new() => len 0; feed that 0 into `idle_shutdown_decision(0, grace, grace, false)` => Shutdown; insert one id => len 1; feed 1 => HoldOpen.

=== WORKSPACE WIRING (shared file — coordinate) ===
- Add the new crate to the workspace: edit `/Users/jeffrymilan/Personal/agent-teams/Cargo.toml` and add EXACTLY the string `"core/daemon"` to the `[workspace].members` array — change NOTHING else in that file (Lane 3 also edits this file). After: members read `["core/state-adapter", "core/supervisor", "core/mcp", "agent-teams-mcp", "core/daemon"]`. Optionally add one comment line in the crate-roster block. (If a pre-seed commit already added this member, leave it — do not duplicate.)

=== ACCEPTANCE / DONE ===
- `cargo build -p agent-teams-daemon` succeeds.
- `cargo test -p agent-teams-daemon` is GREEN (no test exercises a `todo!()` body).
- `cargo clippy -p agent-teams-daemon` is clean.
- All seven named tests exist and pass.
- No file outside `core/daemon/` is modified EXCEPT the single `"core/daemon"` member added to the workspace-root `Cargo.toml`.
```

---

# LANE 2 — frontend-surfaces  (branch `agent-teams/frontend-surfaces`)

Domain: Tauri/JS frontend — read-only diff viewer + state-machine alt-view board. **Fully disjoint — zero Cargo touch, sole owner of the three app files.**

```
YOU OWN the Agent Teams app frontend for this run, on branch `agent-teams/frontend-surfaces` in your OWN worktree. You are the SOLE editor of these three files this run: `app/src-tauri/src/lib.rs`, `app/src/main.js`, `app/src/styles.css`. Do NOT touch any other file — in particular NOT `app/src/index.html` (another lane may own it; build all new UI dynamically via createElement, exactly as the existing `renderRail` / `renderWorkspaces` / `renderScheduler` do), NOT `core/mcp/src/lib.rs` or `core/state-adapter/src/lib.rs` (you reuse them, you never edit them), and NOTHING under `core/task/*` or `core/daemon/*`.

You build TWO things from the ratified 09-01 plan (`.paul/phases/09-surfaces/09-01-PLAN.md`): A) the 09-04 SLICE 1 read-only diff viewer (AC-5), and B) the 09-03 TIER A alt-view board (AC-2 / AC-3 / AC-6). Both are ADDITIVE opt-in surfaces. The ranked Queue stays the default/primary surface; ⌘⇧J stays exactly as shipped.

================================================================
PART A — READ-ONLY DIFF VIEWER (09-04 Slice 1, AC-5)
================================================================
BACKEND — new READ-ONLY #[tauri::command]s in `app/src-tauri/src/lib.rs`:
1. Resolve a pane's worktree path the SAME way the Bridge code already does at `lib.rs:1505-1517`: read `state.meta` — `Mutex<HashMap<String, Option<(PathBuf, PathBuf)>>>` where the tuple is `(git_root, worktree_root)`, keyed by the PANE id. The pane id equals the id passed to `spawn_workspace`, the key in `state.meta`, AND the `QueueRow.id` from `list_queue`. (In `main.js` a pane id is `${wsId}-p${idx}`, see `spawnPane` main.js:466-470.) For an id with `None` (no git worktree) or absent from `meta`, return a clean `Err`, never a panic. The worktree cwd is the SECOND tuple element (`.1`), NOT `.0` (git_root).
2. REUSE the existing read-only git shell-out helper `git_capture(wt: &Path, args: &[&str]) -> Option<String>` at `lib.rs:1111` (runs `git -C <wt> <args>` with `supervisor::harness_path()` on PATH). This is the SAME pattern `gather_pane_truth` (lib.rs:1127) uses for `diff --stat`. Add NO new write path; add NO new Command other than these read-only git reads + a filesystem file read.
3. Add three commands, all read-only:
   - `diff_changed_files(state, id) -> Result<Vec<...>, String>`: `git_capture(wt, &["status", "--porcelain"])` (or `&["diff", "--name-status"]`) → parse into `{path, status}` rows.
   - `diff_unified(state, id) -> Result<String, String>`: `git_capture(wt, &["diff"])` (optionally also `--cached`).
   - `diff_read_file(state, id, rel_path) -> Result<String, String>`: filesystem read of ONE changed file. NEEDS A CONTAINMENT GUARD: canonicalize `worktree_root.join(rel_path)` and verify the canonical path is still UNDER the canonical worktree root before reading. Reject (Err) any path that escapes — `../../../...`, absolute, or a symlink resolving outside. A frontend-supplied relpath is untrusted. Write a pure containment helper so it is unit-testable without real git.
4. REGISTER all three in the `invoke_handler` macro at `lib.rs:3368` (`tauri::generate_handler![...]`) as PLAIN cross-platform entries — do NOT put them inside the trailing `#[cfg(unix)] mcp_http_*` block.
5. DO NOT touch `write_to_pane` (lib.rs:757), its `is_alive()` gate (lib.rs:763), or `send_input` (lib.rs:772).

FRONTEND — a client-side diff renderer in `app/src/main.js` + styling in `app/src/styles.css`:
- A lightweight unified-diff renderer (class added/removed/context lines). NOT an editor — display only, no textareas, no save.
- Reach it from a per-pane affordance (e.g. a "Diff" button createElement'd into the `#main` topbar action row or the active pane head) that invokes `diff_changed_files` + `diff_unified` for the active pane id. Render into a createElement'd overlay/panel (do NOT edit index.html).
- Style strictly against the D27 token system in `styles.css` (`:root` at styles.css:2-66): surfaces `--bg`/`--panel`/`--elevated`/`--overlay`; added lines `--success` (#3fc97f), removed `--danger` (#ff6b6b), context `--fg-secondary`/`--muted`; 4pt spacing `--s-1..--s-8`; radii `--r-1..--r-pill`; mono `--font-mono`. No new color system, no emoji.

================================================================
PART B — ALT-VIEW BOARD, TIER A (09-03 Tier A, AC-2 / AC-3 / AC-6)
================================================================
This is the DERIVED, machine-owned board (Model A): the app REFLECTS state, never sets it.

COLUMN MAPPING — a TOTAL pure function `columnFor(row)`. Source rows from `list_queue` (returns `QueueRow{ id, harness, state, reason, needs_human, since }`, wire strings from core/mcp). MUST cover every row:
  - `needs_human === true` → "Needs you" (waiting+approval / waiting+question; same first-ranked signal the Queue uses). Check needs_human BEFORE state.
  - else `state === "working"` → "Working"
  - else `state === "idle"` → "Idle"
  - else `state === "done"` → "Done" (includes done+turn_end)
  - else `state === "error"` → "Error"
  - else `reason === "rate_limit"` (waiting+rate_limit, needs_human=false) → "Scheduled"/rate-limit bucket — NOT "Needs you" (RateLimit is scheduler-owned, D33).
  - else (unknown/synthesized) → "Starting". `renderRail` (main.js:301-303) synthesizes `{ state:"starting" }` rows for ids `list_workspaces` returns but `list_queue` dropped. Source the FULL per-workspace set the same way `renderRail` does (queue rows ∪ list_workspaces extras) so idle/done/just-spawned panes are not lost.
The function must be TOTAL: never throw, never drop a row.

IN-COLUMN ORDER — the SINGLE-SOURCE rank, NO second ranking (HARD invariant, AC-2):
  - `list_queue` (lib.rs:807-811) is ALREADY ranked via `agent_teams_core::compute_queue` → the one canonical `state_adapter::rank` (needs_human → reason priority → longest wait), and `rank` is STABLE.
  - The board takes rows in the order `list_queue` returned, buckets by `columnFor`, and PRESERVES array order within each bucket. Bucketing a stable-ranked array preserves order ⇒ in-column order == list_queue order FOR FREE.
  - DO NOT call `.sort()` anywhere in board code. `list_queue` is the SOLE row source AND order source. Consume the cached `_lastQueue` (main.js:59) — no extra backend call.

PLACEMENT IS MACHINE-OWNED (AC-3, Model A):
  - Cards AUTO-PLACED into the column matching their state. On a state change the next `pollQueue` tick (1s, main.js:281-295) re-renders and the card auto-moves (verify ≤2s).
  - Dragging a card ACROSS state columns is FORBIDDEN: a cross-column drop is a NO-OP (must NOT call any backend command, must NOT change the card's column).
  - The ONLY permitted drag is intra-column REORDER, session-only. RESOLVE THE POLL FIGHT: `pollQueue` re-renders every 1s and would wipe a drag-reorder. Hold the reorder in a session-local `id → order` override map in JS, RE-APPLY it after the rank-derived bucket order on each render. The override map is NON-DURABLE and MUST reset when that row's state changes (durable ordering is the Task-model line — do NOT cross it in Tier A; flag it in a comment).

TOGGLE + QUEUE STAYS PRIMARY (AC-6):
  - Add an OPT-IN toggle next to the Queue (createElement into `#rail-head` / the `#rail` aside holding `<ul id="queue">`, or a Queue/Board segmented control). The ranked Queue is the DEFAULT; the board is the alternate lens — toggling does NOT demote the Queue.
  - ⌘⇧J (keydown at main.js:2095-2099 → `focusTop`, and the OS-global `jump-to-top` listener at main.js:2128-2131) is UNCHANGED — no board keybinding shadows it.
  - Style columns/cards against D27 tokens: column surfaces `--panel`/`--elevated`; Needs-you accent `--need` (#ffb340); identity color from `WS_PALETTE` (main.js:63); 4pt spacing; `:focus-visible` ring (`--focus`); honor `prefers-reduced-motion`.

================================================================
ANCHORS (verbatim, already grounded)
================================================================
- invoke_handler: `app/src-tauri/src/lib.rs:3368` (generate_handler!) — plain entries, NOT the #[cfg(unix)] mcp_http block.
- worktree path: `AppState.meta` (lib.rs:36-40), `Mutex<HashMap<String, Option<(PathBuf, PathBuf)>>>`, tuple `(git_root, worktree_root)`, keyed by PANE id; resolve like lib.rs:1509-1517; worktree = `.1`.
- read-only git: `git_capture` (lib.rs:1111) / `gather_pane_truth` (lib.rs:1127).
- rank reuse: `list_queue` (lib.rs:807-811) → `compute_queue` → `state_adapter::rank`; board consumes cached `_lastQueue` (main.js:59). No second ranker.
- column enum source: `core/state-adapter/src/lib.rs` `State{Idle,Working,Waiting,Done,Error}` + `WaitingReason{Approval,Question,TurnEnd,RateLimit}` + `needs_human()`; surfaced as `QueueRow` wire strings from `core/mcp/src/lib.rs`.
- D27 tokens: `app/src/styles.css` `:root` (styles.css:2-66).

VERIFY: `cargo test --manifest-path app/src-tauri/Cargo.toml` (app crate is a workspace `exclude` → `-p app` errors; MUST use --manifest-path). Confirm the new Rust unit tests pass + the app builds. Rust tests to add: column_mapping_is_total, diff_read_path_stays_inside_worktree, changed_files_and_diff_use_readonly_git_forms, diff_command_errors_on_unknown_pane_id. JS assertions: in_column_order_equals_list_queue_order (no .sort()), board_never_mutates_state (cross-column drop is a no-op).
```

---

# LANE 3 — task-model  (branch `agent-teams/task-model`)  ⛔ OPTION-B ONLY

Domain: Rust core crate / durable persistence (zero-Tauri-dep, serde JSONL, sibling-of-state_root). **Gate: only dispatch if the surfaces D46 decision = option-b. Under option-a this crate is NOT built.**

```
## LANE 3 — Persisted Task model (NEW crate `core/task`)

### CRITICAL SCOPE GATE — read first
This lane exists ONLY under the surfaces OPTION-B arc (the full Task-gated kanban: Task model -> alt-view board -> true kanban -> diff viewer). It is the ratified plan-item #1 of `.paul/phases/09-surfaces/09-01-PLAN.md` Task 1 / AC-1 / AC-4-prerequisite-half. Under OPTION-A (alt-view board only, no persistence) this crate is NOT built at all. You are building it because option-b was selected. If you discover the selection is option-a, STOP and report — do not build.

You work in your OWN worktree on branch `agent-teams/task-model`. Repo root: `/Users/jeffrymilan/Personal/agent-teams`.

### What you build (the ONLY two new files)
1. `core/task/Cargo.toml`
2. `core/task/src/lib.rs`
Plus ONE shared edit: add `"core/task"` to `[workspace].members` in workspace-root `Cargo.toml` (single-line array insertion only; Lane 1 also touches this file — if a pre-seed commit already added it, leave it).

### The Cargo.toml (mirror core/mcp's conventions, but LEANER)
[package] name = "agent-teams-task", version = "0.1.0", edition = "2021"
[lib] name = "agent_teams_task", path = "src/lib.rs"
[dependencies] serde = { version = "1", features = ["derive"] }, serde_json = "1"
DEPENDENCY DISCIPLINE (load-bearing): serde + serde_json ONLY. NO `state-adapter` dep (Task is independent of the state machine; depending would re-couple it to pane/RunRecord). NO `schemars` (no MCP wire need). ZERO Tauri deps (unit-testable offline like compute_queue). NO `tempfile` — hand-roll tempdirs like `struct Scratch` (core/mcp/src/lib.rs:625-659): `std::env::temp_dir()` + `std::process::id()` + a Drop guard.

### The Task entity (minimum viable shape — PLAN Task 1)
- `Column` enum { Backlog, Doing, Review, Done } with `#[serde(rename_all = "lowercase")]`, derive Copy+PartialEq+Eq.
- `Task { id: String, title: String, column: Column, order: i64, created_at: u64, updated_at: u64, workspace_id: Option<String>, pane_id: Option<String>, run_id: Option<String> }`. The three Optionals use `#[serde(default, skip_serializing_if = "Option::is_none")]`. `order` is signed (i64) so a reorder can nudge without unsigned underflow. Crate does NOT mint ids — callers supply them. `run_id` joins to `runs.jsonl` `RunRecord.id` (app/src-tauri/src/lib.rs:340-346). Derive Debug, Clone, PartialEq, Eq, Serialize, Deserialize.

### THE SIBLING-PATH HELPER (load-bearing — mirror EXACTLY, with a twist)
Durable file MUST be a SIBLING of state_root, NOT inside it (the app wipes state_root every startup, D7). Two helpers establish the convention and you must SYNTHESIZE them:
- core/mcp/src/lib.rs:206-210 `registry_path(state_root: &Path) -> Option<PathBuf>`: parametrized, `state_root.parent().map(|p| p.join(LIVE_REGISTRY_FILE))`. The parametrized form is what lets a TEST inject a tempdir.
- app/src-tauri/src/lib.rs:376-387 `default_runs_path()`: NO args, reads $HOME via default_state_root(), derives filename via file_name() + format!("{name}-runs.jsonl").
Your helper MUST be the PARAMETRIZED form WITH the filename derivation. DO NOT copy default_runs_path verbatim (its no-arg default_state_root reads real $HOME → would pollute home / break the restart test). Emit exactly:
  pub fn tasks_path(state_root: &Path) -> Option<PathBuf> {
      let name = state_root.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "agent-teams".to_string());
      state_root.parent().map(|p| p.join(format!("{name}-tasks.jsonl")))
  }
Returns Some(<state_root>/../<name>-tasks.jsonl); None when no parent (mirrors registry_path, never panics).

### MUTABLE store — NOT append-only (the distinction from runs.jsonl)
runs.jsonl is APPEND-ONLY (append_run, lib.rs:355-360, OpenOptions append). Tasks are MUTABLE — column/order change in place — so the writer is a FULL-FILE REWRITE:
- `read_tasks(path) -> Vec<Task>`: tolerant line reader (mirror read_runs at lib.rs:365-374 — read_to_string, .lines(), skip blanks, filter_map(from_str)); empty Vec if absent/unreadable.
- `write_tasks(path, &[Task])`: TRUNCATE + write all lines (one JSON object per line). NEVER OpenOptions::append (would duplicate ids).
- `upsert_task(path, &Task)`: read_tasks → replace the entry with the same id (or push if new) → write_tasks. The mutation primitive the future Tauri update-column/reorder commands call.

### THE TWO SEAMS — doc-comment them so they're unmissable
1. Task != pane. Panes are EPHEMERAL frontend localStorage (`at_workspaces`). A pane is a live process a Task MAY point at via OPTIONAL workspace_id/pane_id — correlation, NOT ownership. Closing a pane must NOT delete its Task. No supervisor/adapter dep, no pane lifecycle.
2. Task != RunRecord. runs.jsonl is an APPEND-ONLY event log (RunRecord{id,harness,enqueued_at,admitted_at,queued_ms}). A Task's OPTIONAL run_id JOINS to RunRecord.id — but do NOT fold Task into runs.jsonl. Separate file, separate semantics (mutable full-rewrite vs append-only).

### Tests (`#[cfg(test)] mod tests`, hand-rolled tempdir, NO tempfile crate)
Mirror `struct Scratch` (core/mcp/src/lib.rs:625-659). KEY subtlety: state_root must be a SUBDIR of the tempdir root (`let state = root.join("state")`) so the sibling `tasks_path(&state)` lands at root level (OUTSIDE state) — then `remove_dir_all(&state)` simulates the D7 wipe WITHOUT taking the sibling. Drop guard removes root.
1. round_trip_write_read — Vec<Task> (mixed columns/orders, one all-links-Some, one all-None) write→read, assert equal.
2. survives_state_root_wipe — the CRITICAL one: write task, remove_dir_all(&state_root), assert sibling still readable + unchanged.
3. mutate_column_rewrites_not_appends — write Backlog, upsert same id with Doing, read back, assert column==Doing AND exactly ONE record for that id (len==1). Proves full-rewrite, not append.
4. tasks_path_is_sibling_of_state_root — /var/app/agent-teams → /var/app/agent-teams-tasks.jsonl; / → None.
5. column_wire_form_is_stable — serde round-trip asserts lowercase backlog/doing/review/done.

### Verify before done
- `cargo build -p agent-teams-task` (clean).
- `cargo test -p agent-teams-task` (all green).
- `cargo build` at workspace root still succeeds.
Report the file paths created and the test pass count.
```

---

# LANE 4 — ring-buffer  (branch `agent-teams/ring-buffer`)

Domain: Rust data-structure crate (std-only, pure, no I/O). De-risks the daemon's Sub-build 2 (the unbounded `Vec<u8>` → bounded ring buffer) as an isolated, unit-testable crate today. **Narrowed: invariant buffer only; the delta/cursor/subscription API is decision-shaped by Sub-build 3's streaming protocol → DEFERRED (stubbed/omitted), exactly like Lane 1 stubs its launch surface.**

```
YOU ARE BUILDING ONLY a new `core/ringbuf` crate in the repo at /Users/jeffrymilan/Personal/agent-teams, on branch `agent-teams/ring-buffer`, own worktree. A bounded byte ring buffer — the INVARIANT data structure that Phase 08 Sub-build 2 will swap in to replace the daemon/supervisor's unbounded per-pane output buffer. You build the buffer ONLY. You do NOT build any delta/cursor/subscription/streaming API — that surface is shaped by the Sub-build 3 streaming protocol (undesigned), so it is DEFERRED. std-only, pure, no I/O, no threads.

MOTIVATION (context, do not edit these files): today each pane's PTY output is an UNBOUNDED `Arc<Mutex<Vec<u8>>>` (core/supervisor/src/lib.rs:249) fed by a reader thread; the GUI's `read_output` returns the WHOLE buffer every poll (a snapshot) and the frontend diffs `last_len`. Unbounded = a leak in a long-lived daemon (08-01-PLAN hard-problem #7; [[perf-test-gates-plan]] flags ring-buffer as the vetted fix). Your crate is the bounded replacement Sub-build 2 will adopt — but the migration/wiring into supervisor or the daemon is OUT of scope here; you ship a standalone, tested crate.

FILE LAYOUT under core/ringbuf/:
- `Cargo.toml` — package `name = "agent-teams-ringbuf"`, version `0.1.0`, edition `2021`. `[lib] name = "agent_teams_ringbuf"`, `path = "src/lib.rs"`. NO dependencies (std only) — no serde, no Tauri, no supervisor dep. Header comment: Phase 08 Sub-build 2 substrate, invariant bounded byte buffer; delta/subscription API deferred to Sub-build 3.
- `src/lib.rs` — the whole crate.

THE TYPE — a bounded byte ring buffer:
- `pub struct ByteRing { ... }` holding a fixed capacity + the retained bytes. Back it with `std::collections::VecDeque<u8>` (simplest correct) OR a fixed Vec with head/len indices — your choice; VecDeque is fine and clear.
- `pub fn with_capacity(cap: usize) -> Self` — the max RETAINED bytes (the bound). cap==0 is legal (retains nothing); document it.
- `pub fn push(&mut self, bytes: &[u8])` — append bytes; if total would exceed `cap`, DROP OLDEST bytes so retained length never exceeds `cap`. Pushing a slice LARGER than cap retains only its last `cap` bytes (and nothing older). This is the load-bearing invariant: `len() <= cap` ALWAYS, post-push.
- `pub fn recent(&self) -> Vec<u8>` — the retained window, oldest→newest order (a contiguous copy; `VecDeque::iter().copied().collect()` or `make_contiguous`). This is the "snapshot of recent scrollback" a future re-attach reads — but it is a PLAIN read, NOT a cursor/delta. Name it `recent`, not `snapshot`, to avoid implying the deferred streaming API.
- `pub fn len(&self) -> usize`, `pub fn is_empty(&self) -> bool`, `pub fn capacity(&self) -> usize`.
- OPTIONAL `pub fn total_pushed(&self) -> u64` — a monotonic count of ALL bytes ever pushed (not just retained). Useful later as a stable position marker, but DO NOT build a delta/diff API on it now — just expose the counter if trivial; otherwise omit. No subscription, no `since(cursor)`, no `Drain`.

DEFERRED (do NOT build — Sub-build 3 streaming protocol, undesigned):
- Any delta/diff/`since(position)` read, any cursor/subscription type, any push-notification or channel. `recent()` (full retained window) is the ONLY read. Add a `//!` doc line stating the delta/subscription API is deferred and why (the streaming protocol shape is a downstream design decision).
- Any migration of core/supervisor's `Vec<u8>` or the daemon's buffer onto this type (Sub-build 2 wiring).
- Any thread-safety wrapper (Arc/Mutex) — ship the bare data structure; the caller wraps it.

TESTS (`#[cfg(test)] mod tests`, pure, no I/O):
- `under_cap_retains_all` — with_capacity(100), push 30 bytes then 40 bytes, len()==70, recent() == the 70 bytes in order.
- `over_cap_drops_oldest` — with_capacity(10), push b"0123456789", then push b"ABCDE"; len()==10, recent()==b"56789ABCDE" (oldest dropped, newest kept, order preserved).
- `push_larger_than_cap_keeps_last_cap` — with_capacity(4), push b"abcdefgh"; len()==4, recent()==b"efgh".
- `cap_boundary_exact` — with_capacity(5), push 5 bytes → len 5; push 1 more → len 5, oldest dropped.
- `empty_and_zero_cap` — fresh ByteRing is_empty(); with_capacity(0).push(b"x") → len()==0, recent() empty.
- `len_never_exceeds_cap` — a loop of varied pushes asserts len() <= capacity() after every push.

DONE: `cargo build -p agent-teams-ringbuf` ✓; `cargo test -p agent-teams-ringbuf` GREEN; `cargo clippy -p agent-teams-ringbuf` clean; all 6 tests pass. WORKSPACE WIRING: add EXACTLY `"core/ringbuf"` to `[workspace].members` in workspace-root /Users/jeffrymilan/Personal/agent-teams/Cargo.toml — nothing else (Lanes 1 & 3 also edit this file; if a pre-seed commit already added it, leave it). No file outside core/ringbuf/ touched except that one members line.
```

> **Pre-seed update:** the crate set is now whichever of {`core/daemon`, `core/task`, `core/ringbuf`} you dispatch. The pre-seed commit stubs each + adds all their members + regens `Cargo.lock` once; branch all lanes off it. (`core/ringbuf` is decision-free — always in the set if Lane 4 runs. `core/task` only under option-b.)

> **If pressed for a 5th lane:** the only candidate that passes the bar is **core-test hardening** — property/`#[cfg(test)]` tests for the SSOT `rank`/`compute_queue`/`normalize` in `core/state-adapter` + `core/mcp` (disjoint: Lanes 1/2 only path-dep/reuse those crates, never edit them; verifiable in isolation by `cargo test`; hardens the ranking the whole product rests on). Offered only if you want it — not reached for to fill a slot. CI and the sidecar dial are NOT clean parallel lanes (see ceiling note).

---

# LANE 5 — ranking-invariants  (branch `agent-teams/ranking-tests`)

Domain: Rust invariant/fuzz testing of the SSOT ranking + state machine. **Test-only; hand-rolled generators (NO proptest/rand dep) → zero Cargo touch.**

```
YOU ARE ADDING ONLY tests to `core/state-adapter/src/lib.rs` in the repo at /Users/jeffrymilan/Personal/agent-teams, on branch `agent-teams/ranking-tests`, own worktree. You harden the SSOT ranking + state machine the WHOLE product rests on, with invariant + hand-rolled fuzz tests. You change NO production code, add NO dependency (the repo hand-rolls tests — no proptest, no rand). You append a `#[cfg(test)] mod tests { ... }` at the BOTTOM of core/state-adapter/src/lib.rs (this crate currently has NO test module in lib.rs — you add one). Touch NO other file (NOT inject.rs, NOT watch.rs, NOT Cargo.toml).

THE FUNCTIONS UNDER TEST (read them first, lib.rs):
- `pub fn rank<T: Clone>(items: &[(T, AgentState)]) -> Vec<(T, AgentState)>` (lib.rs:158) — sort by needs_human (true first), then reason_priority (approval0<question1<turn_end2<rate_limit3<none4), then `since` ascending (longest wait first). Uses stable `sort_by`.
- `pub fn needs_human(reason: Option<WaitingReason>) -> bool` (lib.rs:91) — true ONLY for Approval | Question.
- `pub fn normalize(ev: &RawEvent) -> AgentState` (lib.rs:99) — maps (Harness, event str, Option<Decision>) → AgentState{state, waiting_reason, needs_human, since}.
- `fn reason_priority(...)` (lib.rs:145) is PRIVATE — do NOT make it pub; assert its ordering THROUGH rank() outputs, never by calling it.
Types: State{Idle,Working,Waiting,Done,Error}, WaitingReason{Approval,Question,TurnEnd,RateLimit}, Decision{Allow,Defer}, Harness{Claude,Cursor}, AgentState{state,waiting_reason,needs_human,since}, RawEvent{harness,event:String,decision:Option<Decision>,at:u64}.

HAND-ROLLED FUZZ (no rand crate): use a tiny seeded LCG for pseudo-randomness, e.g. `let mut s=0x2545F4914F6CDD1Du64; let mut next=||{ s^=s<<13; s^=s>>7; s^=s<<17; s };` (xorshift, std-only, deterministic). Generate many AgentState vectors with random state/reason/since and assert the invariants below over each.

INVARIANTS TO TEST (each its own #[test]):
- `rank_is_a_permutation` — output is the SAME multiset as input (no rows added/dropped); for N random vectors, sort both input and output by a total key and assert equal.
- `rank_needs_human_strictly_first` — in the output, no needs_human=false row precedes a needs_human=true row.
- `rank_priority_then_since_monotonic` — scanning the output, the tuple (needs_human desc, reason_priority asc, since asc) is non-decreasing between adjacent rows (encode the expected reason_priority in the test as the spec: approval<question<turn_end<rate_limit<none).
- `rank_idempotent` — rank(rank(x)) yields the SAME order as rank(x) (run on random vectors).
- `rank_stable_on_equal_keys` — for rows with IDENTICAL (needs_human, reason, since), input order is preserved (tag rows with an index payload T=usize and assert equal-key runs keep ascending index).
- `needs_human_truth_table` — needs_human(Some(Approval))==true, Some(Question)==true, Some(TurnEnd)==false, Some(RateLimit)==false, None==false.
- `normalize_never_panics_over_matrix` — iterate every (Harness × a fixed list of real event strings from lib.rs incl. unknowns × {None,Some(Allow),Some(Defer)}) and just call normalize — asserts total/no-panic, and that needs_human matches needs_human(waiting_reason) for each.
- `normalize_unknown_event_is_working_never_blocks` — an unrecognized event string → state Working, reason None, needs_human false (never a false block — the D9 invariant).
- `normalize_ratelimit_not_needs_human` — Cursor "resource_exhausted" → Waiting/RateLimit with needs_human=false (routes to scheduler, not you — D4/D33).
- `normalize_interception_defer_vs_allow` — Claude "PreToolUse" / Cursor "beforeShellExecution"|"preToolUse": Some(Defer) → Waiting/Approval (needs_human true); Some(Allow) and None → Working/None (needs_human false). The Defer-only-blocks rule (D9).

DONE: `cargo test --manifest-path core/state-adapter/Cargo.toml` GREEN (read the package name from that Cargo.toml if you prefer `-p <name>`); clippy clean on the new test code; all ~10 tests pass. No production code changed, no dependency added, only the new test module in core/state-adapter/src/lib.rs.
```

---

# LANE 6 — security-fuzz  (branch `agent-teams/validator-fuzz`)

Domain: Rust security-property fuzzing of the auth validators. **Test-only; hand-rolled corpora (no dep) → zero Cargo touch. The one lane where a FAILING test = a real security finding, not a test bug.**

```
YOU ARE ADDING ONLY tests to `core/mcp/src/lib.rs` in the repo at /Users/jeffrymilan/Personal/agent-teams, on branch `agent-teams/validator-fuzz`, own worktree. You fuzz the Phase-B loopback-HTTP AUTH validators with adversarial corpora that try to BYPASS them. You change NO production code, add NO dependency. You APPEND #[test] fns to the EXISTING `#[cfg(test)] mod tests` at core/mcp/src/lib.rs:614 (do not create a second test module; do not edit the existing tests). Touch NO other file.

THE VALIDATORS UNDER TEST (read each impl first — your tests must LOCK its CURRENT secure behavior):
- `pub fn bearer_token_matches(auth_header: Option<&str>, expected: &str) -> bool` (lib.rs:581) — hand-rolled constant-time compare of the Authorization header against "Bearer <expected>". Known contract: empty `expected` → ALWAYS false; None header → false.
- `pub fn http_origin_allowed(origin_header: Option<&str>) -> bool` (lib.rs:534) — anti-DNS-rebinding: exact-host loopback only; rejects `http://127.0.0.1.evil.com`, userinfo tricks. Known contract: accepts loopback origins AND localhost AND None (None/origin-absent is token-gated elsewhere).
- `pub fn http_host_allowed(host_header: Option<&str>, bound_port: u16) -> bool` (lib.rs:517) — exact `127.0.0.1:<bound_port>` only.

ADVERSARIAL CORPORA (hand-rolled string arrays; assert each maps to the SECURE verdict):
1. bearer_token_matches — let expected="s3cr3t-deadbeef" (a fixed 14+ char token). Build a NEAR-MISS corpus that MUST all return false: None; ""; "secret" (no scheme); "Bearer "; "Bearer wrong"; "bearer s3cr3t-deadbeef" (lowercase scheme); "Bearer  s3cr3t-deadbeef" (double space); "Bearer s3cr3t-deadbeef " (trailing space); "Bearer s3cr3t-deadbee" (truncated); "Bearer s3cr3t-deadbeefX" (padded); "Bearer S3CR3T-DEADBEEF" (case-flipped); "Bearer x3cr3t-deadbeef" (first char off); "Token s3cr3t-deadbeef"; the expected value WITHOUT the "Bearer " prefix. ONLY "Bearer s3cr3t-deadbeef" returns true. PLUS: bearer_token_matches(Some("Bearer "), "") == false and bearer_token_matches(None, "") == false (empty-expected can never accept). Hand-roll a fuzz loop (xorshift seed, std-only) that mutates the exact token by one random byte and asserts false.
2. http_origin_allowed — REBINDING-BYPASS corpus that MUST all return false: "http://127.0.0.1.evil.com"; "http://127.0.0.1.attacker.com:1234"; "http://127.0.0.1@evil.com"; "http://evil.com"; "http://localhost.evil.com"; "https://127.0.0.1" (if the impl is http-only — verify against the code, lock whatever it actually does); "http://0x7f000001"; "http://127.0.0.1 .evil.com"; "http://[::1].evil"; "null"; "http://127.0.0.1:abc". LOOPBACK-ACCEPT set that MUST return true (verify against the impl, lock its real behavior): "http://127.0.0.1", "http://127.0.0.1:8080", "http://localhost", "http://localhost:5173", None.
3. http_host_allowed — with bound_port=54321: true ONLY for "127.0.0.1:54321"; false corpus: None; "127.0.0.1"; "127.0.0.1:54322"; "localhost:54321"; "127.0.0.1:54321 "; "127.0.0.1:54321.evil"; "[::1]:54321"; "0.0.0.0:54321"; "127.0.0.1:054321".

CRITICAL — this lane finds, it does not fix: your tests assert the CURRENT secure behavior. FIRST read each impl and write the corpus verdicts to match what the code ACTUALLY does (a green suite that documents+locks the security contract). IF a corpus input reveals a REAL bypass — a rebinding string returning true, or any near-miss token accepted, or a wrong-port host accepted — STOP and REPORT it as a SECURITY FINDING (filename:line, the input, expected vs actual). Do NOT modify the validator to "fix" it: changing auth code is a security-review decision, out of this lane. A discovered bypass is the most valuable possible outcome here — surface it, don't patch it.

DONE: `cargo test -p agent-teams-core` GREEN (the validators are in the default lib build, not feature-gated); clippy clean on new test code; the new corpora #[test]s pass — OR a security finding is reported with the exact bypassing input. No production code changed, no dependency added, only new #[test] fns inside the existing mod tests.
```

---

# CURSOR ANALYSIS LANES (7–8) — read-only, new-file-only (NOT build lanes)

No 7th/8th BUILD lane exists (collision/GUI-verify). These two are the genuine non-colliding use of spare cursor capacity: read-only investigation writing ONE new analysis file each, resolving the two blocking checkpoints that cap the follow-on work. They INFORM the operator's decision; they do NOT implement.

## CURSOR 7 — daemon-launch-spec → branch `agent-teams/daemon-launch-spec`

```
READ-ONLY investigation + ONE new file. Resolve the launchd-vs-double-fork BLOCKING checkpoint in Phase 08 by doing the implementation homework. Repo /Users/jeffrymilan/Personal/agent-teams, branch agent-teams/daemon-launch-spec, own worktree. You WRITE ONLY `.paul/analysis/daemon-launch-spec.md`. Read anything; change NO code, NO other file. This is a spec to let the operator ratify the decision, NOT an implementation.

READ: .paul/phases/08-daemon/08-01-PLAN.md (the <task type="checkpoint:decision"> A1-launchd vs A2-double-fork, the socket-activation SSOT caveat + the always-on KeepAlive escape hatch, hard-problem #2); scripts/install-app.sh (the install flow + D34 dev-source-pointer pattern the plist install must fit); core/mcp/src/lib.rs socket_path/registry_path + how the app binds the UDS + 0600 + the getpeereid euid gate (serve_socket_conn / spawn_socket_listener in app/src-tauri/src/lib.rs).

PRODUCE .paul/analysis/daemon-launch-spec.md:
- Recommendation (launchd vs double-fork) with grounded tradeoffs — the plan recommends launchd; CONFIRM with evidence or CHALLENGE.
- If launchd A1: the EXACT com.agent-teams.daemon.plist (Label, ProgramArguments, Sockets + SockPathName for socket-activation, KeepAlive, the path mirrored from socket_path()); the EXACT install-app.sh additions (install/validate/de-quarantine the plist, fit the D34 flow); the Rust fd-inheritance shape (how the daemon accepts launchd's inherited listener fd — launch_activate_socket / LISTEN_FDS), and where the euid getpeereid check stays POST-accept.
- The SSOT resolution: how the socket_path() VALUE is mirrored into the plist (like http_port_path mirrors a runtime value) so "reuse the path SSOT" holds at the value level; vs the always-on KeepAlive escape hatch where the daemon binds socket_path() itself.
- A note tying this to the deferred LaunchMechanism::acquire_listener stubs in core/daemon (Lane 1): this spec is exactly the homework that un-stubs them.
- A security note: the now-PERSISTENT socket (outlives the GUI, socket-activatable by any local connection) warrants the 06-02 review discipline.

DONE: the doc is internally consistent + grounded in real file:line refs; a reviewer can ratify launchd-vs-fork from it without re-deriving. No code changed.
```

## CURSOR 8 — sidecar-dial-threat-model → branch `agent-teams/sidecar-dial-threat-model`

```
READ-ONLY investigation + ONE new file. The SECURITY homework that MUST precede building the deferred Phase-B sidecar HTTP dial (06-04 deferred item). Repo /Users/jeffrymilan/Personal/agent-teams, branch agent-teams/sidecar-dial-threat-model, own worktree. You WRITE ONLY `.paul/analysis/sidecar-dial-threat-model.md`. Read anything; change NO code, do NOT implement the dial. This threat model GATES the build — authoring auth code is the security pass, not this lane.

READ: .paul/phases/06-mcp-context-router/06-04-SUMMARY.md (the deferred dial: "must verify it's talking to OUR listener before sending the Bearer; stale-port caveat"); core/mcp/src/lib.rs validators http_host_allowed(517)/http_origin_allowed(534)/bearer_token_matches(581); app/src-tauri/src/lib.rs spawn_http_listener + the 0600 token file + the port sibling file (http_token_path/http_port_path) + serve_http_request gate order; how the MCP sidecar (agent-teams-mcp/) reads config + dials the UDS today (dial_op).

PRODUCE .paul/analysis/sidecar-dial-threat-model.md:
- Threat model on loopback TCP: what can a dial client be tricked into? — sending the Bearer to a NON-ours listener that grabbed 127.0.0.1:<port>; a stale port file pointing at a reused port; a local process squatting the port between our bind and the dial.
- The verify-before-send protocol: exactly what the dial MUST check BEFORE transmitting the Bearer — read the 0600 token + port sibling files; confirm port-file freshness; an app-listener identity proof (e.g. the dial verifies the listener proves possession of OUR token via a challenge that does NOT itself leak the Bearer, or a mutual check) before sending the secret; reject + abort if the listener can't prove it's ours.
- Stale-port-caveat handling (how to detect the port file is stale / the listener changed).
- The gates the dial reuses: the Origin/Host it must SEND to satisfy the listener; constant-time on any compare; fail-closed.
- A go/no-go recommendation + a security-review CHECKLIST a reviewer runs before the dial merges (mirroring the 3-lens 06-04 discipline).

DONE: a grounded threat model + verify-before-send spec + review checklist, file:line refs to the real listener/validators; a reviewer can decide go/no-go on building the dial from it. No code changed.
```

> **Past Cursor 7–8 it is genuinely idle.** These two are the last non-colliding work; they're analysis (gates), not build. Don't manufacture a 9th.

---

## After the lanes land — integration (sequential, single-owner)

1. (option-b) Reconcile root `Cargo.toml` members + `Cargo.lock` per the pre-seed/manual-union note above.
2. `cargo test -p agent-teams-daemon` · `cargo test -p agent-teams-task` · `cargo test --manifest-path app/src-tauri/Cargo.toml` against the unified workspace — all green.
3. GUI-verify (yours): alt-view board toggles, columns auto-place, cross-column drag is a no-op, diff viewer renders read-only.
4. **Then** the deferred sequential pass (NOT in this run): wire `core/task` CRUD `#[tauri::command]`s into lib.rs (single lib.rs owner), then Tier B true-kanban over Tasks. And separately: daemon Sub-builds 2–4 (the survive-quit payoff — own verified slice, GUI-verify, launchd-vs-fork decision required).

---

*Prep generated 2026-06-05 by the `parallel-lanes-prep` workflow. Lanes 1+2 dispatchable now (option-a); Lane 3 gated on D46=option-b + pre-seed.*
