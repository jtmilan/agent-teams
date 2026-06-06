//! Phase 14 / item 4b (14-02): the **task_\*** MCP write tools, wired into the
//! sidecar **inert-first** (a SEPARATE `task_tool_router` merged in `new()` only
//! under `#[cfg(feature = "task-tools")]`, mirroring the verified memory-notes /
//! Phase-B router pattern) and **ungated** (pure file I/O over `core/task`, the
//! `runs.jsonl` / memory-notes posture — these NEVER call
//! `read_mcp_config().allow_mutations`; the task store is OFF the PTY / Model-A
//! mutation axis, so the right controls are provenance / append-integrity /
//! validate-then-append, not the `allow_mutations` gate — D57).
//!
//! ## What a pane agent can do here
//! - `task_list` / `task_get` (READ) — the board, each row folded with its
//!   `current_lifecycle` from the append-only transition log.
//! - `task_create {title}` (WRITE) — server-mints an id, seats the operator-owned
//!   `title` in the mutable store, and APPENDS the genesis `Created` transition.
//! - `task_transition {id, to}` (WRITE) — advances ITS task along the legal
//!   lifecycle graph; an illegal edge is REJECTED over the wire (nothing appended).
//!
//! ## Security (D57 — these tools become pane-reachable when the feature ships)
//! Ungated ≠ unprotected. This layer is the tool boundary for the NEW pane-write
//! task surface (threat-model `.paul/analysis/bridgeswarm-agent-write-threat-model.md`),
//! so it bakes in:
//! - **(C2) server-minted ids** — `task_create` mints `task_<ms>_<pid>_<ctr>`
//!   (mirror `core/memory::mint_id`); the agent NEVER supplies the id. The id is a
//!   logical key, never a filesystem path (the log file path is derived solely from
//!   `state_root`), so a `../`-laden id supplied to `task_transition` selects no file
//!   and escapes nothing — inert by construction (no `valid_note_id`-style allowlist
//!   is needed, unlike memory's path-derived ids).
//! - **(C2) immutable, server-set provenance** — every transition stamps an [`Actor`]
//!   read from `$AGENT_TEAMS_PANE_ID` (supervisor-set at spawn, NOT an agent tool
//!   arg) as `Actor::Pane { workspace_id }`; `core/task` stays HERMETIC (it takes the
//!   actor as an arg, never reads env). Unset env ⇒ a stable `unknown` sentinel so the
//!   line is still attributable.
//! - **(C4/C5) writes go through `core/task::transition`** — validate-then-append:
//!   `valid_transition(from, to)` is checked FIRST; an illegal edge returns a
//!   structured error and appends NOTHING. The append-only log IS the audit trail.
//!   Even the genesis `Created` routes through `transition` (never a raw
//!   `append_transition`), so no path bypasses `valid_transition`.
//! - **(AC7)** there is NO `status` / `state` field on `Task`, and the transition
//!   Args reject any unknown field (`deny_unknown_fields`) — a client cannot smuggle
//!   a `status` key that would mint a second SSOT (`rank()` stays the sole machine
//!   agent-state authority; the lifecycle machine is orthogonal workflow state).
//!
//! ## Concurrency honesty (the one residual hazard, surfaced not hidden)
//! The agent-writable LIFECYCLE channel is the append-only log — concurrency-safe by
//! construction (single-line `O_APPEND`, no read-modify-write). `task_create` ALSO
//! seats the operator-owned `title` via `upsert_task`, a full-file rewrite of the
//! mutable store. That introduces an MCP writer to the mutable file the threat-model
//! marks single-app-writer (R7 / C4): two concurrent `task_create`s can lose a
//! mutable-record (the title), though every lifecycle transition stays log-safe. The
//! mutable-store hardening (C4 atomic per-record writes) is the threat-model's
//! separate gate; this slice keeps `title` in its existing home because it has none
//! else, and documents the residual race rather than shipping it silently.
//!
//! The whole module is compiled only under the `task-tools` feature.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router, ErrorData};
use serde::{Deserialize, Serialize};

use agent_teams_task::{
    current_lifecycle, read_tasks, read_transitions, tasks_log_path, tasks_path, transition,
    upsert_task, Actor, Column, Lifecycle, Task, Transition,
};

use crate::TeamServer;

