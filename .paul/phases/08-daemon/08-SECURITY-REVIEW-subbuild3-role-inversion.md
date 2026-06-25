# Phase 08 Sub-build 3 — Socket Role-Inversion SECURITY REVIEW

*Build gate for tasks 08-T5 / 08-T6 / 08-T7. Rebuilt grounded report (the /tmp original was lost; only `.paul/phases/08-daemon/08-SECURITY-REVIEW-daemon-socket.md`'s executive summary survived). **Every code claim below was re-verified by Reading the file at its CURRENT state on 2026-06-25** — 08-T4 moved line numbers, so stale refs from the old report and the design draft were NOT trusted. Any ref I could not personally confirm is marked UNVERIFIED.*

This review uses a **3-lens** discipline throughout: **EXPOSURE** (who can reach the write path), **DoS** (who can stall/starve the listener or PTY reader), **BIND-RACE** (TOCTOU on the socket fd / single-instance ownership).

---

## H2 — Scope & What Changed Since the Last Review

Sub-build 3 (08-T5/T6/T7) **inverts the 06-02 control plane**: the daemon becomes the socket *server*; the GUI app and MCP sidecar become *clients*. It also adds a **long-lived per-connection streaming channel** for live PTY output (`Attach`/`Detach` + snapshot/delta frames) on top of the existing one-shot request/response ops.

The original daemon-socket review was written against the Sub-build-1 skeleton (no `sups`, no write handlers). **08-T4 has since landed Sub-build 2**: the daemon now owns a real live-pane map (`core/daemon/src/sups.rs`) and a set of pure request handlers (`core/daemon/src/handlers.rs`). That code introduces a **NEW write-path hardening regression** (Finding 4 below) that did not exist when the original 9 findings were written.

**What is already built vs. what Sub-build 3 must build.** The launch-mechanism layer is DONE (08-T2): both `acquire_listener` impls in `core/daemon/src/launch.rs` are real and unit-tested — `LaunchdSocketActivation` (`:101-204`, real `launch_activate_socket` FFI + fd adoption) and `DoubleFork` (`:223-233`, real self-bind). What is genuinely **unbuilt** is the **socket SERVER itself — the accept loop that CALLS `acquire_listener` and dispatches to the handlers** — confirmed at `core/daemon/src/lib.rs:7-9` and `:39-40` ("it owns NO PTY master fd and NO socket server … the socket server that calls them is Sub-build 3"). The security gap that grounds the four BLOCKER findings is precisely the absence of that accept loop and its per-connection hardening, NOT the fd-acquisition primitives (those are done). Sub-build 3 therefore *wires* an existing launch impl into a new accept loop; it does not implement `acquire_listener`.

---

## H2 — Ground-Truth Anchors (verified this pass)

| Surface | File:line (verified) | What it is today |
|---|---|---|
| App socket accept loop | `app/src-tauri/src/lib.rs:12485-12494` | **SERIAL** — `serve_socket_conn(&app, stream)` called inline in the `for conn in listener.incoming()` body, NOT spawned. |
| App per-conn handler | `app/src-tauri/src/lib.rs:12376-12451` (`serve_socket_conn`) | Reads **exactly one** request line (`read_line`, capped 64 KiB at `:12394-12397`), one response, returns. |
| App request router | `app/src-tauri/src/lib.rs:7302` (`handle_socket_request`) | Re-reads `allow_mutations` **per-request** at `:7304-7307`. |
| Euid gate | `app/src-tauri/src/lib.rs:6892` (`peer_allowed`), `:6908` (`socket_peer_euid`), `:6924` (`our_euid`) | `getpeereid`, fail-closed; load-bearing same-user gate. |
| Input normalizer | `app/src-tauri/src/lib.rs:6870` (`normalize_input`) | Rejects interior `\n`/`\r` + **all** control chars; appends one `\r`. |
| Two-phase write | `app/src-tauri/src/lib.rs:1339` (`write_to_pane`) | D30 `is_alive` gate + split-submit (`:1387-1418`). |
| Split helpers | `app/src-tauri/src/lib.rs:1455` (`harness_needs_split_submit`), `:1431` (`split_settle_ms`) | Every interactive TUI splits; only `Bash` exempt. |
| **Daemon raw write (NEW)** | `core/daemon/src/handlers.rs:44` (`handle_write_to_pane`) | Writes **raw bytes** after only the D30 gate. Doc-comment `:31-43` states it does NOT normalize and does NOT split. |
| Daemon read | `core/daemon/src/handlers.rs:80` (`handle_read_output`) | Lock-shed whole-window snapshot. |
| Daemon live map | `core/daemon/src/sups.rs:51` (`DaemonSups`), `:98` `with_snapshot`, `:109` `with_mut`, `:141` `live_ids`, `:148` `count_live` | The relocated `AppState.sups`. |
| Config reader (shared) | `core/mcp/src/lib.rs:707` (`read_mcp_config`), default `:698-701` | `allow_mutations` defaults **false**; SAFE default on absent/malformed. |
| Timeouts (shared) | `core/mcp/src/lib.rs:363` `FAST_OP_TIMEOUT`=5s, `:369` `ORCHESTRATE_TIMEOUT`=180s, `:379` `SYNTHESIZE_TIMEOUT`=780s, `:355` `op_timeout` | Already in `agent_teams_core`. |
| HTTP gates (shared) | `core/mcp/src/lib.rs:727` `http_host_allowed`, `:743` `http_origin_allowed`, `:787` `bearer_token_matches` | Reusable by the daemon listener. |
| Registry clear | `core/daemon/src/registry_writer.rs:70` (`clear_live_registry`) | Writes empty workspace set, no `app_pid`. |
| Idle-shutdown driver | `core/daemon/src/idle_tick.rs:114` (`spawn`), fires `on_shutdown` at `:157` | Pure tick; `on_shutdown` callback not yet wired to clear the registry. |
| D45 launch impls | `core/daemon/src/launch.rs:101` (`LaunchdSocketActivation::acquire_listener`, real `launch_activate_socket` FFI + fd adoption), `:223` (`DoubleFork::acquire_listener`, real `bind_listener_at_path`), trait decl `:71` | **Both impls are IMPLEMENTED (08-T2 done)** — A1 launchd is production; A2 `DoubleFork` is dev/test-only. (Trait method `:71` is a normal abstract decl; the only `todo!()` string in the file is a STALE doc-comment at `:68`, no `todo!()` macro exists.) |

---

## H2 — Re-Grounded Findings (all 9 from the surviving exec summary)

### Finding 1.1 — Config hot-reload / per-request read — **HIGH / MUST-FIX / BLOCKER — CONFIRMED**

**Lens: EXPOSURE.** Current `handle_socket_request` reads `allow_mutations` **fresh on every request**:

```
app/src-tauri/src/lib.rs:7303-7307
    let allow = {
        let st = app.state::<AppState>();
        read_mcp_config(&st.state_root).allow_mutations
    };
```

This is the load-bearing reason an operator toggle takes effect immediately and a `mutations: true → false` flip closes the write path on the *next* request. The persistent daemon is a **long-lived process** (it survives GUI quit by design — `lib.rs:11-16`), so if Sub-build 3 reads the config **once at daemon startup** and caches it, an operator who later disables mutations would be ignored until the daemon idle-exits and a new one spawns — potentially hours. Worse in the inverted direction: a daemon that cached `true` keeps the write path open after the operator believes they closed it.

`read_mcp_config` already lives in `agent_teams_core` (`core/mcp/src/lib.rs:707`), so the daemon can call the **exact same** reader the app uses — there is no excuse to cache. The daemon currently reads it **nowhere** (verified: no `read_mcp_config` / `allow_mutations` refs in `core/daemon/src/`), which means the per-request gate has to be *added* in Sub-build 3, not merely preserved.

**Verdict: MUST-FIX, BLOCKER.** The daemon's per-connection handler MUST call `read_mcp_config(state_root).allow_mutations` **per request** (mirroring `handle_socket_request:7303-7307`), not at accept time and not at startup. SIGHUP reload is an acceptable alternative *only* if it is the sole config source and is provably hit before every mutating op — the per-request read is simpler and matches the proven app behavior, so prefer it.

---

### Finding 1.2 — Euid gate validity post-inversion — **PASS (with a bind-race caveat) — CONFIRMED**

**Lens: EXPOSURE + BIND-RACE.** The euid gate is `getpeereid` on the *accepted* connection (`socket_peer_euid` at `lib.rs:6908-6920`, decision `peer_allowed` at `:6892-6894`, self euid `our_euid` at `:6924-6927`). It is evaluated **post-accept**, so it is independent of *who bound* the socket. Inverting the server from app to daemon does not weaken it: whoever binds, the daemon still checks every peer's euid == the daemon's euid and fails closed on any libc error (`None → FORBIDDEN`, `lib.rs:12440-12443`).

One caveat that becomes load-bearing under role inversion: the **daemon's euid** is now the comparison anchor. Under A1 launchd as a per-user LaunchAgent (D45, `08-D45-DECISION.md:13`, `:88-91`), the daemon runs as the logged-in user, so `our_euid()` equals the GUI's euid and same-user clients match. This MUST be asserted in Sub-build 3's launch path — a daemon accidentally started in a different user/role context would euid-mismatch its own GUI. Not a regression, but a new invariant to test.

**Verdict: PASS.** Port `socket_peer_euid` / `peer_allowed` / `our_euid` verbatim into the daemon accept loop, as the FIRST thing after `accept()`, before any parse. Add a launch-context test that the daemon's euid equals the invoking user's.

---

### Finding 1.3 — HTTP gates transfer cleanly — **PASS — CONFIRMED**

**Lens: EXPOSURE.** The loopback-HTTP transport's gates — `http_host_allowed` (`core/mcp/src/lib.rs:727`), `http_origin_allowed` (`:743`), `bearer_token_matches` (`:787`) — already live in `agent_teams_core`, decoupled from the app. They are a SECOND path into the same `handle_socket_request` and are **default-OFF** (`http_enabled` defaults false, `McpConfig::default` at `core/mcp/src/lib.rs:698-701`). If Sub-build 3 ever exposes an HTTP transport on the daemon, these gates apply unchanged because they are pure functions over headers. The euid gate does NOT exist on TCP (the code says so at `app/src-tauri/src/lib.rs:18` and `core/mcp/src/lib.rs:722`), so the Bearer-at-rest 0600 secrecy IS the same-user boundary there.

**Verdict: PASS.** No new HTTP surface is required for Sub-build 3 (streaming is over UDS). If HTTP is added later, reuse these core gates; do NOT re-implement. Sub-build 3 should NOT bind an HTTP listener at all (keep the attack surface to the euid-gated UDS).

---

### Finding 1.4 — Persistent socket = wider exposure window — **MEDIUM / MITIGATED by default-off — CONFIRMED**

**Lens: EXPOSURE.** Today the app-owned socket exists only while the GUI is running (`spawn_socket_listener` at `lib.rs:12459`, bound in `setup()`). After Sub-build 3 the socket is held by **launchd socket-activation** and the daemon outlives the GUI (by design, `lib.rs:11-16`). That means **any same-user process** — cron jobs, an SSH session, a background tool, a compromised same-user binary — can `connect()` to the socket and issue ops **whenever a live pane exists**, not just during GUI runtime. The euid gate does not help here: those processes ARE the same user.

The only thing standing between every same-user process and the write path is the `allow_mutations` gate, which defaults **false** (`McpConfig::default`, `core/mcp/src/lib.rs:700`). Read ops (`ListLive`, `Attach`, `Detach`, `read_output`) intentionally bypass that gate so re-attach works on default installs (design draft Part G.1) — but those are read-only and euid-gated, so the residual exposure is *write* exposure, fully governed by `allow_mutations`.

**Verdict: MITIGATED, NOT a blocker — CONDITIONAL on the default-off invariant (see Finding 5).** The widened window is acceptable *only* while `allow_mutations` stays default-false and the daemon reads it per-request (Finding 1.1). Sub-build 3 must NOT flip the default and must NOT add a write op that bypasses the gate.

---

### Finding 2.1 — Serial accept loop + streaming = CRITICAL DoS — **CRITICAL / MUST-FIX / BLOCKER — CONFIRMED**

**Lens: DoS.** The app listener is **still serial today** — verified at the accept loop:

```
app/src-tauri/src/lib.rs:12485-12494
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            match conn {
                Ok(stream) => serve_socket_conn(&app, stream),   // <-- called INLINE, not spawned
                Err(e) => { eprintln!(...); }
            }
        }
    });
```

`serve_socket_conn` reads ONE request line and returns (`:12376-12451`); the loop does not `accept()` the next connection until the current `serve_socket_conn` returns. This is **tolerable for one-shot ops** because each connection is bounded: a 5s `FAST_OP_TIMEOUT` read window (`:12385-12386`), a 64 KiB request cap (`:12394`), per-op write timeout (`:12407-12408`), and the connection closes after one response.

Sub-build 3 **breaks this assumption**: `Attach` upgrades a connection to a **long-lived subscription** that stays open streaming snapshot+delta frames for the lifetime of the pane (design draft Part B.1, the `SubscriptionActive` state). On a serial accept loop, **the first `Attach` connection blocks the accept loop forever** — no second client (not even the GUI issuing `ListLive`) can connect while one subscriber is streaming. A single slow or malicious subscriber that never drains its read buffer wedges the entire control plane. This is a trivially-reachable, same-user, persistent-daemon **DoS** — strictly worse than the app case because the daemon is the sole owner of every live pane.

There is a SECOND DoS coupling the design draft (Part C) already flags but which the review must elevate: a streaming writer that blocks on a full socket buffer (slow reader) must **never block the PTY reader thread** that feeds the ring buffer, or one hung subscriber stalls output for *all* panes. Bounded per-subscriber queues + drop-on-overflow (draft C.1, choice 1) plus a socket **write timeout** are mandatory.

**Verdict: MUST-FIX, HARD BLOCKER for shipping Sub-build 3.** Required before any streaming code lands:
1. **Concurrent connection handling** — thread-per-connection (`std::thread::spawn` per accepted stream, draft Part D.1) or async. The accept loop must `accept()` the next connection immediately, never blocking on an active subscription.
2. **Socket write timeout** on every streaming write (start from `FAST_OP_TIMEOUT`=5s for the per-frame write; a stalled write reaps the subscription rather than blocking).
3. **Bounded per-subscription queue with drop-on-overflow** so a slow client falls off the edge (error frame + reap) and the PTY reader thread is never blocked.
4. **Idle-subscription reaping** (e.g. 30s with no client read → close), so a hung subscriber cannot pin daemon fds/threads forever.

---

### Finding 2.2 — Ring buffer persistence / at-rest secrets — **PASS — CONFIRMED**

**Lens: EXPOSURE.** The ring buffer is **in-memory only**. `ByteRing` (`core/ringbuf/src/lib.rs:24`) is a `VecDeque<u8>`-backed fixed-capacity buffer (`buf: VecDeque<u8>` at `:26`); `recent()` (`:79`) returns a `Vec<u8>` copy, and there is **no file/disk/persist code anywhere in the crate** (verified: no `file`/`disk`/`persist`/`write`-to-path symbols). PTY scrollback — which can contain secrets the agent printed — never lands on disk via this path. Scrollback is lost on daemon restart, which is *expected* and handled by the AC-3 cold-resume fallback (design draft Part E, `cold_resume_pane`).

Note the at-rest discipline already encoded in the repo memory ([state_root startup wipe]): persist-across-restart data must be a sibling of `state_root`, never inside it. The ring buffer sidesteps this entirely by never persisting. Good.

**Verdict: PASS.** Keep the ring in memory. Do NOT add a scrollback-to-disk cache for re-attach; the snapshot+delta stream over the euid-gated socket is the correct delivery path. If a future cache is ever proposed, it returns here as a new HIGH finding (PTY bytes at rest).

---

### Finding 2.3 — Cross-pane info-leak within same user — **ACCEPTED — CONFIRMED**

**Lens: EXPOSURE.** A same-user client that passes the euid gate can `Attach`/`read_output` ANY live pane's scrollback (`handle_read_output` at `handlers.rs:80` resolves any id in `DaemonSups`; the design draft's `Attach` is euid-gated only, Part G.1). There is no per-pane ACL. Under the stated trust model — same `state_root`, same euid, one human operator — this is **accepted**: a same-user process can already read the PTY masters, the registry file, and the scrollback via other means. The socket does not widen the trust boundary; it stays at "same user sees everything."

