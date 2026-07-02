# Q4 — spawn / PTY-ownership-transfer: UNIFY SUMMARY

**Date:** 2026-06-26
**Loop:** PLAN (design #257) → APPLY (build #258/#259/#261) → UNIFY (this doc)
**Status:** Q4 keystone **CODE-COMPLETE**, gated-OFF, 4-PR stack open (NOT merged). Arming + 08-T9 GUI-verify are operator-owned.

---

## What was built

The deferred keystone of Phase 08 — making live-pane PTY master fds **owned by the daemon** so an agent survives app quit (AC-1) — built end-to-end as a **4-PR stack, all default-OFF and byte-inert**, each adversarially verified by a security panel.

| PR | Slice | Base | Files | Panel |
|----|-------|------|-------|-------|
| **#257** | Design + security-review-request | main | docs (825 lines) | adversarial citation-verify |
| **#258** | Daemon `Spawn`/`Close` op + lifecycle | main | 13 (`core/daemon/src/spawn.rs` new + `audit.rs` + handler/server) | 6 fixed (1 HIGH: un-gated wire enum → app E0004) |
| **#259** | App-client routing (F1 ownership XOR + D6 reconcile) | #258 | 3 | 11 fixed (2 HIGH double-spawn/orphan) |
| **#261** | Attach-streaming render | #259 | 3 (`app/src-tauri/src/daemon_stream.rs` new) | 3 fixed (read-vs-close TOCTOU reader-leak) |

**34 agents across 4 workflows; panels caught + fixed 20 real bugs.**

### Chosen approach — DAEMON-SPAWNS-ON-BEHALF (B)
The daemon execs the pane child behind a gated `Spawn{spec}`/`Close{id}` op, so it owns **both** the PTY master fd **and** the `Child` handle (kill stays kernel-tied). Rejected fd-passing (SCM_RIGHTS): it keeps the agent alive (carrier-loss SIGHUP fires on last-master-close, not parent-death; orphan reparents to launchd) **but** a `std::process::Child` can't travel a socket → loses the kernel-tied handle → PID-reuse-unsafe `killpg`.

### Plan vs actual
- **As planned:** approach B, gated-OFF, the 5 operator decisions, the must-fixes. Design (#257) drove the build with no deviation in approach.
- **Deviation — app match arm:** #258 had to add a `Spawn|Close => BAD_REQUEST` arm to `app/src-tauri/src/lib.rs` (the new wire variants made the app's exhaustive match non-exhaustive → E0004). Caught by the no-regression panel as a HIGH; fixed. The app-resident spawn path is otherwise untouched.
- **Deviation — frames.rs:** #261 added `Deserialize` to `StreamFrame` (daemon serializes, app deserializes; one SSOT wire def). Additive, no daemon behavior change.

## 5 operator-approved decisions (baked in)
1. **Double-gate** — `allow_mutations` AND `daemon_spawn_enabled` (daemon) + `daemon_spawn` (app routing); all default OFF.
2. **`extra_dirs` repo-scoped** — canonicalized; out-of-scope → `SPAWN_REJECTED` (allowlist-of-roots opt-in, default empty).
3. **`is_worker` FORBIDDEN over the wire** — workers use the in-app delegate/flywheel local path.
4. **Panic/lifecycle** — `MAX_DAEMON_PANES=16` + 24h TTL + reaper sweep + `kill_all()` (GUI button deferred).
5. **`force_fresh` REFUSED over the wire** — no `SpawnSpec` field; dirty reuse → `UNCOMMITTED_WORK` (GUI-confirmed clean).

Plus must-fixes: daemon independently re-validates the whole spec (WHO≠WHAT); reject-over-live-id (never kills a running pane); per-id in-flight claim lock; reaper + live-registry rewrite; append-only audit JSONL; `child_pid` captured at spawn. App-client: F1 ownership XOR (daemon id → `daemon_panes` only, never `sups`); D6 write-ahead-id + `ListLive` reconcile; dial-failure FAIL-SAFE (definitive-vs-ambiguous error classifier — keep the anchor on ambiguous ack-loss).

## Gates (green)
- #258: `cargo build -p agent-teams-daemon --release` ✓ · daemon **105 tests** (identical feature-on/off — inertness) · `core/mcp` 66 · workspace check · **app lib compiles**.
- #259: workspace clean · app lib **249 tests** · routing subset 22 (7 new).
- #261: app lib **269 tests** · `daemon_stream` 17 · daemon-tagged 42 (2 new).

Default-OFF byte-inertness proven at every layer (feature-gated modules + `strings` finds 0 gated-path strings; ownership consults are empty-set no-ops; no reader thread spawned).

## Deferred (non-blocking follow-ups)
GUI panic button wiring · frontend reopen-loop wiring for reconcile-adopted ids (spawn path already renders) · resize-over-wire for daemon panes · UI dead-dot/reconnect-banner · `extra_dirs` allowlist-of-roots · deployment socket-role cutover (app suppressing its own bind so the daemon owns `socket_path`).

## Operator-owned to close Phase 08
1. Merge the stack bottom-up (gh CLI as jtmilan): #257 → #258 → #259 → #261.
2. **Arm** — flip the 3 gates.
3. **08-T9 AC-1..6 packaged GUI-verify** (detached-PTY survives Cmd+Q · no double-spawn · idle-shutdown) — now finally testable.
4. → **Phase 08 closes.**

## Concurrent (NOT this loop)
The sibling `core/flywheel` work landed independently on main (#256, #260 fresh-base sync, #262 coordinator broadcast gate). Their ledger, not this one — noted, not reconciled here.

Reference: `08-05-Q4-PTY-OWNERSHIP-DESIGN.md` + `08-05-Q4-SECURITY-REVIEW-REQUEST.md` (#257).
