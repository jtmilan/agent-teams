# Phase 08 Q4 — PTY Ownership Transfer SECURITY REVIEW REQUEST

*Human-gate input for the **DAEMON-SPAWNS-ON-BEHALF** design
(`08-05-Q4-PTY-OWNERSHIP-DESIGN.md`). This is the `08-04:221` "the new `Spawn` op is a large,
security-sensitive surface that deserves its own design + review" gate. **Nothing in Q4 flips ON
until this review signs off + the open questions are answered.** Checkout-grounded at `06dca8d`
(origin/main); every code claim re-verified by Reading the file at its current state.*

This review uses the same **3-lens** discipline as the Sub-build 3 review — **EXPOSURE** (who can
reach the spawn path), **DoS** (who can stall/starve/kill), **BIND-RACE / LIFECYCLE** (TOCTOU on
ownership, reaping, idle-shutdown) — plus a fourth lens unique to Q4: **PARENTAGE** (does the agent
survive app quit, who reaps it, and does the surviving process own enough to kill it safely).

---

## H2 — Scope & What Changed Since the Last Review

Sub-build 3 (08-T5/T6/T7) inverted the control plane: the daemon became the socket *server*, the GUI
+ sidecar became *clients*, and a long-lived streaming channel (`Attach`/`Detach`) was added. That
review priced a daemon that could only **write to EXISTING panes** (`SendInput`, `Broadcast`,
`Handoff`, `Delegate`) — all gated by euid + per-request `allow_mutations`.

**Q4 adds the one thing Sub-build 3 deliberately deferred: a wire op that CREATES PROCESSES.** Today
the daemon serves an **empty** `DaemonSups` (`core/daemon/src/main.rs:58-60`); PTY ownership never
moves into it, so AC-1 ("agent survives app quit", `08-04:260`) is unmet. Q4 closes that gap by
adding `Spawn { spec }` / `Close { id }` socket ops: the daemon calls `Supervisor::spawn`
(`core/supervisor/src/lib.rs:836`) itself, so the PTY master fd **and** the owned `Child` handle are
born inside the daemon and the daemon is the child's parent. A daemon-spawned pane lands in
`DaemonSups` → `count_live ≥ 1` (`sups.rs:187`) → `idle_shutdown_decision` HoldOpen
(`lifecycle.rs:54`) → the daemon survives app quit → the agent survives.

**This is strictly more power than the surface Sub-build 3 priced.** A same-user peer that passes
the gates can now make the daemon spawn an arbitrary harness process that survives app quit and is
launchd-supervised — a new persistence primitive. That is why this op gets its own review.

### Why this design and not the alternatives (for the reviewer's context)

Three architectures were designed and adversarially reviewed across 5 lenses:

- **A — APP-SPAWNS-THEN-PASSES-FD (SCM_RIGHTS).** REJECTED. The fd-passing-integrity lens rated it
  **unsafe**: a `std::process::Child` cannot travel over a socket, so the daemon would own the
  master fd but NOT the parent → kill degrades to `killpg(child_pid)` (**PID-reuse-unsafe**) +
  confused-deputy fd adoption (peer-chosen `child_pid`). It also bolts a net-new hand-rolled
  `recvmsg`/`cmsg` channel onto a transport whose read path is a plain `stream.read`
  (`core/daemon/src/server.rs:387`) that **silently discards** SCM_RIGHTS fds. NOTE: A's *survival*
  mechanism is genuinely sound — owning the last master fd keeps the agent alive (the kernel hangs
  up on last-master-close, not parent-death) — but the lost kernel-tied `Child` is the disqualifier.
- **Hybrid — daemon-exec re-parent.** NOT CHOSEN (converges on B). Same parentage class as B, but it
  splits worktree-create (app) from spawn (daemon), introducing a lost-OK-reply corruption window
  (the app removes the worktree the live agent runs in) + an app-crash worktree orphan, and it keeps
  mechanical kill-on-replace over the wire (a DoS).
