# Daemon launch spec — launchd vs double-fork (Phase 08 checkpoint)

**Purpose:** Resolve the `<checkpoint:decision>` in `.paul/phases/08-daemon/08-01-PLAN.md` (A1 launchd vs A2 double-fork) so an operator can ratify before Lane 1 un-stubs `LaunchMechanism::acquire_listener` in `core/daemon/src/launch.rs`. This document is **spec only** — no implementation.

**Scope:** macOS LaunchAgent + socket activation for `agent-teams-daemon`, aligned with existing UDS SSOT (`core/mcp`), install flow (`scripts/install-app.sh`), and post-accept peer-credential gate (`app/src-tauri/src/lib.rs`).

---

## 1. Recommendation: **Confirm A1 (launchd + socket activation)**

**Verdict:** Adopt **A1** as planned in `08-01-PLAN.md`. Do **not** adopt A2 (double-fork + self-built supervision) for v1 of Phase 08.

### Evidence confirming A1

| Factor | A1 (launchd) | A2 (double-fork) | Grounding |
|--------|--------------|------------------|-----------|
| Start-on-demand | Native: launchd holds the listening socket; daemon starts on first connect | Must implement own idle timer + re-bind | Plan hard-problem #2 (`08-01-PLAN.md` ~lifecycle); today GUI binds only while running (`spawn_socket_listener`, `lib.rs:2424–2458`) |
| Crash recovery | `KeepAlive` dict (crash-only restart) without keeping process hot | Custom supervisor loop + pidfile | No pidfile/flock/supervisor code exists in repo |
| Single instance | launchd job label + socket ownership | `flock` on pidfile (plan mentions; **zero implementation**) | `core/daemon/src/launch.rs:31–36` — `DoubleFork::acquire_listener` is `todo!()` |
| Install fit | Plist beside existing `install-app.sh` de-quarantine/codesign flow | Daemon must self-install or document manual launch | `install-app.sh:134–142` (D34 dev-source pointer pattern); no daemon install today |
| Platform idioms | Documented `launch_activate_socket` + `Sockets`/`SockPathName` | Non-standard on macOS for GUI apps | Apple LaunchAgent is the expected path for “helper that outlives GUI” |
| Security surface | Same UDS path + `0600`; **persistent listener** either launchd-owned or daemon-owned (escape hatch) | Same socket semantics if daemon binds | `serve_socket_conn` euid gate is **post-accept** either way (`lib.rs:2377–2408`) |

### When A2 would win (and why it does not here)

A2 is reasonable for Linux/systemd-only shipping or when launchd socket activation is unavailable. This project’s Phase 08 plan is **macOS-first** (LaunchAgent, `~/Library/Application Support/agent-teams`, existing `.app` install). Replicating launchd’s socket-activation + crash-restart + on-demand start in Rust is weeks of operational edge cases with no payoff over a ~40-line plist.

### Residual A1 risks (accepted)

1. **Plist path drift** — `socket_path()` is computed at runtime from `AGENT_TEAMS_STATE_DIR`; plist `SockPathName` is static until reinstall (same class of problem as mirroring HTTP port to a sibling file; see `lib.rs:2715–2724`).
2. **Operator trust** — launchd runs the daemon binary from the installed `.app`; compromised `.app` ⇒ compromised daemon (same as today’s sidecar trust model).
3. **Human security review** — persistent UDS warrants 06-02 review discipline (§6 below).

---

## 2. SSOT: `socket_path()` vs plist `SockPathName`

### Runtime SSOT (Rust)

```254:256:core/mcp/src/lib.rs
pub fn socket_path(state_root: &Path) -> PathBuf {
    state_root.parent().unwrap_or_else(|| Path::new(".")).join(SOCKET_FILE)
}
```

- `SOCKET_FILE` = `"agent-teams-mcp.sock"` (`core/mcp/src/lib.rs:235`).
- Default `state_root` = `~/Library/Application Support/agent-teams` (`app/src-tauri/src/lib.rs:858–864`, env override `AGENT_TEAMS_STATE_DIR`).
- **Default socket path:** `~/Library/Application Support/agent-teams-mcp.sock` (sibling of state dir, **not** `{basename(state_root)}-mcp.sock`).

