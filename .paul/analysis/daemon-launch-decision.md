# Daemon launch decision memo — launchd vs double-fork (Phase 08, D45 checkpoint)

**Status:** DECISION. Resolves the `<checkpoint:decision gate="blocking">` in
`.paul/phases/08-daemon/08-01-PLAN.md` (D45) that gates daemon Sub-builds 2–4.
**Question:** How should the detached `agent-teams-daemon` acquire its listening
socket and get supervised — **(A1) launchd LaunchAgent + socket activation** vs.
**(A2) double-fork + manual daemonize**? Today both
`LaunchMechanism::acquire_listener` impls in `core/daemon/src/launch.rs:50` and
`:69` are `todo!()`; this memo picks one.

> File:line citations reference the un-merged daemon branches
> (`agent-teams/daemon-launch-spec`, `test/daemon-runstate-roundtrip`,
> `agent-teams/daemon-core`), read from their worktrees. The main checkout
> (`preseed/08-09-cargo-members`) does not carry `core/daemon/` or the spec yet.

---

## 1. Recommendation: **A1 — launchd LaunchAgent + socket activation**

Adopt **launchd socket activation** as the primary mechanism. Keep **`DoubleFork`
repurposed as the always-on self-bind escape hatch**, not as the shipping path.

**The unsigned-binary constraint does NOT force double-fork.** This was the one
load-bearing open question — the spec (`daemon-launch-spec.md`) and the PLAN both
recommend A1 but neither actually tests whether launchd will run an unsigned /
ad-hoc binary (D17/D47). I tested it. It does. `blocks_until_signed = false`.

### Why (one paragraph)

