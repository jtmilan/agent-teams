//! The live-pane map PLACEHOLDER whose `len()` feeds [`crate::lifecycle`].
//!
//! In the running daemon this becomes `AppState.sups` relocated out of the GUI: a
//! map from workspace id to a real `Supervisor` owning the PTY master fd
//! (Sub-build 2 — `08-01-PLAN`, out of scope here). This skeleton deliberately
//! holds **no `Supervisor` and no fd** and does NOT depend on the `supervisor`
//! crate — only the *shape and count* that the lifecycle decision needs. The value
//! type [`PaneHandle`] is a zero-field stand-in for that future per-pane state.
//!
//! The single contract this placeholder already honors: **[`SupsPlaceholder::len`]
//! is the live-pane count** that [`crate::lifecycle::idle_shutdown_decision`]
//! consumes. Empty map ⇒ `len() == 0` ⇒ the daemon is eligible for idle shutdown
//! once the grace elapses; a non-empty map holds it open.

use std::collections::HashMap;

/// Zero-field stand-in for a live pane's per-session state (the future
/// `Supervisor` + ring buffer + metadata). Carries nothing yet — Sub-build 2 fills
/// it in.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PaneHandle;

/// The daemon's live-pane map placeholder. Its [`len`](Self::len) is the live-pane
/// count fed to the idle-shutdown decision.
#[derive(Debug, Default)]
pub struct SupsPlaceholder {
    panes: HashMap<String, PaneHandle>,
}

impl SupsPlaceholder {
    /// A new, empty live-pane map.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of live panes — the count [`crate::lifecycle::idle_shutdown_decision`]
    /// uses to decide idle shutdown (0 ⇒ eligible after the grace).
    pub fn len(&self) -> usize {
        self.panes.len()
    }

    /// `true` when there are no live panes.
    pub fn is_empty(&self) -> bool {
        self.panes.is_empty()
    }

    /// Register a pane by id (idempotent on the id). Returns the previous handle if
    /// the id was already present.
    pub fn insert(&mut self, id: impl Into<String>) -> Option<PaneHandle> {
        self.panes.insert(id.into(), PaneHandle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::{idle_shutdown_decision, ShutdownDecision};
    use std::time::Duration;

    #[test]
    fn empty_sups_placeholder_starts_empty_and_len_feeds_idle() {
        let grace = Duration::from_secs(60);

        // Empty ⇒ len 0 ⇒ at/after the grace the daemon is eligible to shut down.
        let mut sups = SupsPlaceholder::new();
        assert!(sups.is_empty());
        assert_eq!(sups.len(), 0);
        assert_eq!(
            idle_shutdown_decision(sups.len(), grace, grace, false),
            ShutdownDecision::Shutdown
        );

        // Insert a pane ⇒ len 1 ⇒ the daemon holds open regardless of elapsed/GUI.
        sups.insert("ws-1");
        assert!(!sups.is_empty());
        assert_eq!(sups.len(), 1);
        assert_eq!(
            idle_shutdown_decision(sups.len(), grace, grace, false),
            ShutdownDecision::HoldOpen
        );
    }
}