- **B — DAEMON-SPAWNS-ON-BEHALF.** CHOSEN. Safest on 3 of 5 lenses; owns worktree+spawn+rollback
  atomically in one handler; tightens kill-on-replace to reject-over-live-id; keeps the kernel-tied
  `Child`. Full rationale in `08-05-Q4-PTY-OWNERSHIP-DESIGN.md §0`.

---

## H2 — Threat Model

**Trust boundary (unchanged from Sub-build 3):** same `state_root`, same euid, one human operator.
The euid gate (`getpeereid`, `server.rs:732`, fail-closed `peer_allowed` `:748`) restricts callers
to the same user. A same-user peer can already exec arbitrary code — so Q4 is NOT a privilege
escalation. What Q4 changes is the *shape* of the same-user capability:

1. **Daemon owning live PTYs across app restarts.** The daemon holds long-lived children + PTY
   masters for its whole uptime (not one app session). A daemon bug/compromise now controls live
   agent sessions for the whole uptime. Blast radius grows.
2. **Process spawn from socket input.** Pre-Q4 the daemon could only write to existing panes. Now a
   same-user peer with the gates open can request NEW harness spawns — argv construction,
   persona/role injection, worktree validation, harness MCP injection, the `extra_dirs`→`--add-dir`
   privilege grant, `is_worker`→`dontAsk` auto-approval — all reachable over the wire unless the
   daemon re-validates the spec itself.
3. **Persistence + loss of the panic button.** A wire-spawned agent SURVIVES app quit by design
   (that IS AC-1). The "quit the app to stop a runaway agent" affordance is GONE for daemon-owned
   panes; the agent stops only on `Close`, idle-shutdown (zero live panes), or killing the daemon.
4. **Parentage / reaping.** The daemon is the parent → a natural agent exit leaves a ZOMBIE until
   the daemon `try_wait`s it, and `count_live`=`HashMap::len()` (`sups.rs:187`) never drops without
   an explicit remove. In the AC-1 window the app is gone, so the frontend dead-sweep
   (`dead_pane_ids`, `app/.../lib.rs:1666`) does NOT run — the daemon must reap itself or it leaks
   zombies AND never idle-shuts-down.

**Core principle the reviewer should hold the design to:** *the euid + `allow_mutations` gates answer
WHO may call `Spawn`, never WHAT is spawned.* A malicious same-user peer bypasses the app entirely
and crafts the `Spawn`/`SpawnSpec` directly — so "the app validates it" is NOT a defense. The daemon
MUST independently re-validate the entire wire spec. This is the Finding-4 lesson Sub-build 3 learned
for `SendInput` (gates = who, `normalize_input` = what), now applied to `Spawn`.

---

## H2 — MUST-FIX Checklist (reviewable items)

Each item is a design constraint already written into `08-05-Q4-PTY-OWNERSHIP-DESIGN.md §10`. The
reviewer should confirm each is REACHABLE and SUFFICIENT, or flag it. Grouped by lens.

### A. Architecture invariants (PARENTAGE / fd-integrity)

- [ ] **A1 — master fd born in the daemon, never crosses the socket.** The daemon is the process
  that calls `openpty()` (`supervisor:987`) + `spawn_command()` (`:1074`). NO SCM_RIGHTS / sendmsg /
  recvmsg / ancillary-data path is introduced. The newline-JSON read loop (`read_available`,
  `server.rs:387`, plain `stream.read`) is NEVER repurposed to carry fds (a plain `read()` silently
  discards SCM_RIGHTS fds → a correctness footgun too). *This single property eliminates the
  forged-fd, validation, double-close, and PID-reuse-kill surface.*
- [ ] **A2 — daemon retains the owned `Child`.** `is_alive`/`kill` stay kernel-tied
  (`Child::try_wait`/`Child::kill`, `supervisor:1171-1177`), reuse-safe. NEVER substitute
  PID/pgid-based `kill(2)`/`killpg` (PID-reuse-unsafe).