/// A monotonic per-process counter so two id mints within the same millisecond
/// never collide (mirrors `core/memory`'s `ID_COUNTER`).
static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// unix-ms wall clock (the ONLY clock read in this module; `core/task` is
/// clock-free and takes `at` as an arg, preserving its testability contract).
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Server-mint a task id: `task_<unix_ms>_<pid>_<counter>` (mirror
/// `core/memory::mint_id`). NEVER caller-supplied — the agent cannot smuggle a
/// path-like id, and the id is a logical key (no file path is ever derived from it).
fn mint_id() -> String {
    let c = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("task_{}_{}_{}", now_ms(), std::process::id(), c)
}

/// The provenance actor for an agent transition: `Actor::Pane { workspace_id }`
/// read from `$AGENT_TEAMS_PANE_ID` (supervisor-set at spawn, NOT an agent tool
/// arg — C2). Unset / empty ⇒ a stable `"unknown"` sentinel so the log line stays
/// attributable (the `Transition.by` field is non-optional by design — every write
/// carries a who). This is the ONLY place env is read; `core/task` stays hermetic.
///
/// NOTE: the spawn-set pane id is a forgeable HINT, not attestation (same caveat as
/// `core/memory` provenance) — a consumer must not treat it as authenticated.
fn pane_actor() -> Actor {
    actor_from(
        std::env::var("AGENT_TEAMS_PANE_ID")
            .ok()
            .filter(|s| !s.is_empty()),
    )
}

/// The PURE core of [`pane_actor`] (no env read) — maps an optional pane id to the
/// provenance [`Actor`]. Split out so it is unit-testable without touching the
/// process-global env var (an env-mutating test would race other tests).
fn actor_from(pane_id: Option<String>) -> Actor {
    Actor::Pane {
        workspace_id: pane_id.unwrap_or_else(|| "unknown".to_string()),
    }
}

// ── object-rooted result wrappers (MCP outputSchema requires a root object) ──

/// A task as seen over the wire: the mutable record's fields + the lifecycle folded
/// from the append-only log.
///
/// This is a LOCAL view type — `core/task::Task` is serde-only (no `schemars` dep,
/// by its load-bearing dependency discipline), so we cannot embed it in a
/// `JsonSchema`-deriving wrapper. We project the fields and render the enums to their
/// stable lowercase wire strings (`column` / `lifecycle`).
#[derive(Serialize, schemars::JsonSchema)]
struct TaskView {
    /// Server-minted task id (logical key).
    id: String,
    title: String,
    /// Operator-owned kanban column wire form (`backlog`/`doing`/`review`/`done`).
    column: String,
    order: i64,
    created_at: u64,
    updated_at: u64,
    /// The agent-writable lifecycle stage folded from the transition log
    /// (`created`/`assigned`/`doing`/`review`/`done`). Orthogonal to `column` (AC7).
    lifecycle: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pane_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    run_id: Option<String>,
}

impl TaskView {
    /// Build a view by folding the task's lifecycle out of the (already-read) log.
    fn from_task(t: &Task, log: &[Transition]) -> Self {
        TaskView {
            id: t.id.clone(),
            title: t.title.clone(),
            column: column_wire(t.column),
            order: t.order,
            created_at: t.created_at,
            updated_at: t.updated_at,
            lifecycle: current_lifecycle(log, &t.id).to_string(),
            workspace_id: t.workspace_id.clone(),
            pane_id: t.pane_id.clone(),
            run_id: t.run_id.clone(),
        }
    }
}

/// The stable lowercase wire token for a `Column` (mirrors the crate's serde form;
/// kept local so we don't add a `Display` to the wave-0 crate from this slice).
fn column_wire(c: Column) -> String {
    match c {
        Column::Backlog => "backlog",
        Column::Doing => "doing",
        Column::Review => "review",
        Column::Done => "done",
    }
    .to_string()
}

#[derive(Serialize, schemars::JsonSchema)]
struct TasksResult {
    tasks: Vec<TaskView>,
}
#[derive(Serialize, schemars::JsonSchema)]
struct TaskResult {
    /// The task, or null if the id is unknown.
    task: Option<TaskView>,
}
#[derive(Serialize, schemars::JsonSchema)]
struct CreateTaskResult {
    /// The server-minted id of the new task.
    id: String,
}
#[derive(Serialize, schemars::JsonSchema)]
struct TransitionResult {
    ok: bool,
    /// The task's lifecycle wire form AFTER the transition.
    lifecycle: String,
}

// ── args ──

#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ListTasksArgs {}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetTaskArgs {
    id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct CreateTaskArgs {
    title: String,
}

/// `task_transition` args. `deny_unknown_fields` is load-bearing for AC7: a client
/// CANNOT smuggle a `status` / `state` key (there is no such field; an extra field
/// is a hard deserialize error, not silently ignored). The agent moves the
/// orthogonal `lifecycle`, never a `rank()`-derived machine status.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct TransitionTaskArgs {
    id: String,
    /// The target lifecycle stage: `assigned` / `doing` / `review` / `done`
    /// (`created` is the genesis only). An illegal edge from the current stage is
    /// rejected with a structured error and nothing is appended.
    to: String,
}