**Verdict: ACCEPTED** under the same-user trust model. Document it explicitly in Sub-build 3 so a future multi-tenant ambition re-opens it. Do NOT add cross-pane ACLs now (false sense of security; the boundary is the euid, not the op).

---

### Finding 2.4 — Snapshot is bounded — **PASS — CONFIRMED**

**Lens: DoS.** The snapshot a re-attach repaints is the bounded ring (`ByteRing::recent`, `core/ringbuf/src/lib.rs:79`, fixed `capacity`). The daemon read handler returns `recent_ring().recent()` (`handlers.rs:87`), a tail-bounded copy — it can NOT return an unbounded buffer that a client could use to balloon daemon memory. Delta windows in the streaming design are bounded by per-subscription queues (Finding 2.1 mitigation), not by the ring. So neither the snapshot nor the delta path is an unbounded-allocation DoS, **provided** the per-subscription queue bound from Finding 2.1 is implemented.

**Verdict: PASS** (contingent on the Finding 2.1 bounded queue actually shipping — they are coupled).

---

### Finding 3.1 — Bind race (A1 vs A2) — **A1 PASS / A2 MUST-NOT-SHIP — CONFIRMED**

**Lens: BIND-RACE.** Under **A1 launchd socket-activation** (ratified in `08-D45-DECISION.md:13`), launchd owns and binds the listening socket; the daemon *inherits* the already-bound fd via `launch_activate_socket` (`core/daemon/src/launch.rs:101` `LaunchdSocketActivation::acquire_listener`). There is **no `bind()` in the daemon's hot path** under A1, so there is **no TOCTOU bind race** and **no `EADDRINUSE` window** — launchd guarantees single-instance by job label (`08-D45-DECISION.md:196-198`). This is *more* robust than the app's current `remove_file` + `bind` dance (`app/src-tauri/src/lib.rs:12468-12469`), which DOES have a stale-socket race the app tolerates because it's the sole binder.

