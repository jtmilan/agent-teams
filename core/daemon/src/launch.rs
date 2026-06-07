//! The launch-mechanism surface — a trait + two GATED `todo!()` impls.
//!
//! ## Why this is stubbed (and only this)
//!
//! How the daemon gets *started* and *acquires its listening socket* is the one
//! UNRESOLVED blocking checkpoint of `08-01-PLAN`: **launchd socket-activation
//! (A1)** vs. **double-fork + self-bind (A2)**. That choice shapes ONLY this
//! surface — how the `UnixListener` comes into existence:
//!
//! * **launchd (A1):** `launchd` owns the bind via the plist `SockPathName`; the
//!   daemon inherits an already-bound socket fd and merely *accepts* on it.
//! * **double-fork (A2):** the daemon double-forks to detach, then binds
//!   [`agent_teams_core::socket_path`] itself under a `KeepAlive` policy.
//!
//! Crucially, **the lifecycle is identical either way** — [`crate::lifecycle`]'s
//! idle-shutdown decision does not depend on which mechanism is chosen. So the
//! checkpoint blocks ONLY socket acquisition, which is why `acquire_listener` is a
//! documented `todo!()` in both impls and nothing else here is gated. When the
//! decision lands, exactly one of these gets a real body; the rest of the daemon
//! is written against the [`LaunchMechanism`] trait and does not change.

use std::os::unix::io::{FromRawFd, RawFd};
use std::os::unix::net::UnixListener;
use std::path::Path;

/// How the daemon comes to own its listening socket. The rest of the daemon is
/// written against this trait so the launchd-vs-double-fork decision touches only
/// the `acquire_listener` body, never the lifecycle or the request handling.
pub trait LaunchMechanism {
    /// Short stable name for logs / diagnostics (`"launchd"` | `"double-fork"`).
    fn name(&self) -> &'static str;

    /// Obtain the daemon's listening socket. GATED: the concrete bodies are
    /// `todo!()` until the launch checkpoint is resolved (see the module doc). The
    /// `state_root` is taken so the double-fork impl can derive
    /// [`agent_teams_core::socket_path`] when it lands.
    fn acquire_listener(&self, state_root: &Path) -> std::io::Result<UnixListener>;
}

/// **A1 — launchd socket activation.** `launchd` binds the socket (plist
/// `SockPathName`) and starts the daemon on first connect; the daemon accepts the
/// inherited fd. GATED until the launch checkpoint is resolved.
#[derive(Debug, Default, Clone, Copy)]
pub struct LaunchdSocketActivation;

impl LaunchMechanism for LaunchdSocketActivation {
    fn name(&self) -> &'static str {
        "launchd"
    }

    fn acquire_listener(&self, _state_root: &Path) -> std::io::Result<UnixListener> {
        todo!(
            "launchd owns the bind via plist SockPathName; daemon accepts inherited fd \
             — gated, see 08-01-PLAN"
        )
    }
}

/// **A2 — double-fork + self-bind.** The daemon double-forks to detach from the
/// launching process, then binds [`agent_teams_core::socket_path`] itself under a
/// `KeepAlive`-style policy. GATED until the launch checkpoint is resolved.
#[derive(Debug, Default, Clone, Copy)]
pub struct DoubleFork;

impl LaunchMechanism for DoubleFork {
    fn name(&self) -> &'static str {
        "double-fork"
    }

    fn acquire_listener(&self, _state_root: &Path) -> std::io::Result<UnixListener> {
        todo!(
            "double-fork: daemon binds agent_teams_core::socket_path(state_root) under \
             KeepAlive — gated, see 08-01-PLAN"
        )
    }
}

// ---- Composable socket-acquisition primitives (Phase-08 pure slice) ----
//
// These are the un-gated building blocks underneath the two `acquire_listener`
// bodies. They are pure (stdlib only — no launchd FFI, no daemonize, no clock),
// so they land + unit-test now while the FFI-bearing `acquire_listener` stays
// `todo!()` until the installed-app GUI-verify (see `08-D45-DECISION.md`).

