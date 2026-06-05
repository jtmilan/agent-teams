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
}
