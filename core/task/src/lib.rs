//! Persisted **Task** model — the first durable, human-owned product entity in
//! Agent Teams (option-b plan-item #1; `.paul/phases/09-surfaces/09-01-PLAN.md`
//! Task 1 / AC-1 / AC-4 prerequisite half).
//!
//! # Why this crate exists
//! Everything durable in the product today is either (a) ephemeral frontend
//! `localStorage` (`at_workspaces`), wiped freely by the user, or (b)
//! machine-owned adapter state under `state_root`, **deliberately wiped on every
//! startup** (D7). There is no persisted product entity with a *human-owned*
//! lifecycle. A real kanban board — drag a card from "Backlog" to "Doing" and
//! have it stick across restarts — needs exactly that. That is the [`Task`].
//!
//! # Durability contract (load-bearing)
//! Tasks live in a JSONL file that is a **SIBLING of `state_root`**
//! (`<state_root>/../<name>-tasks.jsonl`), exactly like `runs.jsonl` /
//! `agent-teams-live.json`. This is the ONLY way the data survives the D7
//! startup wipe of `state_root`. See [`tasks_path`].
//!
//! # Store semantics — mutable, NOT append-only
//! Unlike `runs.jsonl` (an append-only event log), the task store is **mutable**:
//! a human changes a Task's `column`/`order` in place. The writer is therefore a
//! full-file rewrite ([`write_tasks`]), never an append — appending would
//! duplicate ids. [`upsert_task`] is the mutation primitive the future Tauri CRUD
//! commands (`create` / `update-column` / `reorder` / `delete`) call.
//!
//! # Seams — what a Task is NOT
//! - **Task ≠ pane.** Panes are ephemeral frontend `localStorage`
//!   (`at_workspaces`). A pane is a live process a Task *may* point at via the
//!   OPTIONAL [`Task::workspace_id`] / [`Task::pane_id`] — correlation, not
//!   ownership. Closing a pane must NOT delete its Task; the Task outlives the
//!   session (the whole point of persistence). This crate has no
//!   supervisor/adapter dependency and knows nothing of pane lifecycle.
//! - **Task ≠ RunRecord.** `runs.jsonl` is an append-only event log of
//!   `RunRecord{id,harness,enqueued_at,…}`. A Task's OPTIONAL [`Task::run_id`]
//!   JOINS to a `RunRecord.id` for "what happened on this task" — but a Task is
//!   NOT folded into `runs.jsonl`. Separate file, separate semantics (mutable
//!   full-rewrite vs append-only).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The human-owned workflow stage of a [`Task`] — the kanban column.
///
/// Distinct from the *state-machine* columns of the alt-view board (those derive
/// from the adapter `State` and are machine-owned / auto-placed; these are set by
/// a human dragging a card and **persist across restarts**).
///
/// The wire form is lowercase (`backlog` / `doing` / `review` / `done`) and is a
/// stable on-disk contract — see the `column_wire_form_is_stable` test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    Backlog,
    Doing,
    Review,
    Done,
}

/// A persisted Task — one JSONL line in the sibling-of-`state_root` task store.
///
/// `order` is **signed** (`i64`) so an in-column reorder can nudge a card up or
/// down without risking unsigned underflow. This crate does **not** mint `id`s —
/// callers supply a stable, app-owned id (mirroring how `RunRecord.id` is
/// caller-supplied). `created_at` / `updated_at` are unix ms.
///
/// The three link fields are OPTIONAL correlation, not ownership (see the
/// crate-level seams): `workspace_id` / `pane_id` point at a live pane the Task is
/// bound to (if any), and `run_id` JOINS to `runs.jsonl` `RunRecord.id`. A Task
/// can be pure backlog with all three `None` and no agent yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub column: Column,
    pub order: i64,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

/// The task-store path: `<state_root>/../<name>-tasks.jsonl` (a **SIBLING** of
/// `state_root`, where `<name>` is `state_root`'s own dir name). `None` when
/// `state_root` has no parent.
///
/// This synthesizes two existing conventions: it mirrors
/// `agent_teams_core::registry_path`'s parametrized `parent().map(join)` mechanic
/// (so a test can inject a tempdir) AND `default_runs_path`'s filename derivation
/// (`<name>-…jsonl`) — but, unlike `default_runs_path`, it takes `state_root` as
/// an argument rather than reading `$HOME`, so it never touches the real home dir
/// and the restart test stays hermetic.
pub fn tasks_path(state_root: &Path) -> Option<PathBuf> {
    let name = state_root
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "agent-teams".to_string());
    state_root
        .parent()
        .map(|p| p.join(format!("{name}-tasks.jsonl")))
}

/// Read all tasks from `path` (tolerant: skips blank / unparseable lines).
/// Returns an empty `Vec` if the file is absent or unreadable. Mirrors the
/// `read_runs` reader contract.
pub fn read_tasks(path: &Path) -> Vec<Task> {
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<Task>(l).ok())
        .collect()
}

/// Write the **whole** task set to `path`, one JSON object per line, TRUNCATING
/// any existing file.
///
/// This is a full-file rewrite — **never** an append — because tasks are mutable
/// (a reorder / column change rewrites the record in place; appending would
/// duplicate ids). A pathological serialize failure falls back to a blank line,
/// which the tolerant [`read_tasks`] skips, rather than poisoning the file.
pub fn write_tasks(path: &Path, tasks: &[Task]) -> std::io::Result<()> {
    let mut body = String::with_capacity(tasks.len() * 128);
    for t in tasks {
        body.push_str(&serde_json::to_string(t).unwrap_or_default());
        body.push('\n');
    }
    std::fs::write(path, body)
}

