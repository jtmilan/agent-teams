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
use agent_teams_core::SocketData;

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
        MutationError::Rejected(code) if code == response_code::DELEGATION_IN_FLIGHT => {
            "DELEGATION_IN_FLIGHT: a delegation is already running (one at a time) — wait for its write-back".to_string()
        }
        MutationError::Rejected(code) => format!("rejected by the app: {code}"),
        MutationError::Incomplete(s) => (*s).to_string(),
    }
}

// ──────────────── 06-03 Context Router tool plumbing (gated, thin) ──────────────
//
// Three NET-NEW tools on top of the 06-02 mutation seam — `team_orchestrate` /
// `team_broadcast` / `team_handoff`. Like the 06-02 tools they are THIN dialers:
// each builds a [`SocketRequest`], dials the app socket, and maps the reply. The
// app owns the synthesis (`orchestrate`) + the gated writes — the sidecar adds NO
// business logic, NO second synthesizer. The ONLY difference from the 06-02 tools
// is that two of these ops return STRUCTURED DATA (a preview mapping / a fan-out
// result), so they map to [`RouterAck`] (carries an optional [`SocketData`]) rather
// than the bare [`MutationAck`].

/// Args for `team_orchestrate`. `dispatch` defaults FALSE (preview-first, D23) — an
/// MCP client that omits it gets the SAFE preview, never a blind fan-out.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct OrchestrateArgs {
    /// The team goal to synthesize into per-pane tasks (via the in-app synthesizer).
    pub goal: String,
    /// `false` (default) ⇒ PREVIEW: return the `{id,task}` mapping, dispatch nothing.
    /// `true` ⇒ DISPATCH: send each task to its pane through the gate. Preview-first.
    #[serde(default)]
    pub dispatch: bool,
    /// The workspace to fan out to — a workspace id like `ws76101x0` (or the create-time
    /// tag). SCOPES the fan-out to THAT workspace's panes only (pane ids embed the
    /// workspace as `${wsId}-p${idx}`). REQUIRED when more than one workspace is live —
    /// omitting it then is a `BAD_REQUEST` (the app refuses to blast every workspace);
    /// when exactly one workspace is live it may be omitted (unambiguous).
    #[serde(default)]
    pub target_workspace: Option<String>,
}

/// One pane group in an atomic `team_create_workspace` (#262 ext). `count` replicates this
/// exact harness/role/model triple, so a mixed team is a short list:
/// `[{harness:"claude",role:"builder",count:2},{harness:"codex",role:"reviewer"}]`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PaneSpecArg {
    /// Harness wire string ("claude"/"cursor"/"codex"/"commandcode"/"opencode"/"cline"). NO bash/shell.
    pub harness: String,
    /// Optional role/persona for this pane group (e.g. "coordinator"/"reviewer"/"builder"/"tester").
    #[serde(default)]
    pub role: Option<String>,
    /// Optional per-pane model override (verbatim CLI model flag).
    #[serde(default)]
    pub model: Option<String>,
    /// How many panes of THIS spec to open. Default 1. The SUM across specs must be ≤ 4.
    #[serde(default)]
    pub count: Option<u32>,
}

/// Args for `team_create_workspace` (#262 ext: external visible-grid spawn).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateWorkspaceArgs {
    /// Absolute repo path the workspace's worktrees derive under. MUST be in the
    /// trusted-repos allowlist (the app rejects otherwise).
    pub repo: String,
    /// PREFERRED for mixed teams: a per-pane spec list. When provided it OVERRIDES the scalar
    /// harness/count/role/model below, opening ONE workspace with all the panes. Total panes
    /// (sum of each spec's count) must be 1..=8. Example:
    /// `[{"harness":"claude","role":"builder","count":2},{"harness":"codex","role":"reviewer"}]`.
    #[serde(default)]
    pub panes: Vec<PaneSpecArg>,
    /// Harness wire string ("claude"/"cursor"/"codex"/…). Default "claude". NO bash/shell.
    /// Ignored when `panes` is provided.
    #[serde(default)]
    pub harness: Option<String>,
    /// Panes to open (homogeneous). Default 1; the app caps total to 1..=8. Ignored when `panes` is provided.
    #[serde(default)]
    pub count: Option<u32>,
    /// Optional typed role for every pane (homogeneous). Ignored when `panes` is provided.
    #[serde(default)]
    pub role: Option<String>,
    /// Optional per-pane model override (verbatim CLI model flag). Ignored when `panes` is provided.
    #[serde(default)]
    pub model: Option<String>,
    /// Optional correlation tag stamped into the workspace name so you can find YOUR
    /// new workspace on a subsequent list_workspaces (the spawn reply is async).
    #[serde(default)]
    pub tag: Option<String>,
}