The **A2 `DoubleFork` self-bind** path (`core/daemon/src/launch.rs:223-233`) re-introduces the race AND, per D45, **cannot coexist with AC-4 idle-shutdown** in production: self-bind + `KeepAlive=true` defeats idle-shutdown (launchd instantly restarts the idle-exited daemon — `08-D45-DECISION.md:21-22`), and self-bind + `KeepAlive=false` re-introduces a lock-file spawn race. The code already labels `DoubleFork` "the **dev / test fallback** impl" (`launch.rs:20-21`) and warns "A2 CANNOT coexist with AC-4 idle-shutdown in production" (`launch.rs:212-213`). **Both `acquire_listener` impls are already complete** (08-T2): `LaunchdSocketActivation::acquire_listener` does the real `launch_activate_socket` FFI + fd adoption (`launch.rs:101-204`) and `DoubleFork::acquire_listener` does the real self-bind via `bind_listener_at_path` (`launch.rs:223-233`). (The trait method at `launch.rs:71` is a normal abstract declaration; the doc-comment at `:68` still says the bodies are `todo!()`, but that prose is STALE — there is no `todo!()` macro anywhere in the file. See the deletion obligation below.) The remaining Sub-build-3 work is therefore NOT to "resolve" `acquire_listener` — it is to **select** `LaunchdSocketActivation` (and NOT `DoubleFork`) as the production launch mechanism the accept loop calls, and to keep A2 unreachable in an installed build.