/// Bind a fresh Unix-domain listening socket at `path` — creating the parent dir
/// if missing and removing a stale socket file first (a leftover from a crashed
/// prior bind would otherwise fail the bind with `EADDRINUSE`).
///
/// This is the **A2 / dev-mode self-bind** primitive. Under the ratified D45 = A1
/// (launchd socket-activation), the daemon instead INHERITS an already-bound fd via
/// [`adopt_fd_as_listener`], so launchd never calls this. Kept as a tested primitive
/// for the double-fork fallback and for dev/test harnesses that run the daemon
/// outside launchd.
pub fn bind_listener_at_path(path: &Path) -> std::io::Result<UnixListener> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    UnixListener::bind(path)
}

/// Adopt an already-bound, listening Unix-domain socket `raw_fd` (e.g. the one
/// `launchd` hands the daemon under A1 socket-activation via `launch_activate_socket`)
/// as a [`UnixListener`]. Rejects a negative fd; otherwise takes OWNERSHIP of the fd
/// (the returned listener closes it on drop).
///
/// # Safety
/// `raw_fd` must be a valid, open, *listening* Unix-domain socket fd that nothing
/// else owns. That is exactly what `launch_activate_socket` returns. Passing an fd
/// owned elsewhere causes a double-close; passing a non-listening fd makes the first
/// `accept` fail. The FFI call that PRODUCES such an fd lives in the gated
/// `acquire_listener` (it needs launchd at runtime); this adoption step is the pure,
/// testable half and is split out deliberately.
pub unsafe fn adopt_fd_as_listener(raw_fd: RawFd) -> std::io::Result<UnixListener> {
    if raw_fd < 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid file descriptor (negative)",
        ));
    }
    // SAFETY: the caller's contract guarantees a valid, exclusively-owned listening fd.
    Ok(unsafe { UnixListener::from_raw_fd(raw_fd) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_mechanisms_report_their_names() {
        // Only `name()` is exercised — `acquire_listener` is a gated `todo!()` and
        // MUST NOT be called from any test (it would panic the run).
        assert_eq!(LaunchdSocketActivation.name(), "launchd");
        assert_eq!(DoubleFork.name(), "double-fork");
    }

    #[test]
    fn bind_listener_at_path_creates_parent_dirs_and_round_trips() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixStream;
        let base = std::env::temp_dir().join(format!("at-daemon-bind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sock = base.join("nested").join("d.sock"); // nested → exercises create_dir_all
        let listener = bind_listener_at_path(&sock).expect("first bind");
        let s = sock.clone();
        let h = std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().expect("accept");
            let mut buf = [0u8; 2];
            conn.read_exact(&mut buf).unwrap();
            buf
        });
        UnixStream::connect(&s).expect("connect").write_all(b"ok").unwrap();
        assert_eq!(&h.join().unwrap(), b"ok");
        // re-bind at the SAME path must succeed (stale socket file removed → no EADDRINUSE).
        let _again = bind_listener_at_path(&sock).expect("re-bind over stale file");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn adopt_fd_rejects_negative_and_round_trips_a_real_fd() {
        use std::io::{Read, Write};
        use std::os::unix::io::IntoRawFd;
        use std::os::unix::net::UnixStream;
        // negative fd → InvalidInput, never a panic.
        let err = unsafe { adopt_fd_as_listener(-1) }.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        // a REAL bound listener, handed over by fd (ownership transferred via into_raw_fd),
        // must adopt + accept a connection — proves the launchd fd-handoff model (A1).
        let base = std::env::temp_dir().join(format!("at-daemon-adopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let sock = base.join("a.sock");
        let bound = bind_listener_at_path(&sock).expect("bind");
        let fd = bound.into_raw_fd(); // transfer ownership OUT so only the adopted one closes it
        let adopted = unsafe { adopt_fd_as_listener(fd) }.expect("adopt");
        let s = sock.clone();
        let h = std::thread::spawn(move || {
            let (mut conn, _) = adopted.accept().expect("accept");
            let mut buf = [0u8; 2];
            conn.read_exact(&mut buf).unwrap();
            buf
        });
        UnixStream::connect(&s).expect("connect").write_all(b"yo").unwrap();
        assert_eq!(&h.join().unwrap(), b"yo");
        let _ = std::fs::remove_dir_all(&base);
    }
}
