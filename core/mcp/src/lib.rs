//! Agent Teams — core queue projection (MCP Phase A).
//!
//! A **read-only**, serde-able view of the cross-harness state adapter, sized to
//! be the single home for the wire `QueueRow` (PRD §14 / `.paul/analysis/
//! context-router-mcp.md`). The MCP sidecar (`agent-teams-mcp`) and — in a later
//! phase — the Tauri app's `list_queue` are meant to be thin callers of the
//! functions here.
//!
//! ## What this crate is, and what it deliberately is *not*
//!
//! * **Ranking stays single-source.** [`compute_queue`] calls
//!   [`state_adapter::watch::current_states`], which calls the one canonical
//!   [`state_adapter::rank`]. There is no second comparator here.
//! * **The projection is corrected here.** The shared [`QueueRow`] emits the
//!   spec wire form `turn_end` / `rate_limit` (matching the `adapter` binary,
//!   `core/state-adapter/src/bin/adapter.rs:151-159`) and carries `since`.
//!   The app's own `compute_queue` (`app/src-tauri/src/lib.rs:359`) still emits
//!   the off-spec `turnend` / `ratelimit` and lacks `since`; this scaffold does
//!   **not** edit that file, so two projections coexist until the future rewire
//!   makes `lib.rs` import from here. See the bridge note for this lane.
//! * **`state-adapter` stays zero-dep.** serde lives here, not there.
//!
//! ## App-down vs app-up reads (FR-7)
//!
//! [`compute_queue`] takes an optional `live` set. The MCP read path runs
//! app-independently off `events.jsonl`, so by default (`live = None`) it returns
//! *every* discovered workspace — an honest superset that may include stale
//! workspaces from prior runs. When a future phase teaches the sidecar the live
//! set (app `workspace.json` + IPC), pass `Some(&live)` to reproduce the in-app
//! queue exactly. This mirrors the app's `compute_queue(state_root, live)` shape
//! so the eventual extraction is a drop-in.

use serde::Serialize;
use state_adapter::watch::{current_states, discover};
use state_adapter::{AgentState, Harness, State, WaitingReason};
use std::collections::HashSet;
use std::path::Path;

/// One row of the ranked "who needs me" queue, in wire form.
///
/// `reason` is `None` (JSON `null`) when there is no waiting reason; otherwise
/// one of `approval` / `question` / `turn_end` / `rate_limit` (the corrected,
/// underscore wire form). `since` is unix-millis when the state began and drives
/// the wait-time tie-break.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct QueueRow {
    pub id: String,
    pub harness: String,
    pub state: String,
    pub reason: Option<String>,
    pub needs_human: bool,
    pub since: u64,
}

/// `Harness` → wire string (`adapter.rs:134-139`).
fn harness_str(h: Harness) -> &'static str {
    match h {
        Harness::Claude => "claude",
        Harness::Cursor => "cursor",
    }
}

/// `State` → wire string (`adapter.rs:141-149`).
fn state_str(s: State) -> &'static str {
    match s {
        State::Idle => "idle",
        State::Working => "working",
        State::Waiting => "waiting",
        State::Done => "done",
        State::Error => "error",
    }
}

/// `WaitingReason` → corrected wire string (`adapter.rs:151-159`). `None` here
/// becomes JSON `null`, not the table's `"-"` placeholder.
fn reason_str(r: Option<WaitingReason>) -> Option<&'static str> {
    match r {
        Some(WaitingReason::Approval) => Some("approval"),
        Some(WaitingReason::Question) => Some("question"),
        Some(WaitingReason::TurnEnd) => Some("turn_end"),
        Some(WaitingReason::RateLimit) => Some("rate_limit"),
        None => None,
    }
}

/// Project one normalized `(id, harness, AgentState)` triple into a [`QueueRow`].
fn project(id: String, harness: Harness, st: AgentState) -> QueueRow {
    QueueRow {
        id,
        harness: harness_str(harness).to_string(),
        state: state_str(st.state).to_string(),
        reason: reason_str(st.waiting_reason).map(str::to_string),
        needs_human: st.needs_human,
        since: st.since,
    }
}