**Verdict: A1 PASS / A2 MUST-NOT-SHIP-AS-PRODUCTION-FALLBACK.** Sub-build 3 must use `LaunchdSocketActivation` only. Since both impls are already written and tested, the work is *wiring/selection*, not implementation: the production accept loop calls `LaunchdSocketActivation::acquire_listener`; if A1 fd-acquisition fails, **fail loud and exit** (do NOT silently fall back to `DoubleFork` self-bind — that path is the bind-race + AC-4-break; the impl already returns a clear actionable error pointing at `--dev`, `launch.rs:144-147`). `DoubleFork` may remain gated behind an explicit `--dev` flag for developer testing, never reachable in an installed build. **Housekeeping (do this as part of Sub-build 3):** delete the stale `todo!()` doc-comment at `launch.rs:67-68` — both bodies are real, so the comment is misleading; the reviewer flagged it as a false "remaining work" signal.

---

### Finding 3.2 — Pid-reuse in the registry — **MEDIUM / DEFERRED — CONFIRMED**

**Lens: BIND-RACE (liveness TOCTOU).** The live registry now carries the daemon's pid + each child pid (`registry_writer.rs:59-64`, `build_registry`). A reader (the sidecar superset fallback) that probes "is pid N alive" can be fooled by pid-reuse: a dead child's pid recycled by the OS to an unrelated process reads as "alive." This is a pre-existing class, not introduced by Sub-build 3, and the *authoritative* liveness is the daemon's own `DaemonSups::contains` / `count_live` (`sups.rs:89`, `:148`) via the socket `ListLive`, not the pid probe. The registry pid is a best-effort fallback for when the daemon is down.

