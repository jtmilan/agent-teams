# Phase 08 — Sub-build 3 HARDENED Socket Design (role inversion + streaming)

*Ground-truthed design, 2026-06-25. **SUPERSEDES the DRAFT [`08-03-SUBBUILD3-SOCKET-DESIGN.md`](08-03-SUBBUILD3-SOCKET-DESIGN.md)** (flagged "single read-only Explore agent's proposal; NOT yet ground-truthed"). This document re-verifies every load-bearing claim in that draft against the CURRENT source tree (post-08-T4 Sub-build 2), folds in the must-fix checklist from [`08-SECURITY-REVIEW-daemon-socket.md`](08-SECURITY-REVIEW-daemon-socket.md), and bakes the security findings in as design constraints rather than appendix notes. The 08-03 draft remains on disk for provenance; do NOT build from it — build from this.*

> **Status:** REVIEW INPUT for a go/no-go on the gated Sub-build 3 build. No source was modified in producing it. Every code claim cites a `file:line` verified against the working tree at HEAD `bd4afe2`.

---

## §0. Supersedes 08-03 draft — claim-by-claim re-verification

The 08-03 draft cited pre-08-T4 line numbers (it referenced `lib.rs:3084` for the per-request `allow_mutations` read, `lib.rs:2800–3400` for the socket code, etc.). Sub-build 2 (08-T4) landed `core/daemon/src/{sups,handlers,reattach,registry_writer}.rs` and the app's `lib.rs` grew to 18,965 lines, shifting every offset. The table below re-verifies each load-bearing claim against current source.

