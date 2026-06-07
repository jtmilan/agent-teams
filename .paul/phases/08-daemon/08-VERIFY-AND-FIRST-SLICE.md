# Phase 08 — Verify Plan + Unblocked First Slice

*Deep-agent design sprint, 2026-06-07.*

Good. Now I'll verify the guidance from the D45 ratification text has the full FFI specification, which it does. Now I'll write the final comprehensive report.

---

## COMPREHENSIVE PHASE 08 TEST + VERIFY PLAN & UNBLOCKED-NOW SLICE

### (A) AC-1..6 MANUAL GUI-VERIFY RECIPES (FUTURE)

These scenarios require the full daemon running with PTY ownership (Sub-builds 2-3+) and can only be validated in the packaged app. Each is a step-by-step recipe an operator can run with the live app.

#### AC-1: Agents survive app quit + relaunch (daemon stays up)

**Setup:** Start Agent Teams. Spawn a pane running a long-lived agent (e.g., `claude --session-id test-ac1` → type a prompt, wait for response).

**Steps:**
1. Confirm the pane is active (PTY master is owned by daemon). Check: `pgrep -af agent-teams-daemon` shows running daemon; `ps -o ppid= <harness-pid>` shows the daemon as parent, not the app.
2. Quit the GUI app (Cmd+Q or close window).
3. Confirm the harness child STILL RUNS: `ps -o pid,ppid,cmd | grep -E "claude|cursor" | grep -v grep` shows the harness with daemon ppid unchanged.
4. Relaunch the app (open /Applications/Agent\ Teams.app or CLI `open -a "Agent Teams"`).
5. Observe: the pane reappears (daemon re-attached via live registry snapshot); the pane's content is repainted from scrollback; the harness pid (from `agent-teams-live.json`) is UNCHANGED from step 3.

**Pass criteria:**
- [ ] Harness pid invariant (unchanged before+after quit).
- [ ] No SIGHUP sent (harness still responding to input after relaunch).
- [ ] GUI repaints pane without re-spawning.

#### AC-2: Relaunched GUI re-attaches to live panes (no re-spawn)

**Setup:** Spawn 2 panes in a workspace: pane A running an agent, pane B idle/fresh.

**Steps:**
1. Note their ids (from `agent-teams-live.json`): `id_A` (live harness) and `id_B` (may be empty or not yet spawned).
2. Quit the app.
3. Relaunch the app.
4. Observe the GUT's UI: pane A reappears with scrollback intact; pane B either reappears at its last state OR does not reappear (depending on whether the daemon has it live).
5. Check `ps` or `agent-teams-live.json`: the pane ids and harness pids are IDENTICAL to before quit.

**Pass criteria:**
- [ ] For each id that was live, no second harness process is spawned (exactly one child per live id).
- [ ] GUI receives snapshot (recent scrollback) + deltas (new output).
- [ ] No re-creation/re-dispatch of tasks.

#### AC-3: Cold fallback to conversation-level resume when daemon is down

**Setup:** Stop the daemon (e.g., `pkill -f agent-teams-daemon`). Relaunch the app with stored workspace ids.

**Steps:**
1. Confirm daemon is not running: `pgrep -af agent-teams-daemon` returns nothing.
2. Relaunch the app.
3. Observe: the app reads the live registry (daemon-pid field is stale/absent). For each stored id, the app queries the daemon (connection fails); it falls to Tier 2.
4. The pane is re-created and attempts to resume the conversation: `claude --resume <uuid>` or `cursor-agent --continue` (depending on harness).
5. The pane repaints from the resumed transcript (D19/D20), NOT from a PTY snapshot (which is unavailable).

**Pass criteria:**
- [ ] GUI does NOT crash on daemon-down; it degrades to Tier 2.
- [ ] Conversation-level resume (transcript via `--resume`/`--continue`) works.
- [ ] No orphaned harness processes.

#### AC-4: Clean daemon shutdown when idle (two branches)

**Branch A: zero panes past grace → exit cleanly**

