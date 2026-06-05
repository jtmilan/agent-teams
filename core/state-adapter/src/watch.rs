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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Harness;

    /// Write `body` as a workspace's events.jsonl in a unique temp dir; return the
    /// Workspace. Zero-dep (temp_dir convention, like tests/inject.rs).
    fn ws_with(tag: &str, body: &str) -> Workspace {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("at-watch-{tag}-{nonce}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let events = dir.join("events.jsonl");
        fs::write(&events, body).unwrap();
        Workspace { id: tag.to_string(), events_path: events }
    }

    #[test]
    fn str_field_extracts_present_and_none_for_absent() {
        let line = r#"{"harness":"claude","event":"PermissionRequest","decision":"na","ts":1000}"#;
        assert_eq!(str_field(line, "harness"), Some("claude"));
        assert_eq!(str_field(line, "event"), Some("PermissionRequest"));
        // the writer DEFAULTS decision="na"; it is neither allow nor defer → maps to None.
        assert_eq!(str_field(line, "decision"), Some("na"));
        assert_eq!(str_field(line, "missing"), None);
        // torn: opening quote present but no closing quote → None.
        assert_eq!(str_field(r#"{"harness":"cla"#, "harness"), None);
    }

    #[test]
    fn num_field_parses_digits_and_none_otherwise() {
        let line = r#"{"event":"stop","ts":1234,"x":"y"}"#;
        assert_eq!(num_field(line, "ts"), Some(1234));
        assert_eq!(num_field(line, "absent"), None);
        // a non-numeric value yields a zero-length digit slice → parse fails → None.
        assert_eq!(num_field(r#"{"ts":"NaN"}"#, "ts"), None);
    }

    #[test]
    fn last_nonempty_line_returns_last_skipping_blanks() {
        let ws = ws_with("lastline", "first\n\nsecond\n\n  \n");
        assert_eq!(last_nonempty_line(&ws.events_path), Some("second".to_string()));
        let empty = ws_with("emptyfile", "\n  \n\n");
        assert_eq!(last_nonempty_line(&empty.events_path), None);
    }

    #[test]
    fn latest_parses_valid_harness_and_drops_malformed() {
        assert!(matches!(
            latest(&ws_with("c", r#"{"harness":"claude","event":"PermissionRequest","ts":1}"#)),
            Some((Harness::Claude, _))
        ));
        assert!(matches!(
            latest(&ws_with("u", r#"{"harness":"cursor","event":"stop","ts":2}"#)),
            Some((Harness::Cursor, _))
        ));
        // unknown harness, missing harness, missing event, torn line → all None.
        assert!(latest(&ws_with("x", r#"{"harness":"codex","event":"stop","ts":3}"#)).is_none());
        assert!(latest(&ws_with("nh", r#"{"event":"stop","ts":4}"#)).is_none());
        assert!(latest(&ws_with("ne", r#"{"harness":"claude","ts":5}"#)).is_none());
        assert!(latest(&ws_with("torn", r#"{"harness":"cla"#)).is_none());
    }

    #[test]
    fn latest_uses_the_last_event_line() {
        // older cursor line, newest claude line → the newest (claude) is read.
        let ws = ws_with(
            "multi",
            "{\"harness\":\"cursor\",\"event\":\"stop\",\"ts\":1}\n\
             {\"harness\":\"claude\",\"event\":\"PermissionRequest\",\"ts\":2}\n",
        );
        assert!(matches!(latest(&ws), Some((Harness::Claude, _))));
    }

    #[test]
    fn current_states_drops_workspace_with_malformed_latest() {
        // one valid, one whose newest line has no harness → silently dropped (the
        // documented divergence: discover lists it, current_states omits it).
        let good = ws_with("good", r#"{"harness":"claude","event":"PermissionRequest","ts":1}"#);
        let bad = ws_with("bad", r#"{ torn / no harness field"#);
        let rows = current_states(&[good, bad]);
        assert_eq!(rows.len(), 1, "malformed-latest workspace is dropped");
        assert_eq!(rows[0].0, "good");
    }
}