impl TeamServer {
    /// The mutable store path + the append-only transition log path (both siblings
    /// of `state_root`, via the wave-0 `tasks_path` / `tasks_log_path` derivations).
    /// Errors if `state_root` has no parent (cannot site the siblings).
    fn task_paths(&self) -> Result<(PathBuf, PathBuf), ErrorData> {
        let store = tasks_path(&self.state_dir);
        let log = tasks_log_path(&self.state_dir);
        match (store, log) {
            (Some(store), Some(log)) => Ok((store, log)),
            _ => Err(ErrorData::internal_error(
                "no parent for the state dir — cannot resolve the task store / log paths"
                    .to_string(),
                None,
            )),
        }
    }
}

#[tool_router(router = task_tool_router, vis = "pub(crate)")]
impl TeamServer {
    #[tool(
        name = "task_list",
        description = "List all tasks on the board, each with its current lifecycle \
            stage folded from the append-only transition log. Read-only; works \
            whether or not the app is running. Fields per task: \
            {id, title, column, order, created_at, updated_at, lifecycle, \
            workspace_id?, pane_id?, run_id?}."
    )]
    async fn task_list(
        &self,
        Parameters(_a): Parameters<ListTasksArgs>,
    ) -> Result<Json<TasksResult>, ErrorData> {
        let (store, log_path) = self.task_paths()?;
        let log = read_transitions(&log_path);
        let tasks = read_tasks(&store)
            .iter()
            .map(|t| TaskView::from_task(t, &log))
            .collect();
        Ok(Json(TasksResult { tasks }))
    }

    #[tool(
        name = "task_get",
        description = "Read one task by id (with its current lifecycle folded from the \
            transition log), or null if the id is unknown. Read-only."
    )]
    async fn task_get(
        &self,
        Parameters(a): Parameters<GetTaskArgs>,
    ) -> Result<Json<TaskResult>, ErrorData> {
        let (store, log_path) = self.task_paths()?;
        let log = read_transitions(&log_path);
        let task = read_tasks(&store)
            .iter()
            .find(|t| t.id == a.id)
            .map(|t| TaskView::from_task(t, &log));
        Ok(Json(TaskResult { task }))
    }

    #[tool(
        name = "task_create",
        description = "Create a task. The server MINTS the id (never caller-supplied) \
            and seats the operator-owned title in the mutable store (column=backlog), \
            then APPENDS the genesis `created` transition to the append-only log \
            (Actor::Pane from $AGENT_TEAMS_PANE_ID). Ungated local file I/O — no PTY, \
            no agent state, no allow_mutations gate. Returns {id}."
    )]
    async fn task_create(
        &self,
        Parameters(a): Parameters<CreateTaskArgs>,
    ) -> Result<Json<CreateTaskResult>, ErrorData> {
        let (store, log_path) = self.task_paths()?;
        let id = mint_id();
        let at = now_ms();

        // (1) Seat the operator-owned title in the mutable store. (Concurrency
        //     honesty: this is a full-file rewrite — the C4/R7 residual race; the
        //     lifecycle channel below is the log-safe one.)
        let task = Task {
            id: id.clone(),
            title: a.title,
            column: Column::Backlog,
            order: 0,
            created_at: at,
            updated_at: at,
            workspace_id: None,
            pane_id: None,
            run_id: None,
        };
        upsert_task(&store, &task)
            .map_err(|e| ErrorData::internal_error(format!("task_create (store): {e}"), None))?;

        // (2) Append the GENESIS transition through `transition()` (NEVER a raw
        //     append) — `from=None`, `to=Created`, validated then appended (C5).
        transition(&log_path, &id, None, Lifecycle::Created, pane_actor(), at)
            .map_err(|e| ErrorData::internal_error(format!("task_create (log): {e}"), None))?;

        Ok(Json(CreateTaskResult { id }))
    }

    #[tool(
        name = "task_transition",
        description = "Advance a task's lifecycle along the legal graph \
            (created→{assigned,doing}; assigned→doing; doing→{review,done}; \
            review→{doing,done}; done is terminal). Resolves the current stage from \
            the log, validates the edge, then APPENDS one transition line \
            (Actor::Pane from $AGENT_TEAMS_PANE_ID). An ILLEGAL edge is REJECTED \
            (structured error, nothing appended). There is NO status/state field — \
            an unknown arg key is rejected (the lifecycle is orthogonal to rank()'s \
            machine agent-state). Returns {ok, lifecycle}."
    )]
    async fn task_transition(
        &self,
        Parameters(a): Parameters<TransitionTaskArgs>,
    ) -> Result<Json<TransitionResult>, ErrorData> {
        let to: Lifecycle = a
            .to
            .parse()
            .map_err(|e: String| ErrorData::invalid_params(e, None))?;
        let (_store, log_path) = self.task_paths()?;

        // Resolve `from` = current lifecycle (fold the log); `transition()` does the
        // validate-then-append (C5).
        let log = read_transitions(&log_path);
        // Existence guard (review T4/phantom): an unknown id folds to `Created`, so
        // WITHOUT this a pane could transition a never-created id (phantom log line) or
        // garbage. Require a real genesis for this id before appending. (Cross-pane
        // transition of an EXISTING task is the wider T4 ownership case — deferred to the
        // scope-pinning env in the enablement slice; this kills the phantom subset.)
        if !log.iter().any(|t| t.task_id == a.id) {
            return Err(ErrorData::invalid_params(
                format!("task_transition: unknown task id {:?} (no genesis)", a.id),
                None,
            ));
        }
        let from = current_lifecycle(&log, &a.id);

        transition(&log_path, &a.id, Some(from), to, pane_actor(), now_ms()).map_err(|e| {
            // An illegal edge is an InvalidData error from `core/task` — surface it
            // as a structured `invalid_params` rejection over the wire (nothing was
            // appended; the log is unchanged).
            ErrorData::invalid_params(format!("task_transition: {e}"), None)
        })?;

        Ok(Json(TransitionResult {
            ok: true,
            lifecycle: to.to_string(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Server-minted ids carry the `task_` prefix and are UNIQUE per call (the
    /// counter increments) — an agent never supplies the id (C2).
    #[test]
    fn mint_id_is_prefixed_and_unique() {
        let a = mint_id();
        let b = mint_id();
        assert!(a.starts_with("task_"), "id must be `task_<...>`: {a}");
        assert!(b.starts_with("task_"), "id must be `task_<...>`: {b}");
        assert_ne!(a, b, "two mints in the same ms must differ (counter increments)");
        // No path separators / traversal in a minted id (it is a logical key).
        assert!(!a.contains('/') && !a.contains(".."), "minted id is path-free: {a}");
    }

    /// `actor_from` (the pure core of `pane_actor`) maps the spawn-set pane id to
    /// `Actor::Pane{workspace_id}` (C2 provenance), and falls back to a stable
    /// `unknown` sentinel when unset — `Transition.by` is non-optional, so every
    /// write stays attributable. Pure: no env read, so it can't race other tests.
    #[test]
    fn actor_from_stamps_pane_provenance_with_unknown_fallback() {
        assert_eq!(
            actor_from(Some("ws-7".to_string())),
            Actor::Pane { workspace_id: "ws-7".to_string() },
            "a set pane id becomes Actor::Pane{{workspace_id}}"
        );
        assert_eq!(
            actor_from(None),
            Actor::Pane { workspace_id: "unknown".to_string() },
            "an unset pane id falls back to the `unknown` sentinel"
        );
    }

    /// The illegal-edge rejection the tools rely on, asserted at this crate's layer
    /// (core/task owns the canonical graph test; this pins the contract the tool
    /// boundary depends on — illegal edge ⇒ error, log unchanged; C4/C5). The tool
    /// methods are `async` + need a live router, so we exercise the underlying
    /// `transition()` directly with the SAME `from = current_lifecycle(log,..)`
    /// resolution `task_transition` uses.
    #[test]
    fn illegal_edge_is_rejected_and_appends_nothing() {
        let dir = std::env::temp_dir().join(format!(
            "at-mcp-task-test-{}-{}",
            std::process::id(),
            mint_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let log_path = dir.join("tasks-log.jsonl");

        // Genesis Created (legal), via the same path task_create uses.
        transition(&log_path, "t1", None, Lifecycle::Created, actor_from(Some("w".into())), 1)
            .expect("genesis Created is legal");
        assert_eq!(read_transitions(&log_path).len(), 1);

        // task_transition resolves `from` by folding the log, then calls transition().
        let from = current_lifecycle(&read_transitions(&log_path), "t1");
        assert_eq!(from, Lifecycle::Created);

        // Created→Done is ILLEGAL — must error and append nothing.
        let err = transition(
            &log_path,
            "t1",
            Some(from),
            Lifecycle::Done,
            actor_from(Some("w".into())),
            2,
        )
        .expect_err("Created→Done must be rejected");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert_eq!(
            read_transitions(&log_path).len(),
            1,
            "an illegal edge must append NOTHING (log unchanged)"
        );

        // A legal edge (Created→Doing) appends exactly one line.
        let from = current_lifecycle(&read_transitions(&log_path), "t1");
        transition(&log_path, "t1", Some(from), Lifecycle::Doing, actor_from(None), 3)
            .expect("Created→Doing is legal");
        let log = read_transitions(&log_path);
        assert_eq!(log.len(), 2);
        assert_eq!(current_lifecycle(&log, "t1"), Lifecycle::Doing);

        let _ = std::fs::remove_dir_all(&dir);
        // Touch `Path` import so the test file stays warning-free if refactored.
        let _: &Path = log_path.as_path();
    }
}
