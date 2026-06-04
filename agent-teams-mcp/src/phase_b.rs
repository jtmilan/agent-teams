//! PHASE B — INCOMPLETE SCAFFOLD (mutations + loopback IPC + auth).
//!
//! This module exists to make the **shape** of Phase B reviewable in code without
//! shipping any of its behavior or attack surface. It is compiled only under
//! `--features phase-b-mutations`, is **not** registered in the `#[tool_router]`
//! (registering it would be the "live wiring" this task forbids), and performs
//! **no real I/O**: no socket is bound, no HTTP listens, no Keychain is touched.
//!
//! Every entry point returns [`PhaseBError::Incomplete`] — never `unimplemented!()`
//! / `todo!()` (those panic if reached). The types + signatures + doc-comments
//! are the deliverable; the bodies are inert.
//!
//! ## What Phase B must build here (from PRD §14 / analysis §2–§4)
//! - **Mutation tools** `team_send_input` / `team_focus_workspace`, routed over a
//!   **net-new Unix-domain socket** (MCP → running Tauri app) — there is no
//!   external IPC seam today; the only path to `send_input` is the webview bridge.
//! - **`is_alive()` + `\n`-rule gate (C-7).** Every mutation = exactly one line +
//!   a single trailing `\n`, and MUST reject a write to a dead pane.
//! - **Auth.** Unix socket: peer-cred / euid (same-user). Opt-in loopback HTTP:
//!   `127.0.0.1` only, `Origin`/`Host` validated (DNS-rebinding guard), 256-bit
//!   Bearer from the **macOS Keychain** (NOT a dependency of this scaffold),
//!   rotatable from Settings.
//! - **Model A invariant.** MCP notifies/routes; it **never auto-approves**.

#![allow(dead_code)] // Scaffold: nothing here is wired or consumed yet.

use serde::{Deserialize, Serialize};

/// Error returned by every Phase-B entry point until the phase is implemented.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PhaseBError {
    /// Compiles, but the behavior is deliberately not implemented yet.
    Incomplete(&'static str),
    /// An auth failure the real implementation will distinguish.
    Auth(AuthError),
}

/// Auth-failure shapes the loopback transports will distinguish in Phase B.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum AuthError {
    /// No bearer presented on the HTTP transport.
    MissingToken,
    /// Bearer present but did not match the Keychain token.
    BadToken,
    /// `Origin`/`Host` failed the loopback / DNS-rebinding check.
    ForbiddenOrigin,
    /// Unix-socket peer credential (euid) did not match the app's user.
    PeerCredMismatch,
}

// ───────────────────────────── mutation tool surface ───────────────────────────
// Defined as plain functions, NOT `#[tool]` methods on `TeamServer` — so they are
// reviewable but unregistered. The future `#[tool_router]` adopts these once IPC
// + auth land.

/// Arguments for the future `team_send_input`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SendInputArgs {
    /// Target workspace id.
    pub id: String,
    /// Exactly one line of input. The writer appends a SINGLE trailing `\n`
    /// (the "\n-submits-TUI" invariant); `text` MUST NOT contain interior
    /// newlines and MUST NOT pre-include the trailing one.
    pub text: String,
}

/// Arguments for the future `team_focus_workspace`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FocusWorkspaceArgs {
    /// Workspace id to focus in the running app.
    pub id: String,
}

/// Acknowledgement a mutation tool will return once implemented.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct MutationAck {
    pub ok: bool,
    pub detail: String,
}

/// `team_send_input` (Phase B). When implemented it MUST: (1) reject if the target
/// pane is not `is_alive()` (dead-pane gate, C-7); (2) transmit exactly one line +
/// one trailing `\n`; (3) route to the *live* PTY over the app IPC socket;
/// (4) never auto-approve (Model A). Today: inert.
pub fn team_send_input(_args: SendInputArgs) -> Result<MutationAck, PhaseBError> {
    Err(PhaseBError::Incomplete(
        "team_send_input: Phase B — mutation IPC + is_alive/\\n gate not implemented",
    ))
}

/// `team_focus_workspace` (Phase B). Routes a focus request to the running app
/// over IPC. Today: inert.
pub fn team_focus_workspace(_args: FocusWorkspaceArgs) -> Result<MutationAck, PhaseBError> {
    Err(PhaseBError::Incomplete(
        "team_focus_workspace: Phase B — app IPC not implemented",
    ))
}

