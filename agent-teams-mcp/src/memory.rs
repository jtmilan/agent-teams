//! Phase 10 / Mem-1 (10-03): the BridgeMemory note tools, wired into the sidecar
//! **inert-first** (a SEPARATE `memory_tool_router` merged in `new()` only under
//! `#[cfg(feature = "memory-notes")]`, mirroring the verified Phase-B pattern) and
//! **ungated** (pure file I/O over `core/memory`, the `runs.jsonl` posture — these
//! NEVER call `read_mcp_config().allow_mutations`; memory is OFF the PTY/Model-A
//! mutation axis, so the right controls are containment/limits/provenance, not the
//! `allow_mutations` gate — D57).
//!
//! ## Security (D57 — these tools become pane-reachable when the feature ships, 2b)
//! Ungated ≠ unprotected. This layer is the tool boundary for a NEW pane-write
//! attack surface, so it:
//! - **path-contains** caller ids — `get/update/delete_memory` reject any id failing
//!   `agent_teams_memory::valid_note_id` with a structured `invalid_params` error
//!   (defense-in-depth: `core/memory` ALSO guards, but the tool returns a clean
//!   rejection instead of a silent null that would mask the attempt);
//! - **stamps provenance** — `create/update_memory` read `$AGENT_TEAMS_PANE_ID` and
//!   pass it as the `writer` ARG (the tool layer reads env; `core/memory` stays
//!   HERMETIC — it never reads env, preserving 10-01's testability contract);
//! - inherits the byte/count write caps `core/memory` enforces (oversize → error).
//!
//! The whole module is compiled only under the `memory-notes` feature.

use std::path::PathBuf;

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router, ErrorData};
use serde::{Deserialize, Serialize};

use agent_teams_memory::{
    backlinks, build_graph, create_note, delete_note, get_note, list_notes, memory_root, repo_dir,
    repo_key_for, search_notes, suggest, update_note, valid_note_id, MemoryGraph, Note, NotePatch,
    Suggestion,
};

use crate::TeamServer;

// ── object-rooted result wrappers (MCP outputSchema requires a root object) ──
#[derive(Serialize, schemars::JsonSchema)]
struct NoteResult {
    /// The note, or null if absent/unknown.
    note: Option<Note>,
}
#[derive(Serialize, schemars::JsonSchema)]
struct MemoriesResult {
    memories: Vec<Note>,
}
#[derive(Serialize, schemars::JsonSchema)]
struct BacklinksResult {
    backlinks: Vec<Note>,
}
#[derive(Serialize, schemars::JsonSchema)]
struct SuggestionsResult {
    suggestions: Vec<Suggestion>,
}
#[derive(Serialize, schemars::JsonSchema)]
struct DeleteResult {
    deleted: bool,
}