**Verdict: DEFERRED** (unchanged). Sub-build 3 should make `ListLive` (socket, authoritative) the GUI's primary liveness source and treat the registry pid only as a cold fallback, which the design draft already does (Part E.1 calls `list_live` first). No new work required beyond honoring that ordering.

---

### Finding 3.3 — Idle-shutdown clears the registry — **PASS, with a WIRING OBLIGATION — CONFIRMED**

**Lens: BIND-RACE / stale-state.** `clear_live_registry` exists and writes an empty workspace set with no `app_pid` (`registry_writer.rs:70-81`). The idle-shutdown driver fires its `on_shutdown` callback exactly once (`idle_tick.rs:157`, the `spawn` at `:114`). **BUT** the two are not yet connected: `clear_live_registry`'s doc-comment says it is called on the daemon's **cold start** (`registry_writer.rs:67-68`), and I found **no call site** wiring it into the `on_shutdown` path. If the daemon idle-exits **without** clearing the registry, it leaves a stale `app_pid` + workspace set that a later reader trusts, until the next cold start overwrites it.

**Verdict: PASS on the primitive / WIRING OBLIGATION for Sub-build 3.** The `on_shutdown` callback (whatever calls `std::process::exit`, `idle_tick.rs:18`) MUST call `clear_live_registry(state_root)` before exit, so a clean idle-shutdown never leaves a stale registry. Add a test that the shutdown path empties the registry.

