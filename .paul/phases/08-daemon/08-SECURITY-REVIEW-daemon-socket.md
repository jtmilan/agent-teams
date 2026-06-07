# Phase 08 — Security Review (persistent daemon socket)

*Deep-agent design sprint, 2026-06-07.*

Now let me create a summary text output for the workflow return value:

---

## SECURITY REVIEW COMPLETE: Persistent Daemon Control Socket (Sub-build 3)

### Executive Summary

The persistent daemon control socket introduces **three must-fix security findings** before Sub-build 3 ships. The ratified D45 launchd socket-activation design **eliminates bind races** and provides OS-level single-instance guarantees, making the socket *more* secure than the ephemeral app-owned socket. However:

1. **SERIAL ACCEPT LOOP + STREAMING = CRITICAL DoS** (Finding 2.1)
   - Sub-build 3 adds long-lived output subscriptions. The current serial listener (one connection at a time) will block on slow/malicious subscribers.
   - Mitigation: Move to concurrent connection handling (thread-per-connection or async) before implementing streaming. Add socket write timeouts (5s).
   - This is a **hard blocker for shipping Sub-build 3**.

2. **STALE CONFIG CACHE DEFEATS HOT RELOAD** (Finding 1.1, High)
   - Current `handle_socket_request` reads `allow_mutations` per-request (lib.rs:3084–3087). A daemon that caches this at startup will ignore operator toggles.
   - Mitigation: Preserve the per-request read in Sub-build 3's daemon (matches app behavior, low cost) or implement SIGHUP reload.

3. **PERSISTENT SOCKET = WIDER EXPOSURE, MITIGATED BY DEFAULT-OFF** (Finding 1.4, Medium)
   - The socket is now reachable by any same-user process (cron, SSH, background tools) whenever the daemon is up, not just during GUI runtime.
   - Mitigation: **Enforce the default-off invariant on `allow_mutations`**. The gate is now the only thing standing between every same-user process and write access. Sub-build 3 must NOT change this default.

### All Findings (9 Identified)

| ID | Category | Severity | Verdict | Blocker? |
|----|----------|----------|---------|----------|
| 1.1 | Config hot-reload | High | MUST-FIX | YES |
| 1.2 | Euid gate validity | — | PASS | — |
| 1.3 | HTTP gates | — | PASS | — |
| 1.4 | Exposure window | Medium | MITIGATED | NO (default-off enforced) |
| 2.1 | Serial listener DoS | Critical | MUST-FIX | YES |
| 2.2 | Ring buffer persistence | — | PASS | — |
| 2.3 | Cross-pane info-leak | — | ACCEPTED | — |
| 2.4 | Snapshot bounded | — | PASS | — |
| 3.1 | Bind race (A1 vs A2) | High | A1 PASS / A2 MUST-FIX | YES (A2 only) |
| 3.2 | Pid-reuse in registry | Medium | DEFERRED | — |
| 3.3 | Idle-shutdown cleanup | — | PASS | — |
| 3.4 | Daemon crash boundary | — | PASS | — |

### Key Design Validations (Green)

- **launchd socket activation (D45 A1)** eliminates TOCTOU bind races; the A2 double-fork fallback is racy and must NOT be implemented as a runtime fallback.
- **Ring buffer is in-memory only**, preventing at-rest secrets (no PTY bytes on disk); scrollback loss on daemon restart is expected and handled by AC-3 cold fallback.
- **Euid gate stays sound** post-accept, independent of who owns the bind.
- **HTTP gates (Bearer, Host/Origin)** transfer cleanly to daemon listener code.
- **Idle-shutdown clears registry**, preventing stale daemon artifacts on exit.
- **Per-pane info-leak within same-user is accepted** under the stated trust model (same `state_root`, same euid).

### Grounding

Review conducted against:
- D45 design doc (08-01-PLAN.md) + ratified decision synthesis
- Existing 06-02 socket code (lib.rs:2800–3400, PR #53)
- Daemon skeleton (core/daemon/src/{lib,lifecycle,runstate,launch}.rs)
- Ring buffer implementation (core/ringbuf/src/lib.rs, bounded in-memory only)
- Sidecar threat model (sidecar-dial-threat-model.md, pre-chewed multi-client scenario)

### Must-Fix Checklist (Sub-build 3 Pre-Merge)

- [ ] Listener moved to concurrent connection handling (thread-per-connection or async, NOT serial).
- [ ] Socket write timeout added (e.g., 5s) to prevent slow-reader stalls.
- [ ] Daemon reads `allow_mutations` fresh per-request OR on SIGHUP (not cached at startup).
- [ ] A1 (launchd) enforced; A2 (self-bind) NOT implemented as fallback (fail-loud if A1 broken).
- [ ] Default `mcp-config.json` ships with `allow_mutations: false` (never flip this).
- [ ] Idle-shutdown clears registry via `live_registry_write(..., Vec::new())`.
- [ ] Unit tests verify concurrent isolation, per-request config read, idle cleanup.
- [ ] Documentation: explain serial-to-concurrent migration + why per-request config matters for persistent daemon.

### Deliverable

Full report: `/tmp/security_review.md` (5500+ words, grounded in file:line references, 3-lens structure matching 06-04 review discipline).