| # | Draft claim | Verdict | Current ground truth (file:line) |
|---|-------------|---------|----------------------------------|
| 1 | Today's app-side listener is **serial** (one connection at a time). | **CONFIRMED** | `spawn_socket_listener` runs `for conn in listener.incoming() { serve_socket_conn(&app, stream) }` on ONE thread — `app/src-tauri/src/lib.rs:12485-12494`. No per-connection spawn. |
| 2 | Wire types `SocketRequest`/`SocketResponse`/`SocketData`/`response_code`/`socket_path` live in `core/mcp` and are the shared SSOT. | **CONFIRMED** | `SocketRequest` `core/mcp/src/lib.rs:294`; `SocketResponse` `:484`; `SocketData` `:449`; `response_code` `:515`; `socket_path` `:257`. |
| 3 | `handle_socket_request` reads `allow_mutations` **per-request** (not cached). | **CONFIRMED — but corrected scope** | Per-request read at `app/src-tauri/src/lib.rs:7304-7307`. CORRECTION: it gates **every** op including would-be read ops — there is no read-op bypass today because no read ops exist. (Draft cited `lib.rs:3084`; stale offset.) |
| 4 | Euid gate (`getpeereid`, NOT `SO_PEERCRED`) is the load-bearing access control, post-accept. | **CONFIRMED** | `socket_peer_euid` via `libc::getpeereid` `app/src-tauri/src/lib.rs:6908-6920`; `peer_allowed` `:6892`; gate applied in `serve_socket_conn` `:12389-12390`; FORBIDDEN reject `:12440`. |
| 5 | `normalize_input` rejects interior `\n`/`\r` and all control chars, appends one `\r`. | **CONFIRMED — corrected submit byte** | `normalize_input` `app/src-tauri/src/lib.rs:6870-6887`. CORRECTION: the appended submit byte is **CR `\r`**, not LF `\n` (the draft + the `SocketRequest::SendInput` doc-comment at `core/mcp/src/lib.rs:295-299` both still say `\n`; the implementation switched to `\r` — raw-mode TUIs bind Enter to CR). |
| 6 | The GUI `write_to_pane` is the ONE gated write (D30 `is_alive`) + the split-submit two-phase write. | **CONFIRMED** | `write_to_pane` `app/src-tauri/src/lib.rs:1339`; D30 gate `:1384-1386`; split-submit branch `:1387-1396`; deferred lone-`\r` write `:1408-1417`. |
| 7 | `harness_needs_split_submit` / `split_settle_ms` exist app-side only. | **CONFIRMED — corrected coverage** | `harness_needs_split_submit` `app/src-tauri/src/lib.rs:1455-1461`; `split_settle_ms` `:1431-1441`. CORRECTION: split-submit now applies to **every harness except bash** (`!matches!(h, Harness::Bash)`) — claude/opencode joined the coalescing set since the draft. Neither symbol exists in `agent_teams_core` or `core/daemon` (grep-confirmed). |
| 8 | The daemon's `handle_write_to_pane` is **RAW** (no normalize, no split-submit). | **CONFIRMED — load-bearing** | `core/daemon/src/handlers.rs:44-53`: a single `sup.write(data)` after the D30 gate. Its own doc-comment (`handlers.rs:31-43`) already names this the "SUB-BUILD 3 TRANSFER OBLIGATION" and points at the 08-03 draft. |
| 9 | `ByteRing::recent()` / `total_pushed()` are the streaming substrate. | **CONFIRMED — but no delta cursor** | `recent()` `core/ringbuf/src/lib.rs:79`; `total_pushed()` `:102`; `evicted()` `:117`. CRITICAL CORRECTION: ByteRing has **NO `since(position)` / delta / cursor** API — explicitly deferred to Sub-build 3 (`core/ringbuf/src/lib.rs:9-15, 99-101`). The draft's delta-frame design assumes a per-subscriber byte window that does NOT exist yet. |
| 10 | `LiveRegistry`/`LiveWorkspace` mirror the live pane set for `ListLive`. | **CONFIRMED** | `LiveWorkspace` `core/mcp/src/lib.rs:162`; `LiveRegistry` `:183`; `read_registry` `:218`; `LiveRegistry::live_ids` `:201`. |
| 11 | Re-attach is a pure partition over the registry (anti-double-spawn). | **CONFIRMED — already built** | `partition_reattach(registry, stored_ids) -> HashMap<String, ReattachDecision{Reattach|ColdResume}>` ALREADY EXISTS at `core/daemon/src/reattach.rs:39-56`. The draft proposed this as future GUI JS; the pure decision is landed and unit-tested. |
| 12 | Idle-shutdown gates on **zero live panes**, not zero subscribers; GUI presence is not a trigger. | **CONFIRMED** | `idle_shutdown_decision` `core/daemon/src/lifecycle.rs:43-63`: `live_panes >= 1 → HoldOpen`; `gui_attached` deliberately ignored (`:49-52`). Driver `IdleTicker::spawn` `core/daemon/src/idle_tick.rs:114`. |
| 13 | A1 launchd socket-activation; A2 self-bind must NOT be a runtime fallback. | **CONFIRMED — A1 now real, not a stub** | `LaunchdSocketActivation::acquire_listener` is a FULL `launch_activate_socket(3)` FFI impl `core/daemon/src/launch.rs:101-204` (no longer `todo!()`, contrary to the 08-phase memory). A2 `DoubleFork` `:216-234` is doc-flagged dev/test-only and "CANNOT coexist with AC-4 idle-shutdown in production" (`:212-214`). |
| 14 | `ListLive`/`Attach`/`Detach`/`STREAMING`/`PANE_DIED`/`LivePanes` are net-new additive variants. | **CONFIRMED** | grep over `core/` + `app/src-tauri/src/` finds ZERO occurrences of these as enum variants/codes (only unrelated substrings: a `with_data` "Attach a payload" doc, a "STREAMING worker log" comment). The draft's protocol additions are genuinely additive to `SocketRequest`/`SocketData`/`response_code`. |
| 15 | Per-op timeout SSOT (`op_timeout`, `FAST_OP_TIMEOUT`) covers the wedged-peer bound. | **CONFIRMED** | `op_timeout` `core/mcp/src/lib.rs:349`; `FAST_OP_TIMEOUT=5s` `:363`; `ORCHESTRATE_TIMEOUT=180s` `:369`; `SYNTHESIZE_TIMEOUT=780s` `:379`. Applied in `serve_socket_conn` after parse `app/src-tauri/src/lib.rs:12406-12408`. |
| 16 | The GUI keeps a byte-cursor delta path the daemon read handler does NOT use. | **CONFIRMED** | GUI `read_output_delta` → `PaneBuffer::delta(since) -> (start, bytes)` `app/src-tauri/src/lib.rs:1544` + `core/supervisor/src/lib.rs:980-986` (clamp/self-heal on stale cursor). Daemon `handle_read_output` uses the whole-window `recent_ring().recent()` `core/daemon/src/handlers.rs:80-90`. |
| 17 | The daemon has a wired socket server already. | **STALE / FALSE** | There is NO socket server in `core/daemon`. `main.rs` is a Sub-build-1 stub that prints "launch mechanism unresolved … exiting" (`core/daemon/src/main.rs:8-17`); the handlers are explicitly "NOT wired to a socket server here" (`handlers.rs:5-7`). Sub-build 3 builds this server from scratch. |
| 18 | Idle-shutdown clears the registry on exit (AC-5). | **CONFIRMED** | `clear_live_registry` writes `{app_pid:None, workspaces:[]}` `core/daemon/src/registry_writer.rs:70-79`; the security checklist's `live_registry_write(..., Vec::new())` line maps to this. |