- [ ] **A3 — no SCM_RIGHTS trapdoor in any shipped build.** Forbid the Hybrid `08-05-...-HYBRID-
  REPARENT-DESIGN.md §0` "app must spawn" fd-pass fallback. (If it were ever genuinely required it
  would have to satisfy: fail-closed PTY-master validation on recv — `S_ISCHR` is insufficient,
  positively identify a master AND require `tcgetpgrp(fd)==child_pid`; `recvmsg` with
  `MSG_CMSG_CLOEXEC` strictly after a READY handshake on the same euid-verified connection; reject
  `MSG_CTRUNC`/≠1 fd; one `OwnedFd` only; PID-reuse-safe kill; single-fire idempotent app-death
  detection that cannot start two readers on the single-consumer master; a per-peer adopted-fd cap.
  B avoids ALL of this by never passing an fd.)

### B. Gating (EXPOSURE — WHO)

- [ ] **B1 — exhaustive classifier gating.** `Spawn`/`Close` classify `op_requires_mutations=true`
  (`mcp:515`) and `op_served_by_app=false` (`mcp:543`) so they ride behind BOTH the accept-loop euid
  gate (`server.rs:108` + re-check `:287`) and the FRESH per-request `allow_mutations` read
  (`server.rs:451`). Ship `allow_mutations:false` so a default install refuses `Spawn` and the GUI
  falls back to byte-identical local spawn.
- [ ] **B2 — dedicated daemon-side spawn-enable gate, read FRESH per request, SEPARATE from
  `allow_mutations` and from the GUI routing flag.** `handle_spawn` refuses (`SPAWN_DISABLED`) unless
  its own daemon-side config flag is true. *Rationale: once the `daemon-spawn` FEATURE compiles in,
  `handle_spawn` gated ONLY by euid+`allow_mutations` makes the user's GUI-side `daemon_spawn=false`
  a FALSE opt-out — a peer sends `Spawn` directly and the daemon honors it.*
- [ ] **B3 — double-gated default-OFF.** Keep BOTH the compiled-out `daemon-spawn` feature AND the
  runtime gate default-false; the flip is gated on THIS review + a throwaway-repo AC-1 live-verify.

### C. Payload validation (EXPOSURE — WHAT; daemon re-validates independently of the app)

- [ ] **C1 — validate the peer-supplied `id`** (charset/length allowlist, reject path separators +
  `..`) BEFORE it touches `add_worktree`/`write_lock`/registry. The id keys the worktree dir
  (`supervisor:337`), the `write_lock` map, and the live registry — an unvalidated id is a
  path-traversal + registry-poisoning primitive.
- [ ] **C2 — re-validate the worktree** with the sound `show-toplevel`==canonical-path guard DERIVED
  from `id`+`repo` (carry `repo`+`id` over the wire, NOT the pre-resolved path) so it proves THE
  sanctioned per-id worktree, not merely "a genuine worktree." `Supervisor::spawn` does NOT
  create/validate `spec.worktree` — it cwd's in and writes injection files there
  (`supervisor:849-872`), so a redirected path lands injection writes in an attacker-chosen dir.
- [ ] **C3 — allowlist / repo-scope `extra_dirs`** before they reach `worker_args`→`--add-dir`
  (`supervisor:1047`). An unconstrained `extra_dirs` grants the spawned agent arbitrary same-user FS
  write.
- [ ] **C4 — re-assert the worker-guard** (`is_worker ⇒ claude-only`, `do_spawn:843`) daemon-side,
  and constrain who may set `is_worker=true` over the wire (`dontAsk` auto-approval is the
  highest-capability spawn).
- [ ] **C5 — `force_fresh` NOT wire-settable.** The destructive freshen (`git reset --hard` +
  `git clean -fd`, `supervisor:1182`) must NOT be socket-triggerable — it would bypass the
  `UNCOMMITTED_WORK:` confirm-sentinel (`do_spawn:873-893`) and silently destroy uncommitted work.
  `force_fresh` is absent from the wire DTO; the daemon returns `UNCOMMITTED_WORK` on a dirty reused
  worktree and the GUI handles the confirm + clean app-side, then re-issues `Spawn`.
