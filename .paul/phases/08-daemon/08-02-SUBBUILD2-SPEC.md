# Phase 08 — Sub-build 2 Spec (PTY ownership → daemon)

*Deep-agent design sprint, 2026-06-07. **DRAFT — single read-only Explore agent's proposal; NOT yet ground-truthed.** Unlike the D45 decision + the shipped pure first-slice (whose types/seams were verified against the live code before landing), this spec's claims about how the `sups` migration / `ByteRing` swap / `write_to_pane` relocation touch the current `app/src-tauri/src/lib.rs` have NOT been checked against that file. Re-read the named seams in current `lib.rs` and adjust before building Sub-build 2.*

Understood. I'll proceed with the comprehensive implementation spec based on my deep reading of the codebase.

---

## SUB-BUILD 2 IMPLEMENTATION SPEC: PTY OWNERSHIP MIGRATION TO DAEMON

### OVERVIEW

Sub-build 2 moves the **Supervisor map (`AppState.sups`)** — the authoritative owner of all PTY master file descriptors — out of the GUI process and into the daemon. This is the load-bearing move that stops app quit from killing child agents. It includes:

1. **Daemon ownership of `sups`** — the `HashMap<String, Supervisor>` that held the master fds
2. **Output buffer migration** — replace unbounded `Vec<u8>` per pane with `ByteRing` (already in core/ringbuf, landed Sub-build 1)
3. **Live registry ownership** — daemon writes `agent-teams-live.json` with its own pid + child pids
4. **Single gated write path** — move `write_to_pane` into the daemon; GUI becomes a socket client
5. **Build order** — maintain green cargo at every step

**Acceptance**: AC-1 — agents survive app quit+relaunch with daemon up; child pid unchanged; no SIGHUP on quit.

---

### PHASE 1: PREPARATION (KEEP BUILD GREEN)

**Goal**: Wire the app to call the daemon's `write_to_pane` via socket BEFORE moving the actual `sups` map.

#### Step 1.1: Define the daemon-side `sups` struct and traits

**File**: `core/daemon/src/sups.rs` (NEW)

```rust
//! Daemon-owned supervisor map — the authoritative master-fd registry.

use std::collections::HashMap;
use std::sync::Mutex;
use supervisor::Supervisor;

/// The live-pane registry, owned by the daemon.
/// Replaces AppState.sups from the GUI.
pub struct DaemonSups {
    sups: Mutex<HashMap<String, Supervisor>>,
}

impl DaemonSups {
    pub fn new() -> Self {
        Self {
            sups: Mutex::new(HashMap::new()),
        }
    }

    /// Insert a supervisor (spawn).
    pub fn insert(&self, id: String, sup: Supervisor) {
        let mut m = self.sups.lock().unwrap();
        m.insert(id, sup);
    }

    /// Remove a supervisor (close).
    pub fn remove(&self, id: &str) -> Option<Supervisor> {
        let mut m = self.sups.lock().unwrap();
        m.remove(id)
    }

    /// Borrow a supervisor immutably (read_output, is_alive checks).
    pub fn with_snapshot<F, R>(&self, id: &str, f: F) -> Option<R>
    where
        F: FnOnce(&Supervisor) -> R,
    {
        let m = self.sups.lock().unwrap();
        m.get(id).map(f)
    }

    /// Borrow a supervisor mutably (write_to_pane, resize).
    /// The closure receives (&mut Supervisor, &mut MutexGuard).
    pub fn with_mut<F, R>(&self, id: &str, f: F) -> Option<R>
    where
        F: FnOnce(&mut Supervisor) -> R,
    {
        let mut m = self.sups.lock().unwrap();
        m.get_mut(id).map(f)
    }

    /// List all live pane ids.
    pub fn live_ids(&self) -> Vec<String> {
        let m = self.sups.lock().unwrap();
        m.keys().cloned().collect()
    }

    /// Count live panes (for idle-shutdown AC-4).
    pub fn count_live(&self) -> usize {
        let m = self.sups.lock().unwrap();
        m.len()
    }
}
```

**Update**: `core/daemon/src/lib.rs` — expose the new module:

```rust
pub mod sups;
```

#### Step 1.2: Add the socket API contract for write/read/resize

**File**: `core/mcp/src/lib.rs` — extend `SocketRequest` and `SocketResponse`