**Net effect of re-verification:** the draft's *architecture* is sound and most of its supporting machinery (re-attach partition, idle decision, A1 FFI, ring buffer, registry writer) is already landed and tested. The draft's *citations* were uniformly stale, and three substantive corrections matter for the build: (a) the submit byte is CR `\r` not LF `\n` (claim 5); (b) split-submit is now all-harnesses-but-bash (claim 7); (c) **there is no delta cursor on ByteRing** (claim 9) — the single biggest piece of net-new work the streaming protocol depends on.

---

## §1. Scope & invariants carried forward

Sub-build 3 inverts the 06-02 UDS control plane: the **daemon becomes the socket server**, the **GUI and MCP sidecar become clients**, and a **long-lived per-connection streaming channel** is added for live PTY output so a relaunched GUI re-attaches to already-live panes (AC-2/AC-6) instead of double-spawning.

Sound parts of the draft kept verbatim (with corrected citations):

- **Role inversion, protocol reuse.** Reuse the `core/mcp` wire SSOT (claim 2). The daemon binds the socket; the app and sidecar dial it at the same `socket_path(state_root)` (`core/mcp/src/lib.rs:257`).
- **Per-connection threads** (not serial). Mandatory from the first line of the server, not a later optimization (security Finding 2.1, claim 1).
- **`ListLive` / `Attach` / `Detach`** as net-new ops (claim 14), with multiplexed subscriptions over one connection, snapshot+delta frames, base64 binary, and the `list_live`-before-spawn anti-double-spawn invariant (claim 11/14).
- **Snapshot+delta framing** over newline-delimited JSON, consistent with the 06-02 wire form.

---

## §2. Baked-in security must-fixes (design constraints, not appendix)

These fold the `08-SECURITY-REVIEW-daemon-socket.md` must-fix checklist into the design as hard constraints. Each is a build gate.

### MF-A — Per-connection threading from the start (Finding 2.1, Critical)

The accept loop MUST spawn one thread per accepted connection BEFORE any streaming code exists. A serial loop plus a long-lived subscription is a self-DoS: one slow subscriber blocks `accept()` for every other client and every one-shot op.

- **Seam:** the daemon's new accept loop (does not exist yet). Mirror the app's `spawn_socket_listener` shape (`app/src-tauri/src/lib.rs:12485`) but replace `serve_socket_conn(&app, stream)` with `std::thread::spawn(move || handle_conn(state.clone(), stream))`.
- **Listener provenance:** the `UnixListener` comes from `LaunchMechanism::acquire_listener` (`core/daemon/src/launch.rs:71`) — A1 in production (`:101`), NOT a fresh `UnixListener::bind` (that is the A2 self-bind path the daemon must never take in production; MF-F).
- **Panic boundary:** carry the app's `catch_unwind(AssertUnwindSafe(...))` around the per-request handler call (the app does this at `app/src-tauri/src/lib.rs:12414-12433`) so one panicked connection thread never takes the listener down. With per-connection threads the blast radius is already one connection; the catch keeps a poisoned-mutex panic from aborting the process.

### MF-B — Bounded per-subscriber queue + write timeout (Finding 2.1, Critical)

A slow/dead subscriber must NEVER block the PTY reader thread that feeds the ring buffer.

