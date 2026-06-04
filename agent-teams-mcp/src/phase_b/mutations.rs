//! Mutation tool surface SKELETON — `team_send_input` / `team_focus_workspace`.
//!
//! Defined as plain functions, NOT `#[tool]` methods on `TeamServer`, so the shape
//! is reviewable while the tools stay **unregistered** in the `#[tool_router]`
//! (registering them is the live wiring this task forbids). The future
//! `#[tool_router]` adopts these once the socket ([`super::socket`]) + auth
//! ([`super::auth`]) land.
//!
//! **Thin client, not business logic.** The app owns `send_input` / focus; each
//! tool here just builds a [`super::socket::SocketRequest`], dials, and maps the
//! reply. The `\n`-rule is enforced at the APP boundary (lib.rs:626) — the sidecar
//! passes `text` through verbatim (no divergent normalizer here).
//!
//! **Model A invariant.** A mutation routes the *human's* input and notifies; it
//! NEVER auto-approves an agent's pending prompt and NEVER auto-empties the ranked
//! queue (D9–D10).

#![allow(dead_code)] // Scaffold: unregistered, unconsumed.

use serde::{Deserialize, Serialize};

use super::PhaseBError;

/// Args for the future `team_send_input` tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SendInputArgs {
    /// Target workspace id (matches `QueueRow.id` / the live registry's `id`).
    pub id: String,
    /// Exactly ONE line of input. The **app** appends the single trailing `\n` at
    /// the `send_input` boundary (the `\n`-submits-TUI invariant); `text` MUST NOT
    /// contain interior newlines and MUST NOT pre-include the trailing one.
    /// Enforcement is APP-side — the sidecar transmits `text` verbatim.
    pub text: String,
}

/// Args for the future `team_focus_workspace` tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FocusWorkspaceArgs {
    /// Workspace id to raise / focus in the running app.
    pub id: String,
}

/// Acknowledgement a mutation tool returns once implemented. Object-rooted (MCP
/// `outputSchema` discipline, Phase-A gotcha) via the `schemars` derive.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct MutationAck {
    /// `true` iff the app applied the mutation.
    pub ok: bool,
    /// Human-readable detail (e.g. the app's [`super::socket::SocketResponse`] code
    /// echoed back). Never secret-bearing.
    pub detail: String,
}

/// Sidecar-side mutation outcome error. Distinguished from a transport/auth
/// failure so the MCP client gets an actionable, structured result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum MutationError {
    /// The app socket is absent / unreachable — the live app is required to mutate
    /// (AC-3). Reads still work app-independently off `events.jsonl`. Surfaces the
    /// [`APP_NOT_RUNNING`] code.
    AppNotRunning,
    /// The app replied with a non-`OK` [`super::socket::SocketResponse`] (e.g.
    /// `DEAD_PANE` from the D30 gate, `UNKNOWN_WORKSPACE`, `FORBIDDEN`,
    /// `MUTATIONS_DISABLED`) — carries the code string.
    Rejected(String),
    /// Still unimplemented (scaffold) — mirrors [`PhaseBError::Incomplete`].
    Incomplete(&'static str),
}

/// The machine code the sidecar surfaces when the app socket is absent (AC-3).
/// This is a *sidecar* error, distinct from any
/// [`super::socket::response_code`] (those come from a *present* app).
pub const APP_NOT_RUNNING: &str = "APP_NOT_RUNNING";

/// `team_send_input` (Phase B). When implemented it MUST: (1) build
/// [`super::socket::SocketRequest::SendInput`]`{id,text}` and
/// [`super::socket::dial`] it; (2) a socket that is absent / refuses ⇒
/// [`MutationError::AppNotRunning`] ([`APP_NOT_RUNNING`]); (3) map a non-`OK`
/// reply (e.g. the `is_alive()` / D30 dead-pane gate) to
/// [`MutationError::Rejected`] — never a silent vanish (AC-2); (4) NEVER
/// auto-approve (Model A). Today: inert.
pub fn team_send_input(_args: SendInputArgs) -> Result<MutationAck, PhaseBError> {
    Err(PhaseBError::Incomplete(
        "team_send_input: Phase B — socket dial + is_alive/\\n gate routing not implemented",
    ))
}

/// `team_focus_workspace` (Phase B). When implemented: dial
/// [`super::socket::SocketRequest::Focus`]`{id}`; socket absent ⇒
/// [`MutationError::AppNotRunning`]. Today: inert.
pub fn team_focus_workspace(_args: FocusWorkspaceArgs) -> Result<MutationAck, PhaseBError> {
    Err(PhaseBError::Incomplete(
        "team_focus_workspace: Phase B — socket dial (focus) not implemented",
    ))
}

/// The Phase-B mutation tool names — the surface the future `#[tool_router]` will
/// register once IPC + auth land. Listed so the shape is reviewable while unwired.
pub const MUTATION_TOOLS: &[&str] = &["team_send_input", "team_focus_workspace"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutation_stubs_are_inert_not_panicking() {
        assert!(matches!(
            team_send_input(SendInputArgs {
                id: "w".into(),
                text: "approve".into()
            }),
            Err(PhaseBError::Incomplete(_))
        ));
        assert!(matches!(
            team_focus_workspace(FocusWorkspaceArgs { id: "w".into() }),
            Err(PhaseBError::Incomplete(_))
        ));
    }

    #[test]
    fn tool_surface_and_codes_are_stable() {
        assert_eq!(MUTATION_TOOLS, &["team_send_input", "team_focus_workspace"]);
        assert_eq!(APP_NOT_RUNNING, "APP_NOT_RUNNING");
    }
}