- [ ] **C6 — spawn-payload validation lifted to `agent_teams_core` and shared** (the `normalize_
  input` pattern, applied to `Spawn`). One implementation, no second drifting validator.
- [ ] **C7 — claude banner-prime is a HARDCODED Esc** through the one daemon-side normalize-bypassing
  path, keyed by a per-pane primed set (reset in `handle_spawn`, set on first `SendInput`), and NEVER
  carries peer bytes — so MF-E's "only literal text reaches the PTY" holds except the single fixed
  internal prime.

### D. Lifecycle / liveness (DoS / BIND-RACE / PARENTAGE)

- [ ] **D1 — daemon-side reaper sweep.** A periodic (or SIGCHLD-driven) loop calls `Supervisor::is_
  alive` (`:1171` = `Child::try_wait`, which REAPS the zombie) across `DaemonSups` and REMOVES dead
  entries. *Without it the daemon — being the parent — leaks zombies on every natural agent exit,
  AND `count_live`=`len()` (`sups.rs:187`) never drops to 0 → idle-shutdown (`lifecycle.rs:54`) holds
  the daemon open forever (AC-4 broken). The reader-thread PTY-EOF is NOT a reaper — it has no Child
  handle. The frontend `dead_pane_ids` (`app/.../lib.rs:1666`) does not run when the app is gone.*
- [ ] **D2 — reaper REMOVES from `DaemonSups` AND rewrites the registry** (not just a dead flag),
  else a relaunched GUI's `ListLive`/`partition_reattach` (`reattach.rs:43-51`) returns `Reattach`
  for a dead id → the GUI attaches to a corpse. Pair with `clear_live_registry` on daemon cold start
  (`registry_writer.rs:70`).
- [ ] **D3 — capture `child_pid` AT SPAWN** into the registry (`registry_writer.rs:33-52`);
  `portable-pty process_id()` returns `None` after reap, so a lazy read loses the pid.
- [ ] **D4 — in-flight-spawn hold.** A pending-ops counter incremented at `handle_spawn` entry
  (before `add_worktree`/`Supervisor::spawn`) and decremented at completion, ORed into the hold
  condition (`count_live ≥ 1 OR pending > 0 → HoldOpen`). *Without it the 5s idle tick reads
  `count_live==0` mid-spawn (`idle_tick.rs:141`) and fires `on_shutdown`→process exit
  (`idle_tick.rs:155-162`) out from under a half-forked child → SIGHUP kills the fresh agent + leaks
  the worktree.*
- [ ] **D5 — reject Spawn-over-a-live-id (`ALREADY_LIVE`); do NOT kill-on-replace over the wire.**
  `ListLive` (`server.rs:629`) hands a peer the live id set, and benign kill-on-replace
  (`do_spawn:978`, `sups.rs:116-118`) would let a peer `Spawn` over a live id to KILL the user's
  running agent (DoS) or hijack its argv. Keep kill-on-replace a GUI-reopen-only affordance (explicit
  `Close` then `Spawn`); the wire path rejects, never replaces.
- [ ] **D6 — write-ahead the id + reconcile on relaunch.** The app persists the workspace id to
  durable store BEFORE issuing `Spawn`, and on relaunch reconciles `ListLive ≥ stored_ids` (adopt or
  `Close` unknown live ids). *Else an app crash between Spawn-success and id-persist leaves an
  invisible live orphan that holds the daemon open forever — `partition_reattach` ignores ids not in
  `stored_ids` (`reattach.rs:48`).*
- [ ] **D7 — `ListLive` authoritative over the stale registry file.** After a daemon crash the stale
  `agent-teams-live.json` can race the relaunched daemon's `clear_live_registry` →
  `partition_reattach` returns a phantom `Reattach{owner_pid=dead}`. The GUI confirms liveness via a
  live `ListLive` before re-attaching and falls back to `ColdResume` on `Attach`→`PANE_DIED`.

