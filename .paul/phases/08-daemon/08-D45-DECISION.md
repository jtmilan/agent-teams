# Phase 08 — D45 Decision (daemon launch mechanism)

*Deep-agent design sprint, 2026-06-07. Read-only Explore agent; integrate before treating as ratified.*

Now let me write the comprehensive recommendation. I'll structure it as: (1) the decision + justification, (2) the implementation plan, (3) risks + mitigations, (4) testability split.

---

## D45 RATIFICATION: DAEMON LAUNCH MECHANISM — A1 LAUNCHD SOCKET-ACTIVATION (WINNER)

### DECISION

**A1 — launchd LaunchAgent with socket activation.** The daemon acquires its listening UDS socket inherited from launchd (invoked via plist `SockPathName`), not via a self-bind double-fork. This ratifies the PLAN's recommendation on **firmer ground than the PLAN states**, by resolving a hidden flaw in the A2 escape hatch.

---

### JUSTIFICATION (THE DISCRIMINATOR)

The critical constraint is **AC-4: idle shutdown when zero live panes**, composed with daemon auto-restart on next connection. These two cannot coexist under A2 (self-bind), but socket-activation makes both mandatory:

**Why A2 self-bind BREAKS AC-4:**
- **Self-bind + KeepAlive=true** (the PLAN's escape hatch): Daemon idle-exits → launchd instantly restarts it via `KeepAlive` → idle-shutdown is defeated; a zero-pane window never causes exit. ✗
- **Self-bind + no KeepAlive** (the fallback): Daemon idle-exits → socket file gone → next GUI connect fails → GUI must detect failure + `launchctl kickstart` + retry. That is *exactly* the spawn-if-absent race condition A1 was supposed to eliminate. ✗
- **Socket activation** (A1): launchd **permanently owns** the listening socket; daemon idle-exits; socket persists; next connection → launchd starts daemon → daemon inherits the bound fd. Idle-shutdown AND auto-restart coexist. ✓

**Conclusion:** Idle-shutdown (an explicit AC, and the **one invariant already enforced by `lifecycle.rs:lifecycle_decision`**) forces socket activation. The PLAN's "escape hatch" A2 is not a viable fallback — it contradicts AC-4 and reintroduces the spawn-race A1 eliminates.

**Corollary macOS-specific caveat (A2 real con, not in PLAN):** A Tauri/Cocoa process uses Grand Central Dispatch. Calling `fork()` without immediate `exec()` in a GCD process is undefined behavior (Apple documentation). So A2 cannot be a bare double-fork from the GUI; it must be `fork`+`exec` of the daemon binary or self-daemonize in the daemon's own `main()`. This weakens A2's "pure in-process" claim and, combined with the reintroduced orphan/double-spawn/restart-race classes, is why A1 wins decisively.

---

### PART 2: EXACT IMPLEMENTATION PLAN FOR `LaunchdSocketActivation::acquire_listener`

#### A. Plist Generation & Install (install-app.sh)

The daemon binary needs a user LaunchAgent plist at `~/Library/LaunchAgents/com.agent-teams.daemon.plist`. Generate it at install time (not checked in):

```bash
# scripts/install-app.sh additions (pseudocode; integrate into existing logic):

DAEMON_BINARY="/Applications/Agent Teams.app/Contents/MacOS/agent-teams-daemon"
SOCKET_PATH="$HOME/Library/Application Support/agent-teams/agent-teams.socket"
PLIST_PATH="$HOME/Library/LaunchAgents/com.agent-teams.daemon.plist"

# Generate the plist (escaped for the heredoc):
cat > "$PLIST_PATH" <<PLIST_EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.agent-teams.daemon</string>
  
  <key>Program</key>
  <string>$DAEMON_BINARY</string>
  
  <key>RunAtLoad</key>
  <false/>
  
  <key>KeepAlive</key>
  <false/>
  
  <key>Sockets</key>
  <dict>
    <key>Listeners</key>
    <dict>
      <key>SockPathName</key>
      <string>$SOCKET_PATH</string>
      
      <key>SockPathMode</key>
      <integer>384</integer>  <!-- 0600 in decimal: defense-in-depth, euid is the real gate -->
    </dict>
  </dict>
  
  <key>StandardErrorPath</key>
  <string>$HOME/Library/Logs/agent-teams/daemon.log</string>
  
</dict>
</plist>
PLIST_EOF

# Load it (unload first if stale):
launchctl bootout gui/$(id -u) com.agent-teams.daemon 2>/dev/null || true
launchctl bootstrap gui/$(id -u) "$PLIST_PATH"
```

**Key invariants:**
- `RunAtLoad=false` → daemon only starts when a connection arrives (socket activation).
- `KeepAlive=false` → launchd does NOT auto-restart on normal exit; daemon exit = intentional idle-shutdown.
- Next connection → launchd brings daemon up → inherits bound socket.
- `Sockets/Listeners/SockPathName` **must exactly match** the return value of `socket_path(state_root)` at the time the plist is generated. This is the SSOT mirror the PLAN mentions. If they drift, the daemon either fails to acquire the socket or launchd starts a stray listener on a different path.

#### B. Daemon-side FFI: `acquire_listener` Implementation

```rust
// core/daemon/src/launch.rs
use std::ffi::CString;
use std::os::unix::net::UnixListener;
use std::os::unix::io::FromRawFd;
use std::path::Path;

impl LaunchMechanism for LaunchdSocketActivation {
    fn name(&self) -> &'static str {
        "launchd"
    }

    fn acquire_listener(&self, _state_root: &Path) -> std::io::Result<UnixListener> {
        // The socket *name* (the Sockets dict key in the plist) is the lever launchd uses
        // to hand us the bound fd. This MUST match the `Sockets/Listeners` key in the plist
        // (in the install case, it's hardcoded to "Listeners" in the plist generation above).
        const SOCKET_NAME: &str = "Listeners";

        let name_cstr = CString::new(SOCKET_NAME)
            .map_err(|_| std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "socket name contains null byte (should be impossible)",
            ))?;

        // Query launchd for the fds associated with this socket name.
        let mut fds: *mut libc::c_int = std::ptr::null_mut();
        let mut cnt: libc::size_t = 0;

        // SAFETY: launch_activate_socket is a libc function; the pointers are valid and
        // the function writes to the out-params. It's safe to call when the process IS
        // launched by launchd with a Sockets dict in the plist (the normal case).
        // If the daemon is run outside launchd, the call fails (rc != 0) and we return an error.
        let rc = unsafe {
            libc::launch_activate_socket(
                name_cstr.as_ptr(),
                &mut fds as *mut _,
                &mut cnt as *mut _,
            )
        };

        if rc != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!(
                    "launch_activate_socket('{}') failed: errno {}. \
                     Is the daemon running under launchd with a Sockets plist? \
                     (running outside launchd is a dev error; use A2 or direct bind for testing)",
                    SOCKET_NAME, rc
                ),
            ));
        }

        if cnt == 0 {
            // launchd said success but gave us no fds — impossible under correct plist config.
            // SAFETY: must free the fds array even on error (libc contract).
            if !fds.is_null() {
                unsafe { libc::free(fds as *mut libc::c_void) };
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("launch_activate_socket('{}') returned 0 fds", SOCKET_NAME),
            ));
        }

        if cnt > 1 {
            // We expect exactly 1 socket fd. Multiple would be unusual (but not impossible if
            // the plist was misconfigured to list multiple sockets under the same key — which
            // doesn't match the single-listener-fd expectation). Log a warning and take the first.
            eprintln!(
                "[daemon] WARNING: launch_activate_socket returned {} fds, expected 1; using the first",
                cnt
            );
        }

        let raw_fd = unsafe { *fds };

        // SAFETY: fds is a malloc'd array from launchd; libc contract requires the caller to free().
        unsafe { libc::free(fds as *mut libc::c_void) };

        // SAFETY: raw_fd is a valid, already-bound AF_UNIX listener socket from launchd.
        // We now own it (FromRawFd consumes it). The socket is in listening state.
        let listener = unsafe { UnixListener::from_raw_fd(raw_fd) };

        Ok(listener)
    }
}
```

**What this does:**
1. Queries launchd for the fd bound to the socket name "Listeners" (the Sockets dict key from the plist).
2. On success, receives a malloc'd array of fds; we take the first (and expect exactly 1).
3. Frees the malloc'd array (libc contract).
4. Wraps the raw fd in a `UnixListener` (which we now own).
5. On failure (rc != 0, cnt == 0), returns a detailed error — helps distinguish "not launched by launchd" from other failures.

**FFI correctness notes:**
- `launch_activate_socket` signature: `int launch_activate_socket(const char *name, int **fds, size_t *cnt)`.
- Return 0 = success; non-zero = error (no specific errno; the return code itself is the only signal).
- Caller **must free()** the fds array even if an error occurs (libc contract).
- The socket name **must match** the plist's Sockets dict key (installed, it's "Listeners"; in tests, it varies).