/// Args for `team_add_pane` (add one pane to a TARGET workspace).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddPaneArgs {
    /// Harness for the new pane; default = the target workspace's harness. NO bash/shell.
    #[serde(default)]
    pub harness: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    /// Which workspace to add the pane to: a workspace id (wsNNNNN…) OR the `tag` you passed
    /// to team_create_workspace. When omitted, adds to whatever workspace is currently ACTIVE
    /// in the app (less reliable — prefer naming the target).
    #[serde(default)]
    pub target_workspace: Option<String>,
}

/// Args for `team_broadcast`. The operator's text, delivered VERBATIM to every live
/// pane (Model A — never an auto-approve).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct BroadcastArgs {
    /// Exactly ONE line; the app appends the trailing newline + gates each pane.
    pub text: String,
}

/// Args for `team_handoff`. ONE relay hop: a composed single-line message
/// (provenance `from` + `instruction`) is sent to pane `to` through the gate.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct HandoffArgs {
    /// The pane the work is handed off FROM (provenance; recorded in the message).
    pub from: String,
    /// The pane that RECEIVES the relayed instruction.
    pub to: String,
    /// The operator's single-line instruction for `to`.
    pub instruction: String,
}

/// Args for `team_delegate` (autonomous workers MVP, depth-1). The caller's own pane id
/// is NO LONGER an arg — the tool layer auto-fills it from `$AGENT_TEAMS_PANE_ID`
/// (supervisor-injected at spawn, the established `memory.rs`/`task.rs` pattern), so the
/// minimal call is `team_delegate{goal}` and an agent can no longer typo its own id into a
/// silent `UNKNOWN_WORKSPACE`. `max_workers` (default 3) is clamped app-side to the fairness
/// budget (`cap-1`); `depth` (default 1) is rejected app-side if >1 (no recursion in the MVP).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DelegateArgs {
    /// The goal the invisible workers should autonomously pursue.
    pub goal: String,
    /// Number of invisible PTY workers to spawn (optional, default 3). Clamped
    /// app-side to `min(this, max_concurrent-1, 3)` so a human slot is always reserved.
    #[serde(default)]
    pub max_workers: Option<u32>,
    /// Delegation depth (optional, default 1). The MVP rejects depth>1 (no recursion).
    #[serde(default)]
    pub depth: Option<u32>,
}

/// Args for `team_synthesize` (06-05 fan-in). The run dir is REQUIRED (the sidecar has
/// no notion of "the current run"); `goal` is optional context for the consolidation.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SynthesizeArgs {
    /// Absolute path to the Bridge run directory — the folder holding `manifest.json`
    /// (the authoritative dispatched-id set) and each dispatched pane's `<id>.md` report.
    /// Fan-in reads EXACTLY the manifest's ids; `final.md` is written into this dir.
    pub dir: String,
    /// The shared goal the panes worked toward (frames the consolidation, anti-injection
    /// guarded app-side). Optional — a neutral default is used when omitted/empty.
    #[serde(default)]
    pub goal: Option<String>,
}

