//! The daemon's accept-loop socket SERVER — the role-inversion request path
//! (Phase 08 Sub-build 3 / slice 2).
//!
//! This is the daemon-side mirror of the app's `serve_socket_conn` +
//! `spawn_socket_listener` (`app/src-tauri/src/lib.rs`), but with three hardened
//! differences the role-inversion security review made CONDITIONAL-GO must-fixes:
//!
//! * **MF-A — one thread PER CONNECTION (not serial).** The app serves connections
//!   serially on one listener thread; here [`serve`] spawns a fresh thread per
//!   accepted connection so a slow same-user peer can wedge only its OWN connection,
//!   never the listener or another peer (Finding 2.1). Each connection thread also
//!   wraps the per-request handler in [`std::panic::catch_unwind`] so a panicked
//!   request can never unwind past the loop and take the connection (or, since the
//!   listener thread only spawns, the listener) down.
//!
//! * **MF-C — `allow_mutations` is read FRESH per mutating request.** Never cached at
//!   startup: [`handle_conn`] re-reads [`agent_teams_core::read_mcp_config`] for every
//!   mutating op, so toggling the gate in `mcp-config.json` takes effect on the next
//!   request (mirror of the app's per-request read). Absent/malformed config ⇒ the
//!   safe default (mutations OFF).
//!
//! * **MF-D — per-op gate routing.** Read ops (`ListLive`/`Attach`/`Detach`) are
//!   EUID-gated ONLY (no `allow_mutations`), so a default install can re-attach; the
//!   mutating ops additionally pass the fresh `allow_mutations` gate. The classifier
//!   is the shared [`agent_teams_core::op_requires_mutations`].
//!
//! ## What this slice does NOT do
//!
//! * NO streaming / snapshot / delta / subscription machinery. `Attach`/`Detach` are
//!   answered with [`response_code::STREAMING_UNAVAILABLE`] and the connection is kept
//!   ALIVE (slice 3 replaces these stubs with real subscription handling).
//! * NO spawn / PTY-ownership-transfer: the server is built + tested against a
//!   test-populated [`DaemonSups`] (how panes get INTO the daemon's map is design Q4,
//!   deferred). The handlers are generic over the stored value via [`PaneWrite`], so
//!   the tests drive them with the same `FakePane` double the slice-1 handlers use.
//! * The synthesis/orchestration ops (`Orchestrate`/`Broadcast`/`Handoff`/`Synthesize`/
//!   `Delegate`) WRAP the in-app synthesizer (design §7); the daemon does NOT relocate
//!   it — it answers [`response_code::SERVED_BY_APP`] and the GUI routes them to the app.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::handlers::{handle_send_input, PaneWrite};
use crate::sups::DaemonSups;
use agent_teams_core::{
    op_requires_mutations, op_served_by_app, op_timeout, read_mcp_config, response_code,
    SocketData, SocketRequest, SocketResponse, FAST_OP_TIMEOUT,
};

/// Cap on a single request line so a same-user peer that never sends a newline can't
/// grow daemon memory unbounded. Mirrors the app's `MAX_REQUEST_BYTES` (64 KiB).
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

/// Bounded cap on concurrently-served connections (MF-A). A same-user connection flood
/// (or a buggy client) must not grow daemon handler threads without limit: once this many
/// are in flight, further connections are refused with [`response_code::BUSY`] WITHOUT
/// spawning a thread. Generous enough that a legitimate GUI (one app + a handful of
/// re-attach probes) never approaches it; revisit alongside slice-3's long-lived `Attach`
/// subscriptions (which PIN a thread for the connection's whole lifetime).
const MAX_INFLIGHT_CONNS: usize = 128;