/// The ranked queue across all workspaces under `state_dir`, in wire form.
///
/// Ranking is the canonical single-source [`state_adapter::rank`] (via
/// [`current_states`]); this only projects + optionally filters. When `live` is
/// `Some`, only workspaces whose id is in the set are kept (app-up exact match);
/// when `None`, every discovered workspace is returned (app-down superset, FR-7).
/// Filtering after ranking is order-preserving — `rank` is stable.
pub fn compute_queue(state_dir: &Path, live: Option<&HashSet<String>>) -> Vec<QueueRow> {
    current_states(&discover(state_dir))
        .into_iter()
        .filter(|(id, _, _)| live.map_or(true, |set| set.contains(id)))
        .map(|(id, h, st)| project(id, h, st))
        .collect()
}

/// Discovered workspace ids under `state_dir`, sorted. Read-only directory scan;
/// does not parse events. Empty when `state_dir` is missing/unreadable.
pub fn list_workspaces(state_dir: &Path) -> Vec<String> {
    let mut ids: Vec<String> = discover(state_dir).into_iter().map(|w| w.id).collect();
    ids.sort();
    ids
}

/// The [`QueueRow`] for a single workspace id, or `None` if it has no current
/// state (missing/empty `events.jsonl`) or is unknown.
pub fn get_workspace(state_dir: &Path, id: &str) -> Option<QueueRow> {
    compute_queue(state_dir, None)
        .into_iter()
        .find(|row| row.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// A unique scratch state dir, cleaned at drop. No `notify`/serde needed —
    /// we write the same fixed JSONL shape `state-writer.sh` emits.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("at-mcp-{}-{}", tag, std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
        /// Write `<state>/<id>/events.jsonl` with a single event line.
        fn workspace(&self, id: &str, line: &str) {
            let wsdir = self.0.join(id);
            fs::create_dir_all(&wsdir).unwrap();
            fs::write(wsdir.join("events.jsonl"), format!("{line}\n")).unwrap();
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn projects_corrected_wire_strings_and_since() {
        let s = Scratch::new("wire");
        // claude PermissionRequest → waiting/approval/needs_human, since = ts.
        s.workspace(
            "blocked",
            r#"{"harness":"claude","event":"PermissionRequest","ts":1000}"#,
        );
        let rows = compute_queue(s.path(), None);
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.id, "blocked");
        assert_eq!(r.harness, "claude");
        assert_eq!(r.state, "waiting");
        assert_eq!(r.reason.as_deref(), Some("approval"));
        assert!(r.needs_human);
        assert_eq!(r.since, 1000);
    }

    #[test]
    fn turn_end_uses_underscore_form_not_the_lib_bug() {
        let s = Scratch::new("turnend");
        // cursor stop → done/turn_end (the wire form, NOT `turnend`).
        s.workspace("finished", r#"{"harness":"cursor","event":"stop","ts":2000}"#);
        let row = get_workspace(s.path(), "finished").expect("row");
        assert_eq!(row.state, "done");
        assert_eq!(row.reason.as_deref(), Some("turn_end"));
        assert!(!row.needs_human);
    }

    #[test]
    fn ranks_needs_human_first_via_single_source_rank() {
        let s = Scratch::new("rank");
        s.workspace("idle", r#"{"harness":"cursor","event":"stop","ts":500}"#);
        s.workspace(
            "needsme",
            r#"{"harness":"claude","event":"PermissionRequest","ts":900}"#,
        );
        let rows = compute_queue(s.path(), None);
        assert_eq!(rows.len(), 2);
        // needs_human ranks first regardless of insertion / dir order.
        assert_eq!(rows[0].id, "needsme");
        assert!(rows[0].needs_human);
        assert!(!rows[1].needs_human);
    }

    #[test]
    fn live_filter_drops_stale_workspaces() {
        let s = Scratch::new("live");
        s.workspace("alive", r#"{"harness":"claude","event":"SessionStart","ts":1}"#);
        s.workspace("stale", r#"{"harness":"claude","event":"SessionStart","ts":2}"#);
        let live: HashSet<String> = ["alive".to_string()].into_iter().collect();
        let rows = compute_queue(s.path(), Some(&live));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "alive");
    }

    #[test]
    fn list_workspaces_is_sorted_and_get_unknown_is_none() {
        let s = Scratch::new("list");
        s.workspace("bbb", r#"{"harness":"claude","event":"SessionStart","ts":1}"#);
        s.workspace("aaa", r#"{"harness":"claude","event":"SessionStart","ts":1}"#);
        assert_eq!(list_workspaces(s.path()), vec!["aaa", "bbb"]);
        assert!(get_workspace(s.path(), "nope").is_none());
    }
}
