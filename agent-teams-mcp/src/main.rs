//! `agent-teams-mcp` — read-only MCP sidecar over the Agent Teams state adapter
//! (PRD §14 Phase A; `.paul/analysis/context-router-mcp.md`).
//!
//! **Pitch:** expose *your* team state to *your* MCP clients (Cursor / Claude
//! Code / Codex) — not BridgeMind interop. **Phase A is read-only and stdio
//! only.** Three tools + read-only resources project the ranked "who needs me"
//! queue, the workspace list, and a single workspace's state.
//!
//! Mutations, the Unix-domain socket to the running app, loopback HTTP, and auth
//! are **Phase B** and are intentionally absent here. The read path is
//! app-independent: it reads `events.jsonl` straight off disk via
//! [`agent_teams_core`], so it works whether or not the Tauri app is running
//! (FR-7: app-down returns an honest superset of discovered workspaces).
//!
//! State dir resolution mirrors the `adapter` binary: `$AGENT_TEAMS_STATE_DIR`,
//! else `~/Library/Application Support/agent-teams`.

use std::path::PathBuf;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{
    AnnotateAble, ListResourcesResult, PaginatedRequestParams, RawResource,
    ReadResourceRequestParams, ReadResourceResult, ResourceContents, ServerCapabilities, ServerInfo,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::stdio;
use rmcp::{tool, tool_handler, tool_router, ErrorData, ServerHandler, ServiceExt};
use serde::{Deserialize, Serialize};

use agent_teams_core::{compute_queue, get_workspace, list_workspaces, QueueRow};

/// Read-only MCP server. Holds the resolved state dir + the macro-generated
/// tool router. `Clone` is cheap (a `PathBuf` + an `Arc`-backed router).
#[derive(Clone)]
struct TeamServer {
    state_dir: PathBuf,
    // Read by the `#[tool_handler]`-generated dispatch; the dead-code lint can't
    // see through the macro + derived `Clone`, hence the allow.
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

/// URI of the read-only queue resource.
const QUEUE_URI: &str = "team://queue";
/// URI of the read-only workspace-list resource.
const WORKSPACES_URI: &str = "team://workspaces";

/// Arguments for [`TeamServer::get_workspace`].
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct GetWorkspaceArgs {
    /// The workspace id (the directory name under the state dir).
    id: String,
}

// Tool outputs must be object-rooted (MCP requires `outputSchema` root type
// `object`), so each tool returns a named wrapper rather than a bare array /
// `serde_json::Value` (whose schema has no root `type`). The wrappers reuse the
// single shared [`QueueRow`] — no duplicated row shape.

/// Output of `team_get_queue`.
#[derive(Serialize, schemars::JsonSchema)]
struct QueueResult {
    /// Ranked queue rows, "who needs me" first.
    queue: Vec<QueueRow>,
}

/// Output of `list_workspaces`.
#[derive(Serialize, schemars::JsonSchema)]
struct WorkspacesResult {
    /// Discovered workspace ids, sorted.
    workspaces: Vec<String>,
}

/// Output of `get_workspace`.
#[derive(Serialize, schemars::JsonSchema)]
struct WorkspaceResult {
    /// The row, or `null` if the workspace has no current state / is unknown.
    workspace: Option<QueueRow>,
}

#[tool_router]
impl TeamServer {
    fn new(state_dir: PathBuf) -> Self {
        Self {
            state_dir,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        name = "team_get_queue",
        description = "The ranked 'who needs me' queue across all workspaces: \
            agents needing a human (approval/question) first, then turn_end > \
            rate_limit, tie-broken by longest wait. Each row: \
            {id, harness, state, reason, needs_human, since}. Read-only; reflects \
            on-disk events and works whether or not the app is running."
    )]
    async fn team_get_queue(&self) -> Result<Json<QueueResult>, ErrorData> {
        Ok(Json(QueueResult {
            queue: compute_queue(&self.state_dir, None),
        }))
    }

    #[tool(
        name = "list_workspaces",
        description = "List discovered workspace ids (sorted). A workspace is any \
            directory under the state dir that has an events.jsonl. Read-only."
    )]
    async fn list_workspaces(&self) -> Result<Json<WorkspacesResult>, ErrorData> {
        Ok(Json(WorkspacesResult {
            workspaces: list_workspaces(&self.state_dir),
        }))
    }

    #[tool(
        name = "get_workspace",
        description = "Current ranked-queue row for a single workspace id, or null \
            if it has no current state / is unknown. Read-only."
    )]
    async fn get_workspace(
        &self,
        Parameters(GetWorkspaceArgs { id }): Parameters<GetWorkspaceArgs>,
    ) -> Result<Json<WorkspaceResult>, ErrorData> {
        Ok(Json(WorkspaceResult {
            workspace: get_workspace(&self.state_dir, &id),
        }))
    }
}

#[tool_handler]
impl ServerHandler for TeamServer {
    fn get_info(&self) -> ServerInfo {
        // `ServerInfo` is `#[non_exhaustive]` — start from default, then set the
        // fields we care about (advertise both tools and resources).
        let mut info = ServerInfo::default();
        info.capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .build();
        info.instructions = Some(
            "Read-only Agent Teams state. Tools: team_get_queue, list_workspaces, \
             get_workspace. Resources: team://queue (ranked queue), team://workspaces \
             (id list), team://workspace/{id} (one row). Phase A: no mutations."
                .to_string(),
        );
        info
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let resources = vec![
            RawResource::new(QUEUE_URI, "queue")
                .with_description("The ranked 'who needs me' queue (JSON array of rows).")
                .with_mime_type("application/json")
                .no_annotation(),
            RawResource::new(WORKSPACES_URI, "workspaces")
                .with_description("Discovered workspace ids (sorted JSON array).")
                .with_mime_type("application/json")
                .no_annotation(),
        ];
        Ok(ListResourcesResult {
            resources,
            next_cursor: None,
            meta: None,
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResult, ErrorData> {
        let uri = request.uri.as_str();
        let json = if uri == QUEUE_URI {
            serde_json::to_string_pretty(&compute_queue(&self.state_dir, None))
        } else if uri == WORKSPACES_URI {
            serde_json::to_string_pretty(&list_workspaces(&self.state_dir))
        } else if let Some(id) = uri.strip_prefix("team://workspace/") {
            serde_json::to_string_pretty(&get_workspace(&self.state_dir, id))
        } else {
            return Err(ErrorData::resource_not_found(
                format!("unknown resource uri: {uri}"),
                None,
            ));
        }
        .map_err(|e| ErrorData::internal_error(format!("serialize resource: {e}"), None))?;

        // Set the mime type explicitly so it agrees with `list_resources`
        // (`ResourceContents::text` would default to a bare "text").
        Ok(ReadResourceResult::new(vec![
            ResourceContents::TextResourceContents {
                uri: request.uri,
                mime_type: Some("application/json".to_string()),
                text: json,
                meta: None,
            },
        ]))
    }
}

/// `$AGENT_TEAMS_STATE_DIR`, else `~/Library/Application Support/agent-teams`
/// (mirrors `core/state-adapter/src/bin/adapter.rs`).
fn default_state_dir() -> PathBuf {
    if let Ok(d) = std::env::var("AGENT_TEAMS_STATE_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/agent-teams")
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let server = TeamServer::new(default_state_dir());
    // Serve MCP over stdio (stdin/stdout). Logs MUST go to stderr — stdout is
    // the protocol channel.
    let service = server.serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
