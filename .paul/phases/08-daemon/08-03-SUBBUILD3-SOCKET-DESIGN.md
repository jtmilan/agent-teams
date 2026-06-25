# Phase 08 — Sub-build 3 Socket Design (role inversion + streaming)

*Deep-agent design sprint, 2026-06-07. **DRAFT — single read-only Explore agent's proposal; NOT yet ground-truthed.** Its claims about the existing 06-02 socket internals (`handle_socket_request`, the bind/accept seam, `SocketRequest`/`SocketResponse`) must be re-verified against current `app/src-tauri/src/lib.rs` + `core/mcp` before building Sub-build 3. Depends on Sub-build 2 landing first.*

Perfect. Now I have all the grounding I need. Let me write a comprehensive Sub-build 3 socket protocol design document.

---

# **PHASE 08 SUB-BUILD 3: SOCKET PROTOCOL DESIGN — DAEMON SERVER + STREAMING CHANNEL**

## Overview

Sub-build 3 inverts the 06-02 UDS control plane so the **daemon is the server** (instead of the GUI app) and the **GUI + MCP sidecar are clients**. This design adds a **long-lived, per-connection streaming channel** for live PTY output (ByteRing snapshots + deltas) alongside the existing one-shot request/response ops, enabling AC-2/AC-6 re-attach without double-spawn.

### Key Constraints (from advisor + D45 ratification)

1. **Serial → per-connection threading:** Today's app-side listener is serial (one connection at a time, line-by-line). The daemon must use **per-connection threads** from the start to accommodate long-lived subscriptions without blocking the accept loop.

2. **Role inversion, protocol reuse:** Use 06-02's wire types (`SocketRequest`/`SocketResponse`/`SocketData`), euid gate, `socket_path()` SSOT **VALUE**, but relocate the server from app to daemon. Daemon binds the socket (under launchd socket-activation per D45 A1).

3. **Read ops are NOT capability-gated:** `list_live`, `attach`, `detach` must work on default installs where `allow_mutations=false`. They bypass the mutation gate; only `send_input`/`focus`/`orchestrate`/`broadcast`/`handoff`/`delegate` stay behind `allow_mutations`.

4. **Backpressure and slow clients:** A slow or dead client reading from a streaming socket must never block the PTY reader thread that feeds the ring buffer. Use bounded per-subscriber queues + timeout-based reaping.

5. **Re-attach protocol correctness:** The GUI must call `list_live` **before** any spawn to prevent AC-6 double-spawn. Idle-shutdown gates on **zero live panes**, not zero subscribers (AC-4).

---

## PART A: WIRE PROTOCOL EXTENSIONS

### A.1 New `SocketRequest` Variants (Additive to 06-02)

```rust
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SocketRequest {
    // ──── EXISTING 06-02 ────
    SendInput { id: String, text: String },
    Focus { id: String },
    Orchestrate { goal: String, dispatch: bool },
    Broadcast { text: String },
    Handoff { from: String, to: String, instruction: String },
    Delegate { parent_id: String, goal: String, max_workers: u32, depth: u32 },
    
    // ──── NEW 08-03 ────
    
    /// Query the daemon's live pane set. Returns immediately with the current
    /// snapshot. Euid-gated ONLY (no `allow_mutations` check) — must work on
    /// default installs (mutations OFF). The relaunched GUI calls this BEFORE
    /// any spawn to discover already-live ids (AC-6 anti-double-spawn).
    ListLive,
    
    /// Upgrade the current connection to a LONG-LIVED output subscription
    /// for pane `id`. On success (pane exists + alive), the server immediately
    /// sends a snapshot frame, then enters delta-mode on the same connection.
    /// The client may later send `Detach{id}` on the SAME connection to close
    /// the subscription and return to awaiting-request state, OR close the
    /// connection entirely to detach all subscriptions.
    /// 
    /// **Semantics:** one subscription per `Attach{id}` until an explicit
    /// `Detach{id}` or connection-close. Multiple `Attach{id}` on the same
    /// connection means the server MULTIPLEXES multiple subscriptions over the
    /// one TCP/UDS socket (each frame is tagged with its pane id).
    /// 
    /// **Failure modes:** pane doesn't exist / is not live → immediate error
    /// frame + connection stays in "awaiting request" state (client can try
    /// another Attach or a ListLive). This is NOT a half-upgrade; the
    /// connection only enters subscription mode on SUCCESS.
    Attach { id: String },
    
    /// Close the subscription for pane `id` (one of possibly many on this
    /// connection). Server stops sending frames for that `id`. Other active
    /// subscriptions on the same connection persist. Returns a SocketResponse
    /// one-liner. If `id` is not currently subscribed, this is a no-op (returns OK).
    /// 
    /// The client may then `Attach` a different pane on the same connection
    /// or close the connection to drop all subscriptions at once.
    Detach { id: String },
}
```