### E. Operability (EXPOSURE — persistence)

- [ ] **E1 — audit-log every `Spawn` + record the real `child_pid`** in `agent-teams-live.json`
  (`registry_writer.rs:59`). A wire-spawned, app-quit-surviving, launchd-supervised agent is a new
  same-user persistence primitive; operator visibility + a kill handle are mandatory.
- [ ] **E2 — document the daemon-crash residual.** A daemon crash closes the master fd →
  carrier-loss SIGHUP kills the agent (launchd reaps the corpse, relaunches the daemon, but the
  in-memory `Supervisor`s are lost — re-adopt is impossible in B). Acceptable/bounded, but AC-1 must
  be stated as "survives APP quit," not "survives daemon crash."

### F. Ownership integrity

- [ ] **F1 — hard per-pane ownership XOR** (app-resident OR daemon-owned, never both) across
  render/type/close/list, so a half-on `daemon_spawn` flag cannot double-spawn (GUI sends `Spawn`
  AND keeps a local `Supervisor`) and break `ListLive`-before-spawn.

---

## H2 — Open Questions (need an operator decision before flip)

1. **Gate model: coupled or independent axis?** Must-fix B2 requires a dedicated daemon-spawn gate
   SEPARATE from `allow_mutations`. Should enabling daemon-spawn require **BOTH** `allow_mutations=
   true` AND `daemon_spawn_enabled=true` (defense-in-depth — daemon-spawn is a strict superset of the
   mutation surface), or should daemon-spawn be its **own independent** axis (so an operator can
   enable spawn without enabling `SendInput`/`Broadcast`/`Handoff`/`Delegate`, or vice-versa)?
   *Recommendation: require BOTH (a spawned pane is useless without `SendInput` to drive it, and
   defense-in-depth is cheap).* **Operator decision needed.**

2. **`extra_dirs` policy.** What is the server-side allowlist policy for `extra_dirs`→`--add-dir`
   (C3)? Options: (a) reject ALL `extra_dirs` over the wire (GUI-local spawn only for `--add-dir`
   panes); (b) allow only paths under the spawn's `repo`; (c) a configured allowlist of roots.
   *Recommendation: (b) repo-scoped by default, with (c) as an opt-in config.* **Operator decision
   needed.**

3. **`is_worker` over the wire (C4).** Should `is_worker=true` (claude `dontAsk` auto-approval, the
   highest-capability spawn) be settable over the socket AT ALL, or only via the GUI's local-spawn
   path? If allowed over the wire, gate it behind a third flag? *Recommendation: forbid wire
   `is_worker=true` in v1 — workers are spawned by the in-app delegate/flywheel controller, which can
   use the local-spawn path; the wire `Spawn` is for operator-visible panes.* **Operator decision
   needed.**

4. **The persistence primitive / panic button (E1).** AC-1 by design removes "quit app to kill a
   runaway agent" for daemon-owned panes. Is audit-log + registry `child_pid` + `Close` +
   idle-shutdown + kill-daemon sufficient operator control, or do we also want: an explicit "kill all
   daemon panes" GUI affordance, a max-daemon-pane cap, and/or a per-pane TTL? *Recommendation: ship
   a "kill all daemon panes" GUI button + a configurable max-pane cap in v1.* **Operator decision
   needed.**

5. **`force_fresh` UX (C5).** With `force_fresh` refused over the wire, the destructive-freshen of a
   dirty reused worktree moves to the GUI (detect `UNCOMMITTED_WORK`, confirm, clean app-side,
   re-`Spawn`). Confirm this is the desired UX vs. a separate explicitly-gated `FreshenWorktree{id}`
   wire op (more surface, own gate). *Recommendation: GUI-local clean, no new wire op.* **Operator
   decision needed.**