/// Acknowledgement a Context Router tool returns. Object-rooted (MCP `outputSchema`
/// discipline) and carries the OPTIONAL typed [`SocketData`] payload — the
/// `team_orchestrate{dispatch:false}` preview mapping or the `team_broadcast`
/// `{sent,skipped}` result. `data` is `null` for ops that only ack (handoff, a
/// dispatched orchestrate still returns its `{sent,skipped}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct RouterAck {
    /// `true` iff the app applied the op.
    pub ok: bool,
    /// Human-readable detail echoed from the app (never secret-bearing).
    pub detail: String,
    /// The typed payload (preview mapping / broadcast result), or `null`.
    pub data: Option<SocketData>,
}

/// Map the app's [`socket::SocketResponse`] (or a transport failure) into a
/// [`RouterAck`] / [`MutationError`], PRESERVING the structured `data` payload. Pure
/// → unit-testable. Same code-mapping as [`map_reply`]; the only addition is that an
/// `ok` reply carries its `data` through to the host (the preview mapping / fan-out
/// result), and a non-`OK` reply is still a structured [`MutationError::Rejected`] —
/// never a silent vanish.
pub fn map_router_reply(
    reply: Result<socket::SocketResponse, PhaseBError>,
) -> Result<RouterAck, MutationError> {
    match reply {
        Err(_) => Err(MutationError::AppNotRunning),
        Ok(resp) if resp.ok => Ok(RouterAck { ok: true, detail: resp.detail, data: resp.data }),
        Ok(resp) => Err(MutationError::Rejected(resp.code)),
    }
}

/// `team_orchestrate` (06-03). Dials [`SocketRequest::Orchestrate`]`{goal,dispatch,
/// target_workspace}` — the app runs the EXISTING synthesizer; `dispatch:false` returns
/// the mapping (preview, D23), `dispatch:true` fans it out. `target_workspace` (B4) scopes
/// the fan-out to one workspace's panes; the app refuses (`BAD_REQUEST`) when it is omitted
/// AND >1 workspace is live. The sidecar adds NO synthesis. This op needs the LONG read
/// window (the app runs headless claude up to 120s), so it dials via the per-op SSOT timeout.
pub fn team_orchestrate(socket_path: &Path, args: OrchestrateArgs) -> Result<RouterAck, MutationError> {
    let req = SocketRequest::Orchestrate {
        goal: args.goal,
        dispatch: args.dispatch,
        target_workspace: args.target_workspace,
    };
    map_router_reply(socket::dial_op(socket_path, &req))
}

/// `team_broadcast` (06-03). Dials [`SocketRequest::Broadcast`]`{text}`; the app
/// sends it to every live pane through the gate and returns `{sent,skipped}`. Model
/// A: the operator's text verbatim — no queue read, no "y"/"yes" branch.
pub fn team_broadcast(socket_path: &Path, args: BroadcastArgs) -> Result<RouterAck, MutationError> {
    let req = SocketRequest::Broadcast { text: args.text };
    map_router_reply(socket::dial_op(socket_path, &req))
}

/// `team_handoff` (06-03). Dials [`SocketRequest::Handoff`]`{from,to,instruction}`;
/// the app composes ONE single-line message and relays it to `to` through the gate.
/// ONE hop — no multi-turn loop.
pub fn team_handoff(socket_path: &Path, args: HandoffArgs) -> Result<RouterAck, MutationError> {
    let req = SocketRequest::Handoff { from: args.from, to: args.to, instruction: args.instruction };
    map_router_reply(socket::dial_op(socket_path, &req))
}

/// `team_synthesize` (06-05 fan-in). Dials [`SocketRequest::Synthesize`]`{dir,goal}`; the
/// app reads the run dir's manifest + per-pane reports, runs the EXISTING in-app
/// synthesizer (no second copy) into `final.md`, and returns the path + the per-pane
/// `verify_dispatched` verdicts in [`SocketData::Synthesis`]. WRAPS headless claude → the
/// LONG read window (`dial_op` resolves it via the per-op SSOT timeout). `goal` defaults
/// to empty (the app substitutes a neutral consolidation objective).
pub fn team_synthesize(socket_path: &Path, args: SynthesizeArgs) -> Result<RouterAck, MutationError> {
    let req = SocketRequest::Synthesize { dir: args.dir, goal: args.goal.unwrap_or_default() };
    map_router_reply(socket::dial_op(socket_path, &req))
}