/// The Phase-B mutation tool names — the surface a future `#[tool_router]` will
/// register once IPC + auth land. Listed so the shape is reviewable while unwired.
pub const MUTATION_TOOLS: &[&str] = &["team_send_input", "team_focus_workspace"];

// ──────────────────────── loopback-socket / auth skeleton ───────────────────────

pub mod ipc {
    //! Loopback transport SKELETON. No socket is bound and no bytes flow. Phase B
    //! adds a Unix-domain socket (sibling of `state_root`, peer-cred/euid checked)
    //! and an opt-in loopback HTTP transport (`127.0.0.1` only, `Origin`/`Host`
    //! validated, 256-bit Bearer from the macOS Keychain). None of that is a
    //! dependency of this scaffold — these are inert signatures only.

    use super::{AuthError, PhaseBError};
    use std::path::{Path, PathBuf};

    /// Filename of the Unix-domain mutation socket (sibling of `state_root`,
    /// alongside the live registry). Path policy only — nothing is created.
    pub const SOCKET_FILE: &str = "agent-teams-mcp.sock";

    /// The mutation socket path: `<state_root>/../agent-teams-mcp.sock`.
    pub fn socket_path(state_root_parent: &Path) -> PathBuf {
        state_root_parent.join(SOCKET_FILE)
    }

    /// Config for the loopback transports. Inert placeholder — never acted on.
    #[derive(Debug, Clone)]
    pub struct LoopbackConfig {
        /// Unix-domain socket path (peer-cred / euid trust, no token).
        pub socket: PathBuf,
        /// Optional loopback HTTP bind (`127.0.0.1:<port>`), opt-in in Phase B.
        pub http_addr: Option<String>,
        /// Capability gate: whether mutating tools are permitted at all.
        pub allow_mutations: bool,
    }

    /// Bearer-token auth SKELETON. Phase B sources/rotates the token from the
    /// macOS Keychain — there is **no** `security`/Keychain dependency here, and
    /// the token is never logged.
    #[derive(Debug, Default)]
    pub struct BearerAuth {
        /// Placeholder for the Keychain-loaded token. Unused in this scaffold.
        token: Option<String>,
    }

    impl BearerAuth {
        /// Verify a presented bearer token against the Keychain token. Inert.
        pub fn verify(&self, _presented: &str) -> Result<(), PhaseBError> {
            let _ = &self.token; // keep the field meaningful for review
            Err(PhaseBError::Incomplete(
                "BearerAuth::verify: Phase B — Keychain-backed token check not implemented",
            ))
        }
    }

    /// Validate an HTTP `Origin`/`Host` against DNS-rebinding (MCP spec). Inert:
    /// the real check allowlists loopback hosts; this stub rejects everything.
    pub fn validate_origin(_origin: Option<&str>, _host: Option<&str>) -> Result<(), AuthError> {
        Err(AuthError::ForbiddenOrigin)
    }

    /// Bind the loopback mutation socket. Inert: NO socket is created. Phase B
    /// adds `tokio::net::UnixListener` (needs the tokio `net` feature) + a
    /// peer-cred (euid) check before accepting any frame.
    pub fn bind(_cfg: &LoopbackConfig) -> Result<(), PhaseBError> {
        Err(PhaseBError::Incomplete(
            "ipc::bind: Phase B — UnixListener + peer-cred not implemented",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutation_stubs_are_inert_not_panicking() {
        assert!(matches!(
            team_send_input(SendInputArgs { id: "w".into(), text: "approve".into() }),
            Err(PhaseBError::Incomplete(_))
        ));
        assert!(matches!(
            team_focus_workspace(FocusWorkspaceArgs { id: "w".into() }),
            Err(PhaseBError::Incomplete(_))
        ));
        assert_eq!(MUTATION_TOOLS, &["team_send_input", "team_focus_workspace"]);
    }

    #[test]
    fn ipc_skeleton_is_inert_and_paths_are_siblings() {
        let cfg = ipc::LoopbackConfig {
            socket: ipc::socket_path(std::path::Path::new("/var/app")),
            http_addr: None,
            allow_mutations: false,
        };
        assert_eq!(cfg.socket, std::path::PathBuf::from("/var/app/agent-teams-mcp.sock"));
        assert!(matches!(ipc::bind(&cfg), Err(PhaseBError::Incomplete(_))));
        assert!(matches!(
            ipc::BearerAuth::default().verify("x"),
            Err(PhaseBError::Incomplete(_))
        ));
        assert!(ipc::validate_origin(Some("http://evil.example"), Some("evil.example")).is_err());
    }
}
