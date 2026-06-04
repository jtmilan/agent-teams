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
//! queue (D9–D10). These fns take only `(id, text)` / `(id)` and pass the operator's
//! text through verbatim — they NEVER read queue / approval state and have NO branch
//! keyed on "y"/"yes". That ABSENCE is the invariant; the app boundary normalizes
//! and gates.

#![allow(dead_code)] // Wired into the (feature-gated) tool router by main.rs.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::socket::{self, response_code, SocketRequest};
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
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

/// Map the app's [`super::socket::SocketResponse`] (or a transport failure) into a
/// sidecar [`MutationError`] / [`MutationAck`]. Pure → unit-testable without I/O.
///
/// - transport `Incomplete` (socket absent / refused / wedged) ⇒ [`MutationError::AppNotRunning`].
/// - reply `ok:true` ⇒ [`MutationAck`].
/// - reply `ok:false` (e.g. `DEAD_PANE` from the D30 gate, `UNKNOWN_WORKSPACE`,
///   `MUTATIONS_DISABLED`, `FORBIDDEN`, `BAD_REQUEST`) ⇒ [`MutationError::Rejected`] —
///   never a silent vanish (AC-2).
pub fn map_reply(reply: Result<socket::SocketResponse, PhaseBError>) -> Result<MutationAck, MutationError> {
    match reply {
        // Any dial failure means we could not reach the live app.
        Err(_) => Err(MutationError::AppNotRunning),
        Ok(resp) if resp.ok => Ok(MutationAck { ok: true, detail: resp.detail }),
        Ok(resp) => Err(MutationError::Rejected(resp.code)),
    }
}

/// `team_send_input` (Phase B). Builds [`SocketRequest::SendInput`]`{id,text}`,
/// dials the app socket, and maps the reply. The sidecar transmits `text`
/// **verbatim** — the `\n`-rule (one line + single trailing newline) and interior-
/// newline rejection are enforced at the APP boundary, not divergently here. Socket
/// absent ⇒ [`MutationError::AppNotRunning`] ([`APP_NOT_RUNNING`]); a non-`OK` reply
/// (e.g. the `is_alive()` / D30 dead-pane gate, or the `allow_mutations` gate) ⇒
/// [`MutationError::Rejected`] — never a silent vanish (AC-2). NEVER auto-approves
/// (Model A): there is no queue read and no branch on the text content.
pub fn team_send_input(socket_path: &Path, args: SendInputArgs) -> Result<MutationAck, MutationError> {
    let req = SocketRequest::SendInput { id: args.id, text: args.text };
    map_reply(socket::dial(socket_path, &req))
}

/// `team_focus_workspace` (Phase B). Dials [`SocketRequest::Focus`]`{id}`; socket
/// absent ⇒ [`MutationError::AppNotRunning`]; an unknown id ⇒
/// [`MutationError::Rejected`]`(UNKNOWN_WORKSPACE)`.
pub fn team_focus_workspace(socket_path: &Path, args: FocusWorkspaceArgs) -> Result<MutationAck, MutationError> {
    let req = SocketRequest::Focus { id: args.id };
    map_reply(socket::dial(socket_path, &req))
}

/// A short, MCP-client-facing message for a [`MutationError`] (no secrets).
pub fn mutation_error_message(e: &MutationError) -> String {
    match e {
        MutationError::AppNotRunning => format!(
            "{APP_NOT_RUNNING}: the Agent Teams app is not running (mutations require the live app; reads still work)"
        ),
        MutationError::Rejected(code) if code == response_code::DEAD_PANE => {
            "DEAD_PANE: the target workspace PTY is no longer alive (write rejected, not dropped)".to_string()
        }
        MutationError::Rejected(code) if code == response_code::UNKNOWN_WORKSPACE => {
            "UNKNOWN_WORKSPACE: no such workspace id in the live set".to_string()
        }
        MutationError::Rejected(code) if code == response_code::MUTATIONS_DISABLED => {
            "MUTATIONS_DISABLED: mutations are off in mcp-config.json (allow_mutations=false)".to_string()
        }
        MutationError::Rejected(code) if code == response_code::FORBIDDEN => {
            "FORBIDDEN: caller failed the same-user (euid) check".to_string()
        }
        MutationError::Rejected(code) => format!("rejected by the app: {code}"),
        MutationError::Incomplete(s) => (*s).to_string(),
    }
}

/// The Phase-B mutation tool names — the surface the future `#[tool_router]` will
/// register once IPC + auth land. Listed so the shape is reviewable while unwired.
pub const MUTATION_TOOLS: &[&str] = &["team_send_input", "team_focus_workspace"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dial_to_absent_socket_maps_to_app_not_running() {
        // No app ⇒ connect refused ⇒ the structured APP_NOT_RUNNING outcome, never
        // a panic and never a silent success.
        let nope = std::env::temp_dir().join("agent-teams-mut-DEFINITELY-ABSENT.sock");
        let _ = std::fs::remove_file(&nope);
        let r = team_send_input(&nope, SendInputArgs { id: "w".into(), text: "approve".into() });
        assert_eq!(r, Err(MutationError::AppNotRunning));
        let r = team_focus_workspace(&nope, FocusWorkspaceArgs { id: "w".into() });
        assert_eq!(r, Err(MutationError::AppNotRunning));
    }

    #[test]
    fn map_reply_distinguishes_ok_rejected_and_app_down() {
        use super::socket::SocketResponse;
        // ok:true ⇒ ack
        assert_eq!(
            map_reply(Ok(SocketResponse::ok("sent"))),
            Ok(MutationAck { ok: true, detail: "sent".into() })
        );
        // ok:false (D30 dead-pane gate) ⇒ Rejected, NOT a silent vanish (AC-2)
        assert_eq!(
            map_reply(Ok(SocketResponse::err(response_code::DEAD_PANE, "dead"))),
            Err(MutationError::Rejected(response_code::DEAD_PANE.to_string()))
        );
        // transport failure ⇒ AppNotRunning (AC-3)
        assert_eq!(
            map_reply(Err(PhaseBError::Incomplete("x"))),
            Err(MutationError::AppNotRunning)
        );
    }

    #[test]
    fn error_messages_are_structured_and_secret_free() {
        let m = mutation_error_message(&MutationError::AppNotRunning);
        assert!(m.starts_with(APP_NOT_RUNNING));
        let m = mutation_error_message(&MutationError::Rejected(
            response_code::MUTATIONS_DISABLED.to_string(),
        ));
        assert!(m.contains("MUTATIONS_DISABLED"));
    }

    #[test]
    fn tool_surface_and_codes_are_stable() {
        assert_eq!(MUTATION_TOOLS, &["team_send_input", "team_focus_workspace"]);
        assert_eq!(APP_NOT_RUNNING, "APP_NOT_RUNNING");
    }
}
