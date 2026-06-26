# 08 Q4 — PTY ownership transfer: HARDENED DESIGN (recommended: DAEMON-SPAWNS-ON-BEHALF)

Status: **DESIGN — gated-OFF, not yet built. Pre-merge security review required (see
`08-05-Q4-SECURITY-REVIEW-REQUEST.md`).** Synthesizes the 3-design panel
(`08-Q4-PTY-OWNERSHIP-DAEMON-SPAWNS-DESIGN.md`, `08-Q4-PTY-OWNERSHIP-FD-PASSING-DESIGN.md`,
`08-05-Q4-PTY-OWNERSHIP-HYBRID-REPARENT-DESIGN.md`) + the 5-lens security panel
(fd-passing-integrity, process-parentage, spawn-surface-move, hardening-preservation,
lifecycle-races). Checkout-grounded at `06dca8d` (origin/main); every `file:line` below was
re-verified by Reading the file at its current state.

The single still-unmet AC is **AC-1** — "agent survives app quit" (`08-04:260`). AC-2/3/4/5/6
are already served by the landed slices (`reattach.rs`, `server.rs` Attach/streaming,
`lifecycle.rs`, `idle_tick.rs`). Today the daemon serves an **empty** `DaemonSups`
(`core/daemon/src/main.rs:58-60`) — moving the PTY owner into it is the whole gap.

---

## 0. Decision: DAEMON-SPAWNS-ON-BEHALF (approach B)

**Recommendation: approach B (daemon-spawns), gated-OFF, incremental, behind its own security
review.** The daemon calls `Supervisor::spawn` itself behind a gated `Spawn`/`Close` socket op,
so the PTY master fd **and** the owned `Child` handle are born inside the daemon process and the
daemon is the child's parent from birth.

### 0.1 The decisive finding: does owning ONLY the fd keep the agent alive? (process-parentage)

The orchestration question was: *if the daemon owns only a duplicated PTY master fd (approach A),
does that actually keep the agent alive past app quit — or does it merely keep an output pipe open
on a dying child?* The security panel's process-parentage lens verified the kernel mechanism:

- The agent does `setsid()` + `TIOCSCTTY` (`core/supervisor/.../unix.rs:220-237`) → it is its OWN
  session leader / controlling process, so app quit cannot fire a *controlling-process* SIGHUP.
- The only app-death kill vector is *carrier-loss* SIGHUP: the kernel hangs up the slave when the
  **last master fd closes**, NOT when the parent dies.
- So owning the master fd (even without the process) genuinely keeps the agent alive: on app quit
  the app's master fds close, the orphan reparents to launchd (PID 1) as a *healthy* orphan, and
  the held master fd keeps the carrier up → no SIGHUP. **AC-1 is mechanically satisfiable by
  fd-ownership alone.**

**But that does not make approach A the right choice.** Owning the fd *without* the process is
strictly weaker, because a `std::process::Child` cannot travel over a socket (it is
unserializable; only its PID survives — `portable-pty Child::process_id`). The daemon would own
the master but NOT be the parent, so:

- `Supervisor::is_alive` (`core/supervisor/src/lib.rs:1171`, `matches!(self.child.try_wait(),
  Ok(None))`) and `Supervisor::kill` (`:1175`, `self.child.kill()`) — both **kernel-tied and
  PID-reuse-safe** — become unavailable. Kill degrades to `killpg(child_pid)`, which is
  **PID-reuse-unsafe** (if the agent exits and macOS reuses the pid before the signal, the daemon
  SIGKILLs an unrelated pgroup).
- The passed-fd channel is a net-new **confused-deputy**: a same-user peer can hand the daemon an
  arbitrary fd + an attacker-chosen `child_pid` that the daemon later `killpg`s.

So: **owning the fd DOES keep the agent alive, but loses the kernel-tied `Child` handle — and that
loss is the disqualifier.** The recommendation therefore moves to the *daemon-execs-the-child*
class (B or Hybrid), where the surviving process is BOTH the master-fd owner AND the parent, and
`is_alive`/`kill` stay kernel-tied.

### 0.2 Why B over the FD-pass design (approach A) — REJECTED

The fd-passing-integrity lens rated approach A **unsafe**. Beyond the PID-reuse kill and
confused-deputy above:

- **Net-new unsafe FFI with no precedent.** There is no `sendmsg`/`recvmsg`/`cmsg` anywhere in
  `core/` or `app/` today. The newline-JSON transport's read loop is a **plain** `stream.read`
  (`core/daemon/src/server.rs:387`, `read_available`) — and a plain `read()` *silently discards*
  SCM_RIGHTS fds arriving as ancillary data. So fd-passing would be both a security footgun
  (hand-rolled cmsg parsing: `MSG_CTRUNC` truncation leaks the fd, multi-fd payloads,
  double-close of a reused fd number) AND a correctness footgun (the fd vanishes unless the daemon
  swaps to `recvmsg` for exactly that step).