/// The accept loop. ONE THREAD PER CONNECTION (MF-A) — mirrors the app's
/// `spawn_socket_listener` accept-error handling, but spawns a connection thread per
/// `incoming()` instead of serving serially, so a wedged peer never blocks the listener
/// or another connection.
///
/// `state_root` is threaded so each connection thread can read `mcp-config.json` FRESH
/// per mutating request (MF-C). `sups` is the daemon's live-pane map (a test-populated
/// stand-in in the unit tests; the real `DaemonSups<Supervisor>` in production once
/// PTY-ownership transfer lands — design Q4).
pub fn serve<V>(listener: UnixListener, sups: Arc<DaemonSups<V>>, state_root: PathBuf)
where
    V: PaneWrite + Send + 'static,
{
    // In-flight handler-thread count for the bounded concurrency cap (MF-A).
    let inflight = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        match conn {
            Ok(mut stream) => {
                // EUID GATE BEFORE SPAWN (MF-A): reject a foreign peer WITHOUT paying a
                // thread spawn. `handle_conn` re-checks the euid once more (defense in
                // depth + it stays unit-testable standalone over a socketpair), but a peer
                // that will be rejected must never cost a thread here.
                match socket_peer_euid(&stream) {
                    Some(peer) if peer_allowed(peer, our_euid()) => {}
                    _ => {
                        write_response(
                            &mut stream,
                            &SocketResponse::err(
                                response_code::FORBIDDEN,
                                "peer euid does not match the daemon (same-user only)",
                            ),
                        );
                        continue;
                    }
                }
                // BOUNDED CONCURRENCY CAP (MF-A): a connection flood cannot grow threads
                // without limit. At the cap, refuse with BUSY (no spawn). The count is
                // decremented on ANY thread exit (clean/error/panic) via the RAII guard.
                if inflight.load(Ordering::SeqCst) >= MAX_INFLIGHT_CONNS {
                    write_response(
                        &mut stream,
                        &SocketResponse::err(
                            response_code::BUSY,
                            "daemon connection cap reached; retry shortly",
                        ),
                    );
                    continue;
                }
                inflight.fetch_add(1, Ordering::SeqCst);
                let s = Arc::clone(&sups);
                let sr = state_root.clone();
                let inflight_for_thread = Arc::clone(&inflight);
                // ONE THREAD PER CONNECTION (MF-A): a slow/wedged peer wedges only its
                // own thread; the listener returns to `accept()` immediately.
                std::thread::spawn(move || {
                    // Decrement the in-flight count on ANY exit (clean, read error, or a
                    // handler panic that escaped the per-request catch_unwind).
                    struct InflightGuard(Arc<AtomicUsize>);
                    impl Drop for InflightGuard {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                    let _inflight_guard = InflightGuard(inflight_for_thread);
                    handle_conn(stream, &sr, |req| route_request(&s, req));
                });
            }
            Err(e) => {
                // Mirror the app: an accept error is logged and the loop continues —
                // one bad connection never kills the listener.
                eprintln!("[daemon] mcp socket: accept error: {e} (continuing)");
            }
        }
    }
}