#### C. Single-Instance Guard (launchd PROVIDES FOR FREE)

launchd jobs are single-instance by job label (`com.agent-teams.daemon`). If the GUI or another process calls `launchctl bootstrap` again, launchd reuses the existing job (no second daemon). This is automatic; no advisory flock needed.

#### D. The D34 Dev-vs-Installed Bridge

The plist generator in `install-app.sh` must resolve the **daemon binary path** from the installed app bundle (`/Applications/Agent Teams.app/Contents/MacOS/agent-teams-daemon`). In **dev** (running from `target/debug`), the daemon binary path is different. Two paths:

1. **Installed:** `install-app.sh` generates the plist with the `/Applications/...` path → `launchctl bootstrap` loads it.
2. **Dev:** Skip the plist; run the daemon manually or via a helper script that **does NOT use launchd socket activation** (because there's no plist + launchd involvement). For dev testing, fall back to bare `UnixListener::bind(socket_path(state_root))` (A2's self-bind path, but triggered by an explicit flag, not a crash handler).

The app can detect "dev mode" via the same dev-source-pointer pattern (D34) already used for the in-app updater. If the daemon binary is running from `target/` or a sibling of state_root (not `/Applications`), assume dev and skip plist install.

---

### PART 3: TOP 3 RISKS + MITIGATIONS