Test anchor:

```777:780:core/mcp/src/lib.rs
        assert_eq!(
            socket_path(Path::new("/var/app/agent-teams")),
            PathBuf::from("/var/app/agent-teams-mcp.sock")
        );
```

Registry sibling uses the same parent-dir pattern (`registry_path`, `core/mcp/src/lib.rs:258–261`).

### Mirroring into plist (install time)

**Pattern:** Same as HTTP port discovery — runtime value written to a well-known sibling path at install/startup (`http_port_path` in `core/mcp/src/lib.rs:263–265`; writer in `lib.rs:2715–2724`).

For the daemon plist:

1. **`install-app.sh`** computes `STATE_DIR` (already: `install-app.sh:138`) and derives:
   ```bash
   SOCKET_PATH="$(dirname "$STATE_DIR")/agent-teams-mcp.sock"
   ```
2. **Generate or sed-substitute** `SockPathName` in `com.agent-teams.daemon.plist` to that absolute path before `launchctl bootstrap`.
3. **Document:** If the operator sets `AGENT_TEAMS_STATE_DIR` to a non-default location, they must **re-run install** (or a dedicated `install-daemon-plist.sh`) so plist and runtime SSOT match.

**Under socket activation (primary mode):** launchd creates and owns the socket at `SockPathName`; the daemon **must not** `bind()` that path — it inherits the listener fd via `launch_activate_socket` (§4).

**Value-SSOT in daemon:** After activation, daemon may call `agent_teams_core::socket_path(&state_root)` only for **logging, client hints, and consistency checks** (compare env/path to plist), not for binding.

### Always-on escape hatch (`KeepAlive` + self-bind)

From `08-01-PLAN.md` checkpoint caveat: if socket activation proves brittle (TCC, fd inheritance, CI), fall back to:

- Plist **without** `Sockets` (or disable socket activation job).
- `KeepAlive` = `true` (or dict with `SuccessfulExit`/`Crashed` tuned for always-on).
- Daemon uses the **same bind path** as today’s GUI listener:

```2444:2447:app/src-tauri/src/lib.rs
    if let Err(e) = fs::remove_file(&path) {
        if e.kind() != io::ErrorKind::NotFound {
            eprintln!("[agent-teams] socket: failed to remove stale {}: {e}", path.display());
        }
    }
    // ... UnixListener::bind(&path) ...
    // chmod 0600
```

In escape hatch, **`socket_path()` is both value-SSOT and bind target** — no plist mirroring of the path for activation (launchd does not hold the socket).

---

## 3. Exact LaunchAgent plist (A1 primary — socket activation)

**Path:** `~/Library/LaunchAgents/com.agent-teams.daemon.plist`  
**Label:** `com.agent-teams.daemon`

Replace `__SOCKET_PATH__` and `__DAEMON_BINARY__` at install time.

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/apple.dtd/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.agent-teams.daemon</string>

    <key>ProgramArguments</key>
    <array>
        <string>__DAEMON_BINARY__</string>
        <string>--launch-mechanism</string>
        <string>launchd-socket</string>
    </array>

    <key>RunAtLoad</key>
    <false/>

    <key>StandardOutPath</key>
    <string>__STATE_DIR__/logs/daemon.stdout.log</string>
    <key>StandardErrorPath</key>
    <string>__STATE_DIR__/logs/daemon.stderr.log</string>

    <key>Sockets</key>
    <dict>
        <key>Listeners</key>
        <dict>
            <key>SockPathName</key>
            <string>__SOCKET_PATH__</string>
            <key>SockType</key>
            <string>stream</string>
            <key>SockFamily</key>
            <string>Unix</string>
            <key>SockMode</key>
            <integer>384</integer>
        </dict>
    </dict>

    <key>KeepAlive</key>
    <dict>
        <key>SuccessfulExit</key>
        <false/>
    </dict>

    <key>ProcessType</key>
    <string>Background</string>

    <key>EnvironmentVariables</key>
    <dict>
        <key>AGENT_TEAMS_STATE_DIR</key>
        <string>__STATE_DIR__</string>
    </dict>
