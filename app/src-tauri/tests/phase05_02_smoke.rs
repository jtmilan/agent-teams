use std::fs;
use std::path::PathBuf;

fn app_source(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

#[test]
fn ac1_dispatch_mints_a_run_directory_before_fanout() {
    let js = app_source("../src/main.js");

    assert!(
        js.contains(r#"invoke("bridge_new_run", { repo, label: bridgeRunLabel() })"#),
        "dispatchBridge must mint a run directory before sending pane work"
    );
    assert!(
        js.contains("write your COMPLETE result as Markdown")
            && js.contains("bridgeRunDir + '/' + d.id"),
        "each dispatched pane must receive an exact per-pane result path"
    );
    // 07-01: authoritative dispatched-id manifest + structured pane-report instruction
    assert!(
        js.contains(r#"invoke("bridge_write_manifest""#),
        "dispatch must write the authoritative dispatched-id manifest (P2-B)"
    );
    assert!(
        js.contains("## CONTRACT") && js.contains("## UNVERIFIED"),
        "the pane-report instruction must require the structured verification sections (P2-A)"
    );
}

#[test]
fn ac2_dispatched_run_survives_bridge_modal_close() {
    let js = app_source("../src/main.js");

    assert!(
        js.contains(r#"localStorage.setItem("at_bridge_run""#),
        "fan-in run metadata must be persisted while agents are working"
    );
    assert!(
        js.contains("function restoreBridgeRun()") && js.contains(r#"localStorage.getItem("at_bridge_run")"#),
        "Bridge reopen must restore an in-flight run"
    );
    assert!(
        js.contains(r#"localStorage.removeItem("at_bridge_run")"#),
        "completed synthesis must clear stale run metadata"
    );
}

#[test]
fn p4_scheduler_admit_event_does_not_silently_drop_missing_pending_record() {
    let js = app_source("../src/main.js");

    // P4 found a fan-in risk in the scheduler UI lane: if the webview reloads
    // while the backend still holds pending work, `workspace-admitted` can arrive
    // after the transient frontend `pending` map is empty. Once that UI exists,
    // this guard requires a recovery path instead of a bare early return.
    if !js.contains("function admitPending") {
        return;
    }

    assert!(
        js.contains(r#"tauriEvent.listen("workspace-admitted""#)
            || js.contains(r#".listen("workspace-admitted""#),
        "scheduler UI must listen for backend admission events"
    );
    // Scope the silent-drop check to the admitPending function body only — an unrelated
    // `if (!rec) return;` guard elsewhere (e.g. the split-resize divider code) would
    // otherwise false-positive against the whole-file `js`.
    let admit_start = js
        .find("function admitPending")
        .expect("admitPending function must exist");
    let admit_rest = &js[admit_start..];
    // slice to the next top-level function boundary (or end of file)
    let admit_body = match admit_rest[1..].find("\nfunction ") {
        Some(off) => &admit_rest[..off + 1],
        None => admit_rest,
    };
    assert!(
        !admit_body.contains("if (!rec) return;"),
        "admitPending must recover or refresh when pending[id] is missing, not silently drop the admitted live pane"
    );
    assert!(
        js.contains("ensureSession(id)") || js.contains("list_workspaces") || js.contains("restore"),
        "missing pending[id] should still attach or refresh the now-live workspace"
    );
}

#[test]
fn ac3_fanin_reads_agent_markdown_and_writes_final_markdown() {
    let rs = app_source("src/lib.rs");

    assert!(
        rs.contains("fn bridge_synthesize") && rs.contains(r#"extension().and_then(|x| x.to_str()) == Some("md")"#),
        "bridge_synthesize must read markdown agent outputs"
    );
    assert!(
        rs.contains(r#"file_name().and_then(|x| x.to_str()) != Some("final.md")"#),
        "bridge_synthesize must not feed a previous final.md back into synthesis"
    );
    // 07-06 / D57: the hardcoded `final.md` write was replaced by the verdict-gated
    // `route_synthesis` (Pass → final.md; Hold/Reject → final.HELD.md). The synthesized
    // doc is still written from bridge_synthesize — now via the routed (write_path, body).
    assert!(
        rs.contains("route_synthesis(verdict, result, &held_reason, &dirp)")
            && rs.contains("std::fs::write(&write_path, &body)"),
        "bridge_synthesize must write the synthesized doc via the verdict-routed route_synthesis"
    );
    // route_synthesis still guarantees the Pass path lands at final.md.
    assert!(
        rs.contains(r#"BridgeVerdict::Pass => (dir.join("final.md"), doc.to_string())"#),
        "route_synthesis must write final.md on a Pass verdict"
    );
}

#[test]
fn ac4_run_labels_are_sanitized_before_becoming_path_segments() {
    let rs = app_source("src/lib.rs");

    assert!(
        rs.contains("fn sanitize_run_label") && rs.contains("is_ascii_alphanumeric()"),
        "run labels must be sanitized before filesystem use"
    );
    assert!(
        rs.contains(r#"trim_matches('-')"#) && rs.contains(r#""run".to_string()"#),
        "empty or punctuation-only labels must fall back to a safe segment"
    );
}

#[test]
fn ac5_runs_jsonl_is_a_sibling_of_state_root() {
    let rs = app_source("src/lib.rs");

    assert!(
        rs.contains("runs.jsonl"),
        "expected a durable runs.jsonl registry for fan-in runs"
    );
    assert!(
        rs.contains("default_state_root()") && rs.contains(".parent()") && rs.contains("runs.jsonl"),
        "runs.jsonl must be resolved as a sibling of state_root so startup wipes do not delete it"
    );
}
