//! events.jsonl reader + workspace discovery (Plan 01-01, Task 4).
//!
//! Reads the latest event line per workspace, normalises it, and returns the
//! ranked "who needs me" list. std-only: a minimal field extractor parses our
//! own fixed JSONL shape (written by `state-writer.sh`), so no serde/notify
//! dependency — the crate stays offline-buildable. The CLI ([`bin/adapter`])
//! polls these functions; Phase 02 can swap polling for the `notify` crate.

use crate::{normalize, rank, AgentState, Decision, Harness, RawEvent};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Workspace {
    pub id: String,
    pub events_path: PathBuf,
}

/// Find workspaces under a state dir: each `<state_dir>/<id>/events.jsonl`.
pub fn discover(state_dir: &Path) -> Vec<Workspace> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(state_dir) {
        for entry in rd.flatten() {
            let dir = entry.path();
            let events = dir.join("events.jsonl");
            if events.exists() {
                if let Some(id) = dir.file_name().and_then(|s| s.to_str()) {
                    out.push(Workspace {
                        id: id.to_string(),
                        events_path: events,
                    });
                }
            }
        }
    }
    out
}

fn last_nonempty_line(path: &Path) -> Option<String> {
    let body = fs::read_to_string(path).ok()?;
    body.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.to_string())
}

/// Extract a string field `"key":"value"` from one of our JSONL lines.
fn str_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\":\"");
    let start = line.find(&pat)? + pat.len();
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Extract a numeric field `"key":123`.
fn num_field(line: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{key}\":");
    let start = line.find(&pat)? + pat.len();
    let rest = &line[start..];
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Parse the latest event for a workspace → (harness, normalized state).
pub fn latest(ws: &Workspace) -> Option<(Harness, AgentState)> {
    let line = last_nonempty_line(&ws.events_path)?;
    let harness = match str_field(&line, "harness")? {
        "claude" => Harness::Claude,
        "cursor" => Harness::Cursor,
        _ => return None,
    };
    let event = str_field(&line, "event")?.to_string();
    let decision = match str_field(&line, "decision") {
        Some("allow") => Some(Decision::Allow),
        Some("defer") => Some(Decision::Defer),
        _ => None,
    };
    let at = num_field(&line, "ts").unwrap_or(0);
    Some((
        harness,
        normalize(&RawEvent {
            harness,
            event,
            decision,
            at,
        }),
    ))
}

/// Current ranked states across all workspaces: `(id, harness, state)`, ordered
/// by the "who needs me" comparator (AC-4).
pub fn current_states(workspaces: &[Workspace]) -> Vec<(String, Harness, AgentState)> {
    let items: Vec<((String, Harness), AgentState)> = workspaces
        .iter()
        .filter_map(|w| latest(w).map(|(h, s)| ((w.id.clone(), h), s)))
        .collect();
    rank(&items)
        .into_iter()
        .map(|((id, h), s)| (id, h, s))
        .collect()
}