/// `team_delegate` (autonomous workers MVP). Dials [`SocketRequest::Delegate`]
/// `{parent_id,goal,max_workers,depth}`; the app's `socket_delegate` controller spawns
/// invisible PTY workers, fans their results in, and writes ONE line back to
/// `parent_id` — the socket reply is a FAST ack carrying `{run_id,workers}` (the real
/// work runs detached app-side), so this dials via the per-op timeout like the other
/// router ops. App-side double-gated: `allow_mutations` AND `autonomy_ceiling>=1`;
/// depth>1 ⇒ DEPTH_EXCEEDED. Defaults: `max_workers`=3, `depth`=1. `parent_id` is now
/// resolved by the tool layer (`$AGENT_TEAMS_PANE_ID`) and passed in, not carried on args.
pub fn team_delegate(
    socket_path: &Path,
    parent_id: String,
    args: DelegateArgs,
) -> Result<RouterAck, MutationError> {
    let req = SocketRequest::Delegate {
        parent_id,
        goal: args.goal,
        max_workers: args.max_workers.unwrap_or(agent_teams_core::DELEGATE_MAX_WORKERS),
        depth: args.depth.unwrap_or(1),
    };
    map_router_reply(socket::dial_op(socket_path, &req))
}

/// The Phase-B mutation tool names — the surface the future `#[tool_router]` will
/// register once IPC + auth land. Listed so the shape is reviewable while unwired.
pub const MUTATION_TOOLS: &[&str] = &["team_send_input", "team_focus_workspace"];

/// The autonomous-workers tool name (registered alongside the mutation/router tools
/// under `phase-b-mutations`, gated by `allow_mutations` + `autonomy_ceiling`).
pub const DELEGATE_TOOLS: &[&str] = &["team_delegate"];