/// Serve one connection: euid-gate ONCE, then loop reading newline-delimited request
/// lines (each capped at [`MAX_REQUEST_BYTES`]) and replying a [`SocketResponse`] line.
///
/// `dispatch` is the per-request router (production passes `|req| route_request(&sups,
/// req)`; the tests pass a closure so a panicking handler can be exercised). It is
/// invoked inside [`std::panic::catch_unwind`] so a handler panic is caught, logged, and
/// returned as a `HANDLER_PANIC` error — the connection loop survives (MF-A panic
/// isolation), exactly as the app's `serve_socket_conn` does.
///
/// Gate order per request (MF-C/MF-D): parse → (if mutating) FRESH `allow_mutations`
/// read → dispatch. The euid gate is checked once up front (the peer cannot change uid
/// mid-connection).
fn handle_conn<F>(mut stream: UnixStream, state_root: &Path, dispatch: F)
where
    F: Fn(SocketRequest) -> SocketResponse,
{
    // FAST_OP_TIMEOUT read window while AWAITING a request (mirror the app): a silent
    // peer can't pin the connection thread forever. Widened per-op only AFTER a valid
    // request is parsed (the daemon serves no long op in slice 2, but mirror the shape).
    let _ = stream.set_read_timeout(Some(FAST_OP_TIMEOUT));
    let _ = stream.set_write_timeout(Some(FAST_OP_TIMEOUT));

    // PEER-CRED (euid) — the load-bearing same-user gate, checked ONCE. Fail closed on
    // any libc error. A mismatch ⇒ one FORBIDDEN reply, then the connection is dropped.
    match socket_peer_euid(&stream) {
        Some(peer) if peer_allowed(peer, our_euid()) => {}
        _ => {
            write_response(
                &mut stream,
                &SocketResponse::err(
                    response_code::FORBIDDEN,
                    "peer euid does not match the daemon (same-user only)",
                ),
            );
            return;
        }
    }

    // One BufReader for the whole connection; each line is independently capped via
    // `by_ref().take(MAX_REQUEST_BYTES)` so the cap is PER LINE while the BufReader's
    // buffered bytes survive across iterations (a single `take` would consume it).
    let mut reader = BufReader::new(stream.try_clone().expect("clone unix stream for read"));
    loop {
        let mut line = String::new();
        match reader.by_ref().take(MAX_REQUEST_BYTES).read_line(&mut line) {
            // EOF — the peer closed the connection. Clean exit.
            Ok(0) => return,
            Ok(_) => {
                let resp = match serde_json::from_str::<SocketRequest>(line.trim_end()) {
                    Ok(req) => {
                        // Per-op read/write window (mirror the app). The daemon answers no
                        // long op in slice 2, but threading `op_timeout` keeps the shape.
                        let to = op_timeout(&req);
                        let _ = stream.set_read_timeout(Some(to));
                        let _ = stream.set_write_timeout(Some(to));

                        // MF-D routing FIRST (ahead of the mutation gate): the synthesis/
                        // orchestration ops are NEVER served by the daemon — it owns no
                        // synthesizer — so answer SERVED_BY_APP regardless of
                        // `allow_mutations`. This is a routing fact, not a capability grant
                        // (the daemon does no work either way). Doing it before the gate is
                        // load-bearing: these ops are ALSO classified mutating, so on a
                        // default install (mutations OFF) the gate would otherwise return
                        // MUTATIONS_DISABLED, which the GUI cannot distinguish from "wrong
                        // endpoint" → it would never re-route (e.g. an Orchestrate preview).
                        if op_served_by_app(&req) {
                            SocketResponse::err(
                                response_code::SERVED_BY_APP,
                                "synthesis/orchestration ops are served by the app, not the daemon",
                            )
                        }
                        // MF-C/MF-D: read `allow_mutations` FRESH per MUTATING request —
                        // never cached. Read ops (ListLive/Attach/Detach) skip this gate.
                        else if op_requires_mutations(&req)
                            && !read_mcp_config(state_root).allow_mutations
                        {
                            SocketResponse::err(
                                response_code::MUTATIONS_DISABLED,
                                "allow_mutations is false in mcp-config.json",
                            )
                        } else {
                            // MF-A panic boundary: a handler panic is caught here so it
                            // can never unwind past the loop and drop the connection.
                            match std::panic::catch_unwind(AssertUnwindSafe(|| dispatch(req))) {
                                Ok(r) => r,
                                Err(payload) => {
                                    let msg = panic_message(&payload);
                                    eprintln!(
                                        "[daemon] mcp socket: handler panic caught (connection survives): {msg}"
                                    );
                                    SocketResponse::err("HANDLER_PANIC", msg)
                                }
                            }
                        }
                    }
                    Err(_) => SocketResponse::err(response_code::BAD_REQUEST, "malformed request"),
                };
                // Reset the read window to the fast default before awaiting the NEXT
                // request (a prior long op must not widen the await window).
                let _ = stream.set_read_timeout(Some(FAST_OP_TIMEOUT));
                let _ = stream.set_write_timeout(Some(FAST_OP_TIMEOUT));
                write_response(&mut stream, &resp);
            }
            // A read error (timeout on a silent peer, or a broken pipe) ends THIS
            // connection only — the per-connection thread exits, the listener is fine.
            Err(_) => return,
        }
    }
}