</dict>
</plist>
```

**Notes:**

- **`SockMode` 384** = octal `0600`, matching GUI bind (`lib.rs:2447` area — `chmod 0600` after bind).
- **`Listeners`** key name must match the first argument to `launch_activate_socket("Listeners", ...)` in Rust (§4).
- **`RunAtLoad` false** + socket activation ⇒ start-on-demand on first connection to `__SOCKET_PATH__`.
- **`KeepAlive` / `SuccessfulExit` false** ⇒ restart on crash (non-zero exit); **clean exit 0** (idle shutdown) does not force restart; next client connect re-activates via socket (plan hard-problem #2 idle shutdown).
- **`__DAEMON_BINARY__`** = `$DEST/Contents/MacOS/agent-teams-daemon` once Sub-build 1 stages the binary (plan: external bin beside `whisper-cli`; not in `tauri.conf.json` yet).

### Escape-hatch plist variant (always-on, self-bind)

Omit the entire `Sockets` dict. Set:

```xml
<key>KeepAlive</key>
<true/>
```

Program argument `--launch-mechanism self-bind`. Daemon calls `UnixListener::bind(socket_path(&state_root))` + `chmod 0600` (mirror `spawn_socket_listener`).

---

## 4. Rust fd inheritance shape (A1)

### Target code locations

| Piece | File | Today | After Lane 1 |
|-------|------|-------|--------------|
| Trait | `core/daemon/src/launch.rs:7–10` | `acquire_listener() -> io::Result<UnixListener>` | Implement for `LaunchdSocketActivation` |
| Stub | `core/daemon/src/launch.rs:19–22` | `todo!("08-01 checkpoint:decision …")` | Replace with `launch_activate_socket` |
| Accept loop | `core/daemon/src/main.rs` | Stub exit 0 | Accept loop + `serve_socket_conn` equivalent |
| Peer gate | `app/src-tauri/src/lib.rs:2377–2408` | `serve_socket_conn` | **Move or share** into `core/` or `agent-teams-daemon` — gate stays **after** `accept()` |

### Acquisition algorithm (`LaunchdSocketActivation::acquire_listener`)

1. Call **`launch_activate_socket("Listeners", &mut fds, &mut count)`** from `<launch.h>` (liblaunch).
   - On success, `fds[0..count]` are listening socket fds (typically one).
2. Wrap fd: `unsafe { UnixListener::from_raw_fd(fds[0]) }`.
3. **Do not** `bind()` / `remove_file()` on `socket_path()` in this mode.
4. Optional sanity check: `socket_path(&state_root)` equals plist `SockPathName` (log warning if mismatch).

**Dependency note:** Add a thin FFI crate (e.g. `launch` or `objc2`/`core-foundation` pattern) or `bindgen` against `launch.h` in `core/daemon/Cargo.toml` — not present yet (`core/daemon/Cargo.toml` only depends on `agent-teams-core`).

**LISTEN_FDS / fd 3+:** Linux/systemd convention; macOS primary API is `launch_activate_socket`. If implementing a cross-platform `LaunchMechanism` later, systemd can use `LISTEN_FDS=1` + fd 3; macOS uses launchd API only.

### Accept loop and euid gate (unchanged semantics)

Mirror `spawn_socket_listener` + `serve_socket_conn`:

```2424:2458:app/src-tauri/src/lib.rs
fn spawn_socket_listener(...) {
    // bind + chmod — ONLY in self-bind / escape hatch, NOT launchd-socket mode
    ...
    match listener.accept() {
        Ok((stream, _addr)) => {
            serve_socket_conn(stream, ...);
        }
    }
}
```

```2377:2408:app/src-tauri/src/lib.rs
fn serve_socket_conn(stream: UnixStream, ...) {
    let peer_euid = socket_peer_euid(&stream);  // getpeereid
    if !peer_allowed(peer_euid, allow_mutations) {
        // reject with structured error — BEFORE reading mutation requests
    }
    // ... read JSON line, dispatch ...
}
```

**Invariant (06-02):** Peer credential check is **post-accept, pre-read** — inherited fd does not bypass `getpeereid` (`socket_peer_euid`, `lib.rs:2114–2125`; `peer_allowed`, `lib.rs:2098–2112`).

MCP sidecar continues to connect to the **same path** (`agent-teams-mcp.sock`); only the **holder** of the listener changes (launchd → daemon instead of GUI).

---

## 5. Exact `install-app.sh` additions (fit D34)

**Anchor — existing D34 dev-source pointer** (same `STATE_DIR` SSOT):

```134:142:scripts/install-app.sh
# D34: dev-source pointer — sibling of state dir, not inside it.
STATE_DIR="${AGENT_TEAMS_STATE_DIR:-$HOME/Library/Application Support/agent-teams}"
DEV_SOURCE="$(dirname "$STATE_DIR")/$(basename "$STATE_DIR")-dev-source"
...
```

**Proposed block** (insert after app copy + codesign, before reopen — exact line TBD at implement time):

```bash
# --- Phase 08: LaunchAgent for agent-teams-daemon (D45) ---
install_daemon_launch_agent() {
  local DEST="$1"
  local STATE_DIR="${AGENT_TEAMS_STATE_DIR:-$HOME/Library/Application Support/agent-teams}"
  local SOCKET_PATH="$(dirname "$STATE_DIR")/agent-teams-mcp.sock"
  local DAEMON_BIN="$DEST/Contents/MacOS/agent-teams-daemon"
  local PLIST_LABEL="com.agent-teams.daemon"
  local PLIST_DEST="$HOME/Library/LaunchAgents/${PLIST_LABEL}.plist"
  local PLIST_SRC="$SCRIPT_DIR/com.agent-teams.daemon.plist.template"

  if [[ ! -x "$DAEMON_BIN" ]]; then
    echo "warn: $DAEMON_BIN missing — skip LaunchAgent (daemon not bundled yet)"
    return 0
  fi

  mkdir -p "$STATE_DIR/logs"

  sed -e "s|__STATE_DIR__|$STATE_DIR|g" \
      -e "s|__SOCKET_PATH__|$SOCKET_PATH|g" \
      -e "s|__DAEMON_BINARY__|$DAEMON_BIN|g" \
      "$PLIST_SRC" > "$PLIST_DEST"

  # De-quarantine (same discipline as .app — install-app.sh uses xattr -dr on DEST)
  xattr -dr com.apple.quarantine "$PLIST_DEST" 2>/dev/null || true

  # Idempotent reload (macOS modern launchctl)
  launchctl bootout "gui/$(id -u)/$PLIST_LABEL" 2>/dev/null || true
  launchctl bootstrap "gui/$(id -u)" "$PLIST_DEST"

  # Validate: job loaded
  launchctl print "gui/$(id -u)/$PLIST_LABEL" >/dev/null \
    || { echo "error: LaunchAgent $PLIST_LABEL failed to load"; return 1; }
}
```

**Validation checklist (operator / CI):**

1. `launchctl print gui/$UID/com.agent-teams.daemon` shows program path and socket endpoints.
2. `test -S "$SOCKET_PATH"` after bootstrap (launchd creates socket even before daemon runs).
3. `nc -U "$SOCKET_PATH"` or sidecar connect triggers daemon start (`launchctl print` shows running PID).
4. Plist `SockPathName` equals `agent_teams_core::socket_path(state_root)` for the same `AGENT_TEAMS_STATE_DIR`.

**Uninstall hook (future):** `launchctl bootout` + remove plist; optionally remove socket if escape hatch.

---

## 6. Security: persistent socket + 06-02 review discipline

Today the MCP UDS exists **only while the GUI runs** (`spawn_socket_listener` in GUI process). Phase 08 makes the socket **persistent**:

- Survives GUI quit.
- **Socket-activatable** — any local user/process that can open the path may trigger daemon start (subject to `0600` — typically same-user).
- Mutation tools remain gated by **`allow_mutations`** in `mcp-config.json` **and** `peer_allowed` euid checks (`lib.rs:2098–2112`).

This matches the plan flag (**“Security of the now-PERSISTENT socket”**, `08-01-PLAN.md` ~585–608) and PARALLEL-LANES prep (**“warrants the 06-02 review discipline”**, `.paul/phases/PARALLEL-LANES-PREP.md:392`).

**06-02 review checklist (carry forward):**

| Control | Location | Daemon phase |
|---------|----------|--------------|
| Socket mode `0600` | launchd `SockMode` / `chmod` after self-bind | Plist + escape hatch |
| Peer euid gate | `serve_socket_conn` | Shared crate, post-accept |
| `allow_mutations` default OFF | sidecar + app MCP config | Unchanged |
| No auto-approve on pending prompts | MCP tools / Model A | Unchanged |
| Foreign-euid rejection tests | `core/mcp` tests | Extend for daemon listener |

Treat daemon launch PR like **06-02-SUMMARY** (“DRAFT, needs human security review”) before enabling mutations on a persistent listener.

---

## 7. Un-stubbing `LaunchMechanism` (Lane 1 map)

```7:36:core/daemon/src/launch.rs
pub trait LaunchMechanism {
    fn acquire_listener(&self, state_root: &Path) -> io::Result<UnixListener>;
}
// LaunchdSocketActivation — todo!(checkpoint)
// DoubleFork — todo!(checkpoint)
```

| Mechanism | `acquire_listener` behavior | `main.rs` flags |
|-----------|----------------------------|-----------------|
| **`LaunchdSocketActivation`** (A1 default) | `launch_activate_socket("Listeners", …)` → `UnixListener::from_raw_fd` | `--launch-mechanism launchd-socket` |
| **`DoubleFork` / self-bind** (A2 or escape hatch) | `remove_file` stale, `bind(socket_path(state_root))`, `chmod 0600` — copy `spawn_socket_listener` bind half | `--launch-mechanism self-bind` |
| **Dev / tests** | `UnixListener::bind` on temp path | `--launch-mechanism dev` (optional) |

**CLI wiring** (`core/daemon/src/main.rs`): Replace stub message with:

1. Parse `--launch-mechanism` + state root from env (`AGENT_TEAMS_STATE_DIR`).
2. `let listener = mechanism.acquire_listener(&state_root)?;`
3. Accept loop → `serve_socket_conn` (shared with app or duplicated until PTY move).

This spec **unblocks** removing both `todo!()` gates in `launch.rs:19–22` and `launch.rs:31–36` with a single operator decision: **implement `LaunchdSocketActivation` first**; keep `DoubleFork` as alias for self-bind escape hatch only.

---

## 8. Operator ratification checklist

- [ ] **A1 confirmed** — launchd LaunchAgent + socket activation as primary; A2 limited to escape hatch / dev.
- [ ] **Default paths accepted** — `~/Library/Application Support/agent-teams-mcp.sock` mirrored at install.
- [ ] **Idle shutdown** — exit 0 + `KeepAlive/SuccessfulExit=false` + on-demand re-activate is acceptable.
- [ ] **Install ownership** — `install-app.sh` owns plist generation + `launchctl bootstrap` (D34-aligned).
- [ ] **Security review scheduled** — persistent UDS reviewed under 06-02 discipline before `allow_mutations` on-by-default.
- [ ] **Sub-build 1 prerequisite** — `agent-teams-daemon` staged to `Contents/MacOS/` before plist is non-noop.

---

## 9. References (file:line index)

| Topic | Location |
|-------|----------|
| Checkpoint A1 vs A2 | `.paul/phases/08-daemon/08-01-PLAN.md` (checkpoint:decision, hard-problem #2, persistent socket note) |
| `socket_path` / `SOCKET_FILE` | `core/mcp/src/lib.rs:235–256, 777–780` |
| GUI bind + accept | `app/src-tauri/src/lib.rs:2424–2458` |
| `getpeereid` gate | `app/src-tauri/src/lib.rs:2098–2125, 2377–2408` |
| Default state root | `app/src-tauri/src/lib.rs:858–864` |
| HTTP port mirror pattern | `app/src-tauri/src/lib.rs:2715–2724`, `core/mcp/src/lib.rs:263–265` |
| D34 install / STATE_DIR | `scripts/install-app.sh:134–142` |
| Launch stubs | `core/daemon/src/launch.rs:7–36`, `core/daemon/src/main.rs:1–8` |
| 06-02 review discipline | `.paul/phases/06-mcp-context-router/06-02-SUMMARY.md`, `PARALLEL-LANES-PREP.md:392` |

---

*Generated for branch `agent-teams/daemon-launch-spec` — analysis only, no code changes.*