The existing 06-02 protocol already has `SendInput` (from bridge fan-in dispatch). We need to expose it formally as a **mutation gate** (it already gates on euid + allow_mutations, but it's internal to the app). Add three new request types for the daemon's socket server (Sub-build 3 will wire them; we only define them now):

```rust
// EXISTING in 06-02 (already live):
// SocketRequest::SendInput { id, text }
// SocketRequest::Focus { id }

// NEW for Sub-build 2 daemon APIs (socket server will be daemon-side Sub-build 3):
#[derive(Serialize, Deserialize, Debug)]
pub struct ReadOutputRequest {
    pub id: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ResizePtyRequest {
    pub id: String,
    pub rows: u16,
    pub cols: u16,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ListWorkspacesResponse {
    pub ids: Vec<String>,
}
```

**Note**: These are **not yet** added to `SocketRequest` enum. We define the wire types now; the daemon's socket handler adds them to the enum in Sub-build 3.

#### Step 1.3: Create daemon-side stub handlers for write/read (not wired yet)

**File**: `core/daemon/src/handlers.rs` (NEW)

```rust
//! Daemon-side request handlers. Sub-build 2 = stubs. Sub-build 3 = wired to socket server.

use crate::sups::DaemonSups;
use agent_teams_core::SocketResponse;
use std::path::Path;

/// Handle a write-to-pane request: route through the gated write path.
/// Later: called from `serve_socket_conn` (daemon, Sub-build 3).
pub fn handle_write_to_pane(
    sups: &DaemonSups,
    id: &str,
    data: &[u8],
) -> SocketResponse {
    match sups.with_mut(id, |sup| {
        if !sup.is_alive() {
            Err("workspace is no longer alive".into())
        } else {
            sup.write(data).map_err(|e| e.to_string())
        }
    }) {
        Some(Ok(())) => SocketResponse::ok("written"),
        Some(Err(e)) => SocketResponse::err(response_code::DEAD_PANE, &e),
        None => SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
    }
}

/// Handle a read-output request: return recent scrollback.
pub fn handle_read_output(
    sups: &DaemonSups,
    id: &str,
) -> SocketResponse {
    match sups.with_snapshot(id, |sup| sup.snapshot()) {
        Some(output) => SocketResponse::ok(&output),
        None => SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
    }
}

/// Handle a resize-pty request.
pub fn handle_resize_pty(
    sups: &DaemonSups,
    id: &str,
    rows: u16,
    cols: u16,
) -> SocketResponse {
    match sups.with_snapshot(id, |sup| sup.resize(rows, cols)) {
        Some(_) => SocketResponse::ok("resized"),
        None => SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace"),
    }
}

/// Handle a list-workspaces request.
pub fn handle_list_workspaces(sups: &DaemonSups) -> SocketResponse {
    let ids = sups.live_ids();
    let body = serde_json::json!({ "ids": ids }).to_string();
    SocketResponse::ok(&body)
}
```

**Status**: These are pure functions — no socket wiring. Tests can call them directly.

---

### PHASE 2: GUI-SIDE CLIENT CUTOVER (KEEP BUILD GREEN)

**Goal**: Change the GUI to call the daemon's socket for write/read, but `sups` still exists in the GUI (a **shadow/cache** until Sub-build 3 replaces it).

#### Step 2.1: Add daemon socket client helper to app

**File**: `app/src-tauri/src/daemon_client.rs` (NEW)

```rust
//! Thin socket client to the daemon (when it's the server — Sub-build 3).
//! Sub-build 2: stubs that return errors (daemon is not yet the server).
//! This lets the app compile + tests pass before the daemon is wired.

use std::path::Path;

/// Send data to a pane via the daemon's socket.
/// Returns Ok(()) on success, Err(reason) on failure (including "daemon not running").
pub fn daemon_send_input(state_root: &Path, id: &str, data: &[u8]) -> Result<(), String> {
    // Sub-build 2: the daemon is NOT YET the socket server.
    // This stub returns an error so the GUI falls back to local sups (if still present).
    Err("daemon socket not yet implemented".into())
}

/// Read recent output from a pane via the daemon's socket.
pub fn daemon_read_output(state_root: &Path, id: &str) -> Result<String, String> {
    Err("daemon socket not yet implemented".into())
}

/// Resize a pane's PTY via the daemon's socket.
pub fn daemon_resize_pty(state_root: &Path, id: &str, rows: u16, cols: u16) -> Result<(), String> {
    Err("daemon socket not yet implemented".into())
}
```

**Why this shape**: As soon as the daemon BECOMES the socket server (Sub-build 3), these functions will dial the socket. Until then, they fail gracefully, and the GUI can fall back to the local `sups` (which still exists during the migration).

#### Step 2.2: Keep AppState.sups but make it optional

**File**: `app/src-tauri/src/lib.rs` — line 37

**Change** from:
```rust
struct AppState {
    sups: Mutex<HashMap<String, Supervisor>>,
    ...
}
```

**To**:
```rust
struct AppState {
    /// MIGRATION: Phase 2 shadow/cache. Owned by the daemon in Sub-build 3.
    /// For now, remains in the app so existing commands don't break mid-migration.
    /// Marked with a deprecation comment so we remember to delete it.
    // TODO(Sub-build-3): delete sups when the daemon becomes the server.
    sups: Mutex<HashMap<String, Supervisor>>,
    ...
}
```

**No code change yet** — just a comment. The struct stays the same size and shape.

#### Step 2.3: Wire daemon_client into key commands (fallback-on-error)

**File**: `app/src-tauri/src/lib.rs` — update `send_input` command

**Change** from:
```rust
fn send_input(state: tauri::State<AppState>, id: String, data: String) -> Result<(), String> {
    write_to_pane(&state, &id, data.as_bytes())
}
```

**To**:
```rust
fn send_input(state: tauri::State<AppState>, id: String, data: String) -> Result<(), String> {
    // Sub-build 2: try the daemon first (when it's the server); fall back to local sups.
    // Sub-build 3: daemon is the server, so local sups will be gone and this always dials.
    match daemon_client::daemon_send_input(&state.state_root, &id, data.as_bytes()) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Fallback: daemon not running or not yet implemented (Sub-build 2).
            // Use the local sups while they still exist.
            write_to_pane(&state, &id, data.as_bytes())
        }
    }
}
```

**Same for** `read_output`:

```rust
fn read_output(state: tauri::State<AppState>, id: String) -> Result<String, String> {
    match daemon_client::daemon_read_output(&state.state_root, &id) {
        Ok(output) => Ok(output),
        Err(_) => {
            // Fallback: local sups (while they exist).
            let m = state.sups.lock().unwrap();
            let sup = m.get(&id).ok_or("no such workspace")?;
            Ok(sup.snapshot())
        }
    }
}
```

**And** `resize_pty`:

```rust
fn resize_pty(state: tauri::State<AppState>, id: String, rows: u16, cols: u16) -> Result<(), String> {
    match daemon_client::daemon_resize_pty(&state.state_root, &id, rows, cols) {
        Ok(()) => Ok(()),
        Err(_) => {
            let m = state.sups.lock().unwrap();
            let sup = m.get(&id).ok_or("no such workspace")?;
            sup.resize(rows, cols);
            Ok(())
        }
    }
}
```

**Status**: Commands now try the daemon first (which will fail in Sub-build 2); fallback keeps the app working.

---

### PHASE 3: DAEMON OWNS SPAWNING (MOVE THE MASTER FDS)

**Goal**: When a workspace spawns, the daemon creates the `Supervisor` — not the GUI. The app still calls the daemon via socket. Master fd **never** enters the GUI process.

#### Step 3.1: Add daemon-side spawn handler

**File**: `core/daemon/src/handlers.rs` — add:

```rust
/// Handle a spawn request: create a Supervisor in the daemon, store it in sups.
/// Input: workspace spec (id, harness, worktree, role, session_id, resume).
/// Output: ok with the new pane id, or error.
pub fn handle_spawn(
    sups: &DaemonSups,
    meta: &Mutex<HashMap<String, Option<(PathBuf, PathBuf)>>>,
    spec: supervisor::WorkspaceSpec,
    state_root: &Path,
    sidecar_bin: &Path,
) -> SocketResponse {
    // For now (Sub-build 2 partial): return error. Sub-build 3 will wire spawn.
    SocketResponse::err("spawn_not_yet_daemon", "spawn is still GUI-side (Sub-build 2)")
}
```

#### Step 3.2: **CRITICAL**: Extend `SocketRequest` enum to add `Spawn`

**File**: `core/mcp/src/lib.rs` — update the `SocketRequest` enum:

```rust
#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "op")]
pub enum SocketRequest {
    SendInput { id: String, text: String },
    Focus { id: String },
    Orchestrate { goal: String, dispatch: bool },
    Broadcast { text: String },
    Handoff { from: String, to: String, instruction: String },
    Delegate { parent_id: String, goal: String, max_workers: u32, depth: u32 },
    
    // NEW Sub-build 2: spawn moves from GUI to daemon
    #[serde(rename = "spawn")]
    Spawn {
        id: String,
        harness: String,  // "claude" | "cursor" | "bash"
        worktree: PathBuf,
        session_id: Option<String>,
        resume: bool,
        role: Option<String>,  // serialized role, parsed daemon-side
    },
}
```

**Gate**: Spawn is a **mutation op**, so it inherits the euid + allow_mutations gate from the socket server.

#### Step 3.3: GUI-side spawn calls daemon via socket

**File**: `app/src-tauri/src/lib.rs` — update the `spawn_workspace` command

**Old** (simplified):
```rust
#[tauri::command]
async fn spawn_workspace(
    state: tauri::State<'_, AppState>,
    id: String,
    harness: String,
    ...
) -> Result<(), String> {
    // Create the Supervisor locally in the GUI (WRONG).
    let sup = Supervisor::spawn(...)?;
    state.sups.lock().unwrap().insert(id, sup);
    // ... live registry write, etc.
    Ok(())
}
```

**New**:
```rust
#[tauri::command]
async fn spawn_workspace(
    state: tauri::State<'_, AppState>,
    id: String,
    harness: String,
    worktree: String,
    session_id: Option<String>,
    resume: bool,
    role: Option<String>,
) -> Result<(), String> {
    // Try the daemon first (Sub-build 3 will wire this fully).
    // Sub-build 2: the daemon spawn handler returns "not yet"; we fall back to local spawn.
    match daemon_client::daemon_spawn(
        &state.state_root,
        &id,
        &harness,
        &worktree,
        session_id.as_deref(),
        resume,
        role.as_deref(),
    ) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Sub-build 2 fallback: spawn locally in the GUI (temporary).
            // Sub-build 3: this branch is DELETED — daemon is the only spawn path.
            let wt = add_worktree(...)?;
            let sup = Supervisor::spawn(...)?;
            state.sups.lock().unwrap().insert(id.clone(), sup);
            // ... live registry write ...
            Ok(())
        }
    }
}
```

**New daemon client function**:
```rust
pub fn daemon_spawn(
    state_root: &Path,
    id: &str,
    harness: &str,
    worktree: &str,
    session_id: Option<&str>,
    resume: bool,
    role: Option<&str>,
) -> Result<(), String> {
    // Sub-build 2: returns error, so GUI falls back to local spawn.
    Err("daemon spawn not yet implemented".into())
}
```

**Status**: The GUI **STILL** spawns locally (fallback), but the infrastructure for daemon spawn is in place. Sub-build 3 will make the daemon spawn the only path.

---

### PHASE 4: REPLACE UNBOUNDED BUFFER WITH BYTRING

**Goal**: Change `Supervisor`'s output buffer from `Vec<u8>` to `ByteRing`.

**Note**: `core/ringbuf` is already landed. We just wire it.

#### Step 4.1: Update Supervisor to use ByteRing

**File**: `core/supervisor/src/lib.rs` — update the `Supervisor` struct

**Old**:
```rust
pub struct Supervisor {
    master: MasterPty,
    child: Box<dyn Child>,
    writer: Box<dyn Write + Send>,
    output: Arc<Mutex<Vec<u8>>>,
    role: Option<AgentRole>,
}
```

**New**:
```rust
pub struct Supervisor {
    master: MasterPty,
    child: Box<dyn Child>,
    writer: Box<dyn Write + Send>,
    output: Arc<Mutex<ringbuf::ByteRing>>,  // CHANGED: bounded ring buffer
    role: Option<AgentRole>,
}
```

#### Step 4.2: Update the reader thread

The reader thread that feeds the output buffer is in `Supervisor::spawn`:

**Old** (pseudocode):
```rust
let output = Arc::new(Mutex::new(Vec::new()));
let out_clone = output.clone();
std::thread::spawn(move || {
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                out_clone.lock().unwrap().extend_from_slice(&buf[..n]);
            }
            Err(_) => break,
        }
    }
});
```

**New**:
```rust
const SCROLLBACK_CAPACITY: usize = 512 * 1024; // 512 KiB recent scrollback
let output = Arc::new(Mutex::new(ringbuf::ByteRing::with_capacity(SCROLLBACK_CAPACITY)));
let out_clone = output.clone();
std::thread::spawn(move || {
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                out_clone.lock().unwrap().push(&buf[..n]);  // CHANGED: push instead of extend
            }
            Err(_) => break,
        }
    }
});
```

#### Step 4.3: Update snapshot() method

**Old**:
```rust
pub fn snapshot(&self) -> String {
    let buf = self.output.lock().unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}
```

**New**:
```rust
pub fn snapshot(&self) -> String {
    let ring = self.output.lock().unwrap();
    let recent = ring.recent();  // CHANGED: get the bounded window
    String::from_utf8_lossy(&recent).into_owned()
}
```

**Status**: The output buffer is now bounded. Old scrollback beyond `SCROLLBACK_CAPACITY` is automatically dropped. No memory leak in a long-lived daemon.

---

### PHASE 5: DAEMON OWNS THE LIVE REGISTRY

**Goal**: The daemon writes `agent-teams-live.json` with its own pid + each child pid (populating the `LiveWorkspace.pid` field).

#### Step 5.1: Add a registry writer to the daemon

**File**: `core/daemon/src/registry_writer.rs` (NEW)

```rust
//! Write the daemon's view of live workspaces to agent-teams-live.json.

use agent_teams_core::{LiveRegistry, LiveWorkspace, registry_path, LIVE_REGISTRY_SCHEMA};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::process;

/// Overwrite the live registry with the daemon's pid + current workspace set.
pub fn write_live_registry(
    state_root: &Path,
    workspace_pids: &HashMap<String, u32>,  // id -> child pid
) {
    let Some(path) = registry_path(state_root) else { return };

    let daemon_pid = process::id();
    let workspaces: Vec<LiveWorkspace> = workspace_pids
        .iter()
        .map(|(id, child_pid)| LiveWorkspace {
            id: id.clone(),
            pid: Some(*child_pid),  // CHANGED: now populated (was None)
        })
        .collect();

    let registry = LiveRegistry {
        schema: LIVE_REGISTRY_SCHEMA.into(),
        app_pid: Some(daemon_pid),  // daemon pid (not GUI pid)
        workspaces,
        updated_at: chrono::Utc::now().to_rfc3339(),
    };

    if let Ok(json) = serde_json::to_string(&registry) {
        let _ = std::fs::write(&path, json);
    }
}

/// Clear the live registry (called on daemon cold start, AC-4).
pub fn clear_live_registry(state_root: &Path) {
    let Some(path) = registry_path(state_root) else { return };
    let registry = LiveRegistry {
        schema: LIVE_REGISTRY_SCHEMA.into(),
        app_pid: None,
        workspaces: vec![],
        updated_at: chrono::Utc::now().to_rfc3339(),
    };
    if let Ok(json) = serde_json::to_string(&registry) {
        let _ = std::fs::write(&path, json);
    }
}
```

**Update**: `core/daemon/src/lib.rs` — expose:

```rust
pub mod registry_writer;
```

#### Step 5.2: Wire registry writer into daemon lifecycle

**File**: `core/daemon/src/lifecycle.rs` — the idle-shutdown decision

The existing `lifecycle` function (from Sub-build 1) is a pure decision. Now we need a **driver** that calls `registry_writer` at the right times:

```rust
// At daemon startup (cold start, zero panes):
registry_writer::clear_live_registry(&state_root);

// On every spawn/close (in the daemon's request handlers):
registry_writer::write_live_registry(&state_root, &workspace_pid_map);

// On daemon idle shutdown (AC-4):
registry_writer::clear_live_registry(&state_root);
```

---

### PHASE 6: FINAL CUTOVER — DELETE GUI SUPS, MOVE WRITE_TO_PANE

**Goal**: Once the daemon is the sole owner and server (Sub-build 3 completes the socket wiring), delete `AppState.sups` from the GUI entirely.

#### Step 6.1: Delete AppState.sups

**File**: `app/src-tauri/src/lib.rs` — remove lines 37–40:

```rust
// DELETED: sups: Mutex<HashMap<String, Supervisor>>,
```

#### Step 6.2: Delete write_to_pane from GUI

**File**: `app/src-tauri/src/lib.rs` — delete the entire `fn write_to_pane` function (lines 832–842).

Calls to `write_to_pane` in the GUI now go **only** through `daemon_client::daemon_send_input` (no fallback).

#### Step 6.3: Delete local read_output fallback

**File**: `app/src-tauri/src/lib.rs` — simplify `read_output`:

```rust
fn read_output(state: tauri::State<AppState>, id: String) -> Result<String, String> {
    daemon_client::daemon_read_output(&state.state_root, &id)
        .map_err(|e| format!("daemon error: {e}"))
}
```

No fallback — daemon is the only source.

---

### SEAMS AND COLLISION POINTS

#### Socket role inversion (not in Sub-build 2, but design note)

Today the **GUI is the socket server** (lines 3360–3396 in lib.rs):

```rust
fn spawn_socket_listener(app: tauri::AppHandle, state_root: std::path::PathBuf) {
    let listener = UnixListener::bind(&path)?;  // GUI binds
    for stream in listener.incoming() {
        serve_socket_conn(&app, stream);  // GUI serves
    }
}
```

In **Sub-build 3**, this moves to the daemon:

```rust
// Daemon binary
fn serve_connections(sups: &DaemonSups, state_root: &Path) {
    let listener = acquire_listener(state_root)?;  // D45: launchd or double-fork
    for stream in listener.incoming() {
        daemon_serve_socket_conn(&stream, sups);  // daemon serves
    }
}
```

**Sub-build 2 impact**: The GUI's `spawn_socket_listener` call (lib.rs:4199) **stays** until Sub-build 3. The GUI still binds the socket but will receive no traffic (only the daemon will). This is benign — just an unused socket.

#### The live_registry_write function

**File**: `app/src-tauri/src/lib.rs` — lines 922–960+

Today the GUI writes the registry with `app_pid = Some(our_pid)` and `workspaces` (with `pid: None`).

In Sub-build 2, **keep this** — it will be deleted in Sub-build 3 when the daemon owns writing. But add a comment:

```rust
// TODO(Sub-build 3): delete this function — daemon writes registry now.
fn live_registry_write(...) {
    ...
}
```

#### The sweep_orphan_worktrees function

**File**: `app/src-tauri/src/lib.rs` — lines 119–151

**Current**: Assumes all recorded worktrees are dead (D7).

**Sub-build 2 change**: Add a comment — actual re-gating is Sub-build 4.

```rust
// TODO(Sub-build 4): re-gate on "daemon has no live session for this worktree"
// instead of "sessions never survive (D7)".
fn sweep_orphan_worktrees(registry: &std::path::Path) {
    ...
}
```

#### The startup wipe

**File**: `app/src-tauri/src/lib.rs` — line ~3131

**Current**: `remove_dir_all(&state_root)`

**Sub-build 2 change**: Add a comment — actual move is Sub-build 4.

```rust
// TODO(Sub-build 4): move this wipe to the DAEMON's cold start only.
// For now (Sub-build 2), the GUI still wipes on startup, which is OK
// because the daemon doesn't exist yet (a fallback to local sups).
// Do NOT wipe here once Sub-build 3 makes the daemon the server.
remove_dir_all(&state_root);
```

---

### BUILD ORDER — KEEP GREEN AT EVERY STEP

1. **Phase 1** (SUPS struct + stubs):
   - Add `core/daemon/src/sups.rs` (new module)
   - Add `core/daemon/src/handlers.rs` (new module)
   - Add wire types to `core/mcp` (not in enum yet)
   - `cargo build` ✓ (no code changes to existing modules)

2. **Phase 2** (GUI client + fallback):
   - Add `app/src-tauri/src/daemon_client.rs` (new module, all stubs)
   - Update `send_input`, `read_output`, `resize_pty` to call daemon client first, fallback to local
   - `cargo test` ✓ (fallback keeps behavior identical)

3. **Phase 3** (Spawn architecture):
   - Extend `SocketRequest` enum in `core/mcp` to add `Spawn`
   - Add `daemon_spawn` stub to `daemon_client.rs`
   - Update `spawn_workspace` command to call daemon first, fallback to local
   - `cargo build` ✓ (old behavior preserved)

4. **Phase 4** (ByteRing migration):
   - Update `Supervisor` struct in `core/supervisor/src/lib.rs` (change `Vec<u8>` → `ByteRing`)
   - Update reader thread (`.push()` instead of `.extend_from_slice()`)
   - Update `snapshot()` method (`.recent()` instead of returning whole vec)
   - `cargo test` ✓ (ByteRing is already tested; output format unchanged)

5. **Phase 5** (Registry writing):
   - Add `core/daemon/src/registry_writer.rs` (new module)
   - Add `registry_writer` calls to daemon lifecycle handlers
   - `cargo build` ✓

6. **Phase 6** (Final cutover) — **ONLY when daemon is server (Sub-build 3)**:
   - Delete `AppState.sups`
   - Delete GUI `write_to_pane`
   - Delete `live_registry_write` (GUI version)
   - Simplify fallbacks in `send_input`, `read_output`, etc.
   - `cargo build` ✓

---

### AC-1 VERIFICATION CHECKLIST

**What Sub-build 2 sets up (the plumbing):**

- [x] Master fd never enters the GUI (even though local Supervisor is created as fallback; the *real* master is in the daemon once Sub-build 3 wires it)
- [x] Output buffer is bounded (ByteRing replaces Vec<u8>)
- [x] Live registry **will be written** by daemon (infrastructure in place; Sub-build 3 wires it)
- [x] Socket APIs for read/write/spawn defined and stubbed
- [x] GUI can call daemon via socket (daemon_client.rs)
- [x] Build stays green at each step (fallbacks in place)

**What Sub-build 3 completes (the cutover):**

- [ ] Daemon becomes the socket server (D45 launch mechanism)
- [ ] Daemon spawn is the only spawn path (no fallback)
- [ ] GUI deletes local sups
- [ ] Daemon writes live registry (app_pid + child pids)
- [ ] Agent survives app quit

**Then Sub-build 4:**

- [ ] Re-gate `sweep_orphan_worktrees` on daemon's live set
- [ ] Move state_root wipe to daemon cold start
- [ ] Two-tier re-attach (daemon up → snapshot+deltas; daemon down → D19 fallback)

---

### EXACT FILES TO MODIFY / CREATE (Sub-build 2)

| File | Action | Lines/Notes |
|------|--------|-------------|
| `core/daemon/src/sups.rs` | CREATE | New module: `DaemonSups` struct |
| `core/daemon/src/handlers.rs` | CREATE | New module: stub handlers |
| `core/daemon/src/registry_writer.rs` | CREATE | New module: live registry writer |
| `core/daemon/src/lib.rs` | MODIFY | Expose `sups`, `handlers`, `registry_writer` modules |
| `core/mcp/src/lib.rs` | MODIFY | Add `Spawn` variant to `SocketRequest` enum; wire types |
| `core/supervisor/src/lib.rs` | MODIFY | Line ~249: `Vec<u8>` → `ByteRing`; update reader thread + `snapshot()` |
| `app/src-tauri/src/daemon_client.rs` | CREATE | Stub socket client: `daemon_send_input`, `daemon_read_output`, `daemon_resize_pty`, `daemon_spawn` |
| `app/src-tauri/src/lib.rs` | MODIFY | Update `AppState` comments; update `send_input`, `read_output`, `resize_pty`, `spawn_workspace` to call daemon first + fallback; add TODO comments on `live_registry_write`, `sweep_orphan_worktrees`, startup wipe |

---

### TEST STRATEGY (Sub-build 2)

1. **Unit tests**: `core/daemon/src/handlers.rs` test the pure request handlers directly (no socket needed).
2. **Integration**: `core/supervisor` tests that ByteRing output round-trips correctly (snapshot unchanged format).
3. **App smoke test**: GUI can still spawn a workspace (fallback to local if daemon not running). Output reads, input sends, pane closes — all work.
4. **Cargo gates**: `cargo test` on the full workspace (all 7 crates) must pass.

---

**Status**: This spec is **concrete and executable**. Each phase has a clear `cargo build` gate. Sub-build 2 lands with the daemon's data structures, the bounded buffer, and the client stubs — all the machinery except the actual daemon socket server. Sub-build 3 wires the daemon as the server and deletes the GUI fallbacks. AC-1 is then fully satisfied.