/// Insert-or-update one task: read the current set, replace the entry with the
/// same `id` (or push it if new), then rewrite the whole file.
///
/// This is the mutation primitive the future Tauri `update-column` / `reorder` /
/// `create` commands call. Because it rewrites (never appends), an upsert of an
/// existing id leaves **exactly one** record for that id.
pub fn upsert_task(path: &Path, task: &Task) -> std::io::Result<()> {
    let mut tasks = read_tasks(path);
    match tasks.iter_mut().find(|t| t.id == task.id) {
        Some(existing) => *existing = task.clone(),
        None => tasks.push(task.clone()),
    }
    write_tasks(path, &tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A unique scratch dir tree, cleaned on Drop. `state` is NESTED under `root`
    /// (`<root>/state`) precisely so the task store — a SIBLING of `state`
    /// (`<root>/state-tasks.jsonl`) — lands at `root` level, OUTSIDE `state`.
    /// That lets `survives_state_root_wipe` `remove_dir_all(&state)` (the D7 wipe)
    /// without taking the sibling file with it. Mirrors core/mcp's `Scratch`
    /// pattern — no `tempfile` crate dep.
    struct Scratch {
        root: PathBuf,
        state: PathBuf,
    }
    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().join(format!("at-task-{}-{}", tag, std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let state = root.join("state");
            fs::create_dir_all(&state).unwrap();
            Scratch { root, state }
        }
        /// The `state_root` handed to [`tasks_path`] (its sibling is the store).
        fn state_root(&self) -> &Path {
            &self.state
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn sample(id: &str, column: Column, order: i64) -> Task {
        Task {
            id: id.to_string(),
            title: format!("task {id}"),
            column,
            order,
            created_at: 1_000,
            updated_at: 1_000,
            workspace_id: None,
            pane_id: None,
            run_id: None,
        }
    }

    /// 1. Round-trip a mixed Vec (mixed columns/orders, one all-links-Some, one
    ///    all-None) through write → read and assert it is unchanged.
    #[test]
    fn round_trip_write_read() {
        let s = Scratch::new("roundtrip");
        let path = tasks_path(s.state_root()).unwrap();
        let tasks = vec![
            Task {
                workspace_id: Some("ws1".into()),
                pane_id: Some("ws1-p0".into()),
                run_id: Some("run-abc".into()),
                ..sample("a", Column::Doing, 10)
            },
            sample("b", Column::Backlog, -5), // pure backlog, all links None
            sample("c", Column::Review, 0),
            sample("d", Column::Done, 99),
        ];
        write_tasks(&path, &tasks).unwrap();
        assert_eq!(read_tasks(&path), tasks);
    }

    /// 2. THE CRITICAL ONE — the store is a sibling of `state_root`, so wiping
    ///    `state_root` (the D7 startup wipe) must leave it intact and unchanged.
    #[test]
    fn survives_state_root_wipe() {
        let s = Scratch::new("wipe");
        let state_root = s.state_root().to_path_buf();
        let path = tasks_path(&state_root).unwrap();
        let tasks = vec![sample("keep", Column::Doing, 1)];
        write_tasks(&path, &tasks).unwrap();

        fs::remove_dir_all(&state_root).unwrap(); // simulate the D7 startup wipe
        assert!(!state_root.exists(), "state_root wipe did not happen");
        assert!(path.exists(), "task store must survive the state_root wipe");
        assert_eq!(
            read_tasks(&path),
            tasks,
            "task store must be unchanged after the wipe"
        );
    }

    /// 3. An upsert of an existing id REWRITES in place — it does not append a
    ///    duplicate. Write Backlog, upsert same id to Doing, assert exactly one
    ///    record and column == Doing (proves full-rewrite, not append).
    #[test]
    fn mutate_column_rewrites_not_appends() {
        let s = Scratch::new("mutate");
        let path = tasks_path(s.state_root()).unwrap();
        upsert_task(&path, &sample("x", Column::Backlog, 0)).unwrap();
        upsert_task(&path, &sample("x", Column::Doing, 0)).unwrap();

        let back = read_tasks(&path);
        assert_eq!(back.len(), 1, "upsert must rewrite, not append a duplicate id");
        assert_eq!(back[0].column, Column::Doing, "column must reflect the mutation");
    }

    /// 4. The path is a sibling of `state_root`; no parent → `None`
    ///    (mirrors `registry_path`).
    #[test]
    fn tasks_path_is_sibling_of_state_root() {
        assert_eq!(
            tasks_path(Path::new("/var/app/agent-teams")),
            Some(PathBuf::from("/var/app/agent-teams-tasks.jsonl"))
        );
        assert_eq!(tasks_path(Path::new("/")), None);
    }

    /// 5. The `Column` wire form is the stable lowercase contract.
    #[test]
    fn column_wire_form_is_stable() {
        for (col, wire) in [
            (Column::Backlog, "backlog"),
            (Column::Doing, "doing"),
            (Column::Review, "review"),
            (Column::Done, "done"),
        ] {
            assert_eq!(serde_json::to_string(&col).unwrap(), format!("\"{wire}\""));
            let back: Column = serde_json::from_str(&format!("\"{wire}\"")).unwrap();
            assert_eq!(back, col);
        }
    }
}