#### Risk 1: Plist Installation Drift / Stale Daemon Invocation

**Scenario:** A user installs Agent Teams v0.6.1 (plist generated, daemon running). They then downgrade to v0.5.0 (before daemon existed) or upgrade to a future version whose socket path or binary path changed. The old plist is still loaded, pointing to a stale or nonexistent daemon binary.

**Mitigation:**
- `install-app.sh` **always regenerates** the plist (unload stale, generate new, bootstrap new).
- Unload via `launchctl bootout gui/$(id -u) com.agent-teams.daemon` before bootstrap; this is safe (succeeds if the job is loaded, no-ops if it's not).
- Plist generation reads `socket_path(state_root)` **at install time**, ensuring the plist's `SockPathName` always matches the running app's expectation.
- Uninstall script (future) calls `launchctl bootout` to prevent orphaned jobs on app removal.

#### Risk 2: Daemon Crash or Forced Kill

**Scenario:** The daemon crashes (a panic in the PTY handler, or a user force-kills it). Its children (the harness processes) receive SIGHUP and die (hard-problem #4 / AC boundary). The GUI tries to reconnect to the socket and gets ECONNREFUSED.

**Mitigation:**
- This is **expected and explicitly in-scope for the daemon-crash boundary** (hard-problem #4): "Agents survive **app quit**, NOT **daemon crash**." A crashed daemon is treated the same as an intentional exit.
- launchd's socket activation still holds the listening socket, so the next GUI connection **automatically restarts the daemon**. The GUI reads the now-empty `agent-teams-live.json` (or the file is missing) and falls back to Tier 2 (conversation-level resume, D19/D20).
- No action needed; the system recovers via the Tier-2 fallback + auto-restart.

#### Risk 3: Plist File Permissions / Security (0600 Token at Rest)

**Scenario:** A malicious local user reads the socket token file (if HTTP is enabled) or exploits the socket path to bypass the euid gate.

**Mitigation:**
- **Unix socket (UDS):** euid gate via `getpeereid` post-accept (lib.rs:2851) is load-bearing; `SockPathMode=0600` is defense-in-depth only. Same-user-only access by kernel enforces the boundary.
- **HTTP Bearer token:** Bearer secret lives in a 0600 file (sibling of state_root); the plist has no role in this — it's the existing HTTP transport gate (06-02 Phase B, lib.rs:3430-3456). A malicious same-user process with file access can read the token; a malicious different-user process cannot (0600 blocks it). This is the same "same-user boundary" as the UDS path; no new exposure.
- **Plist file itself:** `~/Library/LaunchAgents/com.agent-teams.daemon.plist` is world-readable (standard macOS convention; users' plists are not secrets). It contains the socket path and daemon binary path, but no credentials. No hardening needed.

---

### PART 4: WHAT CAN BE IMPLEMENTED + TESTED NOW

#### NOW (before installed-app GUI verify):

1. **Unit-test: `LaunchdSocketActivation::name()` returns `"launchd"`** (already written in launch.rs; just a getter).

2. **Unit-test: plist generation** — `install-app.sh` can generate a plist as a function that's called + verified. Write a shell function `generate_daemon_plist(socket_path, binary_path)` → outputs plist XML, then a test verifies:
   - `SockPathName` is correctly escaped and matches the argument.
   - `Program` path is correct.
   - `RunAtLoad=false`, `KeepAlive=false` (the AC-4 constraints).
   - XML is well-formed.

3. **Unit-test: fd→UnixListener wrap** (mock the FFI) — use `socketpair()` to create a paired AF_UNIX socket; manually wrap the "listening" end in a `UnixListener` via `from_raw_fd`; verify it accepts a connection from the other end. This tests the Rust side of the fd ownership, independent of launchd.

4. **Lifecycle idle-decision is already tested** (lifecycle.rs line 40+; pure function, no clock).

5. **Test: dev-mode fallback** — when `acquire_listener` is called on a daemon NOT launched by launchd (e.g., `cargo run`), the error is clear and actionable. For dev testing, implement a **second path** that's explicitly callable (e.g., `DoubleFork::acquire_listener` or a helper `bind_socket_dev(state_root)`) and test that path.

#### DEFERRED TO INSTALLED-APP GUI VERIFY (Sub-build 2+):

1. **Full socket-activation flow:** daemon launched by launchd via plist → inherits socket → accepts on it → GUI connects → works. This requires the full Sub-build 2 (PTY ownership in daemon) + actual GUI launch.

2. **Idle-shutdown + auto-restart:** daemon with zero panes exits → next GUI connection → launchd starts daemon → daemon comes up with empty registry → GUI Tier-2 falls back. Requires live PTY ownership + the re-attach protocol.

3. **Crash recovery:** force-kill the daemon → GUI reconnects → launchd starts it → Tier-2 fallback.

4. **Single-instance:** two users try `launchctl bootstrap` for the same label → launchd reuses the job. Verify via `launchctl list com.agent-teams.daemon | grep -q "Listeners"`.

---

### SUMMARY TABLE: DECISION CLOSURE

| Aspect | A1 Launchd | A2 Double-Fork | Winner |
|--------|-----------|----------------|--------|
| **Idle shutdown + auto-restart (AC-4)** | Socket persists; daemon exits; next conn → restart. ✓ | Either defeat idle-shutdown OR reintroduce race. ✗ | A1 |
| **Single-instance** | Free from launchd. | Manual flock + spawn-if-absent (racy). | A1 |
| **Crash recovery** | Free from launchd reusing job. | Manual supervisor. | A1 |
| **Start-on-demand** | Socket activation (free). | Lock-file race. | A1 |
| **macOS GCD hazard** | N/A (launchd starts). | `fork()+exec()` or self-daemonize needed. | A1 |
| **Install burden** | One plist (existing flow D34). | None. | A2 |
| **Dev-vs-installed** | Different binary paths (handled by plist generator). | Same; daemon self-detaches everywhere. | Draw |

**Recommendation ratified: A1 — launchd LaunchAgent with socket activation.**

The plist generation belongs in `install-app.sh` (already handles similar dev-artifact staging); the FFI impl in `core/daemon/src/launch.rs` is a straightforward `launch_activate_socket` call; the dev-mode fallback uses explicit flag detection + a separate bind path; testability is split clearly (plist + fd-wrap NOW, full socket-activation + lifecycle LATER at GUI-verify).