### A.2 New `SocketData` Variants

```rust
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SocketData {
    // ──── EXISTING 06-03 ────
    Mapping { tasks: Vec<DispatchEntry> },
    Broadcast { sent: Vec<String>, skipped: Vec<String> },
    Delegate { run_id: String, workers: u32 },
    
    // ──── NEW 08-03 ────
    
    /// Response to `ListLive`: the current set of live workspace ids + metadata.
    /// Mirrors [`LiveRegistry.workspaces`] for convenience; the GUI could also
    /// read the file directly, but this keeps the socket as the SSOT for "what
    /// is live right now."
    LivePanes {
        /// The live workspace ids (same set as in `agent-teams-live.json`).
        /// Empty = daemon has no live panes (may be mid-startup or idle-shutting-down).
        ids: Vec<String>,
        /// Optional metadata for each live pane (harness, pid, repo, spawned_at).
        /// Mirrors [`LiveWorkspace`] rows; present for forward-compat when the
        /// daemon populates it. A minimal reply may omit this (serde default).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workspaces: Option<Vec<LiveWorkspace>>,
    },
}
```

### A.3 New `response_code` Values

```rust
pub mod response_code {
    // ──── EXISTING 06-02+ ────
    pub const OK: &str = "OK";
    pub const DEAD_PANE: &str = "DEAD_PANE";
    pub const UNKNOWN_WORKSPACE: &str = "UNKNOWN_WORKSPACE";
    pub const FORBIDDEN: &str = "FORBIDDEN";
    pub const MUTATIONS_DISABLED: &str = "MUTATIONS_DISABLED";
    pub const BAD_REQUEST: &str = "BAD_REQUEST";
    pub const AUTONOMY_DISABLED: &str = "AUTONOMY_DISABLED";
    pub const DEPTH_EXCEEDED: &str = "DEPTH_EXCEEDED";
    pub const DELEGATE_UNAVAILABLE: &str = "DELEGATE_UNAVAILABLE";
    
    // ──── NEW 08-03 ────
    
    /// `Attach{id}` succeeded; the connection has entered streaming mode.
    /// The daemon has sent (or is about to send) the first frame. The client
    /// should expect binary snapshot+delta frames on this connection until
    /// a `Detach` or close.
    pub const STREAMING: &str = "STREAMING";
    
    /// `Attach{id}` failed: the daemon lost the pane during subscription
    /// setup. The pane WAS live at `ListLive` time but died between the list
    /// and the attach. The connection stays in "awaiting request" state;
    /// the client may try attaching a different id or issue `ListLive` again.
    pub const PANE_DIED: &str = "PANE_DIED";
}
```

---

## PART B: STREAMING PROTOCOL (OVER THE SAME UNIX DOMAIN SOCKET / TCP)

### B.1 Connection State Machine (Per-Connection, Daemon-Side)