---

### Finding 3.4 — Daemon crash boundary — **PASS — CONFIRMED**

**Lens: DoS (listener continuity).** The app already contains one bad connection inside `serve_socket_conn` with a `catch_unwind` panic boundary so a poisoned mutex or handler panic cannot kill the listener thread (`app/src-tauri/src/lib.rs:12409-12433`). `DaemonSups` recovers a poisoned lock via `into_inner` rather than panicking (`sups.rs:70-72`), and the handlers are written panic-free (write errors map to `Err`, not unwind — `handlers.rs:44-53`, and the `sups.rs:33-41` doc mandates panic-free closures). Under launchd A1, a daemon process crash is recovered for free by socket-activation on the next connection (`08-D45-DECISION.md:229-230`).

**Verdict: PASS.** Sub-build 3's per-connection thread MUST replicate the `catch_unwind` boundary around the handler call (draft Part D shows the loop but NOT the panic guard — add it), so one panicking subscription thread cannot poison shared state or take down the accept loop. With per-connection threading (Finding 2.1), a panic is naturally isolated to one thread, but the shared `DaemonSups`/ring state still needs the poison-recovery already present.

---

## H2 — NEW Finding 4 — WRITE-PATH HARDENING REGRESSION (08-T4) — **HIGH / MUST-FIX / BLOCKER**

**This finding did not exist at the time of the original 9-finding review.** It is introduced by the 08-T4 Sub-build-2 daemon write handler.

**Lens: EXPOSURE (payload injection), not access control.** The euid + `allow_mutations` gates answer *who may write*. They do NOT sanitize the *payload*. Inside the same-user trust boundary the app's `write_to_pane` (`app/src-tauri/src/lib.rs:1339`) applies **two payload defenses** before the bytes hit the PTY. The 08-T4 daemon handler `handle_write_to_pane` (`core/daemon/src/handlers.rs:44`) applies **neither** — it writes **raw bytes** after only the D30 `is_alive` gate:

```
core/daemon/src/handlers.rs:44-53
pub fn handle_write_to_pane(sups: &DaemonSups, id: &str, data: &[u8]) -> SocketResponse {
    let outcome = sups.with_mut(id, |sup| {
        if !sup.is_alive() {
            Err("workspace is no longer alive".to_string())
        } else {
            sup.write(data).map_err(|e| e.to_string())   // <-- RAW write, no normalize, no split
        }
    });
    write_outcome_to_response(outcome)
}
```

The handler's own doc-comment admits the gap and assigns it to Sub-build 3 (`handlers.rs:31-43`): "the GUI's `write_to_pane` does TWO things this raw handler does NOT, and the daemon's accept loop (08-T5/T6) MUST replicate them BEFORE calling this."

Today this is **inert** — the handler is unwired (no socket server calls it). **Sub-build 3 makes it live.** When the daemon becomes the server, a same-user MCP/socket client's `SendInput` reaches this RAW path. Two concrete consequences:

**4a — Missing `normalize_input` (TUI line-injection / control-char drive).** The app gates every `SendInput.text` through `normalize_input` (`app/src-tauri/src/lib.rs:6870`, called at `handle_socket_request:7318`):
- It **rejects interior `\n`/`\r`** (`lib.rs:6875-6877`) — without this, a same-user client sends `"approve\nyes\n"` and injects a **second TUI submission**, the Model-A auto-confirm risk (the exact attack the normalizer was built to stop; see the security-model comment `lib.rs:6851-6854`).
- It **rejects ALL other control characters** (`lib.rs:6879-6881`) — ESC (`\x1b`), Ctrl-C (`\x03`), tab, backspace, DEL, C1 — without this, a client **drives the TUI** (interrupt the agent, walk history, trigger completion, send signals) rather than delivering literal text.
- The single appended trailing `\r` (`lib.rs:6886`) is the ONLY control byte allowed through.

The raw daemon write does none of this: arbitrary control bytes and multi-line payloads reach the PTY verbatim.

**4b — Missing split-submit two-phase write (glued-submit swallow).** For `harness_needs_split_submit` harnesses — every interactive agent TUI; only `Bash` is exempt (`app/src-tauri/src/lib.rs:1455-1461`) — the body and the lone `\r` MUST be **separate PTY writes** with a per-harness, payload-scaled settle between them (`split_settle_ms`, `:1431-1441`; the two-phase write at `:1387-1418`). A single glued write is swallowed mid-paste by the Ink/paste-burst coalescers (the original bug this was built to fix — `:1365-1371`, `:1443-1454`). The raw daemon write issues **one** `sup.write(data)`, so a Sub-build-3 `SendInput` to a claude/codex/cursor/opencode/commandcode pane would frequently **fail to submit** — a correctness *and* a hardening regression (the `\r` gets folded into the composer instead of submitting, leaving operator/agent input silently stuck).

**Verdict: MUST-FIX, BLOCKER for Sub-build 3.** Required:
1. **Lift `normalize_input`, `harness_needs_split_submit`, and `split_settle_ms` into `agent_teams_core`** so the GUI and the daemon share ONE implementation — a second write path that drifts from the first is itself a future regression vector. (`read_mcp_config`, `op_timeout`, and the HTTP gates already proved this pattern works — they live in core and both sides call them.)
2. **Gate the daemon's `SendInput` through `normalize_input` BEFORE `handle_write_to_pane`**, returning `BAD_REQUEST` (never writing) on a non-normalizable payload — exactly as `handle_socket_request:7318-7321` does.
3. **Apply the two-phase split-submit** in the daemon path — either by porting the app's two-phase body into a `handle_split_write` companion that takes `harness`/`split_settle_ms`, or by moving the whole two-phase `write_to_pane` body into core and calling it from both. The D30 `is_alive` gate the daemon handler already owns (`handlers.rs:46`) must remain.
4. **Mirror the per-harness Esc-prime** for claude panes if the daemon ever owns first-write priming (`write_to_pane:1340-1364`) — currently app-side; confirm whether the daemon inherits it or whether re-attach makes it moot (the pane is already past first-write). Flag for the implementer to verify, not necessarily port.

Until these land, `allow_mutations: true` on a Sub-build-3 daemon is unsafe: it exposes a raw, un-normalized, un-split write path to every same-user process.

---

## H2 — Finding 5 — Default-off invariant (Finding 1.4 corollary) — **MUST-HOLD**

**Lens: EXPOSURE.** Restating as a hard invariant because the persistent socket (Finding 1.4) makes it the *only* write-exposure control: `McpConfig::default` ships `allow_mutations: false` (`core/mcp/src/lib.rs:700`), and `read_mcp_config` returns that SAFE default on an absent/malformed config (`:707-709`). With the daemon reachable by any same-user process whenever a pane is live, this default is the boundary between "read-only observability" and "any same-user process can drive every agent's TUI."

**Verdict: MUST-HOLD.** Sub-build 3:
- MUST NOT flip the `allow_mutations` default to `true`.
- MUST NOT ship a default `mcp-config.json` with mutations enabled.
- MUST NOT add a write op (or a streaming `Attach` variant) that bypasses the `allow_mutations` gate. Read ops (`ListLive`/`Attach`/`Detach`/`read_output`) bypassing the gate is intentional and acceptable (euid-gated, read-only); any WRITE bypass is a critical regression.
- MUST read the flag per-request (Finding 1.1), so a flip-to-false closes the write path immediately on the persistent daemon.