For a feature whose entire reason to exist is **"survive,"** lean on the OS
supervisor rather than reimplementing supervision in app code. launchd gives
**start-on-demand** (socket activation), **crash-restart** (`KeepAlive`), and
**single-instance** (one job per label) for free — the exact three properties the
plan calls out (`08-01-PLAN.md` hard-problem #2). A2 would require building all
three by hand (spawn-if-absent lock dance, racy under concurrent GUI launches;
flock pidfile; a re-spawn supervisor loop) — none of which exists in the repo
today (`launch.rs` has only the trait + two `todo!()`s; no pidfile/flock/supervisor
code anywhere). The unsigned constraint, which is the only thing that could have
tipped this toward A2, is already neutralized by the existing install flow (§3).

---

## 2. The load-bearing constraint: unsigned/ad-hoc binary (D17/D47) — TESTED

This is the constraint the task flagged as decisive and that the prior spec did not
resolve. The fear: *a LaunchAgent for an unsigned/ad-hoc binary gets blocked by
Gatekeeper/launchd; the install can't `bootstrap` it; or launchd refuses to exec
it.* I split that into the two things people conflate and tested the real one.

| Step | Signature-gated? | Verdict |
|------|------------------|---------|
| `launchctl bootstrap` (load the plist) | No — never inspects the binary's signature | Loads fine |
| launchd **exec** of the binary | arm64 kernel requires **at least ad-hoc**; notarization/Developer-ID **not** required for a local user LaunchAgent | **Runs** |

### The empirical test (run on this machine, Darwin 25, arm64)

Built a trivial arm64 Mach-O, ad-hoc-signed it, stripped provenance/quarantine
(mirroring `install-app.sh`'s fallback + the [[macos-copied-binary-provenance-kill]]
fix), then loaded it as a `RunAtLoad` user LaunchAgent and checked it actually ran:

- `file` → `Mach-O 64-bit executable arm64`
- `codesign -dv` → `Signature=adhoc`, `TeamIdentifier=not set`
- `spctl -a -t exec` → **`rejected`** ← this proves it is genuinely NOT notarized
  / not Gatekeeper-approved — i.e. exactly the daemon's situation, the unsigned
  case.
- `launchctl bootstrap gui/$UID` + `kickstart` → `bootstrap rc=0`,
  `last exit code = 0`, and the binary's side-effect file was **present** with the
  launchd-spawned child pid. No exec denial in the job's stderr.

**Conclusion:** launchd executes an ad-hoc-signed, `spctl`-rejected arm64 binary
via a user LaunchAgent without complaint. Ad-hoc is the kernel's *minimum* exec
gate on Apple Silicon, and ad-hoc is exactly what `install-app.sh` guarantees.

### Why D47's Keychain rejection does NOT transfer to launchd (the disanalogy)

D47 rejected Keychain for the HTTP-token-at-rest *specifically because* "its ACLs
key on the churning ad-hoc code identity (would prompt/fail per build)"
(`STATE.md:87`). That is a real, sharp constraint — but it is the wrong shape to
bind launchd:

- **Keychain ACLs key on code identity (cdhash).** Ad-hoc cdhash churns on every
  `tauri build` → the ACL no longer matches → prompt/fail. Fatal for Keychain.
- **launchd keys a job on its `Label` + binary path, never on code identity.** A
  churned cdhash across rebuilds does **not** break a loaded job. The reinstall
  path already does `launchctl bootout` + `bootstrap` (spec §5), so the new binary
  (new cdhash) is simply re-bootstrapped under the same label.

So the one constraint that killed Keychain is precisely the constraint that
*doesn't apply* to launchd. This disanalogy is the heart of the decision and was
absent from both the spec and the PLAN.

### The install flow already produces a launchd-runnable daemon binary

`scripts/install-app.sh` already:

- prefers a **stable self-signed identity** (`"Agent Teams Dev"`, auto-provisioned
  by `ensure-dev-cert.sh`), falling back to **ad-hoc** (`codesign --force --deep -s
  -`) only on a headless/fresh box — and **never leaves the bundle unsigned**
  (`install-app.sh:109–126`);
- re-signs `--deep`, which covers **every** Mach-O under the bundle, including
  helpers in `Contents/MacOS/`;
- `xattr -dr com.apple.quarantine "$DEST"` to clear provenance/quarantine
  (`install-app.sh:127`).

The daemon binary lands at `$DEST/Contents/MacOS/agent-teams-daemon` (spec §3, line
169) — the *same directory* that today already holds `app` (the GUI) **and**
`whisper-cli` (an unsigned `externalBin` helper, `tauri.conf.json:25`). Both are
verified present and running in the installed bundle. The bundled, `--deep`-signed,
de-quarantined daemon binary is in exactly the proven-runnable state — no new
signing work is required for launchd to run it.

**Net:** the unsigned constraint is real, but the existing install flow already
satisfies launchd's actual requirement (ad-hoc + de-quarantine). It does **not**
block A1, and does **not** force a double-fork-now / launchd-later staging.

---

## 3. Why A1 wins on the design goals (re-attach, survive-quit, install)

| Goal | A1 (launchd) | A2 (double-fork) |
|------|--------------|------------------|
| **GUI re-attach as thin client** (D45) | GUI just dials `socket_path()`; if the daemon is down, **launchd brings it up on connect** — no "is the daemon running?" race in app code | GUI must implement spawn-if-absent + wait-for-ready, racy under concurrent launches |
| **Live-registry handoff** | Daemon writes `agent-teams-live.json` (daemon pid + child pids); presence = daemon-up; cleaner because launchd owns process lifecycle, daemon owns only state | Same registry, but the GUI also owns "did I need to spawn the daemon?" logic |
| **Survive-quit (no SIGHUP)** | Master-fd leaves the GUI into the daemon; daemon runs detached *by launchd* — the daemon's own setsid is moot | Same master-fd lever, but the daemon's own double-fork + setsid is the load-bearing detach you must write and get right |
| **Install/update (install-app.sh, D34)** | ~40-line plist generated + `launchctl bootstrap`, beside the existing D34 dev-source pointer + de-quarantine flow (spec §5) | Self-daemonizing binary; nothing to install, but all supervision is now app code |
| **Idle shutdown** | Daemon self-exits at zero live panes for the grace; launchd re-activates on next connect — already the exact shape of `idle_shutdown_decision` (`lifecycle.rs:43`, **zero live panes, NOT no-GUI**) | Daemon must re-bind `socket_path()` on its next launch; no socket-activation re-entry |

The **survive-quit lever is identical in both** — it is master-fd ownership leaving
the GUI process (`08-01-PLAN.md` hard-problem #1), not process-group signalling.
A2's *only* genuine value-add (its own setsid/double-fork detach) is **moot under
launchd**, which already runs the job detached. So A2 pays for supervision it must
build while adding nothing A1 doesn't already give.

### Socket activation is *required* by AC-4, not merely convenient

The decisive structural argument: socket activation is the **only** mechanism
coherent with the daemon's idle-shutdown rule (`idle_shutdown_decision`,
`lifecycle.rs:43`: exit when **zero live panes** sustained past the grace). Walk the
self-bind / daemon-owns-the-bind alternative against AC-4:

- `KeepAlive=true` (always-on) + idle-exit on zero panes → launchd restarts
  immediately → a **restart loop** every `grace` seconds while idle.
- `KeepAlive`=`SuccessfulExit=false` (crash-only) + idle-exit → daemon is gone, and
  **the daemon held the bind, so there is now no listener** → the next GUI connect
  gets `ECONNREFUSED`, there is no on-demand re-entry, and durability silently
  breaks.

So a self-binding daemon is *either* always-on (idle-shutdown sacrificed) *or*
idle-capable-but-not-restartable (on-demand broken). Only socket activation — where
**launchd owns the socket, not the daemon** — lets the daemon idle-exit cleanly AND
get re-launched on the next connect. AC-4's shape therefore **forces** socket
activation as the primary mechanism; the self-bind escape hatch (§4) is viable only
under the explicit trade of accepting an always-on daemon with idle-shutdown
dropped.

---

## 4. What `acquire_listener` concretely becomes

### `LaunchdSocketActivation::acquire_listener` (the chosen impl) — `launch.rs:50`

Replace the `todo!()` with launchd fd inheritance:

1. Call **`launch_activate_socket("Listeners", &mut fds, &mut count)`** from
   `<launch.h>` (liblaunch). The string `"Listeners"` must match the plist
   `Sockets`→`Listeners` key (spec §3). On success `fds[0..count]` are the
   already-bound listening socket fds (typically one).
2. Wrap it: `unsafe { UnixListener::from_raw_fd(fds[0]) }`.
3. **Do NOT** `bind()` / `remove_file()` / `chmod` on `socket_path()` in this mode —
   launchd already created and owns the socket at the plist `SockPathName`
   (`SockMode 384` = `0600`, matching the GUI's `chmod 0600`). Binding it would be
   wrong.
4. Optional sanity check only: compare `agent_teams_core::socket_path(&state_root)`
   to the inherited socket's path / the plist value; **log a warning on mismatch**,
   do not bind.

**Build cost (not a signing cost):** `core/daemon/Cargo.toml` today depends only on
`agent-teams-core` (+ serde). `launch_activate_socket` needs a thin FFI shim —
`bindgen`/manual `extern "C"` against `launch.h`, or a small crate. That is the one
real piece of new plumbing A1 adds, and it is unrelated to the signing question.

The **euid gate stays post-accept** and unchanged: after `accept()`, call
`socket_peer_euid` (`getpeereid`, `lib.rs:2253`) + `peer_allowed` (`lib.rs:2237`)
**before** reading any request. An inherited fd does not bypass `getpeereid`. This
is the 06-02 invariant carried verbatim into the daemon — `0600` is
defense-in-depth (macOS doesn't reliably honor it; `lib.rs:2197`), euid is the real
gate.

### `DoubleFork::acquire_listener` (the other impl) — `launch.rs:69`: **repurpose, do NOT delete**

Do not delete it; **rename its semantics to the always-on self-bind escape hatch**.
Its `todo!()` becomes the self-bind half of today's `spawn_socket_listener`
(`lib.rs:2563`):

1. `let path = agent_teams_core::socket_path(state_root);`
2. `let _ = std::fs::remove_file(&path);` (clear a stale socket; `lib.rs:2572`)
3. `UnixListener::bind(&path)` then `set_permissions(&path, 0o600)`
   (`lib.rs:2573–2584`).

Pair it with a plist variant that **omits the `Sockets` dict** and sets
`KeepAlive=true` (always-on; spec §3 escape-hatch variant), selected via
`--launch-mechanism self-bind`. This is the documented fallback if
`launch_activate_socket` fd inheritance proves brittle (TCC, CI, fd ordering). In
that mode `socket_path()` is BOTH the value-SSOT and the bind target — no plist
path-mirroring needed because launchd no longer holds the socket.

> **The escape hatch costs idle-shutdown.** Because a self-binding daemon owns the
> socket, taking this path means accepting an **always-on daemon** (`KeepAlive=true`)
> with the AC-4 idle-shutdown rule **dropped** (see §3 "Socket activation is required
> by AC-4"). It is a real fallback for fd-inheritance brittleness, not a way to keep
> both idle-shutdown and on-demand restart — only socket activation gives both.

> Keep `DoubleFork` because it carries the only self-bind path the build needs as a
> fallback. The misleading part is the *name* — it currently implies the full
> double-fork/setsid daemonize (moot under launchd). Either rename the struct to
> `SelfBind` or document at `launch.rs:58` that under launchd the OS does the
> detach, so this impl only needs the bind half, never a manual `fork()`/`setsid()`.

---

## 5. Operator-decision points that remain (not blocking this memo)

These are install/UX choices, not architecture. None reopens A1 vs A2.

1. **Idle-shutdown grace window** — the constant feeding `idle_shutdown_decision`'s
   `grace` (`lifecycle.rs:43`). Pick a value (e.g. 60s in the unit tests is just a
   test fixture, not the product default).
2. **Non-default `AGENT_TEAMS_STATE_DIR` re-install** — plist `SockPathName` is
   static; `socket_path()` is computed at runtime. If the operator moves the state
   dir, they must re-run install so the plist and runtime SSOT agree (spec §2/§5).
   Decide: document-only, or add an `install-daemon-plist.sh`.
3. **`Sockets`/socket-activation vs `KeepAlive=true` escape hatch as default** —
   ship socket activation; the self-bind escape hatch exists if fd inheritance is
   brittle. Operator/build confirms the primary at Sub-build 1 verify.
4. **`allow_mutations` on a now-persistent socket** — the socket survives GUI quit
   and is socket-activatable by any same-user connection. Keep `allow_mutations`
   **default OFF** and run the persistent UDS through the **06-02 security review
   discipline** (spec §6; `08-01-PLAN.md` risks ~585) before enabling mutations on
   by default.
5. **Uninstall hook** — `launchctl bootout` + remove plist (+ socket if escape
   hatch). Decide whether install-app.sh ships it now or later.

---

## 6. Failure modes — how each mechanism handles them

| Failure mode | A1 (launchd) — chosen | A2 (double-fork) — not chosen |
|--------------|------------------------|-------------------------------|
| **Stale socket** | launchd owns/recreates it; under escape hatch the daemon `remove_file`s before bind (`lib.rs:2572`) | Daemon must `remove_file` + handle a live binder racing it |
| **Crash-restart** | `KeepAlive`/`SuccessfulExit=false` → restart on non-zero exit, free | Must build a re-spawn supervisor in app code |
| **Multiple instances** | One job per `Label` — launchd refuses a second; double-spawn class eliminated | Advisory `flock` on a pidfile — must write it; racy |
| **Boot persistence / on-demand** | Socket activation: any connect to the path starts the daemon. (The job unloads at logout — the running daemon does NOT survive logout — but the plist persists and re-activates on the next connect after login. The AC is app-quit, not logout.) | Spawn-if-absent lock dance in the GUI, racy under concurrent launches |
| **Daemon crash boundary** | Out of scope either way: a live PTY master can't be re-parented; launchd restarts the daemon EMPTY, GUI re-attaches to empty, panes fall to D19/D20 conversation resume (`08-01-PLAN.md` hard-problem #4) | Same boundary, but you also own the restart loop |

### Residual A1 risks (accepted, none signing-blocking)

1. **`launch_activate_socket` FFI plumbing** — the one genuinely new piece (new dep
   in `core/daemon/Cargo.toml`); validate fd inheritance at Sub-build 1.
2. **plist `SockPathName` ↔ runtime `socket_path()` drift** on non-default
   `AGENT_TEAMS_STATE_DIR` — mitigated by re-install (§5.2).
3. **Reinstall must `bootout` + `bootstrap`** to pick up the churned-cdhash binary
   — already in the spec's install block (§5).
4. **Persistent socket** — broader, always-reachable surface than today's
   GUI-lifetime socket; warrants the 06-02 review (§5.4).
5. **TCC is largely moot for the daemon** — it runs harness *children*, not
   mic/screen capture, so the cdhash→TCC-churn problem that motivates the stable
   signing identity for the GUI does not bite the daemon. (Noted so a reviewer
   doesn't import the GUI's TCC concern.)

---

## 7. One-line answer to D45

**Confirm A1: launchd LaunchAgent + socket activation.** The unsigned/ad-hoc binary
constraint (D17/D47) was the only thing that could have forced double-fork; an
empirical test on this machine shows launchd runs an ad-hoc-signed, `spctl`-rejected
arm64 binary via a user LaunchAgent without complaint, and the existing
`install-app.sh` `--deep` re-sign + `xattr -dr` already produces that runnable
state. **It does not block; double-fork-now / launchd-later is unnecessary.**
`LaunchdSocketActivation::acquire_listener` becomes a `launch_activate_socket` +
`from_raw_fd` (no bind); `DoubleFork` is repurposed (not deleted) as the always-on
self-bind escape hatch.

---

*Decision memo for the Phase 08 D45 checkpoint. Analysis + one local launchd probe;
no production code changed.*