```
     [Accept]
        ↓
   [Euid Check] ← load-bearing, unchanged from 06-02
        ↓
   [AwaitingRequest]
        ↓
        ├─→ ListLive
        │    ↓
        │    [send SocketResponse{ok:true, code:STREAMING, data:LivePanes}]
        │    ↓
        │    [stay in AwaitingRequest]
        │    ↓
        │    [ready for next command]
        │
        ├─→ SendInput / Focus / Orchestrate / Broadcast / Handoff / Delegate
        │    ↓
        │    [send SocketResponse{ok:true|false, code:..., data:...}]
        │    ↓
        │    [stay in AwaitingRequest]
        │    ↓
        │    [ready for next command]
        │
        ├─→ Attach{id}
        │    ↓
        │    [pane exists + alive? YES]
        │    ↓
        │    [SubscriptionActive] ← NEW STATE
        │    ↓
        │    [send snapshot frame + switch to streaming]
        │    ↓
        │    [send delta frames as bytes arrive]
        │
        │    [pane exists + alive? NO]
        │    ↓
        │    [send SocketResponse{ok:false, code:PANE_DIED}]
        │    ↓
        │    [stay in AwaitingRequest]
        │
        └─→ [Timeout or Client Close]
             ↓
             [Clean exit]


    [SubscriptionActive] (inside multiplexed state)
        ↓
        ├─→ [Delta frame for pane P]
        │    ↓
        │    [client reads frame]
        │    ↓
        │    [stay in SubscriptionActive]
        │
        ├─→ [Timeout (slow client, no reads for X seconds)]
        │    ↓
        │    [close connection, reap subscription]
        │    ↓
        │    [PTY reader thread is unblocked]
        │
        ├─→ [Detach{id}]
        │    ↓
        │    [remove subscription for id]
        │    ↓
        │    [send SocketResponse{ok:true, code:OK}]
        │    ↓
        │    [if any other subscriptions remain, stay in SubscriptionActive]
        │    [else return to AwaitingRequest]
        │
        └─→ [Client closes connection]
             ↓
             [drop all subscriptions for this conn]
             ↓
             [clean exit]
```

### B.2 Frame Format for Streaming Output

All frames are sent as **newline-delimited JSON** for consistency with 06-02. Each frame is one line.

#### B.2.1 Snapshot Frame (First Frame After Successful `Attach`)

```json
{
  "frame": "snapshot",
  "id": "pane-id-string",
  "code": "OK",
  "total_pushed": 12345678,
  "data_len": 4096,
  "data": "<base64-encoded recent scrollback bytes>"
}
```

**Fields:**
- `frame`: literal `"snapshot"` (discriminator for the streaming protocol).
- `id`: the pane id (allows multiplexing multiple subscriptions).
- `code`: `"OK"` on success, or an error code if the snapshot failed (pane died, ring buffer evicted).
- `total_pushed`: monotonic byte count from `ByteRing::total_pushed()` at snapshot time. The client uses this as the baseline for the next delta window.
- `data_len`: number of bytes in the snapshot (before base64 encoding).
- `data`: base64-encoded bytes from `ByteRing::recent()`. Base64 is safe for JSON and handles arbitrary binary (UTF-8 lossy might have mangled scrollback; ring buffer is raw bytes).

#### B.2.2 Delta Frame (Subsequent Frames, Sent When New Data Arrives)

```json
{
  "frame": "delta",
  "id": "pane-id-string",
  "prev_total": 12345678,
  "new_total": 12347000,
  "data": "<base64-encoded new bytes>"
}
```