- **Two-reader corruption.** A PTY master is single-consumer; A's dormant-fd model activates the
  daemon reader on a lifeline-EOF heuristic. A false-positive (lifeline drops but app lives) starts
  a daemon reader while the app's reader is still live → stream corruption.
- **Survival scope is no better.** A still dies on a daemon crash, and its launchd-reaping
  advantage is moot once B's reaper sweep (§7) is in place.

### 0.3 Why B over the Hybrid daemon-exec design — NOT CHOSEN (converges on B)

Hybrid (architecture R, `08-05-...-HYBRID-REPARENT-DESIGN.md`) is the *same parentage class* as B
(the daemon calls `Supervisor::spawn`), so on fd-passing and process-parentage it is equally safe.
B is preferred for two concrete, panel-verified reasons:

1. **Atomic worktree+spawn+rollback in ONE daemon handler (lifecycle-races).** Hybrid keeps
   `add_worktree`/freshen app-side and relocates only the terminal spawn — so the app creates the
   worktree and the daemon spawns into it. A **lost OK reply** makes the app believe spawn failed
   and *remove the worktree the live daemon-spawned agent is running inside* (corruption); an app
   crash *between* worktree-create and Spawn orphans the worktree. B owns the entire
   worktree+spawn+rollback inside one daemon handler and avoids both windows.
2. **Reject-over-live-id, not mechanical kill-on-replace (hardening-preservation).** Hybrid mirrors
   `do_spawn:978-980` kill-on-replace over the wire, leaving a same-user-peer DoS: a `Spawn` over a
   live id kills + re-argvs the user's running agent. B tightens this to reject-over-live-id
   (`ALREADY_LIVE`).

Hybrid's only real win — keeping the **destructive freshen** (`git reset --hard` + `git clean -fd`,
`core/supervisor/src/lib.rs:1182-1183`) app-side and off the wire — is **neutralized in B** by
must-fix C5: the daemon refuses `force_fresh` over the wire and never performs the destructive
reset from socket input (§6.5). With C5 in place, B has no wire-reachable destructive surface that
Hybrid avoids, and B keeps the atomic-handler + reject-over-live-id advantages Hybrid lacks.

The security panel's "prefer Hybrid over B" caveat (spawn-surface-move) rests entirely on B moving
the destructive freshen into the daemon — C5 removes that. And the lens's own decisive caveat
applies to BOTH: *"the app validates it" is NOT a defense, because a malicious same-user peer
bypasses the app and crafts the Spawn directly — the daemon MUST independently re-validate the
entire wire spec.* That makes Hybrid's "app keeps all validation" framing illusory; the validation
surface lands in the daemon either way (must-fixes C1-C6). Given equal daemon-side validation
obligations, B's atomic ownership wins.

### 0.4 Safest-vote tally

| Lens | Safest | Note |
|---|---|---|
| fd-passing-integrity | **B** | no fd crosses the wire; no SCM_RIGHTS surface; keeps owned `Child` |
| process-parentage | Hybrid (≡ B) | "daemon-execs-the-child" class; B shares it |
| spawn-surface-move | Hybrid (A on pure axis, but A rejected) | caveat: app-validation is no defense; daemon must re-validate |
| hardening-preservation | **B** | only design that strengthens kill-on-replace → reject-over-live-id |
| lifecycle-races | **B** | smallest race surface; atomic worktree+spawn+rollback |

B = 3 explicit votes; the 2 Hybrid votes both state B is equivalent on parentage and that Hybrid's
app-validation advantage does not hold. **Net: B, with every Hybrid-favoring concern closed by a
baked-in must-fix.**

---

## 1. The reframing that makes B cheap (from the panel)

The `08-04` DEFER priced "move spawn into the daemon" as a *large* move because spawn "touches argv
construction, persona/role injection, worktree validation, harness MCP injection, kill-on-replace."
Re-recon shows **that surface already lives in shared crates the daemon already links**:

- `Supervisor::spawn(&spec, hooks_dir, state_root, sidecar_bin)` — `core/supervisor/src/lib.rs:836`
  — performs argv construction, persona/role injection, harness MCP injection, trust pre-seed, the
  `openpty` (`:987`) + `spawn_command` (`:1074`), and the reader/subscriber thread.
- `WorkspaceSpec` — `core/supervisor/src/lib.rs:70` (pub).
- `add_worktree` / `remove_worktree` / `freshen_worktree` — `:316` / `:424` / `:1191` (pub).
- The daemon **already** depends on `supervisor` and stores `DaemonSups<Supervisor>` (`sups.rs:51`).

So B is "have the daemon call the `core/supervisor` function the app already calls," not "lift a
security-sensitive surface into the daemon." The genuinely app-resident glue that must move/mirror:

| App-resident glue | Site | Disposition (with must-fix) |
|---|---|---|
| `parse_harness` (wire str → `Harness`) | `app/.../lib.rs:406` | move to `core` (or send a validated wire enum) |
| worker-guard (`is_worker && !claude`) | `do_spawn:843` | move into daemon `handle_spawn` (C4) |
| resume safety-net | `do_spawn` (after `:893`) | move helpers to `core/supervisor` |
| `UNCOMMITTED_WORK:` sentinel + `force_fresh` | `do_spawn:873-893` | shared `prepare_worktree`; **force_fresh refused over wire (C5)** |
| worktree-orphan registry | `app/.../lib.rs` (registry_add) | move daemon-side (daemon owns worktrees) |
| kill-on-replace insert | `do_spawn:978-980`, `sups.rs:116-118` | **reject-over-live-id over wire (D5); keep kill-on-replace GUI-local only** |
| live-registry stamp | `do_spawn` | replaced by `registry_writer::write_live_registry` (`registry_writer.rs:59`) |
| `claude_primed` reset | `do_spawn:984` | daemon-side primed set (§4 / C7) |

Net new code: a wire DTO + a daemon `handle_spawn` orchestrating already-shared functions + a
`child_pid()` accessor + a daemon-side primed set + a daemon worktree registry + a reaper sweep
(§7) + an in-flight-spawn hold (§7).

---

## 2. Wire protocol additions (`core/mcp/src/lib.rs`)

Add two variants to the EXHAUSTIVE `SocketRequest` (`core/mcp/src/lib.rs:294-360`):

```rust
/// Daemon-spawns-on-behalf (Q4). The GUI sends a fully-specified spec; the DAEMON
/// constructs argv + opens the PTY + spawns the child, owning the master fd AND the
/// Child handle from birth. MUTATING + daemon-local. Most consequential op in the
/// protocol — gated by euid + per-request allow_mutations + a dedicated daemon-spawn
/// gate, and the daemon RE-VALIDATES every field (see the security review).
Spawn { spec: SpawnSpec },
/// Close a daemon-owned pane: remove from DaemonSups, kill the child, remove the worktree.
Close { id: String },
```

`SpawnSpec` is a new `core/mcp` DTO (the wire SSOT) carrying ONLY constrained fields — never argv,
never a `Box<dyn Child>`, never an fd: `{ id, harness (wire str), repo, session_id:
Option<String>, resume: bool, role: Option<String>, is_worker: bool, extra_dirs: Vec<String>,
model: Option<String>, fresh_from_main: bool, require_worktree: bool }`. **`force_fresh` is
deliberately absent from the wire DTO (C5)** — the destructive freshen is never socket-triggerable.

The wire carries **`repo` + `id` separately, not a pre-resolved worktree path** (C2), so the daemon
re-derives and re-validates the sanctioned per-id worktree itself.

Classifier arms (both matches are EXHAUSTIVE, no `_` — adding the variants will NOT compile until
the read-vs-mutate / served-vs-local decision is made; that IS the safety net):

- `op_requires_mutations` (`mcp:515-528`): `Spawn{..} | Close{..} => true` (B1). A default install
  (`allow_mutations:false`) refuses them.
- `op_served_by_app` (`mcp:543-556`): `Spawn{..} | Close{..} => false` (daemon-local — the daemon
  owns `DaemonSups` and links `supervisor`).
- `op_timeout` (`mcp:375`): `Spawn` gets a window wider than `FAST_OP_TIMEOUT`=5s (`mcp:389`)
  (worktree add + process spawn + trust pre-seed take seconds); `Close` stays fast.

Round-trip serde tests beside the existing ones (`mcp` test module).

---

## 3. The `Supervisor::child_pid()` accessor (the only `core/supervisor` change)

```rust
/// The spawned child's OS pid (portable-pty `Child::process_id`). `None` once reaped.
/// Captured at spawn-time by the daemon's registry writer (NOT lazily — it returns None
/// after the child exits, D3). Approach-B-only: the daemon IS the parent, so this is a
/// real owned pid usable for the live registry + operator kill, while is_alive/kill keep
/// using the owned Child handle (try_wait/kill, lib.rs:1171-1177) unchanged.
pub fn child_pid(&self) -> Option<u32> { self.child.process_id() }
```

This is the ONLY field-access change to `Supervisor`. `is_alive`/`kill`/`write`/`resize`/
`snapshot`/`stream_handles` (`lib.rs:1167-1177`) are untouched — the daemon, as the parent, retains
the full `Child`. **Capture `child_pid()` immediately at spawn into the registry, never lazily** (D3,
`registry_writer.rs:33-52`): `process_id()` returns `None` after reap, and `is_alive` reaps.

---