/// Route ONE parsed request to its handler (MF-D). The euid + (for mutating ops) the
/// fresh `allow_mutations` gate have ALREADY passed in [`handle_conn`] before this runs.
///
/// * `ListLive` → the live pane ids (+ optional metadata). EUID-gated only (MF-D).
/// * `SendInput` → the slice-1 [`handle_send_input`] (normalize → split-submit); never
///   a raw write.
/// * `Focus` → daemon-local: validate the pane exists. The daemon owns no window, so
///   "focus" here is the liveness check the relaunched GUI's focus-by-id needs; the
///   actual window raise is the attached GUI's job.
/// * `Orchestrate`/`Broadcast`/`Handoff`/`Synthesize`/`Delegate` → these WRAP the in-app
///   synthesizer (design §7); the daemon does not serve them →
///   [`response_code::SERVED_BY_APP`].
/// * `Attach`/`Detach` → streaming is slice 3 → [`response_code::STREAMING_UNAVAILABLE`]
///   (the connection is kept alive by [`handle_conn`]).
fn route_request<V: PaneWrite>(sups: &DaemonSups<V>, req: SocketRequest) -> SocketResponse {
    match req {
        SocketRequest::ListLive => {
            // EUID-only read op (MF-D): expose the live id set even when mutations are
            // OFF (the AC-6 anti-double-spawn re-attach path). `workspaces` is the
            // optional metadata channel; slice 2 returns the minimal ids-only reply
            // (the per-id LiveWorkspace rows are populated once spawn/registry-writer
            // ownership lands — design Q4).
            SocketResponse::ok("live").with_data(SocketData::LivePanes {
                ids: sups.live_ids(),
                workspaces: None,
            })
        }
        SocketRequest::SendInput { id, text } => handle_send_input(sups, &id, &text),
        SocketRequest::Focus { id } => {
            if sups.contains(&id) {
                SocketResponse::ok("focused")
            } else {
                SocketResponse::err(response_code::UNKNOWN_WORKSPACE, "no such workspace")
            }
        }
        SocketRequest::Orchestrate { .. }
        | SocketRequest::Broadcast { .. }
        | SocketRequest::Handoff { .. }
        | SocketRequest::Synthesize { .. }
        | SocketRequest::Delegate { .. } => SocketResponse::err(
            response_code::SERVED_BY_APP,
            "synthesis/orchestration ops are served by the app, not the daemon",
        ),
        SocketRequest::Attach { .. } | SocketRequest::Detach { .. } => SocketResponse::err(
            response_code::STREAMING_UNAVAILABLE,
            "streaming (Attach/Detach) not yet available (lands in slice 3)",
        ),
    }
}

/// Serialize a response as one JSON line and write it to the stream (best-effort — a
/// write failure on a vanished peer is ignored, never propagated to kill the thread).
fn write_response(stream: &mut UnixStream, resp: &SocketResponse) {
    if let Ok(mut out) = serde_json::to_string(resp) {
        out.push('\n');
        let _ = stream.write_all(out.as_bytes());
        let _ = stream.flush();
    }
}

/// Format a `catch_unwind` payload (a `Box<dyn Any>`, either a `&str` or `String` from
/// `panic!`) into a log/diagnostic string. Mirrors the app's panic-payload formatting.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_string()
    }
}

// ───────────────────────── peer-cred (euid) — same-user gate ─────────────────────────
//
// The daemon has no AppHandle; these mirror the app's `socket_peer_euid` / `our_euid` /
// `peer_allowed` (`app/src-tauri/src/lib.rs`) so the SAME same-user boundary is enforced
// at the daemon's accept loop. Fail closed on any libc error.

/// Read the connected peer's euid via `getpeereid` (macOS; NOT SO_PEERCRED). `None` on
/// any libc error (the caller treats `None` as a hard reject — fail closed).
fn socket_peer_euid(stream: &UnixStream) -> Option<u32> {
    use std::os::unix::io::AsRawFd;
    let mut euid: libc::uid_t = 0;
    let mut egid: libc::gid_t = 0;
    // SAFETY: fd is a live, connected AF_UNIX stream socket (we just accepted it);
    // getpeereid writes two out-params we own. Non-zero return ⇒ failure ⇒ None.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut euid, &mut egid) };
    if rc == 0 {
        Some(euid as u32)
    } else {
        None
    }
}

/// The daemon's own euid (`geteuid`) — the value the peer must match.
fn our_euid() -> u32 {
    // SAFETY: geteuid always succeeds and takes no args.
    unsafe { libc::geteuid() as u32 }
}