6. **Daemon-crash residual acceptance (E2).** A daemon crash is terminal for its panes (in-memory
   `Supervisor` lost, re-adopt impossible). Is that acceptable for v1, or do we want launchd
   `KeepAlive` tuning / crash-rate alerting before flip? *Recommendation: acceptable for v1 + log a
   crash marker so the relaunched daemon's `clear_live_registry` is observable; revisit if crashes
   are seen in live-verify.* **Operator decision needed.**

---

## H2 — Pre-Flip MUST-FIX Gate (the merge/flip checklist)

The operator treats this as the gate; every box checked (or explicitly waived with rationale) before
`daemon_spawn` + the daemon-spawn gate flip ON. (Stages 1-4 land gated-OFF; this gate is Stage 5.)

- [ ] All §A (A1-A3), §B (B1-B3), §C (C1-C7), §D (D1-D7), §E (E1-E2), §F (F1) must-fixes implemented
  and unit/integration-tested.
- [ ] **Throwaway-repo AC-1 live-verify:** spawn a claude pane via the daemon; quit the app; confirm
  the agent SURVIVES (process alive, `ListLive` still lists it). Relaunch the app; confirm
  `ListLive`→`Attach` RE-ATTACHES (not re-spawn, AC-6) and `SendInput` submits (banner-prime works,
  C7). `Close` the pane; confirm the worktree is removed and `count_live` drops.
- [ ] **Reaper live-verify:** let a daemon-spawned agent exit on its own; confirm the reaper removes
  it from `DaemonSups`, rewrites the registry, and — with no other live panes — idle-shutdown fires
  after the grace (AC-4). Confirm no zombie accumulates.
- [ ] **Gate live-verify:** with `allow_mutations=true` but the dedicated daemon-spawn gate FALSE,
  confirm a direct `Spawn` over the socket returns `SPAWN_DISABLED` (B2 is a real opt-out, not a
  no-op).
- [ ] **Negative live-verify:** confirm a `Spawn` with a path-traversal `id`, an out-of-repo
  `extra_dirs`, a redirected worktree, or `force_fresh` is REJECTED daemon-side (C1/C2/C3/C5), and a
  `Spawn` over a live id returns `ALREADY_LIVE` (D5).
- [ ] **Default-off held:** the default build does NOT compile the `daemon-spawn` feature; the
  shipped `mcp-config.json` does not enable mutations OR daemon-spawn; the daemon binary is not
  bundled until the daemon-exec slice ships.

---

## H2 — THE ASK

**Please review the `08-05-Q4-PTY-OWNERSHIP-DESIGN.md` daemon-spawns architecture and:**

1. **Approve (or reject/amend) the architecture choice** — DAEMON-SPAWNS-ON-BEHALF over the
   rejected FD-pass (approach A, unsafe per fd-passing-integrity) and the not-chosen Hybrid
   (converges on B). The decisive finding: owning only the fd DOES keep the agent alive past app
   quit, but loses the kernel-tied `Child` (PID-reuse-unsafe kill + confused-deputy), so the
   recommendation is the daemon-execs-the-child class.
2. **Confirm the MUST-FIX checklist is REACHABLE and SUFFICIENT** to neutralize the new `Spawn`
   attack surface (process spawn from socket input, persistence past app quit, parentage/reaping),
   or flag gaps.
3. **Answer the 6 open questions** (gate model, `extra_dirs` policy, wire `is_worker`, panic-button
   controls, `force_fresh` UX, daemon-crash residual) — these need an operator decision before the
   flip.

**On sign-off:** agents implement Stages 1-4 gated-OFF (compiled-out `daemon-spawn` feature +
runtime gate + `daemon_spawn` routing flag, all default-false — byte-identical to today's local
spawn on a default build), then Stage 5 runs the throwaway-repo AC-1 live-verify above. The flip ON
happens only after this review clears AND the live-verify passes. No PR touches `main` with the
feature enabled; the daemon binary is not bundled until the daemon-exec slice ships.