**Fields:**
- `frame`: literal `"delta"`.
- `id`: the pane id.
- `prev_total`: the `total_pushed` value at the time of the last snapshot/delta sent to this client (the window's lower bound).
- `new_total`: the current `total_pushed` (window's upper bound).
- `data`: base64-encoded bytes that arrived between `prev_total` and `new_total`. This is NOT taken from the ring buffer (which may have evicted older bytes); instead, the daemon buffers new bytes per subscription **in a bounded queue** (see B.3 backpressure).

#### B.2.3 Error Frame (Sent if a Subscription Fails)

```json
{
  "frame": "error",
  "id": "pane-id-string",
  "code": "PANE_DIED",
  "detail": "workspace is no longer alive"
}
```

**Semantics:** If a pane dies while a client is subscribed, the daemon sends an error frame and **closes the subscription** but **leaves the connection open** (if there are other active subscriptions on that connection). The client must decide whether to re-attach, attach a different pane, or close.

---

## PART C: BACKPRESSURE & SLOW CLIENT HANDLING

### C.1 Per-Subscription Bounded Queue

**In the daemon, for each active subscription (id + connection):**

- Allocate a **bounded MPSC channel** (e.g., 64 KiB pending bytes, or ~10 recent delta frames).
- The PTY reader thread **sends** to this queue when new bytes arrive.
- The socket writer **receives** from the queue and sends frames to the client.
- **On queue overflow** (bounded capacity reached): the daemon has two choices, operator-selectable at build time:
  1. **Drop the subscription** (send an error frame to the client, remove from subscriptions, unblock the reader thread).
  2. **Force-resnapshot** (send a fresh snapshot frame, reset the baseline, drop intermediate deltas).

**Recommendation:** Choice (1) — drop the subscription — is simpler, more aggressive, and matches the pattern of D30 (dead panes are not silent; the client learns immediately). A slow network or hung client will fall off the edge and must re-attach if it wants more.

### C.2 Timeout-Based Reaping

**Per socket connection:**

- Set a **read timeout** (inherited from 06-02's `FAST_OP_TIMEOUT` = 5s for one-shot ops, but subscriptions are **long-lived** so a longer idle timeout is needed — e.g., 30s with no client reads → close the connection).
- If a client opens a subscription, reads a snapshot, then never reads another frame for 30s, the daemon **closes the connection** and reaps all subscriptions on it.
- This prevents a hung client from holding daemon resources forever.

**Alternative:** Use SO_KEEPALIVE on the socket to detect dead clients faster (platform-dependent).

---

## PART D: ROLE INVERSION — DAEMON SERVER IMPLEMENTATION SKETCH

### D.1 Accept Loop (Per-Connection Threading)

```rust
// In core/daemon/src/lib.rs or new core/daemon/src/socket.rs

fn listen_socket(daemon: Arc<DaemonState>, socket_path: PathBuf) {
    let listener = UnixListener::bind(&socket_path)
        .expect("bind failed");
    std::fs::set_permissions(&socket_path, Permissions::from_mode(0o600))
        .expect("chmod failed");
    
    for conn in listener.incoming() {
        match conn {
            Ok(stream) => {
                let daemon2 = daemon.clone();
                std::thread::spawn(move || {
                    handle_socket_connection(daemon2, stream);
                });
            }
            Err(e) => eprintln!("[daemon] socket accept: {e}"),
        }
    }
}
```

### D.2 Per-Connection Handler (New State Machine)

```rust
#[derive(Debug)]
enum ConnState {
    AwaitingRequest,
    SubscriptionActive(HashMap<String, SubscriptionHandle>),
}

struct SubscriptionHandle {
    id: String,
    // MPSC receiver for delta frames queued by the PTY reader.
    rx: mpsc::Receiver<DeltaFrame>,
    // Last total_pushed sent (baseline for next delta window).
    last_total: u64,
}

fn handle_socket_connection(daemon: Arc<DaemonState>, stream: UnixStream) {
    use std::io::{BufRead, BufReader, Write};
    
    // Euid gate (unchanged from 06-02).
    if !peer_allowed(&stream) {
        let _ = stream.write_all(
            format!("{{\"ok\":false,\"code\":\"{}\"}}\n", response_code::FORBIDDEN)
                .as_bytes()
        );
        return;
    }
    
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut writer = stream;
    let mut state = ConnState::AwaitingRequest;
    let mut read_buf = String::new();
    
    // Long-lived connection: keep reading until close or error.
    loop {
        read_buf.clear();
        
        // Read one line (with timeout for slow clients).
        writer.set_read_timeout(Some(Duration::from_secs(30))).ok();
        match reader.read_line(&mut read_buf) {
            Ok(0) => break, // Client closed.
            Ok(_) => {},
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Timeout: client didn't send a command for 30s. Close.
                break;
            }
            Err(e) => {
                eprintln!("[daemon] socket read: {e}");
                break;
            }
        }
        
        // Route based on current state.
        match &mut state {
            ConnState::AwaitingRequest => {
                let req: SocketRequest = match serde_json::from_str(&read_buf) {
                    Ok(r) => r,
                    Err(_) => {
                        send_response(&mut writer, SocketResponse::err(
                            response_code::BAD_REQUEST,
                            "invalid JSON"
                        ));
                        continue;
                    }
                };
                
                match req {
                    SocketRequest::ListLive => {
                        let live = daemon.list_live();
                        let resp = SocketResponse::ok("live panes")
                            .with_data(SocketData::LivePanes {
                                ids: live.iter().map(|w| w.id.clone()).collect(),
                                workspaces: Some(live),
                            });
                        send_response(&mut writer, resp);
                    }
                    
                    SocketRequest::Attach { id } => {
                        match daemon.attach(&id) {
                            Ok((snapshot, baseline)) => {
                                // Send snapshot frame.
                                let frame = serde_json::json!({
                                    "frame": "snapshot",
                                    "id": &id,
                                    "code": "OK",
                                    "total_pushed": baseline,
                                    "data_len": snapshot.len(),
                                    "data": base64_encode(&snapshot),
                                });
                                send_frame(&mut writer, frame);
                                
                                // Transition to subscription state.
                                if let ConnState::AwaitingRequest = state {
                                    state = ConnState::SubscriptionActive(HashMap::new());
                                }
                                if let ConnState::SubscriptionActive(subs) = &mut state {
                                    let (tx, rx) = mpsc::channel(64 * 1024);
                                    daemon.subscribe(&id, tx);
                                    subs.insert(id, SubscriptionHandle {
                                        id,
                                        rx,
                                        last_total: baseline,
                                    });
                                }
                            }
                            Err(e) => {
                                send_response(&mut writer, SocketResponse::err(
                                    response_code::PANE_DIED,
                                    e
                                ));
                            }
                        }
                    }
                    
                    SocketRequest::SendInput { id, text } => {
                        let result = daemon.write_to_pane(&id, &text);
                        send_response(&mut writer, result);
                    }
                    
                    // ... other one-shot ops (Focus, Orchestrate, etc.)
                    
                    SocketRequest::Detach { .. } => {
                        // Error: can only detach in subscription state.
                        send_response(&mut writer, SocketResponse::err(
                            response_code::BAD_REQUEST,
                            "detach only valid in subscription state"
                        ));
                    }
                    
                    _ => {}
                }
            }
            
            ConnState::SubscriptionActive(subs) => {
                // In subscription mode, parse the request. If it's `Detach`, remove
                // the subscription. Otherwise, error (can't do one-shot ops while
                // streaming). This design choice keeps subscriptions exclusive.
                let req: SocketRequest = match serde_json::from_str(&read_buf) {
                    Ok(r) => r,
                    Err(_) => {
                        send_response(&mut writer, SocketResponse::err(
                            response_code::BAD_REQUEST,
                            "invalid JSON"
                        ));
                        continue;
                    }
                };
                
                match req {
                    SocketRequest::Detach { id } => {
                        subs.remove(&id);
                        let resp = if subs.is_empty() {
                            // No more subscriptions; return to awaiting request.
                            state = ConnState::AwaitingRequest;
                            SocketResponse::ok("detached")
                        } else {
                            SocketResponse::ok("detached")
                        };
                        send_response(&mut writer, resp);
                    }
                    
                    _ => {
                        send_response(&mut writer, SocketResponse::err(
                            response_code::BAD_REQUEST,
                            "cannot issue one-shot ops while in subscription mode"
                        ));
                    }
                }
                
                // Poll subscriptions for pending delta frames and send them.
                for (_, sub) in subs.iter_mut() {
                    if let Ok(delta) = sub.rx.try_recv() {
                        let frame = serde_json::json!({
                            "frame": "delta",
                            "id": &sub.id,
                            "prev_total": sub.last_total,
                            "new_total": delta.new_total,
                            "data": base64_encode(&delta.data),
                        });
                        send_frame(&mut writer, frame);
                        sub.last_total = delta.new_total;
                    }
                }
            }
        }
    }
}
```

---

## PART E: GUI CLIENT RE-ATTACH PROTOCOL (main.js / frontend)

### E.1 Flow (AC-2, AC-6)

```javascript
// On relaunch:
async function re_attach() {
  // 1. Query the daemon's live set (read-only, no mutations gate).
  const liveResponse = await invoke_socket('list_live');
  if (!liveResponse.ok) {
    // Daemon down or error. Fall back to cold start (D19/D20 conversation-resume).
    cold_fallback();
    return;
  }
  
  const { ids } = liveResponse.data; // Set of live workspace ids from daemon.
  
  // 2. For each STORED workspace id, check if it's in the live set.
  for (const storedId of localStorage.getItem('workspaces')) {
    if (ids.includes(storedId)) {
      // FOUND: this pane is still live in the daemon.
      // Do NOT spawn; instead, re-attach to the existing pane.
      await attach_to_live_pane(storedId);
    } else {
      // NOT in live set: daemon doesn't have it.
      // Fall back to conversation-level resume (Tier 2, D19/D20).
      await cold_resume_pane(storedId);
    }
  }
}

async function attach_to_live_pane(paneId) {
  // Open a LONG-LIVED subscription on the same socket.
  // The socket connection sends:
  // 1. A snapshot frame (recent scrollback).
  // 2. Subsequent delta frames as bytes arrive.
  
  const subscription = await invoke_socket_stream('attach', { id: paneId });
  
  // subscription is an async iterator of frames.
  for await (const frame of subscription) {
    if (frame.frame === 'snapshot') {
      // Repaint xterm with the snapshot.
      xterm_repaint(paneId, base64_decode(frame.data));
      term.scrollToBottom();
    } else if (frame.frame === 'delta') {
      // Append delta to xterm.
      xterm_append(paneId, base64_decode(frame.data));
    } else if (frame.frame === 'error') {
      // Pane died while we were attaching. Fall back to cold resume.
      await cold_resume_pane(paneId);
      break;
    }
  }
}

async function cold_resume_pane(paneId) {
  // Tier 2: re-create the pane and call --resume / --continue.
  // This is the EXISTING D19/D20 path, unchanged.
  const harness = localStorage.getItem(`harness_${paneId}`);
  const sessionId = localStorage.getItem(`session_id_${paneId}`);
  await invoke('spawn_workspace', {
    id: paneId,
    harness,
    repo: getCurrentRepo(),
    session_id: sessionId,
    resume: true,
  });
}
```

### E.2 Key Invariant (Anti-Double-Spawn)

**The GUI MUST call `list_live` BEFORE spawning anything.** This query happens at relaunch, before any workspace open. The `ids` from `list_live` become the source of truth for "what is already live." If a stored workspace id is NOT in the live set, the GUI spawns (or cold-resumes) it. If it IS in the live set, the GUI attaches (never spawns).

---

## PART F: BACK-COMPAT WITH 06-02 ONE-SHOT OPS

### F.1 Existing Ops (Unchanged)

The daemon's socket server responds to `SendInput`, `Focus`, `Orchestrate`, `Broadcast`, `Handoff`, `Delegate` **exactly as the app did in 06-02** — one-line request, one-line response, same capability gates.

**Difference:** The daemon is now the server, and the **app is a client** (or goes away entirely, replaced by socket calls; this is deferred pending an architectural call on whether GUI spawns/closes are also socket ops).

### F.2 MCP Sidecar (Trivial Cutover)

The sidecar (`agent-teams-mcp`) currently dials the app's socket. With Sub-build 3, it dials the **daemon's socket instead** — same path (`socket_path(state_root)`), same ops, same request/response format. The sidecar code needs **zero changes** to the request/response marshalling; only the **connection establishment** moves from app to daemon.

---

## PART G: CAPABILITY GATING (Load-Bearing Correctness)

### G.1 Gate Order (Critical for Re-Attach on Default Installs)

```
[Accept]
   ↓
[Euid Check] ← ALWAYS (unchanged from 06-02, load-bearing same-user gate)
   ↓
[Parse Request]
   ↓
├─→ [ListLive / Attach / Detach]
│    ↓
│    [Euid-gated ONLY. No `allow_mutations` check.]
│    [These MUST work on default installs (mutations OFF) so re-attach works.]
│    ↓
│    [Proceed]
│
└─→ [SendInput / Focus / Orchestrate / Broadcast / Handoff / Delegate]
     ↓
     [`allow_mutations` gate: if OFF → error MUTATIONS_DISABLED]
     ↓
     [Proceed]
```

**Why this matters:** On a default install, `allow_mutations=false`. If `list_live` and `attach` were behind this gate, a relaunched GUI could never re-attach on the default config. The read-side ops must bypass `allow_mutations`.

### G.2 Write-Path Input Hardening (REQUIRED on `SendInput`)

The euid + `allow_mutations` gates are *who-may-write* checks. They do NOT sanitize the *payload*. Inside the same-user trust boundary, the GUI's `write_to_pane` still applies two payload defenses that the daemon's `handle_write_to_pane` (08-T4) does NOT — it writes raw bytes after the D30 `is_alive` gate. The accept loop MUST replicate both BEFORE calling `handle_write_to_pane`, or lift them into `agent_teams_core` for shared reuse:

- **AC-WRITE-1 (normalize):** The accept loop MUST apply `normalize_input` (reject interior `\n`/`\r` and any control character; append the single submit `\r`) to every `SendInput.text` before `handle_write_to_pane`. Without it a same-user MCP client could inject a second TUI line (sneak an extra "yes") or drive the TUI via ESC/Ctrl-C/tab/DEL — the exact Model-A "literal single-line text only" defense (security review A.4 / D38). Non-normalizable input → `BAD_REQUEST`, never written.
- **AC-WRITE-2 (split-submit):** For `harness_needs_split_submit` harnesses (every interactive agent TUI; only bash is exempt) the body and the lone `\r` MUST be SEPARATE PTY writes with a per-harness, payload-scaled settle between them (`split_settle_ms`). A single glued write is swallowed mid-paste by the Ink/paste-burst coalescers — the original bug this was built to fix. Either port the GUI's two-phase `write_to_pane` body or add a `handle_split_write` companion gated identically.

Both `normalize_input` and `harness_needs_split_submit`/`split_settle_ms` currently live only in `app/src-tauri/src/lib.rs`. Preferred: move them into `agent_teams_core` so the GUI and the daemon accept loop share ONE implementation (no second write path drifting from the first).

---

## PART H: IDLE SHUTDOWN & PANE LIVENESS

### H.1 Pane Liveness Definition

A pane is **live** iff:
- Its entry exists in `daemon.sups` (the `Supervisor` struct).
- The underlying `child` process has not exited (checked via `child.try_wait()`).

A pane **becomes dead** when:
- The child process exits (any reason: user quit, panic, system kill).
- The operator explicitly closes it (a socket `close` op, deferred).

### H.2 Idle Shutdown Gate

The daemon self-exits **when**:
- Zero live panes (no `Supervisor` entries in `daemon.sups`).
- For a grace window (e.g., 60s) with no spawns/closes/activity.

The daemon **does NOT shut down** if:
- Any pane is live, even if the GUI is disconnected.
- Clients are connected but inactive (idle subscriptions count as activity? TBD — simpler: activity = actual PTY writes, not just subscriptions; let subscriptions time out on their own).

---

## PART I: ACCEPTANCE CRITERIA MAPPING

| AC | Validation | Implementation Note |
|----|-----------|---------------------|
| **AC-1** | Agent survives app quit | Master fd moves to daemon; daemon outlives app quit by design (launchd supervision). No SIGHUP on GUI exit. |
| **AC-2** | Re-attach, no re-spawn | `list_live` query → `attach{id}` on each live id → snapshot+deltas. GUI never spawns an already-live id. |
| **AC-3** | Cold fallback | ID not in `list_live` → re-create + `--resume`/`--continue` (Tier 2, unchanged). |
| **AC-4** | Clean idle shutdown | Zero live panes for grace window → exit, clearing socket + registry. Non-zero panes block shutdown. |
| **AC-5** | No orphans | Idle shutdown cleans socket + runs worktree sweep. Per-pane close removes entry. |
| **AC-6** | Anti-double-spawn | `list_live` BEFORE spawn; GUI attaches known-live ids instead of spawning them. |

---

## PART J: SUMMARY TABLE — PROTOCOL AT A GLANCE

| Aspect | Old (06-02, app) | New (08-03, daemon) |
|--------|------------------|----------------------|
| **Server** | App process (in-GUI) | Daemon process |
| **Accept loop** | Serial (one conn at a time) | Per-connection threads |
| **One-shot ops** | Unchanged (SendInput, Focus, etc.) | Moved to daemon, unchanged protocol |
| **Output delivery** | app calls `read_output` → whole buffer | Daemon streams snapshot + deltas to client |
| **Re-attach** | N/A (didn't survive quit) | `list_live` → `attach{id}` → snapshot+deltas |
| **Socket path** | Daemon-determined (launchd A1) | Same `socket_path()` SSOT VALUE |
| **Euid gate** | Post-accept in `serve_socket_conn` | Post-accept in daemon handler |
| **Cap gate (`allow_mutations`) | Gating all ops | Gating mutating ops ONLY; read ops bypass |
| **Backpressure** | N/A (one-line request/response) | Per-subscription bounded queue + timeout |
| **Timeout model** | Per-op window (FAST_OP_TIMEOUT / ORCHESTRATE_TIMEOUT) | FAST_OP_TIMEOUT for request read; 30s idle for subscriptions |

---

## Final Note on Design Choices

1. **Multiplexed subscriptions on one connection:** This design allows a single GUI window to open multiple output streams to different panes over one socket connection, reducing file-descriptor pressure. The alternative (per-pane per-connection) would use more fds but isolate backpressure perfectly.

2. **Detach as a request (not implicit close):** Allows a client to manage multiple subscriptions on one connection. If a client wants to close all, it just closes the connection.

3. **Newline-delimited JSON frames:** Consistent with 06-02's wire format. Snapshot/delta frames use a `"frame"` discriminator for clarity.

4. **Base64 encoding:** Safe for arbitrary binary in JSON; handles non-UTF-8 PTY output.

5. **No streaming for one-shot ops:** Subscription mode is **separate** from one-shot mode. A connection is either awaiting a request (one-shot) or streaming subscriptions. Simpler state machine, clearer semantics.

This completes the Sub-build 3 protocol design.