---

## H2 — Sub-build 3 PRE-MERGE MUST-FIX CHECKLIST

The operator should treat this as the gate; every box MUST be checked (or explicitly waived with rationale) before 08-T5/T6/T7 merge.

- [ ] **Concurrent listener** — accept loop spawns a thread (or async task) per connection; `accept()` of the next connection NEVER blocks on an active `Attach` subscription. (Finding 2.1)
- [ ] **Socket write timeout** — every streaming frame write is time-bounded (start `FAST_OP_TIMEOUT`=5s); a stalled write reaps the subscription rather than blocking the writer. (Finding 2.1)
- [ ] **Bounded per-subscription queue + drop-on-overflow** — the PTY reader thread can NEVER be blocked by a slow client; a full queue drops the subscription (error frame + reap). (Finding 2.1 / 2.4)
- [ ] **Idle-subscription reaping** — a subscriber that stops reading is closed after an idle window (e.g. 30s); no hung client pins daemon fds/threads. (Finding 2.1)
- [ ] **Per-request config read** — daemon calls `read_mcp_config(state_root).allow_mutations` on EVERY request, NOT cached at startup. (Finding 1.1)
- [ ] **Write-path normalize + split lifted to core** — `normalize_input` + `harness_needs_split_submit` + `split_settle_ms` moved into `agent_teams_core`; the daemon `SendInput` gates through `normalize_input` (BAD_REQUEST on reject) and uses the two-phase split-submit; the D30 `is_alive` gate retained. ONE shared implementation, no second drifting write path. (Finding 4)
- [ ] **Euid gate first** — `socket_peer_euid`/`peer_allowed`/`our_euid` ported into the accept loop, evaluated immediately post-`accept()`, fail-closed, before any parse. (Finding 1.2)
- [ ] **A1-launchd-only, no A2 fallback** — the production accept loop SELECTS `LaunchdSocketActivation::acquire_listener` (already implemented, `launch.rs:101-204`) as its launch mechanism; A1 fd-acquisition failure **fails loud and exits**; `DoubleFork` self-bind (also already implemented, `launch.rs:223-233`) is gated behind `--dev` and unreachable in an installed build; the stale `todo!()` doc-comment at `launch.rs:67-68` is deleted (both bodies are real — no impl work remains here). (Finding 3.1)
- [ ] **Default-off held** — `allow_mutations` default stays `false`; shipped config does not enable mutations; no WRITE op bypasses the gate; read ops may bypass (euid-gated only). (Finding 5 / 1.4)
- [ ] **Idle-shutdown clears registry** — the `on_shutdown` callback calls `clear_live_registry(state_root)` before exit, so a clean idle-exit leaves no stale `app_pid`/workspace set. (Finding 3.3)
- [ ] **Panic boundary per connection** — each connection thread wraps the handler in `catch_unwind` so one panicking subscription cannot poison shared state or kill the accept loop; `DaemonSups` poison-recovery retained. (Finding 3.4)
- [ ] **No new HTTP surface** — Sub-build 3 binds only the euid-gated UDS; no loopback-HTTP listener added (if ever added later, reuse the core Bearer/Host/Origin gates). (Finding 1.3)
- [ ] **Unit tests** — concurrent-connection isolation (one slow subscriber does not block a second connection); per-request config read (flip false→true→false across requests changes the verdict); write-path hardening (interior `\n` rejected, control char rejected, split-submit issues two writes for a TUI harness and one for bash); idle-shutdown empties the registry.

---

## H2 — GATE VERDICT

**CONDITIONAL GO — Sub-build 3 (08-T5/T6/T7) is NOT cleared to merge until the four BLOCKER findings are closed: 2.1 (concurrent listener + write timeout + bounded queue), 1.1 (per-request `allow_mutations` read), 4 (write-path `normalize_input` + split-submit lifted to core and gating the daemon `SendInput`), and 3.1 (A1-launchd-only, fail-loud, no A2 runtime fallback). With those four closed and the default-off invariant (Finding 5) and registry-clear wiring (Finding 3.3) held, the role-inversion design is sound and the persistent socket is MORE robust than today's app-owned socket (launchd eliminates the bind race). Ship gated-OFF (`allow_mutations: false`) and require a throwaway-repo live-verify of the streaming write path before any operator flips mutations on.**