- Each active subscription owns a **bounded** `mpsc` channel (cap by frame-count, e.g. 256 delta frames, or by pending bytes, e.g. 256 KiB — pick one and assert it; the draft's "64 KiB pending bytes" is a reasonable floor).
- The PTY reader **`try_send`s** to the queue; on a full queue it does NOT block — it **drops the subscription** (sends an `error` frame, removes it, unblocks itself). This matches the D30 "dead is never silent" discipline.
- The socket **writer** sets `stream.set_write_timeout(Some(FAST_OP_TIMEOUT))` (`core/mcp/src/lib.rs:363`, 5s) around every frame `write_all`; a write timeout reaps the connection and all its subscriptions.
- **Decision (resolving the draft's "drop vs force-resnapshot" choice):** **drop the subscription** on overflow. Simpler, aggressive, and the client already has a re-attach path (`partition_reattach` → `Attach`). Force-resnapshot adds a code path that can itself overflow. The dropped client re-attaches and gets a fresh snapshot — identical end state, less code.

### MF-C — Per-request `allow_mutations` read (Finding 1.1, High)

The daemon MUST read `allow_mutations` **fresh from `mcp-config.json` on every mutating request** — never cache at startup. A long-lived daemon that caches the flag silently ignores an operator toggle.

- **Seam:** replicate the app's per-request read (`app/src-tauri/src/lib.rs:7304-7307`: `read_mcp_config(&st.state_root).allow_mutations`). The config path SSOT is `mcp_config_path(state_root)` (`core/mcp/src/lib.rs:263`). Absent/malformed config ⇒ mutations OFF (fail safe).
- This is cheap (one small file read per mutating op) and is the ratified choice over SIGHUP reload.

### MF-D — Read ops euid-gated only; mutating ops behind `allow_mutations` (Finding 1.4, Medium; corrects current code)

Today the app gates **every** op behind `allow_mutations` (claim 3) because there are no read ops. Sub-build 3 introduces read ops (`ListLive`/`Attach`/`Detach`) that MUST work on a default install (`allow_mutations=false`), or re-attach can never happen on the default config.

- **Gate order per request:** `[accept] → [euid check: peer_allowed] → [parse] → branch:`
  - `ListLive` / `Attach` / `Detach` → **euid-gated ONLY**. No `allow_mutations` check.
  - `SendInput` / `Focus` / `Orchestrate` / `Broadcast` / `Handoff` / `Synthesize` / `Delegate` → euid **and** the MF-C per-request `allow_mutations` gate, else `MUTATIONS_DISABLED` (`core/mcp/src/lib.rs:526`).
- **Rationale this is safe:** read ops expose only same-user PTY scrollback the user could already read by attaching the GUI; the cross-pane info-leak within one euid is the ACCEPTED finding (2.3) under the stated trust model (same `state_root`, same euid). No mutation crosses the read-op gate.

### MF-E — WRITE-PATH: daemon `SendInput` MUST go through `normalize_input` + split-submit (load-bearing)

This is the single most important correctness/security constraint of the build. The daemon's `handle_write_to_pane` is **RAW** (claim 8): it writes `data` directly after only the D30 `is_alive` gate (`core/daemon/src/handlers.rs:44-53`). The euid + `allow_mutations` gates are *who-may-write* checks; they do **not** sanitize the *payload*. Without normalize + split-submit, a same-user socket peer (cron, SSH session, a rogue MCP client dialing directly) can:

1. **Inject a second TUI line** — sneak an extra "yes"/approval past the Model-A "literal single line only" invariant (the exact A.4/D38 finding) — because nothing rejects an interior `\n`/`\r`.
2. **Drive the TUI via control bytes** — ESC/Ctrl-C/tab/DEL to abort generation, walk history, trigger completion — because nothing rejects control characters.
3. **Silently swallow the task** — a body glued to its submit `\r` is folded into the composer by every interactive harness's paste/Ink coalescer (claim 6/7), so the task buffers but never submits.

**Design decision — lift, do not duplicate.** Move the two payload defenses into `agent_teams_core` so the GUI accept path and the daemon accept loop share ONE implementation and can never drift:

- **Lift `normalize_input`** (`app/src-tauri/src/lib.rs:6870-6887`) → `agent_teams_core::normalize_input(text) -> Result<String, &'static str>`. Pure, no deps, already unit-test-shaped. The app then calls the core function; the daemon calls the same.
- **Lift `harness_needs_split_submit`** (`:1455`) and **`split_settle_ms`** (`:1431`) → `agent_teams_core`. These need `Harness`; if `Harness` is app-local, either move the minimal `Harness` enum (or its `descriptor().wire` mapping) into core, or thread the harness's already-stored wire string. The daemon's `DaemonSups<Supervisor>` already holds `Supervisor.harness` (`core/supervisor/src/lib.rs:992`), so the daemon can read the per-pane harness under `with_mut` (`core/daemon/src/sups.rs:109`).
- **Add `handle_split_write` to `core/daemon/src/handlers.rs`** (companion to `handle_write_to_pane`) that, under one `with_mut` lock acquisition: applies the D30 gate, splits the body from the lone `\r` for `harness_needs_split_submit` harnesses, writes the body, releases the lock, sleeps `split_settle_ms(harness, body_len)` OUTSIDE the lock, then re-acquires and writes the lone `\r` — exactly the two-phase shape of the GUI `write_to_pane` (`:1378-1418`). The accept loop calls `normalize_input` FIRST (non-normalizable → `BAD_REQUEST`, never written), then `handle_split_write`.
- **Submit byte is CR `\r`** (claim 5 correction), and the `SocketRequest::SendInput` doc-comment in `core/mcp/src/lib.rs:295-299` should be corrected from `\n` to `\r` as part of this lift (it currently lies).

> **AC-WRITE-1 (normalize):** every `SendInput.text` passes `normalize_input` before any PTY write. Interior newline / control char → `BAD_REQUEST`.
> **AC-WRITE-2 (split-submit):** for every harness except bash, body and lone `\r` are SEPARATE PTY writes with a `split_settle_ms` settle between them.

### MF-F — A1 launchd-only; A2 never as a runtime fallback (Finding 3.1, High)

- Production acquires its listener via `LaunchdSocketActivation::acquire_listener` (`core/daemon/src/launch.rs:101`, real `launch_activate_socket(3)` FFI). On A1 failure it **fails loud and exits** — it MUST NOT fall through to `DoubleFork`/`bind_listener_at_path` (`:216`/`:251`). The doc-comment already states A2 "CANNOT coexist with AC-4 idle-shutdown in production" (`:212-214`).
- A2 (`DoubleFork`) stays a `--dev`-only escape hatch for running outside launchd. The launch mechanism is a CLI/config choice at process start, never an automatic fallback when A1 errors.
- The plist `Sockets/Listeners/SockPathName` mirrors `socket_path(state_root)` (`core/daemon/src/install.rs:11, 74`); the daemon's `SOCKET_NAME` key ("Listeners", `launch.rs:104`) MUST match the plist key (`install.rs:72`).

### MF-G — Default-off `allow_mutations` (Finding 1.4, Medium)

The persistent socket widens exposure: it is reachable by any same-user process whenever the daemon is up, not just during GUI runtime. The `allow_mutations` gate is now the ONLY thing between every same-user process and write access.

- The shipped default `mcp-config.json` MUST keep `allow_mutations: false`. Sub-build 3 changes NOTHING about this default. `read_mcp_config` already treats absent/malformed config as OFF (fail safe).
- Read ops (MF-D) are reachable on the default install by design; that is the re-attach path and exposes only same-user-readable scrollback.

---

## §3. Wire protocol additions (additive to `core/mcp`)

All additive — confirmed net-new (claim 14). These extend the existing enums in `core/mcp/src/lib.rs`.

### 3.1 `SocketRequest` (new variants — extend the enum at `core/mcp/src/lib.rs:294`)

```rust
/// Query the daemon's live pane set. Returns immediately. EUID-GATED ONLY
/// (no allow_mutations check — MF-D). The relaunched GUI calls this BEFORE
/// any spawn to discover already-live ids (AC-6 anti-double-spawn).
ListLive,

/// Upgrade THIS connection to a long-lived output subscription for pane `id`.
/// On success the server sends a snapshot frame then enters delta mode on the
/// same connection. Multiplexed: multiple Attach{id} on one connection stream
/// several panes, each frame tagged with its `id`. EUID-GATED ONLY (MF-D).
/// Failure (pane absent / died during setup) → error response; the connection
/// stays in awaiting-request state (no half-upgrade).
Attach { id: String },

/// Close the subscription for pane `id` on this connection. No-op (OK) if not
/// subscribed. Other subscriptions persist; closing the connection drops all.
/// EUID-GATED ONLY (MF-D).
Detach { id: String },
```

### 3.2 `SocketData` (new variant — extend the enum at `core/mcp/src/lib.rs:449`)

```rust
/// Response to ListLive: the live workspace ids + optional metadata. Mirrors
/// LiveRegistry.workspaces. `workspaces` may be omitted (serde default) for a
/// minimal reply.
LivePanes {
    ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workspaces: Option<Vec<LiveWorkspace>>,
},
```

`LiveWorkspace` is already the right shape (`core/mcp/src/lib.rs:162`).

### 3.3 `response_code` (new codes — extend the module at `core/mcp/src/lib.rs:515`)

```rust
/// Attach succeeded; the connection has entered streaming mode.
pub const STREAMING: &str = "STREAMING";
/// Attach failed: the pane was live at ListLive time but died during setup.
pub const PANE_DIED: &str = "PANE_DIED";
```

### 3.4 Streaming frames (newline-delimited JSON, one frame per line)

Three frame kinds, discriminated by `"frame"`:

- **snapshot** — first frame after a successful `Attach`: `{frame:"snapshot", id, code:"OK", baseline:<total_pushed>, data_len, data:<base64(recent())>}`. `baseline` is `ByteRing::total_pushed()` at snapshot time (`core/ringbuf/src/lib.rs:102`); `data` is `recent()` (`:79`), base64'd (binary-safe for non-UTF-8 PTY bytes).
- **delta** — `{frame:"delta", id, prev_total, new_total, data:<base64(new bytes)>}`. **See §4 for the substrate this requires** — the new bytes are NOT read from `recent()` (which evicts), they come from the per-subscriber queue (MF-B).
- **error** — `{frame:"error", id, code:"PANE_DIED", detail}`. Closes that one subscription; the connection stays open if other subscriptions remain.

### 3.5 `op_timeout` interaction

`ListLive` is fast → `FAST_OP_TIMEOUT` (the `_ =>` arm at `core/mcp/src/lib.rs:357`). `Attach`/`Detach` are control messages on a long-lived connection; the per-op read window does NOT bound the subscription's lifetime — the subscription is bounded by the MF-B write timeout and an idle-read timeout (see §6), not `op_timeout`. The accept loop must therefore widen/clear the read timeout once a connection is in subscription mode (the app's per-op widen at `app/src-tauri/src/lib.rs:12406-12408` is single-shot; the daemon's loop is long-lived and needs distinct timeout handling per state).

---

## §4. The delta-cursor substrate — the real net-new work (claim 9)

The draft's delta frames assume a per-subscriber byte window. **No such surface exists on `ByteRing`** — `recent()`/`total_pushed()`/`evicted()` are the only reads, and the crate doc explicitly defers any `since(position)` cursor to Sub-build 3 (`core/ringbuf/src/lib.rs:9-15, 99-101`). Meanwhile the GUI ALREADY HAS a byte-cursor delta protocol on a different type: `PaneBuffer::delta(since) -> (start, bytes)` with clamp-and-self-heal on a stale cursor (`core/supervisor/src/lib.rs:980-986`), driven by `read_output_delta` (`app/src-tauri/src/lib.rs:1544`).

**Design decision — feed subscriptions from the PTY reader, not from a ring cursor.** The snapshot frame is the only read taken from `recent()`; everything after is **push-based**:

1. On `Attach{id}` success, take the snapshot under one lock (clone the `output_handle()` Arc, drop the map lock, lock the buffer, copy `recent()` + `total_pushed()` — the exact lock-shedding `handle_read_output` already uses, `core/daemon/src/handlers.rs:80-89`). Record `baseline = total_pushed`.
2. Register the subscription's bounded `mpsc::Sender` (MF-B) with the pane's PTY reader thread.
3. The PTY reader, which already appends every chunk to the pane buffer, ALSO `try_send`s each new chunk (with its post-push `total_pushed`) to every registered subscriber for that pane. The delta frame's `data` is exactly that chunk — never re-read from the ring (which may have evicted it), so eviction can never corrupt a delta window.

This avoids building a brand-new `ByteRing` cursor under time pressure (the crate doc's stated risk of "committing to the wrong shape"). The `total_pushed` monotonic counter (already present, `:102`) is sufficient as the frame's `prev_total`/`new_total` continuity check; a subscriber that sees `prev_total != its last new_total` (a gap from a dropped/overflowed subscription) treats it like the GUI's stale-cursor self-heal: re-`Attach` for a fresh snapshot.

> **Build note:** the PTY-reader → subscriber fan-out is the one piece that touches `core/supervisor`'s reader thread. It MUST `try_send` (never block) so a slow subscriber cannot stall the reader (MF-B). This is the lock-ordering hazard `handlers.rs:78-79` already flags for "a future Sub-build 3 reader-thread callback" — the fan-out holds the buffer lock first; it MUST NOT then take the map lock.

---

## §5. Resolved architectural questions (decision + rationale)

The draft left four questions open. Resolved:

### Q1. Multiplexed subscriptions over one connection vs per-pane connection → **MULTIPLEX**

One connection carries N subscriptions, each frame tagged with `id`. Rationale: a GUI window holds many panes; per-pane connections multiply fds and accept-loop churn. The draft worried multiplex couples backpressure across panes — MF-B neutralizes this: each subscription has its OWN bounded queue, so a slow pane drops its OWN subscription, not the connection's others. The per-pane-isolation benefit the draft cited is recovered at the queue level, not the connection level.

### Q2. Detach as an explicit request vs implicit close → **EXPLICIT request, close also valid**

`Detach{id}` removes one subscription and leaves the connection (and other subscriptions) live; closing the connection drops all. Rationale: a multiplexing client needs to manage subscriptions individually without tearing down the connection. Implicit-close-only would force a reconnect per pane-detach. **State-machine simplification vs the draft:** do NOT make subscription mode *exclusive* of one-shot ops (the draft's `ConnState::SubscriptionActive` rejected one-shot ops while streaming, `08-03` lines 468-502). Instead keep a single `AwaitingRequest`-style loop that, on each parsed request, routes `ListLive`/`Attach`/`Detach`/one-shot uniformly and interleaves draining the subscription queues. This removes the draft's awkward "cannot issue one-shot ops while in subscription mode → BAD_REQUEST" edge and its two near-duplicate parse branches.

### Q3. Idle-shutdown activity definition → **ZERO LIVE PANES (not zero subscribers)**

Already settled in code: `idle_shutdown_decision` gates on `live_panes == 0` and explicitly ignores `gui_attached` (`core/daemon/src/lifecycle.rs:43-63`). Subscriptions and GUI attachment are IRRELEVANT to shutdown. A daemon with live panes but no subscribers HOLDS OPEN (that is the AC-1 "survive app quit while agents run" guarantee). Subscriptions time out on their own (§6); they do not feed the idle decision. This matches the draft's §H recommendation; we confirm it against the implemented decision rather than restating it as a proposal.

### Q4. Do GUI spawn/close also become socket ops → **DEFER (recommend)**

Recommend Sub-build 3 does NOT move pane spawn/close into the socket protocol. Rationale:

- Spawn touches argv construction, persona/role injection at spawn (`set_pane_roles` is observation-only; the persona is argv-baked, `app/src-tauri/src/lib.rs:1479-1493`), worktree validation, harness MCP injection, and the kill-on-replace seam (`DaemonSups::insert` returns the prior value to kill, `core/daemon/src/sups.rs:74-79`). That is a large, security-sensitive surface (spawning arbitrary processes) that deserves its own design + review, not a rider on the streaming build.
- The re-attach guarantee (AC-2/AC-6) is fully served by `ListLive` + `Attach` + `partition_reattach` WITHOUT moving spawn. The GUI still spawns/cold-resumes locally for ids NOT in the live set (`ReattachDecision::ColdResume`, `core/daemon/src/reattach.rs:25, 50`).
- Deferring keeps the Sub-build 3 socket surface to read-only ops + the existing gated mutations, which is the minimal surface the security review priced.

---

## §6. Per-connection handler — state & timeouts (corrected)

A single long-lived loop per connection (MF-A thread). Pseudo-shape, grounded in the existing app loop it mirrors:

1. `acquire_listener` (A1, `launch.rs:101`) → `UnixListener`; per `accept`, `thread::spawn(handle_conn)`.
2. In `handle_conn`: euid gate ONCE (`socket_peer_euid`/`peer_allowed`, mirror of `app/src-tauri/src/lib.rs:12389-12390`); FORBIDDEN + return on mismatch.
3. Loop reading newline-delimited request lines (cap each line at the 64 KiB `MAX_REQUEST_BYTES` the app uses, `:12394`):
   - Read timeout while AWAITING a request: `FAST_OP_TIMEOUT` (5s) — a connect-but-never-send peer is reaped (mirrors `:12385`).
   - Read timeout while a subscription is ACTIVE: a longer **idle-read** window (e.g. 30s) — a subscriber that streams but never sends another control line is held; if it neither reads (write timeout, MF-B) nor sends for the idle window, reap it. Distinct from the AWAITING window.
   - Parse → euid is already checked; branch:
     - `ListLive` → euid-only (MF-D) → reply `LivePanes` from `DaemonSups::live_ids()` (`sups.rs:141`) + optional `LiveWorkspace` metadata.
     - `Attach{id}` → euid-only → snapshot (§4) → register subscription → reply `STREAMING` + snapshot frame; on absent/dead pane → `PANE_DIED`.
     - `Detach{id}` → euid-only → drop that subscription (no-op OK if absent).
     - `SendInput` → euid + per-request `allow_mutations` (MF-C, MF-D) → `normalize_input` → `handle_split_write` (MF-E).
     - `Focus`/`Orchestrate`/`Broadcast`/`Handoff`/`Synthesize`/`Delegate` → euid + `allow_mutations` → existing handler semantics (these wrap app-side synthesis; see §7 on what the daemon can vs cannot do for them).
   - After handling each request, drain each active subscription's queue and write any pending delta frames (with the MF-B write timeout).
4. Wrap the per-request handler call in `catch_unwind` (MF-A; mirror `:12414`).

---

## §7. One-shot op back-compat & the synthesis caveat

The 06-02/06-03 one-shot ops keep their wire contract. But note a CORRECTION to the draft's "MCP sidecar trivial cutover / zero changes" claim:

- `SendInput`, `Focus`, `Resize`, `ListLive` are pure daemon-local: the daemon owns the `DaemonSups` PTY map (`core/daemon/src/sups.rs`), so it can serve these directly via its handlers.
- `Orchestrate`, `Broadcast`, `Handoff`, `Synthesize`, `Delegate` WRAP the **in-app** synthesizer (headless `claude` passes, `orchestrate_sync`, fan-in) — code that lives in `app/src-tauri/src/lib.rs`, not in `core/daemon`. The daemon does NOT contain a synthesizer. So either (a) these ops remain served by the APP (the daemon forwards or the GUI keeps dialing the app for them), or (b) the synthesis pipeline is also lifted into a shared crate — a much larger move. **Recommend (a) for Sub-build 3:** the daemon serves the daemon-local ops (read + raw-write-with-MF-E); the synthesis ops stay where the synthesizer is. This keeps Sub-build 3 scoped to the PTY-ownership inversion and streaming, not a synthesizer relocation. (The draft assumed a flat cutover; it isn't, because the synthesizer is app-resident.)

---

## §8. AC-1..AC-6 → implementation seams

| AC | Guarantee | Concrete seam (file:line) |
|----|-----------|---------------------------|
| **AC-1** | Agent survives app quit | PTY master fd lives in `DaemonSups<Supervisor>` (`core/daemon/src/sups.rs:51`), owned by the daemon, not the GUI; daemon lifecycle is launchd-supervised (A1, `launch.rs:94-204`). `idle_shutdown_decision` holds open while any pane is live (`lifecycle.rs:54-56`). |
| **AC-2** | Re-attach, no re-spawn | `partition_reattach` (`reattach.rs:39`) → for each `Reattach` id, `Attach{id}` → snapshot+delta (§3.4/§4). |
| **AC-3** | Cold fallback | id absent from registry → `ReattachDecision::ColdResume` (`reattach.rs:25, 50`) → GUI spawns + `--resume`/`--continue` (existing D19/D20, app-side). |
| **AC-4** | Clean idle shutdown | `idle_shutdown_decision` (`lifecycle.rs:43`) driven by `IdleTicker::spawn` (`idle_tick.rs:114`); zero live panes past grace → `on_shutdown` → exit. GUI/subscriber state ignored (`lifecycle.rs:49-52`). |
| **AC-5** | No orphans | Idle-shutdown path calls `clear_live_registry` (`registry_writer.rs:70`) → `{app_pid:None, workspaces:[]}`; per-pane close removes from `DaemonSups` (`sups.rs:82`). Socket cleanup on exit (the app removes a stale socket on bind, `app/src-tauri/src/lib.rs:12468`; the daemon under A1 lets launchd own the socket file). |
| **AC-6** | Anti-double-spawn | `ListLive` BEFORE any spawn; `partition_reattach` returns `Reattach` for every live id so the GUI `Attach`es instead of spawning (`reattach.rs:39-56`; the `Reattach` variant carries `owner_pid`, `:22`). |

---

## §9. Build checklist (the gate items)

- [ ] **MF-A** Per-connection threads in the new daemon accept loop; listener from `acquire_listener` (A1), NOT a fresh bind. `catch_unwind` per request.
- [ ] **MF-B** Bounded per-subscription `mpsc`; PTY reader `try_send` (never block) → drop-on-overflow; 5s write timeout per frame.
- [ ] **MF-C** Per-request `allow_mutations` read via `read_mcp_config(state_root)` (no startup cache).
- [ ] **MF-D** Read ops (`ListLive`/`Attach`/`Detach`) euid-gated only; all mutating ops behind `allow_mutations`.
- [ ] **MF-E** `normalize_input` + `harness_needs_split_submit` + `split_settle_ms` LIFTED into `agent_teams_core`; daemon `handle_split_write` companion; accept loop normalizes BEFORE write; submit byte CR `\r`; fix the `SendInput` doc-comment (`core/mcp/src/lib.rs:295-299`) from `\n` to `\r`.
- [ ] **MF-F** A1 launchd only; A2 never a runtime fallback (fail loud on A1 error); plist `SockPathName` == `socket_path` and key matches `SOCKET_NAME`.
- [ ] **MF-G** Shipped `mcp-config.json` default `allow_mutations:false`, unchanged.
- [ ] **§4** Delta substrate = push-from-PTY-reader (snapshot from `recent()`, deltas from the reader's chunks), NOT a new `ByteRing` cursor; respect the buffer-lock-first → never-take-map-lock ordering (`handlers.rs:78-79`).
- [ ] **§3** Additive wire variants in `core/mcp` (`ListLive`/`Attach`/`Detach`, `LivePanes`, `STREAMING`/`PANE_DIED`); round-trip serde tests beside the existing ones (`core/mcp/src/lib.rs:1187+`).
- [ ] **§7** Daemon serves daemon-local ops; synthesis ops stay app-resident (no synthesizer relocation in this build).
- [ ] Unit tests: per-connection isolation, per-request config read, idle cleanup, overflow-drops-subscription, normalize-rejects-control-bytes, split-submit two-write ordering.

---

## BLOCKED ON

**08-T5/T6/T7 security review** (`08-SECURITY-REVIEW-subbuild3-role-inversion.md`). This document is a design INPUT to that review. The Sub-build 3 build does NOT proceed until that review signs off on: the role-inversion accept loop (MF-A/MF-B), the read-op euid-only gate (MF-D), the lifted shared write path (MF-E), and the A1-only launch posture (MF-F). The `delegate-live`-style default-off discipline applies: no streaming server code reaches a default build until the review clears it.