## 4. Daemon-side claude banner-prime (C7 / the `handlers.rs:94-104` obligation)

The GUI's `write_to_pane` (`app/.../lib.rs:1314`) sends ONE Esc + 250ms settle before the FIRST
write to a claude pane (keyed by `state.claude_primed`, `app/.../lib.rs:94`/`:1328`) to dismiss the
claude "setup issues: MCP" banner that intercepts Enter. In B the daemon owns the claude PTY, so
the daemon's SendInput path MUST carry its own primed set:

- A `Mutex<HashSet<String>>` on the daemon (parallel to `DaemonSups`), reset in `handle_spawn` (a
  fresh pane re-primes — mirror `do_spawn:984`), checked-and-set before the first
  `handle_split_write` to a claude pane.
- **C7 constraint:** the prime is a **HARDCODED** Esc written through the one daemon-side
  normalize-bypassing path, keyed by the per-pane primed set, and **never carries peer bytes** — so
  MF-E's "only literal text reaches the PTY" holds for everything except the single fixed internal
  prime. Without the prime, the first daemon submit to a freshly-spawned claude pane silently fails
  (the highest-likelihood functional bug).

---

## 5. Daemon handler (`core/daemon/src/handlers.rs` + `server.rs` routing)

`handle_spawn(sups, state_root, spec) -> SocketResponse`, gated behind a daemon build feature
`daemon-spawn` (compiled OUT by default, mirroring the app's `delegate-live`) **AND** a dedicated
runtime daemon-spawn gate (B2/B3). Steps — note that the whole sequence is the **single atomic
handler** that owns worktree-create + spawn + rollback (the lifecycle-races advantage over Hybrid):

1. **Dedicated daemon-spawn gate (B2)**: refuse with `SPAWN_DISABLED` unless a daemon-side config
   flag (read FRESH per request via `read_mcp_config`, like `allow_mutations` at `server.rs:451`)
   is true. This is SEPARATE from `allow_mutations` and SEPARATE from the GUI routing flag — so a
   peer's direct `Spawn` cannot piggyback on the general mutation toggle once the feature compiles.
2. **In-flight-spawn hold (D4)**: increment a pending-ops counter BEFORE any worktree op, so the
   idle tick cannot exit mid-spawn (§7).
3. **Validate the id (C1)**: reject path separators / `..` / non-`[A-Za-z0-9_-]` / over-length
   BEFORE it touches `add_worktree`, `write_lock`, or the registry. Over the wire the id is
   attacker-influenced (today it is server-set provenance, `AGENT_TEAMS_PANE_ID`); it keys the
   worktree dir (`supervisor:337`), the `write_lock` map, and the registry.
4. **Worker guard (C4)**: `is_worker && harness != claude` → reject (port `do_spawn:843`).
   Constrain who may set `is_worker=true` over the wire (`dontAsk` auto-approval is the
   highest-capability spawn).
5. **Reject-over-live-id (D5)**: if `sups.contains(&spec.id)` → return `ALREADY_LIVE`. Do NOT
   kill-on-replace over the wire (a peer holds the live id set from `ListLive`). A deliberate reopen
   is an explicit `Close` then `Spawn` (two ops).
6. **Worktree prep — re-validated daemon-side (C2/C5)**: `add_worktree(&repo, &id)`
   (`supervisor:316`); `require_worktree && None` → fail loud; re-assert the **sound
   show-toplevel==canonical-path guard DERIVED from id+repo** (proves THE sanctioned per-id
   worktree under the repo's worktree root, not merely "a genuine worktree"). **Refuse `force_fresh`
   from the socket (C5)**: if a reused worktree is dirty, return `UNCOMMITTED_WORK:<id>:…` (the
   GUI handles the confirm + clean app-side, then re-issues `Spawn`); the daemon NEVER runs the
   destructive `freshen_worktree` (`:1182`) from wire input.
7. **extra_dirs allowlist (C3)**: constrain/repo-scope `extra_dirs` before they reach
   `worker_args` → `--add-dir` (`supervisor:1047`) — an unconstrained `extra_dirs` grants the
   spawned agent arbitrary same-user FS write.
8. **Resume safety-net**: downgrade `--resume` if no transcript/chat (helpers moved to
   `core/supervisor`).
9. **Build `WorkspaceSpec` + spawn**: `Supervisor::spawn(&spec, hooks_dir, state_root, sidecar_bin)`
   (`supervisor:836`). On error, remove the just-created worktree (no leak). `hooks_dir`/
   `sidecar_bin` are resolved daemon-side from its bundle layout (a wrong path silently degrades
   MCP/persona injection — best-effort, never fails the spawn — so resolve carefully).
10. **Insert + reset primed set**: `sups.insert(id, sup)` (`sups.rs:116`); reset the §4 primed set
    for the id.
11. **Capture child_pid + registry write (D3/D2)**: `registry_writer::write_live_registry(
    state_root, &{id→child_pid})` (`registry_writer.rs:59`) stamping the daemon's pid as `app_pid`
    + the REAL child pid (this is what makes `partition_reattach` fire, `reattach.rs:43-51`).
12. **Worktree-registry (durable daemon state)**: record `(id, git_root, root)` in a daemon-owned
    durable file (sibling of `state_root`) so a daemon crash leaves a sweepable trail.
13. **Audit-log (E1)**: append a Spawn audit record (id, harness, repo, is_worker, extra_dirs,
    child_pid, ts) — operator visibility for a now-app-quit-surviving agent.
14. **Decrement the pending-ops counter (D4)** on completion (success or error).

`handle_close(sups, state_root, id)`: `sups.remove(&id)` → `sup.kill()` (`sups.rs:121`,
`Child::kill`, reuse-safe) → remove the worktree → rewrite the registry → audit-log. Mirrors
`close_workspace` (`app/.../lib.rs:1214`).

Wire into `route_request` (`server.rs:627`): add `Spawn { spec } => handle_spawn(...)` and
`Close { id } => handle_close(...)` arms under the `daemon-spawn` cfg (without the feature the arms
return `SPAWN_UNAVAILABLE` so the match stays exhaustive and the GUI falls back to local spawn). The
euid gate (`server.rs:108` pre-thread + re-check `:287`) and the fresh-`allow_mutations` gate
(`server.rs:451`) sit IN FRONT of `route_request` and apply unchanged — Spawn inherits them as a
mutating op. The dedicated daemon-spawn gate (B2) sits alongside the allow_mutations read.

---

## 6. How every existing hardening invariant stays intact (and where it is TIGHTENED)

- **euid gate** (`server.rs:108` pre-thread, fail-closed; `:287` in-handler re-check; helpers
  `getpeereid` `:732`, `our_euid` `:741`, `peer_allowed` `:748`): `Spawn`/`Close` route through the
  SAME accept loop → both euid checks apply with zero new code. A foreign-peer spawn is rejected
  before a thread is spawned.
- **normalize+split MF-E** (`handlers.rs` `handle_send_input`/`handle_split_write`): unchanged.
  `Spawn` CREATES a PTY, it does not write to one — MF-E does not apply to `Spawn`. The FIRST
  `SendInput` to the spawned pane goes through the existing normalize→split path byte-for-byte; the
  only addition is the §4/C7 daemon-side claude prime in front of it (hardcoded, never peer bytes).
- **per-request `allow_mutations`** (`server.rs:451`, read FRESH via `read_mcp_config`, MF-C):
  `Spawn`/`Close` are classified mutating (`op_requires_mutations`, `mcp:515`) → gated. Default
  install (`allow_mutations:false`) refuses Spawn → the GUI falls back to LOCAL spawn → no change.
  **Plus** the dedicated daemon-spawn gate (B2): `allow_mutations=true` alone is NOT sufficient.
- **anti-double-spawn (`ListLive`/`partition_reattach`)**: correct BY CONSTRUCTION — exactly ONE
  owner (the daemon), so `ListLive` (`server.rs:629` → `sups.live_ids()`, `sups.rs:180`) is
  authoritative and `partition_reattach` (`reattach.rs:39-56`) returns `Reattach` for every
  daemon-owned live id → the GUI `Attach`es, never re-spawns (AC-6). **TIGHTENED**: kill-on-replace
  is reject-over-live-id over the wire (D5), kept as a GUI-reopen-only affordance.
- **idle-shutdown `live_panes==0`** (`lifecycle.rs:43-63`, gates ONLY on `count_live`, `gui_attached`
  ignored at `:52`): a daemon-spawned pane lands in `DaemonSups` → `count_live ≥ 1`
  (`sups.rs:187` = `len()`) → `HoldOpen` across app quit (AC-1) automatically. **REQUIRES** the
  reaper (§7/D1) so an exited agent actually drops the count, and the in-flight-spawn hold (§7/D4)
  so a mid-spawn tick cannot exit.
- **per-pane ownership XOR (F1)**: a pane is EITHER app-resident (`state.sups`) OR daemon-owned
  (`DaemonSups`), NEVER both, across render / type / close / list — so a half-on flag cannot
  double-spawn.

---

## 7. Lifecycle: survival, reaping, idle-shutdown (the FD-ownership / parentage story)

- **Birth:** `native_pty_system().openpty()` (`supervisor:987`) and `pair.slave.spawn_command(cmd)`
  (`supervisor:1074`) execute INSIDE the daemon. The PTY master fd is created in the daemon, and the
  daemon is the child's **parent** (the child's `setsid()` + `TIOCSCTTY`, `unix.rs:220-237`).
- **Steady state:** the master fd + writer clone + reader-thread clone live entirely in the daemon's
  `DaemonSups<Supervisor>` (`sups.rs:51`). The app holds NO fd onto this PTY — only an `Attach`
  subscription (an `mpsc::Receiver`, `server.rs` `ActiveSub` `:251`, NOT an fd onto the master).
- **App quit (AC-1):** because the app holds no master fd, app exit closes nothing on this PTY → no
  carrier-loss SIGHUP → the agent survives. The GUI's `UnixStream` closes → the per-conn thread
  reaps → `ActiveSub::drop` deregisters (`server.rs:258`) → the reader thread fans out to zero
  subscribers (no-op). The pane is untouched. Because the daemon is the parent AND alive, the child
  never even reparents.
- **Daemon survival:** launchd-supervised under A1 (`main.rs:11-15`, fail-loud-no-fallback
  `main.rs:45-56`) and `idle_shutdown_decision` HoldOpen while `count_live ≥ 1`
  (`lifecycle.rs:54`).
- **Re-attach:** relaunched GUI calls `ListLive` (authoritative), then `partition_reattach` →
  `Reattach{owner_pid=daemon}` (`reattach.rs:43-51`) → `Attach{id}` → snapshot+deltas. No re-spawn
  (AC-6).

### 7.1 The daemon-side reaper (D1/D2) — the single biggest gap the panel found

The daemon is the parent → a **natural agent exit leaves a zombie until something `try_wait`s the
owned Child**. The reader thread detects PTY-EOF (`supervisor` reader loop) but holds NO Child
handle, so it never reaps. And `count_live()` = `HashMap::len()` (`sups.rs:187`) stays inflated
until the entry is REMOVED. Today the **frontend** drives the dead-sweep (`dead_pane_ids`,
`app/.../lib.rs:1666`) — but in the AC-1 window the app is GONE and nothing drives it. Without a
daemon-resident reaper: zombies accumulate AND idle-shutdown (AC-4) never fires (count never
reaches 0). **Required:**

- A periodic (or SIGCHLD-driven) loop in the daemon that calls `Supervisor::is_alive`
  (`:1171` = `Child::try_wait`, which REAPS the zombie) across `DaemonSups` and REMOVES dead
  entries — relocating the app's `dead_pane_ids` sweep daemon-side.
- The reaper must REMOVE from `DaemonSups` AND rewrite the live registry (not just flag dead), else
  a relaunched GUI's `ListLive`/`partition_reattach` returns `Reattach` for a dead id → attaches to
  a corpse. Pair with `clear_live_registry` on daemon cold start (`registry_writer.rs:70`).

### 7.2 In-flight-spawn hold (D4)

The 5s idle tick reads `count_live` (`idle_tick.rs:141`) and, on a `Shutdown` verdict, fires
`on_shutdown` (`idle_tick.rs:155-162`) which exits the process. An in-flight `Spawn` (PTY open +
fork/exec + inject, ~100ms-2s) is NOT yet in the map, so a first-spawn-after-grace tick could exit
mid-spawn → SIGHUP kills the fresh agent + leaks the worktree. **Required:** a pending-ops counter
incremented at `handle_spawn` entry (before `add_worktree`) and decremented at completion, ORed into
the hold condition (`count_live ≥ 1 OR pending > 0 → HoldOpen`).

### 7.3 Crash-recovery + write-ahead (D6/D7)

- **Write-ahead the id (D6):** the app persists the workspace id to durable store BEFORE issuing
  `Spawn`, and on relaunch reconciles `ListLive ≥ stored_ids` (adopt or `Close` unknown live ids).
  Else an app crash between Spawn-success and id-persist leaves an invisible live orphan that holds
  the daemon open forever (`partition_reattach` ignores ids not in `stored_ids`, `reattach.rs:48`).
- **ListLive authoritative over the stale registry file (D7):** after a daemon crash the stale
  `agent-teams-live.json` (crashed daemon's pid) can race the relaunched daemon's
  `clear_live_registry` → a phantom `Reattach{owner_pid=dead}`. The GUI confirms liveness via a live
  `ListLive` (`server.rs:629`) before re-attaching, and falls back to `ColdResume` on
  `Attach`→`PANE_DIED`.

### 7.4 Daemon-crash residual (E2) — stated so AC-1 is not over-claimed

A **daemon** crash closes the master fd → carrier-loss SIGHUP kills the agent (launchd reaps the
corpse, relaunches the daemon, but the in-memory `Supervisor`s are gone — re-adopt is impossible in
B). This is the ONE non-survival case for the daemon-exec class. It is bounded/acceptable, but must
be documented: **AC-1 = "survives APP quit," NOT "survives daemon crash."**

---

## 8. NEW attack surface (the spawn op is the most dangerous wire op in the system)

`Spawn` lets ANY same-user process that passes the gates cause the daemon to spawn an arbitrary
harness process (attacker-chosen harness/model/role against an attacker-chosen repo) that **survives
app quit** and is **launchd-supervised** — strictly more power than today's `SendInput` (which only
drives an existing pane). The new edges, each with its baked-in mitigation:

| Edge | Mitigation (must-fix) |
|---|---|
| `extra_dirs` → `--add-dir` grants FS-wide write (`supervisor:1047`) | C3 — allowlist/repo-scope server-side |
| attacker-influenced `id` keys worktree dir / write_lock / registry (path traversal) | C1 — charset/length validate, reject `..`/sep |
| worktree path redirect → injection writes into an arbitrary dir (`supervisor:849-872`) | C2 — show-toplevel==canonical DERIVED from id+repo |
| `force_fresh` destroys uncommitted work, bypassing the confirm-sentinel | C5 — force_fresh NOT wire-settable |
| `is_worker`/`dontAsk` auto-approving agent | C4 — re-assert worker-guard, constrain wire `is_worker` |
| kill-on-replace as a DoS weapon (Spawn over a live id kills the running agent) | D5 — reject-over-live-id; kill-on-replace GUI-only |
| app-quit panic button gone for daemon-owned panes (new persistence vector) | E1 — audit-log + registry child_pid; B2/B3 gating |
| `allow_mutations` coupling (daemon-spawn pulls in the whole mutation surface) | B2 — dedicated daemon-spawn gate, separate axis |

**The euid + allow_mutations gates answer WHO may call Spawn — never WHAT is spawned.** The daemon
MUST independently re-validate the full wire spec (C1-C6); app-side validation is no defense because
a peer bypasses the app. This is exactly the Finding-4 lesson Sub-build 3 learned for `SendInput`
(gates answer who, `normalize_input` answers what) — applied to `Spawn`. Lift the spawn-payload
validation into `agent_teams_core` and share it (C6).

---

## 9. Migration path (incremental, gated-OFF, default app-resident)

Every stage is a no-op on a default build until the LAST GUI flag flips. The daemon binary is not
bundled today (`main.rs:3-7`); the new handler is behind a compiled-out feature.

1. **Stage 1 — `Supervisor::child_pid()` accessor** (`core/supervisor`). Additive, dead unless
   called. Unit-tested via the supervisor crate's real-PTY tests. **No behavior change.**
2. **Stage 2 — wire variants** `Spawn`/`Close` + `SpawnSpec` in `core/mcp`, with the EXHAUSTIVE
   `op_requires_mutations=true` / `op_served_by_app=false` / `op_timeout` arms + round-trip serde
   tests. `route_request` arms return `SPAWN_UNAVAILABLE` (no handler). **GUI never sends them →
   inert.**
3. **Stage 3 — shared validation + daemon handler** behind the `daemon-spawn` feature (compiled
   OUT by default). Lift the spawn-payload validation (C1-C6) + `prepare_worktree` (force_fresh
   refused, C5) + the §4 primed set into `core`; build `handle_spawn`/`handle_close` with the
   dedicated gate (B2), reject-over-live-id (D5), reaper sweep (D1/D2), in-flight hold (D4),
   `registry_writer` + worktree-registry + audit-log (E1). Unit-test pure arms with `FakePane`;
   real-PTY arms via supervisor tests + a `#[ignore]`d gated integration test. `main.rs:58-60`
   still builds the empty map; without the feature the daemon can never spawn. **Default build
   unchanged.**
4. **Stage 4 — GUI routing flag** `daemon_spawn` (mcp-config, default **false**). `do_spawn`
   (`app/.../lib.rs:837`) branches at the PTY-construction point: false → today's local spawn
   (byte-identical); true → `Spawn` socket op + render-via-`Attach` + type-via-`SendInput` +
   close-via-`Close`, enforcing the per-pane ownership XOR (F1) + write-ahead id (D6). **Default
   false → no regression.**
5. **Stage 5 — security review + throwaway-repo AC-1 live-verify** (this doc's companion
   `08-05-Q4-SECURITY-REVIEW-REQUEST.md`): spawn via daemon, quit the app, confirm the agent
   survives (AC-1 GUI-verify), relaunch, confirm `ListLive`→`Attach` re-attaches (not re-spawn),
   confirm idle-shutdown fires after the last pane exits (reaper works). Flip BOTH the daemon-spawn
   gate and `daemon_spawn` ON only after sign-off.

---

## 10. Must-fix design constraints (baked into the op — the security-review checklist)

Grouped; each is a design constraint, not an afterthought. The companion review request restates
these as reviewable items.

**A. Architecture invariants**
- **A1** Master fd born in the daemon, NEVER crosses the socket. No SCM_RIGHTS/sendmsg/recvmsg/
  ancillary path. The transport stays ancillary-data-free (`read_available` = plain `stream.read`,
  `server.rs:387`).
- **A2** Daemon retains the owned `Child` → `is_alive`/`kill` stay kernel-tied (`Child::try_wait`/
  `kill`, `supervisor:1171-1177`), reuse-safe. Never PID/pgid kill.
- **A3** Forbid the Hybrid SCM_RIGHTS fd-pass fallback in any shipped build.

**B. Gating (WHO)**
- **B1** `Spawn`/`Close` classify mutating + not-served-by-app in the exhaustive classifiers
  (`mcp:515`/`:543`) → euid (`server.rs:108`) + fresh per-request `allow_mutations` (`:451`);
  ship `allow_mutations:false`.
- **B2** Dedicated daemon-side spawn-enable gate, read FRESH per request, SEPARATE from
  `allow_mutations` and from the GUI routing flag. `handle_spawn` refuses unless its own flag is
  true.
- **B3** Keep BOTH the compiled-out feature AND the runtime flag default-false; gate the flip on
  review + AC-1 live-verify.

**C. Payload validation (WHAT) — daemon re-validates independently of the app**
- **C1** Validate the peer-supplied `id` (charset/length, no sep/`..`) BEFORE add_worktree/
  write_lock/registry.
- **C2** Re-validate the worktree with the sound show-toplevel==canonical guard DERIVED from
  id+repo (carry repo+id over the wire, not the resolved path).
- **C3** Allowlist/repo-scope `extra_dirs` before `--add-dir` (`supervisor:1047`).
- **C4** Re-assert the worker-guard (`is_worker ⇒ claude`, `do_spawn:843`); constrain wire
  `is_worker=true`.
- **C5** `force_fresh` / destructive freshen (`supervisor:1182`) NOT wire-settable; daemon returns
  `UNCOMMITTED_WORK` and the GUI handles the confirm + clean app-side.
- **C6** Lift the spawn-payload validation into `agent_teams_core`, shared (the `normalize_input`
  pattern, applied to `Spawn`).
- **C7** claude banner-prime = hardcoded Esc through the one normalize-bypassing path, per-pane
  primed set, NEVER peer bytes.

**D. Lifecycle / liveness**
- **D1** Daemon-side reaper sweep (`is_alive`=`try_wait` reaps; remove dead) — else zombies leak +
  AC-4 never fires.
- **D2** Reaper REMOVES from `DaemonSups` AND rewrites the registry (not a dead flag); `clear_live_
  registry` on cold start.
- **D3** Capture `child_pid` AT SPAWN (`process_id` is `None` after reap).
- **D4** In-flight-spawn hold (pending-ops counter ORed into the idle hold).
- **D5** Reject-over-live-id (`ALREADY_LIVE`); kill-on-replace stays a GUI-local reopen affordance.
- **D6** Write-ahead the id + reconcile `ListLive ≥ stored_ids` on relaunch.
- **D7** `ListLive` authoritative over the stale registry file; `ColdResume` on `Attach`→`PANE_DIED`.

**E. Operability**
- **E1** Audit-log every `Spawn` + record real `child_pid` (`registry_writer:59`) — the app-quit
  panic button is gone for daemon-owned panes.
- **E2** Document the daemon-crash residual (carrier-loss SIGHUP kills the agent; re-adopt
  impossible) — AC-1 = survives APP quit, not daemon crash.

**F. Ownership integrity**
- **F1** Hard per-pane ownership XOR across render/type/close/list.

---

## 11. Recommendation

**Recommend approach B (daemon-spawns-on-behalf), gated-OFF, incremental, behind its own security
review, with the §10 must-fixes baked into the op.** The decisive process-parentage finding is that
owning only the fd (approach A) DOES keep the agent alive — but loses the kernel-tied `Child` handle
(PID-reuse-unsafe kill + confused-deputy fd adoption + net-new unsafe `recvmsg`/`cmsg` on a
transport whose read path silently drops fds), which the fd-passing-integrity lens rated unsafe. B
(and the Hybrid daemon-exec class) keep the daemon as both fd-owner and parent, so `is_alive`/`kill`
stay kernel-tied. B is chosen over Hybrid because it owns worktree+spawn+rollback atomically in one
handler (no lost-OK-reply corruption, no app-crash worktree orphan) and tightens kill-on-replace to
reject-over-live-id; Hybrid's only advantage (destructive freshen off the wire) is neutralized by
refusing `force_fresh` over the socket (C5). The new `Spawn` op is the most dangerous wire surface in
the system and must be reviewed on its own merits — the daemon independently re-validates id /
worktree / extra_dirs / is_worker (the gates answer WHO, never WHAT), with a dedicated daemon-spawn
gate, a reaper sweep, an in-flight-spawn hold, audit-logging, and default-OFF double-gating built
into the op, not bolted on.