// ── args ──
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct CreateMemoryArgs {
    title: String,
    body: String,
    #[serde(default)]
    tags: Vec<String>,
    /// Outbound links, BY NOTE-ID.
    #[serde(default)]
    links: Vec<String>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SearchMemoriesArgs {
    query: String,
    limit: Option<u32>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct FindBacklinksArgs {
    /// A note id; returns notes that link TO it.
    target: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SuggestConnectionsArgs {
    target: String,
    limit: Option<u32>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct GetMemoryArgs {
    id: String,
}
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
struct ListMemoriesArgs {}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct UpdateMemoryArgs {
    id: String,
    title: Option<String>,
    body: Option<String>,
    tags: Option<Vec<String>>,
    links: Option<Vec<String>>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DeleteMemoryArgs {
    id: String,
}

fn default_limit(limit: Option<u32>) -> usize {
    limit.unwrap_or(20).min(500) as usize
}

/// The CALLER pane id for provenance, from `$AGENT_TEAMS_PANE_ID` (supervisor-set at
/// spawn, NOT agent-controlled). `None` when unset — `core/memory` then stores no
/// origin/last_writer. This is the ONLY place env is read; `core/memory` stays
/// hermetic (it takes the writer as an ARG).
fn writer_id() -> Option<String> {
    std::env::var("AGENT_TEAMS_PANE_ID")
        .ok()
        .filter(|s| !s.is_empty())
}

/// Map an invalid (traversal / non-minted) caller id to a structured rejection so a
/// pane gets a clear error instead of a silent null that would mask the attempt.
/// `core/memory` ALSO guards (the actual containment fix); this is the clean tool-layer
/// message (defense-in-depth).
fn reject_bad_id() -> ErrorData {
    ErrorData::invalid_params("invalid note id".to_string(), None)
}

impl TeamServer {
    /// Resolve the per-repo notes dir: `<state_root>/../<name>-memory/<repo-key>`.
    /// repo-key = `$AGENT_TEAMS_MEMORY_REPO_KEY` (explicit override) else the FNV-1a
    /// of the launch cwd (so each project gets its own notes subdir).
    fn memory_dir(&self) -> Result<PathBuf, ErrorData> {
        let root = memory_root(&self.state_dir).ok_or_else(|| {
            ErrorData::internal_error(
                "no parent for the state dir — cannot resolve the memory root".to_string(),
                None,
            )
        })?;
        let key = std::env::var("AGENT_TEAMS_MEMORY_REPO_KEY").unwrap_or_else(|_| {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            repo_key_for(&cwd)
        });
        Ok(repo_dir(&root, &key))
    }
}

#[tool_router(router = memory_tool_router, vis = "pub(crate)")]
impl TeamServer {
    #[tool(
        name = "create_memory",
        description = "Create a durable note (pain #3: context loss). Ungated local \
            file I/O — never touches a PTY/agent state. Server-mints the id. links are \
            BY NOTE-ID. Returns the stored note."
    )]
    async fn create_memory(
        &self,
        Parameters(a): Parameters<CreateMemoryArgs>,
    ) -> Result<Json<NoteResult>, ErrorData> {
        let dir = self.memory_dir()?;
        let note = create_note(&dir, a.title, a.body, a.tags, a.links, writer_id())
            .map_err(|e| ErrorData::invalid_params(format!("create_memory: {e}"), None))?;
        Ok(Json(NoteResult { note: Some(note) }))
    }

    #[tool(
        name = "search_memories",
        description = "Case-insensitive token search over note title+body+tags, ranked \
            by match count and capped by limit (default 20). Read-only."
    )]
    async fn search_memories(
        &self,
        Parameters(a): Parameters<SearchMemoriesArgs>,
    ) -> Result<Json<MemoriesResult>, ErrorData> {
        let dir = self.memory_dir()?;
        let all = list_notes(&dir);
        Ok(Json(MemoriesResult {
            memories: search_notes(&all, &a.query, default_limit(a.limit)),
        }))
    }

    #[tool(
        name = "find_backlinks",
        description = "Notes that link TO the given note id (DERIVED, never stored). \
            Read-only."
    )]
    async fn find_backlinks(
        &self,
        Parameters(a): Parameters<FindBacklinksArgs>,
    ) -> Result<Json<BacklinksResult>, ErrorData> {
        let dir = self.memory_dir()?;
        let all = list_notes(&dir);
        Ok(Json(BacklinksResult {
            backlinks: backlinks(&all, &a.target),
        }))
    }

    #[tool(
        name = "suggest_connections",
        description = "Zero-dep relatedness for a note id: shared tags + shared link \
            targets + title/body term overlap, ranked. No embeddings. Read-only."
    )]
    async fn suggest_connections(
        &self,
        Parameters(a): Parameters<SuggestConnectionsArgs>,
    ) -> Result<Json<SuggestionsResult>, ErrorData> {
        let dir = self.memory_dir()?;
        let all = list_notes(&dir);
        Ok(Json(SuggestionsResult {
            suggestions: suggest(&all, &a.target, default_limit(a.limit)),
        }))
    }

    #[tool(
        name = "get_memory",
        description = "Read one note by id, or null. Read-only."
    )]
    async fn get_memory(
        &self,
        Parameters(a): Parameters<GetMemoryArgs>,
    ) -> Result<Json<NoteResult>, ErrorData> {
        if !valid_note_id(&a.id) {
            return Err(reject_bad_id());
        }
        let dir = self.memory_dir()?;
        Ok(Json(NoteResult {
            note: get_note(&dir, &a.id),
        }))
    }

    #[tool(
        name = "list_memories",
        description = "All notes in this repo's store, sorted by created_at. Read-only."
    )]
    async fn list_memories(
        &self,
        Parameters(_a): Parameters<ListMemoriesArgs>,
    ) -> Result<Json<MemoriesResult>, ErrorData> {
        let dir = self.memory_dir()?;
        Ok(Json(MemoriesResult {
            memories: list_notes(&dir),
        }))
    }

    #[tool(
        name = "update_memory",
        description = "Patch a note (last-writer-wins atomic write); null fields are \
            unchanged. Returns the updated note, or null if the id is unknown."
    )]
    async fn update_memory(
        &self,
        Parameters(a): Parameters<UpdateMemoryArgs>,
    ) -> Result<Json<NoteResult>, ErrorData> {
        if !valid_note_id(&a.id) {
            return Err(reject_bad_id());
        }
        let dir = self.memory_dir()?;
        let patch = NotePatch {
            title: a.title,
            body: a.body,
            tags: a.tags,
            links: a.links,
        };
        let note = update_note(&dir, &a.id, patch, writer_id())
            .map_err(|e| ErrorData::invalid_params(format!("update_memory: {e}"), None))?;
        Ok(Json(NoteResult { note }))
    }

    #[tool(
        name = "delete_memory",
        description = "Atomically delete a note by id. Returns {deleted:true} if it \
            existed, false otherwise."
    )]
    async fn delete_memory(
        &self,
        Parameters(a): Parameters<DeleteMemoryArgs>,
    ) -> Result<Json<DeleteResult>, ErrorData> {
        if !valid_note_id(&a.id) {
            return Err(reject_bad_id());
        }
        let dir = self.memory_dir()?;
        let deleted = delete_note(&dir, &a.id)
            .map_err(|e| ErrorData::internal_error(format!("delete_memory: {e}"), None))?;
        Ok(Json(DeleteResult { deleted }))
    }

    #[tool(
        name = "get_memory_graph",
        description = "Phase 11 / Mem-2: the memory graph as {nodes, edges} — a pure \
            read-only PROJECTION over the notes (owns no durable file). Edges are \
            'link' (hard, author-made from a note's links) or 'suggested' (soft, \
            heuristic). Read-only; works whether or not the app is running."
    )]
    async fn get_memory_graph(
        &self,
        Parameters(_a): Parameters<ListMemoriesArgs>,
    ) -> Result<Json<MemoryGraph>, ErrorData> {
        let dir = self.memory_dir()?;
        Ok(Json(build_graph(&list_notes(&dir))))
    }
}