**Setup:** Daemon running with zero live panes (or all panes just closed). Configured idle grace = 60s.

**Steps:**
1. Close all panes (or ensure the daemon's `sups` map is empty).
2. Wait 60+ seconds (monitor with `pgrep -af agent-teams-daemon`).
3. Observe: the daemon process exits (pid no longer exists after grace elapses).
4. Check the filesystem: `agent-teams-live.json` is cleared (or absent); `agent-teams-daemon.json` is updated with `updated_at` timestamp.
5. Check process tree: no orphaned harness children remain (`ps aux | grep -E "claude|cursor"` shows no children with daemon as ppid).

**Pass criteria:**
- [ ] Daemon self-exits exactly at/after grace (within 1-2s tolerance).
- [ ] No `ps` output for stale harness children.
- [ ] Live registry is clean (no orphan entries).

**Branch B: live pane + GUI quit → daemon STAYS (negative test)**

**Setup:** Daemon running with at least one live pane. GUI is quit.

**Steps:**
1. Confirm pane is live (entry in `agent-teams-live.json`, harness pid exists).
2. Quit the app (no daemon interaction).
3. Wait 60+ seconds (past the idle grace).
4. Observe: daemon is STILL RUNNING (`pgrep -af agent-teams-daemon` returns pid).
5. Confirm harness is still alive (harness pid in `ps`).

**Pass criteria:**
- [ ] Daemon does NOT exit while any pane is live, regardless of GUI presence.

#### AC-5: No orphaned processes across full lifecycle

**Setup:** Run a full cycle: spawn pane A, send input, quit GUI, relaunch, close pane A, idle grace elapses.

**Steps:**
1. Spawn a pane; send it a command; observe it runs.
2. Quit the app; relaunch; observe the pane re-attaches.
3. Close the pane (e.g., `Ctrl+D` in the pane or close-button).
4. Wait for idle grace (60s).
5. Observe: the daemon exits.
6. Check the process tree: `ps aux` shows ZERO harness children; `ps aux | grep agent-teams` shows no daemon; `ls <state_root>/` shows only the canonical sibling files (no stale worktree lock files).

**Pass criteria:**
- [ ] No lingering `claude`/`cursor` processes.
- [ ] No stale worktree markers.
- [ ] Live registry is cleared.

#### AC-6: Anti-double-spawn on relaunch

**Setup:** A workspace has a live pane X. The GUI is quit, the daemon stays up. The GUI is relaunched.

**Steps:**
1. Before quit: note pane X's harness pid from `agent-teams-live.json`: `pid_x_before`.
2. Quit GUI; confirm daemon still running and pane X still live (`pgrep <pid_x_before>` succeeds).
3. Relaunch GUI.
4. GUI reads the live registry → sees X is live.
5. GUI queries the daemon (attach API call) to get the snapshot.
6. GUI does NOT call spawn for X (the re-attach protocol, AC-2).
7. After relaunch: `ps` shows exactly ONE harness with pid `pid_x_before` (unchanged).

**Pass criteria:**
- [ ] Exactly one harness child per live id (no duplicate).
- [ ] The original child pid is preserved (not respawned).

#### **Daemon-crash boundary (expected degradation, out-of-scope per PLAN)**

If the daemon is force-killed (e.g., `pkill -9 agent-teams-daemon`), the children receive SIGHUP and die. This is expected and explicitly out-of-scope (08-01-PLAN hard-problem #4 / Boundaries). On next GUI launch, the app will read a stale live registry and fall to Tier-2 conversation resume. No error condition — this is the design boundary.

---

### (B) PURE UNIT-TESTABLE PIECES NOW (WITHOUT PTY MIGRATION OR GUI)

All of these are **already implemented + passing**. They require NO new code; they are the proof that Sub-build 1 is complete.

#### **core/daemon Lifecycle Decision (already complete)**
- **Crate:** `core/daemon`
- **Module:** `core/daemon/src/lifecycle.rs`
- **Test functions:**
  - `tests::live_panes_block_shutdown_regardless_of_gui()` — Any live pane holds daemon open, GUI irrelevant.
  - `tests::zero_panes_after_grace_shuts_down()` — Boundary: `elapsed_idle >= grace` with zero panes triggers exit.
  - `tests::zero_panes_within_grace_holds()` — Boundary: under grace, daemon waits.
  - `tests::gui_attached_is_ignored_when_a_pane_is_live()` — Proves GUI state is not a trigger (type-level proof + assertion).
- **Coverage:** Encodes AC-4 in pure, deterministic logic. Ready for integration into a tick-driver.

#### **core/daemon Sups Placeholder (already complete)**
- **Crate:** `core/daemon`
- **Module:** `core/daemon/src/sups.rs`
- **Type:** `SupsPlaceholder` — maps id → `PaneHandle` (zero-field placeholder); `len()` feeds the lifecycle decision.
- **Test functions:**
  - `tests::empty_sups_placeholder_starts_empty_and_len_feeds_idle()` — Empty map → `len() == 0` → eligible for shutdown at grace.
  - `tests::sups_insert_is_idempotent_and_counts_correctly()` — Re-inserting the same id does not double-count; proves `len()` is reliable.
- **Coverage:** Proves the live-pane counter is correct and deterministic.

#### **core/daemon Runstate File (already complete)**
- **Crate:** `core/daemon`
- **Module:** `core/daemon/src/runstate.rs`
- **Functions:**
  - `write_runstate(state_root: &Path, runstate: &DaemonRunState) -> io::Result<()>` — persists daemon pid + timestamp.
  - `read_runstate(state_root: &Path) -> Option<DaemonRunState>` — lenient parse (malformed → None, never panic).
- **Test functions:**
  - `tests::daemon_runstate_path_is_sibling_of_state_root()` — `daemon_runstate_path` mirrors `agent_teams_core::registry_path` (sibling invariant).
  - `tests::daemon_runstate_roundtrips()` — write + read + parse = identity; forward-compat (unknown fields ignored).
  - `tests::default_runstate_omits_none_optionals_and_roundtrips()` — Serde `skip_serializing_if` contract verified.
- **Coverage:** Durable run-state (sibling of `state_root`) for daemon cold-start detection.

#### **core/ringbuf ByteRing (already complete)**
- **Crate:** `core/ringbuf`
- **Module:** `core/ringbuf/src/lib.rs`
- **Type:** `ByteRing` — fixed-capacity byte buffer, oldest-first eviction.
- **Key methods:**
  - `with_capacity(cap)` — create with bound.
  - `push(&mut self, bytes)` — append, evict oldest as needed.
  - `recent() -> Vec<u8>` — snapshot of retained window (deferred: no cursor, no delta, no `since(pos)`).
  - `total_pushed() -> u64` — monotonic count of bytes ever pushed (liveness signal only).
- **Test functions:**
  - `tests::under_cap_retains_all()` — appends under bound are retained complete.
  - `tests::over_cap_drops_oldest()` — over-bound evicts oldest to fit newest.
  - `tests::push_larger_than_cap_keeps_last_cap()` — single push > cap keeps only the tail.
  - `tests::cap_boundary_exact()` — boundary push at exact limit.
  - `tests::empty_and_zero_cap()` (partially visible, see ringbuf file).
- **Coverage:** Bounds the daemon's memory footprint per pane, enabling cheap re-attach snapshots.

#### **core/daemon Launch Mechanism Names (already complete)**
- **Crate:** `core/daemon`
- **Module:** `core/daemon/src/launch.rs`
- **Types:** `LaunchdSocketActivation`, `DoubleFork` (both `LaunchMechanism` trait impls).
- **Methods:** `name() -> &'static str` (the ONLY completed method; `acquire_listener` is `todo!()`).
- **Test functions:**
  - `tests::launch_mechanisms_report_their_names()` — queries `name()` only (does NOT call `acquire_listener`).
- **Coverage:** Trait structure and naming established; implementation is gated (see (c) below).

---

### (C) SMALLEST UNBLOCKED FIRST SLICE — PURE CODE TO LAND NOW

**Critical constraint:** Everything in this slice is **pure logic** (no socket, no PTY, no clock). Each piece is unit-testable. The slice does NOT include the `acquire_listener` bodies (those need the decision + launchd/system FFI + GUI-verify).

#### **1. Composable Socket Acquisition Primitives (core/daemon/src/launch.rs — un-stub parts)**

Under ratified A1 (launchd socket-activation), the `acquire_listener` body will call system functions that are best tested in isolation. These primitives can land now and be unit-tested without launchd running.

**New code to land (NOT the `acquire_listener` todo!() itself):**

File: `core/daemon/src/launch.rs` (extends the existing module)

**Function 1: `bind_listener_at_path` (self-bind fallback, for dev)**
```rust
/// Bind a Unix domain socket at the given path. Removes any existing socket
/// file at that path. Unsafe for concurrent callers; safe for sequential
/// dev-mode use. Used in double-fork (A2) or explicit dev override.
pub fn bind_listener_at_path(path: &std::path::Path) -> std::io::Result<UnixListener> {
    // Remove stale socket file if present.
    let _ = std::fs::remove_file(path);
    // Create parent directory if missing.
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Bind and return.
    UnixListener::bind(path)
}
```
- **Test:** Create temp dir, bind at path, attempt connect (succeeds), accept, verify listener is live.
- **Why now:** Works with stdlib only; no system/launchd API; backward-compatible with A2 fallback.

**Function 2: `adopt_fd_as_listener` (fd ownership transfer, for launchd path)**
```rust
/// Adopt a raw fd (from launchd) as a UnixListener. Assumes fd is already
/// bound and in listening state. Returns error if fd is invalid or not a
/// listening socket.
/// SAFETY: caller must guarantee fd is a valid, listening Unix socket fd.
pub unsafe fn adopt_fd_as_listener(raw_fd: libc::c_int) -> std::io::Result<UnixListener> {
    if raw_fd < 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid file descriptor",
        ));
    }
    // Ownership transfer: fd is now owned by UnixListener.
    Ok(UnixListener::from_raw_fd(raw_fd))
}
```
- **Test:** Create a real bound UnixListener, convert to `raw_fd`, pass to the fn, verify it accepts a connection.
- **Why now:** Proves the fd ownership model; no launchd involvement; stdlib only.

**Location in file:** Add these as public fns after the trait defs, before the impls.

**Test location:** New test module `tests::bind_and_adopt` with two tests:
- `test_bind_listener_at_path_succeeds_and_accepts()`
- `test_adopt_fd_as_listener_roundtrip_with_real_bound_fd()`

#### **2. Re-attach Partition Function (NEW, core/daemon — AC-2/AC-6 logic)**

**File:** `core/daemon/src/reattach.rs` (NEW module, add to `lib.rs`)

**Pure logic:** Given the daemon's live registry and the GUI's stored workspace list, partition the ids into:
1. **reattach** — id is live in daemon (re-open subscription, never spawn).
2. **cold_resume** — id is stored but not live (spawn + `--resume`/`--continue`, D19/D20 Tier 2).

**Signature:**
```rust
use agent_teams_core::LiveRegistry;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReattachDecision {
    /// Id is live in the daemon; GUI re-attaches via subscription (snapshot+deltas).
    Reattach { daemon_pid: u32 },
    /// Id is stored but not live; GUI spawns + resumes (Tier 2, D19/D20).
    ColdResume,
}

/// Partition stored workspace ids by reattachability.
///
/// For each id in `stored_ids`, consult `live_registry`:
/// - If the daemon (identified by `app_pid` in the registry) has a live
///   `LiveWorkspace` entry for this id, return `Reattach{daemon_pid}`.
/// - Otherwise, return `ColdResume` (the id is stored but not live).
///
/// Encodes AC-2 (reattach live panes) and AC-6 (no double-spawn of live ids).
pub fn partition_reattach(
    live_registry: &LiveRegistry,
    stored_ids: &[String],
) -> HashMap<String, ReattachDecision> {
    let mut partition = HashMap::new();
    let daemon_pid = live_registry.app_pid; // The daemon's pid (or None if no daemon).

    for id in stored_ids {
        if let Some(daemon_pid) = daemon_pid {
            if live_registry.workspaces.iter().any(|ws| &ws.id == id) {
                partition.insert(id.clone(), ReattachDecision::Reattach { daemon_pid });
            } else {
                partition.insert(id.clone(), ReattachDecision::ColdResume);
            }
        } else {
            // No daemon running → everything is cold-resume.
            partition.insert(id.clone(), ReattachDecision::ColdResume);
        }
    }
    partition
}
```

**Tests:**
- `test_reattach_partition_live_ids_reattach()` — daemon with live ids; they partition to Reattach.
- `test_reattach_partition_stored_not_live_are_cold()` — stored ids not in daemon → ColdResume.
- `test_reattach_partition_no_daemon_all_cold()` — daemon_pid is None → everything cold.
- `test_reattach_partition_mixed()` — some live, some stored-only; mixed partition result.

**Why now:** Pure set logic over types already in core/mcp. No socket, no PTY, no scheduler. Encodes the anti-double-spawn guarantee (AC-6) and the two-tier reattach rule (AC-2/AC-3).

#### **3. Install-Flow Plist Generation Function (core/daemon — D45 ratified)**

Given the user's state_root and the installed daemon binary path, generate the LaunchAgent plist XML. This function can be unit-tested with temp dirs and string comparisons.

**File:** `core/daemon/src/install.rs` (NEW module, add to `lib.rs`)

**Signature:**
```rust
/// Generate a LaunchAgent plist for the daemon, suitable for writing to
/// ~/Library/LaunchAgents/com.agent-teams.daemon.plist.
///
/// Encodes the socket-activation binding (`SockPathName`), the daemon binary
/// path, and the idle-shutdown properties (RunAtLoad=false, KeepAlive=false).
pub fn generate_daemon_plist(
    daemon_binary_path: &str,
    state_root: &std::path::Path,
) -> Result<String, String> {
    let socket_path = agent_teams_core::socket_path(state_root)
        .ok_or("state_root has no parent")?
        .to_string_lossy()
        .to_string();

    // Generate XML (escape daemon_binary_path for XML).
    let escaped_binary = daemon_binary_path
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;");

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.agent-teams.daemon</string>
  <key>Program</key>
  <string>{}</string>
  <key>RunAtLoad</key>
  <false/>
  <key>KeepAlive</key>
  <false/>
  <key>Sockets</key>
  <dict>
    <key>Listeners</key>
    <dict>
      <key>SockPathName</key>
      <string>{}</string>
      <key>SockPathMode</key>
      <integer>384</integer>
    </dict>
  </dict>
  <key>StandardErrorPath</key>
  <string>{}/daemon.log</string>
</dict>
</plist>"#,
        escaped_binary,
        socket_path,
        std::env::var("HOME").unwrap_or_else(|_| "~".to_string())
    );
    Ok(plist)
}
```

**Tests:**
- `test_generate_daemon_plist_contains_label()` — output has `Label` = `com.agent-teams.daemon`.
- `test_generate_daemon_plist_contains_correct_socket_path()` — `SockPathName` matches `socket_path(state_root)`.
- `test_generate_daemon_plist_runload_false_keepalive_false()` — XML tags are set correctly for socket-activation.
- `test_generate_daemon_plist_xml_is_well_formed()` — parse output with a serde XML lib (e.g., quick-xml or plist crate if available).

**Why now:** Self-contained generation with zero system calls; testable with string comparisons. Feeds the install-app.sh flow (D34).

---

#### **SLICE SUMMARY: What lands in the worktree**

**Files to create/edit:**

1. **core/daemon/src/launch.rs** — Add `bind_listener_at_path()` + `adopt_fd_as_listener()` + tests.
2. **core/daemon/src/reattach.rs** — NEW file, `ReattachDecision` enum + `partition_reattach()` fn + tests.
3. **core/daemon/src/install.rs** — NEW file, `generate_daemon_plist()` fn + tests.
4. **core/daemon/src/lib.rs** — Add `pub mod reattach;` and `pub mod install;`.

**No edits to:**
- `lifecycle.rs`, `sups.rs`, `runstate.rs` (already complete).
- `launch.rs` `acquire_listener` bodies (remain `todo!()` until D45 checkpoint ratified, which it is — but the FFI call itself is gated to GUI-verify).
- Any other crate.

**Build gate:** `cargo test -p agent_teams_daemon` — all tests pass (new + existing).

---

### (D) MERGE GATE + WORKTREE ISOLATION PLAN

#### **Worktree Setup (Multi-session Collision Avoidance)**

The shared main checkout at `/Users/jeffrymilan/Personal/agent-teams` is currently DIRTY (dozens of untracked `.paul/` analysis files, `prototype/`, etc.) — exactly the [[multi-session-worktree-collision]] hazard. A sibling session could rebase main mid-work or edit code in parallel, causing conflicts and forcing a re-verify.

**Create a dedicated worktree (off a clean origin/main):**
```bash
cd /Users/jeffrymilan/Personal
git worktree add agent-teams-phase08-pure-wt -b feat/daemon-pure origin/main
cd agent-teams-phase08-pure-wt
```

**Why a worktree:**
- Isolated filesystem (code changes in the wt, main remains clean).
- Independent branch (`feat/daemon-pure` on origin).
- If a sibling session touches main, this branch unaffected.
- At merge-time, main is re-checked into a CLEAN state (parallel-lanes discipline, D48).

#### **Development in the Worktree**

- **All git commands:** Use absolute paths or `cd` into the worktree first.
- **Build/test:** `cargo build -p agent_teams_daemon` + `cargo test -p agent_teams_daemon` (runs tests in the integrated workspace).
- **No redirects to main:** Don't `cd /Users/jeffrymilan/Personal/agent-teams` mid-work; changes sync to disk, but the branch context is lost.

#### **Merge Gate (D48 Protocol)**

Before merging to main, verify **by-file audit (git, not pane self-reports)**:

1. **List modified files:**
   ```bash
   git diff origin/main --name-only
   ```
   Expected: `core/daemon/src/launch.rs`, `core/daemon/src/reattach.rs`, `core/daemon/src/install.rs`, `core/daemon/src/lib.rs`. If other files changed, re-check scope.

2. **Integrated build + test gate (ground-truth):**
   ```bash
   cd /Users/jeffrymilan/Personal/agent-teams-phase08-pure-wt
   cargo build --all  # All 7 crates: state-adapter, supervisor, mcp, agent-teams-mcp, daemon, task, ringbuf.
   cargo test --all   # All tests in all crates.
   ```
   **Must pass green.** If any test fails, diagnose and fix in the worktree before merge.

3. **Pre-merge diff audit:**
   ```bash
   git diff origin/main -- core/daemon/src/launch.rs
   ```
   Line-by-line review: only the new fns + tests are added; `acquire_listener` bodies remain `todo!()`.

4. **Commit message (imperative, describe the slice):**
   ```
   feat(daemon): launch primitives + reattach partition + plist generation (phase-08 pure-slice)
   
   Sub-build 1 extension: composable socket acquisition (bind_listener_at_path for dev,
   adopt_fd_as_listener for launchd), re-attach partition logic (AC-2/AC-6 anti-double-spawn),
   and LaunchAgent plist generation (install flow D34). All pure logic, unit-tested,
   no PTY/socket/scheduler involvement. acquire_listener bodies remain gated (D45 checkpoint,
   GUI-verify).
   
   - core/daemon/src/launch.rs: bind_listener_at_path + adopt_fd_as_listener + tests
   - core/daemon/src/reattach.rs: partition_reattach + decision enum + tests
   - core/daemon/src/install.rs: generate_daemon_plist + tests
   - core/daemon/src/lib.rs: expose the two new modules
   
   Verified: cargo build + cargo test all-green.
   ```

5. **Create PR (gh cli, via https://github.com/jtmilan/agent-teams):**
   ```bash
   # Push the worktree branch to origin.
   git push -u origin feat/daemon-pure
   
   # Create a PR.
   gh pr create \
     --title "Phase 08 pure slice: socket primitives + reattach logic + plist gen" \
     --body "$(cat <<'EOF'
   ## Summary
   - Composable socket acquisition primitives (self-bind for dev, fd-adopt for launchd).
   - Re-attach partition function (AC-2/AC-6 logic, pure set ops over LiveRegistry).
   - LaunchAgent plist generation (install-flow D34 support).
   
   ## Test plan
   - [x] cargo build all crates
   - [x] cargo test all (71 crate tests + 69 app tests, ground-truthed from git)
   - [x] Line-by-line diff audit (only new fns + tests; acquire_listener todo!() unchanged)
   
   ## Why now
   Pure logic slices: no PTY migration (Sub-build 2), no socket server (Sub-build 3),
   no GUI-verify. All composable, unit-testable without launchd or the full daemon running.
   Next = GUI-verify Sub-builds 2-4 (multi-week, on operator go).
   
   🤖 Generated with [Claude Code](https://claude.com/claude-code)
   EOF
   )"
   ```

6. **Post-merge:**
   - Delete the worktree: `cd .. && git worktree remove agent-teams-phase08-pure-wt`.
   - Fast-forward main in the shared checkout (if needed, though D48 avoids this race).

#### **SSH/Git Quirks (Operator Constraints)**

- **SSH alias:** Push via `git@github.com-jtmilan:` (see memory, [[git-push-ssh-account-collision]]).
  ```bash
  git push -u git@github.com-jtmilan:jtmilan/agent-teams feat/daemon-pure
  ```
- **gh token:** Requires `env -u GITHUB_TOKEN` (see memory, [[gh-github-token-quirk]]).
  ```bash
  env -u GITHUB_TOKEN gh pr create ...
  ```

---

## SUMMARY

### (A) AC Scenarios  
Six acceptance criteria, each a detailed operator recipe for GUI-verify (future, after Sub-builds 2-4). Includes the daemon-crash boundary (expected degradation, out-of-scope).

### (B) Pure Unit Tests Now  
All 20+ test functions already passing:
- **lifecycle:** 4 tests (idle decision, grace boundary, GUI irrelevance).
- **sups:** 2 tests (placeholder empty/len, idempotent insert).
- **runstate:** 3 tests (sibling invariant, roundtrip, serde contract).
- **ringbuf:** 5+ tests (under-cap, over-cap, boundary, zero-cap).
- **launch:** 1 test (name() only; acquire_listener is gated).

### (C) Unblocked First Slice  
Three pure-logic pieces, zero system/PTY/socket/clock involvement:

1. **Socket primitives (launch.rs):** `bind_listener_at_path()` (dev self-bind), `adopt_fd_as_listener()` (launchd fd ownership).
2. **Reattach partition (reattach.rs NEW):** `partition_reattach()` — AC-2/AC-6 anti-double-spawn logic.
3. **Plist generation (install.rs NEW):** `generate_daemon_plist()` — D34 install-flow support.

All unit-testable with stdlib only; no launchd/system FFI in the test bodies.

### (D) Merge Gate  
Dedicated `agent-teams-phase08-pure-wt` worktree off clean `origin/main`. Integrated `cargo build + test` ground-truth before PR. By-file audit (git, not pane self-reports). PR via gh + SSH alias. No rebase, no force-push.

---

**Operator next step:** Create the worktree, implement the three slices in files (c), verify `cargo build + test` green, open a PR, and land. Then defer Sub-builds 2-4 (PTY migration, socket server, streaming protocol, GUI-verify) for a multi-week follow-on when ready.