/// Same-user check: the peer is allowed iff its euid matches ours. A root peer is still
/// a DIFFERENT user → rejected (mirror the app's `peer_allowed`).
fn peer_allowed(peer_euid: u32, our_euid: u32) -> bool {
    peer_euid == our_euid
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    /// A cheap pane stand-in (the slice-1 handlers' `FakePane`): records PTY writes in
    /// order, exposes a wire string + liveness — the exact [`PaneWrite`] surface. A real
    /// `Supervisor` owns a spawned PTY child and can't be built in a unit test.
    #[derive(Debug, Clone)]
    struct FakePane {
        harness: &'static str,
        alive: bool,
        writes: Vec<Vec<u8>>,
    }
    impl FakePane {
        fn new(harness: &'static str) -> Self {
            FakePane { harness, alive: true, writes: Vec::new() }
        }
    }
    impl PaneWrite for FakePane {
        fn is_alive(&mut self) -> bool {
            self.alive
        }
        fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
            self.writes.push(data.to_vec());
            Ok(())
        }
        fn harness_wire(&self) -> &'static str {
            self.harness
        }
    }

    /// Read exactly one newline-delimited JSON response from a stream.
    fn read_response(stream: &UnixStream) -> SocketResponse {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).expect("read response line");
        serde_json::from_str(line.trim_end()).expect("parse response")
    }

    /// Send one request line on a stream (no implicit trailing newline rules — we add it).
    fn send_request(stream: &mut UnixStream, req: &SocketRequest) {
        let mut s = serde_json::to_string(req).unwrap();
        s.push('\n');
        stream.write_all(s.as_bytes()).unwrap();
        stream.flush().unwrap();
    }

    /// Write an `mcp-config.json` SIBLING of `state_root` with the given `allow_mutations`.
    /// Returns the state_root path (a fresh temp dir, with its parent holding the config).
    fn temp_state_root_with_mutations(allow: bool) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "at-daemon-srv-{}-{}",
            std::process::id(),
            // a per-call nonce so concurrent tests never collide on the same config file
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let state_root = base.join("state");
        std::fs::create_dir_all(&state_root).unwrap();
        let cfg = agent_teams_core::mcp_config_path(&state_root).unwrap();
        std::fs::write(&cfg, format!(r#"{{"allow_mutations":{allow}}}"#)).unwrap();
        state_root
    }

    /// Spawn a connection-handler thread over a socketpair (same-user by construction →
    /// the euid ACCEPT path), returning the client end + a join handle. `dispatch` routes
    /// requests; `state_root` feeds the fresh mutation-gate read.
    fn spawn_handler<F>(state_root: PathBuf, dispatch: F) -> (UnixStream, thread::JoinHandle<()>)
    where
        F: Fn(SocketRequest) -> SocketResponse + Send + 'static,
    {
        let (server, client) = UnixStream::pair().expect("socketpair");
        let h = thread::spawn(move || {
            handle_conn(server, &state_root, dispatch);
        });
        (client, h)
    }

    // ── euid gate ──

    #[test]
    fn socketpair_peer_is_same_user_and_allowed() {
        // The security-critical syscall on a REAL connected fd: a same-process socketpair
        // is same-user by construction, so getpeereid returns our euid ⇒ allowed.
        let (a, _b) = UnixStream::pair().expect("socketpair");
        let peer = socket_peer_euid(&a).expect("getpeereid on a live fd");
        assert_eq!(peer, our_euid());
        assert!(peer_allowed(peer, our_euid()));
        // A foreign euid is rejected (the REJECT half — a different uid is unreachable
        // headless, but the pure decision is asserted here).
        assert!(!peer_allowed(peer.wrapping_add(1), our_euid()));
    }

    // ── MF-D: ListLive is EUID-only (works with allow_mutations=false) ──

    #[test]
    fn list_live_returns_live_panes_even_with_mutations_off() {
        // MF-D: ListLive must work on a default install (mutations OFF) — it is the AC-6
        // re-attach path. A test-populated DaemonSups returns its live ids in LivePanes.
        let state_root = temp_state_root_with_mutations(false);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        sups.insert("ws-1", FakePane::new("claude"));
        sups.insert("ws-2", FakePane::new("codex"));
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        send_request(&mut client, &SocketRequest::ListLive);
        let resp = read_response(&client);
        assert!(resp.ok, "ListLive must succeed with mutations off: {resp:?}");
        match resp.data {
            Some(SocketData::LivePanes { mut ids, workspaces }) => {
                ids.sort();
                assert_eq!(ids, vec!["ws-1".to_string(), "ws-2".to_string()]);
                assert!(workspaces.is_none(), "slice 2 returns the minimal ids-only reply");
            }
            other => panic!("expected LivePanes, got {other:?}"),
        }
        drop(client);
        h.join().unwrap();
    }

    // ── MF-C: SendInput refused when mutations off, accepted+normalized when on ──

    #[test]
    fn send_input_refused_when_mutations_off() {
        // MF-C: a mutating op with allow_mutations=false ⇒ MUTATIONS_DISABLED, and the
        // pane receives NO bytes (the gate fires before the handler).
        let state_root = temp_state_root_with_mutations(false);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        sups.insert("ws", FakePane::new("claude"));
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        send_request(&mut client, &SocketRequest::SendInput {
            id: "ws".into(),
            text: "approve".into(),
        });
        let resp = read_response(&client);
        assert!(!resp.ok);
        assert_eq!(resp.code, response_code::MUTATIONS_DISABLED);
        assert!(
            sups.with_snapshot("ws", |p| p.writes.clone()).unwrap().is_empty(),
            "a refused mutation must write no bytes"
        );
        drop(client);
        h.join().unwrap();
    }

    #[test]
    fn send_input_accepted_and_normalized_when_mutations_on() {
        // MF-C + slice-1 reuse: allow_mutations=true ⇒ the op routes through
        // handle_send_input (normalize → split-submit), so a claude pane gets the body
        // then the lone \r as SEPARATE writes (the normalize-appended submit).
        let state_root = temp_state_root_with_mutations(true);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        sups.insert("ws", FakePane::new("claude"));
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        send_request(&mut client, &SocketRequest::SendInput {
            id: "ws".into(),
            text: "approve".into(),
        });
        let resp = read_response(&client);
        assert!(resp.ok, "SendInput must succeed with mutations on: {resp:?}");
        assert_eq!(resp.code, response_code::OK);
        let writes = sups.with_snapshot("ws", |p| p.writes.clone()).unwrap();
        assert_eq!(
            writes,
            vec![b"approve".to_vec(), b"\r".to_vec()],
            "normalize → split-submit: body then the lone \\r"
        );
        drop(client);
        h.join().unwrap();
    }

    // ── MF-D: synthesis ops get the served-by-app code ──

    #[test]
    fn synthesis_op_is_served_by_app() {
        // Orchestrate WRAPS the in-app synthesizer (design §7); the daemon refuses it with
        // SERVED_BY_APP. Mutations are ON so the op clears the gate and reaches the router
        // (proving the SERVED_BY_APP decision is the router's, not the gate's).
        let state_root = temp_state_root_with_mutations(true);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        send_request(&mut client, &SocketRequest::Orchestrate {
            goal: "ship it".into(),
            dispatch: false,
        });
        let resp = read_response(&client);
        assert!(!resp.ok);
        assert_eq!(resp.code, response_code::SERVED_BY_APP);
        drop(client);
        h.join().unwrap();
    }

    #[test]
    fn synthesis_op_is_served_by_app_even_with_mutations_off() {
        // MF-D routing on a DEFAULT install (mutations OFF): a synthesis op must STILL get
        // SERVED_BY_APP — NOT MUTATIONS_DISABLED — so the GUI can tell "wrong endpoint" from
        // "capability off" and re-route. This is the case the old mutations-ON test masked.
        let state_root = temp_state_root_with_mutations(false);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        send_request(&mut client, &SocketRequest::Orchestrate {
            goal: "preview only".into(),
            dispatch: false,
        });
        let resp = read_response(&client);
        assert!(!resp.ok);
        assert_eq!(
            resp.code,
            response_code::SERVED_BY_APP,
            "synthesis op must route SERVED_BY_APP even with mutations OFF, got {resp:?}"
        );
        drop(client);
        h.join().unwrap();
    }

    // ── MF-D: Attach/Detach get the slice-3-not-yet code WITHOUT dropping the connection ──

    #[test]
    fn attach_detach_are_streaming_unavailable_and_keep_connection_alive() {
        // Attach/Detach are EUID-only read ops (no mutation gate). Slice 2 answers
        // STREAMING_UNAVAILABLE and KEEPS the connection alive — proven by issuing a
        // SECOND request on the SAME connection and getting a normal response.
        let state_root = temp_state_root_with_mutations(false);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        sups.insert("ws", FakePane::new("claude"));
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        send_request(&mut client, &SocketRequest::Attach { id: "ws".into() });
        let r1 = read_response(&client);
        assert!(!r1.ok);
        assert_eq!(r1.code, response_code::STREAMING_UNAVAILABLE);

        send_request(&mut client, &SocketRequest::Detach { id: "ws".into() });
        let r2 = read_response(&client);
        assert_eq!(r2.code, response_code::STREAMING_UNAVAILABLE);

        // The connection survived BOTH stubs — a ListLive on the SAME connection still works.
        send_request(&mut client, &SocketRequest::ListLive);
        let r3 = read_response(&client);
        assert!(r3.ok, "connection must stay alive after Attach/Detach stubs: {r3:?}");
        assert!(matches!(r3.data, Some(SocketData::LivePanes { .. })));
        drop(client);
        h.join().unwrap();
    }

    // ── malformed request → BAD_REQUEST, connection survives ──

    #[test]
    fn malformed_request_is_bad_request_and_connection_survives() {
        let state_root = temp_state_root_with_mutations(false);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        client.write_all(b"not json at all\n").unwrap();
        client.flush().unwrap();
        let r1 = read_response(&client);
        assert!(!r1.ok);
        assert_eq!(r1.code, response_code::BAD_REQUEST);

        // The loop continued — a valid request on the same connection still works.
        send_request(&mut client, &SocketRequest::ListLive);
        let r2 = read_response(&client);
        assert!(r2.ok);
        drop(client);
        h.join().unwrap();
    }

    // ── MF-A: a panicking handler is caught; the connection loop survives ──

    #[test]
    fn handler_panic_is_caught_and_connection_loop_survives() {
        // MF-A panic isolation: a dispatch that panics on the FIRST request must be caught
        // by catch_unwind (→ HANDLER_PANIC), and the loop must keep serving — the SECOND
        // request on the same connection gets a normal response.
        let state_root = temp_state_root_with_mutations(true);
        let seen_second = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&seen_second);
        let dispatch = move |req: SocketRequest| -> SocketResponse {
            match req {
                // First request: a handler that panics (e.g. a poisoned-lock unwrap).
                SocketRequest::Focus { .. } => panic!("boom in handler"),
                // Second request: prove the loop survived.
                _ => {
                    flag.store(true, Ordering::SeqCst);
                    SocketResponse::ok("survived")
                }
            }
        };
        let (mut client, h) = spawn_handler(state_root, dispatch);

        send_request(&mut client, &SocketRequest::Focus { id: "x".into() });
        let r1 = read_response(&client);
        assert!(!r1.ok);
        assert_eq!(r1.code, "HANDLER_PANIC", "a panic must be caught, not crash the thread");

        send_request(&mut client, &SocketRequest::ListLive);
        let r2 = read_response(&client);
        assert!(r2.ok, "the connection loop must survive the caught panic: {r2:?}");
        assert!(seen_second.load(Ordering::SeqCst), "the second request must have been dispatched");
        drop(client);
        h.join().unwrap();
    }

    // ── Focus: daemon-local liveness check ──

    #[test]
    fn focus_validates_pane_existence() {
        let state_root = temp_state_root_with_mutations(true);
        let sups: Arc<DaemonSups<FakePane>> = Arc::new(DaemonSups::new());
        sups.insert("ws", FakePane::new("claude"));
        let s = Arc::clone(&sups);
        let (mut client, h) = spawn_handler(state_root, move |req| route_request(&s, req));

        send_request(&mut client, &SocketRequest::Focus { id: "ws".into() });
        assert!(read_response(&client).ok, "focus a live pane → ok");
        send_request(&mut client, &SocketRequest::Focus { id: "ghost".into() });
        let r = read_response(&client);
        assert_eq!(r.code, response_code::UNKNOWN_WORKSPACE, "focus an absent pane → UNKNOWN_WORKSPACE");
        drop(client);
        h.join().unwrap();
    }
}