/// The 06-03 Context Router tool names (registered alongside the mutation tools
/// under `phase-b-mutations`). Listed so the gated surface is reviewable.
pub const CONTEXT_ROUTER_TOOLS: &[&str] =
    &["team_orchestrate", "team_broadcast", "team_handoff", "team_synthesize"];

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
    fn mutation_error_message_covers_every_arm() {
        use MutationError::*;
        // Each SPECIFIC arm yields a distinctive substring the generic
        // "rejected by the app: {code}" fallback never contains — so an arm
        // reorder/drop or a constant drift that fell through to the generic arm
        // is caught (the existing test only checks AppNotRunning + MUTATIONS_DISABLED).
        assert!(mutation_error_message(&AppNotRunning).contains("not running"));
        assert!(mutation_error_message(&Rejected(response_code::DEAD_PANE.to_string())).contains("no longer alive"));
        assert!(mutation_error_message(&Rejected(response_code::UNKNOWN_WORKSPACE.to_string())).contains("no such workspace"));
        assert!(mutation_error_message(&Rejected(response_code::MUTATIONS_DISABLED.to_string())).contains("mutations are off"));
        assert!(mutation_error_message(&Rejected(response_code::FORBIDDEN.to_string())).contains("euid"));
        // an UNRECOGNIZED code falls through to the generic arm (echoing the code).
        let g = mutation_error_message(&Rejected("WAT_UNKNOWN".to_string()));
        assert!(g.contains("rejected by the app") && g.contains("WAT_UNKNOWN"));
        // Incomplete carries its &'static str verbatim.
        assert!(mutation_error_message(&Incomplete("scaffolded")).contains("scaffolded"));
    }

    #[test]
    fn tool_surface_and_codes_are_stable() {
        assert_eq!(MUTATION_TOOLS, &["team_send_input", "team_focus_workspace"]);
        assert_eq!(APP_NOT_RUNNING, "APP_NOT_RUNNING");
    }

    // ───────────────── 06-03 Context Router tool plumbing ───────────────────────

    #[test]
    fn context_router_tool_surface_is_stable() {
        assert_eq!(
            CONTEXT_ROUTER_TOOLS,
            &["team_orchestrate", "team_broadcast", "team_handoff", "team_synthesize"]
        );
    }

    #[test]
    fn map_router_reply_preserves_data_payload_and_distinguishes_outcomes() {
        use super::socket::SocketResponse;
        use agent_teams_core::{DispatchEntry, SocketData};

        // ok + Mapping payload (the dispatch:false preview) flows through to the host.
        let resp = SocketResponse::ok("preview").with_data(SocketData::Mapping {
            tasks: vec![DispatchEntry { id: "a".into(), task: "do A".into() }],
        });
        let ack = map_router_reply(Ok(resp)).expect("ok reply");
        assert!(ack.ok);
        match ack.data.expect("mapping payload preserved") {
            SocketData::Mapping { tasks } => assert_eq!(tasks[0].id, "a"),
            other => panic!("expected Mapping, got {other:?}"),
        }
        // ok + Broadcast payload preserved.
        let resp = SocketResponse::ok("broadcast")
            .with_data(SocketData::Broadcast { sent: vec!["a".into()], skipped: vec!["d".into()] });
        let ack = map_router_reply(Ok(resp)).expect("ok reply");
        assert!(matches!(ack.data, Some(SocketData::Broadcast { .. })));
        // non-OK reply ⇒ Rejected (NOT a silent vanish), carrying the code.
        assert_eq!(
            map_router_reply(Ok(SocketResponse::err(response_code::DEAD_PANE, "dead"))),
            Err(MutationError::Rejected(response_code::DEAD_PANE.to_string()))
        );
        // transport failure ⇒ AppNotRunning.
        assert_eq!(
            map_router_reply(Err(PhaseBError::Incomplete("x"))),
            Err(MutationError::AppNotRunning)
        );
        // a payload-less ok reply ⇒ data is None (handoff acks this way).
        let ack = map_router_reply(Ok(SocketResponse::ok("handoff delivered"))).unwrap();
        assert!(ack.data.is_none());
    }

    #[test]
    fn router_dials_to_absent_socket_map_to_app_not_running() {
        // No app ⇒ connect refused ⇒ structured APP_NOT_RUNNING for all three tools,
        // never a panic and never a silent success.
        let nope = std::env::temp_dir().join("agent-teams-router-DEFINITELY-ABSENT.sock");
        let _ = std::fs::remove_file(&nope);
        assert_eq!(
            team_orchestrate(
                &nope,
                OrchestrateArgs { goal: "g".into(), dispatch: false, target_workspace: None }
            ),
            Err(MutationError::AppNotRunning)
        );
        assert_eq!(
            team_broadcast(&nope, BroadcastArgs { text: "hi".into() }),
            Err(MutationError::AppNotRunning)
        );
        assert_eq!(
            team_handoff(
                &nope,
                HandoffArgs { from: "a".into(), to: "b".into(), instruction: "go".into() }
            ),
            Err(MutationError::AppNotRunning)
        );
    }

    #[test]
    fn orchestrate_dispatch_arg_defaults_false_preview_first() {
        // The preview-first invariant at the args boundary: an MCP client that omits
        // `dispatch` must get the SAFE preview (false), never a blind fan-out.
        let args: OrchestrateArgs = serde_json::from_str(r#"{"goal":"ship it"}"#).unwrap();
        assert!(!args.dispatch, "dispatch must default to false (preview-first)");
        assert!(args.target_workspace.is_none(), "target_workspace defaults to None (unscoped)");
        let args: OrchestrateArgs =
            serde_json::from_str(r#"{"goal":"ship it","dispatch":true}"#).unwrap();
        assert!(args.dispatch);
        // B4: target_workspace round-trips when supplied (scopes the fan-out).
        let args: OrchestrateArgs =
            serde_json::from_str(r#"{"goal":"ship it","target_workspace":"ws76101x0"}"#).unwrap();
        assert_eq!(args.target_workspace.as_deref(), Some("ws76101x0"));
    }
}
