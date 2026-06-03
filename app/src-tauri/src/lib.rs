//! Agent Teams — Tauri backend (Plan 02-02).
//!
//! Holds a registry of PTY [`Supervisor`]s and exposes commands the frontend
//! calls: spawn a workspace, send input, read output, and read the ranked
//! "who needs you" queue (from the Phase-01 state adapter).

use serde::Serialize;
use state_adapter::watch::{current_states, discover};
use state_adapter::Harness as AdapterHarness;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use supervisor::{add_worktree, remove_worktree, Harness, Supervisor, WorkspaceSpec};
use tauri::{Emitter, Manager};

struct AppState {
    sups: Mutex<HashMap<String, Supervisor>>,
    // id -> (original repo, worktree) for cleanup on close
    meta: Mutex<HashMap<String, (PathBuf, PathBuf)>>,
    hooks_dir: PathBuf,
    state_root: PathBuf,
}

#[derive(Serialize)]
struct QueueRow {
    id: String,
    harness: String,
    state: String,
    reason: String,
    needs_human: bool,
}

fn parse_harness(s: &str) -> Option<Harness> {
    match s {
        "claude" => Some(Harness::Claude),
        "cursor" => Some(Harness::Cursor),
        "bash" => Some(Harness::Bash),
        _ => None,
    }
}

/// Create a worktree (best-effort) and spawn the harness in a PTY session.
#[tauri::command]
fn spawn_workspace(
    state: tauri::State<AppState>,
    id: String,
    harness: String,
    repo: String,
) -> Result<(), String> {
    let h = parse_harness(&harness).ok_or("unknown harness")?;
    let repo_path = PathBuf::from(&repo);
    // isolate in a worktree; fall back to the repo dir if it's not a git repo
    let worktree = match add_worktree(&repo_path, &id) {
        Ok((p, _branch)) => p,
        Err(_) => repo_path.clone(),
    };
    let spec = WorkspaceSpec {
        id: id.clone(),
        harness: h,
        worktree: worktree.clone(),
    };
    let sup = Supervisor::spawn(&spec, &state.hooks_dir, &state.state_root)
        .map_err(|e| e.to_string())?;
    state.sups.lock().unwrap().insert(id.clone(), sup);
    state.meta.lock().unwrap().insert(id, (repo_path, worktree));
    Ok(())
}

/// Close a session: kill the PTY, remove its git worktree (if any), drop state.
#[tauri::command]
fn close_workspace(state: tauri::State<AppState>, id: String) -> Result<(), String> {
    if let Some(mut sup) = state.sups.lock().unwrap().remove(&id) {
        sup.kill();
    }
    if let Some((repo, worktree)) = state.meta.lock().unwrap().remove(&id) {
        if worktree != repo {
            let _ = remove_worktree(&repo, &id, &worktree);
        }
    }
    let _ = std::fs::remove_dir_all(state.state_root.join(&id));
    Ok(())
}

/// Default working folder for the new-workspace preset (so the user needn't type one).
#[tauri::command]
fn default_folder() -> String {
    std::env::var("HOME").unwrap_or_else(|_| "/".to_string())
}

/// Interactive region screenshot → temp file → open in Preview for markup
/// (draw/highlight/annotate before pasting into an agent). `-i` blocks until the
/// user finishes dragging, so run it on the blocking pool (an `async` command)
/// instead of the main thread — otherwise the webview freezes while the
/// crosshair is up. Returns the saved file path, or empty string if cancelled.
#[tauri::command]
async fn capture_region() -> Result<String, String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("agent-teams-capture-{ts}.png"));
    let p = path.clone();
    let captured = tauri::async_runtime::spawn_blocking(move || -> Result<bool, String> {
        let status = std::process::Command::new("/usr/sbin/screencapture")
            .args(["-i", "-x"]) // interactive region → file → silent (no -c)
            .arg(&p)
            .status()
            .map_err(|e| e.to_string())?;
        // the file exists only if the user completed the drag (Esc → no file)
        Ok(status.success() && p.exists())
    })
    .await
    .map_err(|e| e.to_string())??;
    if !captured {
        return Ok(String::new());
    }
    // open in Preview so the user can annotate (markup: shapes, text, red pen)
    let _ = std::process::Command::new("open")
        .args(["-a", "Preview"])
        .arg(&path)
        .status();
    Ok(path.to_string_lossy().into_owned())
}

/// Open a URL in the user's default browser (escape hatch for sites that refuse
/// framing via X-Frame-Options). Direct `open` spawn → no extra Tauri capability.
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(&url)
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Send input bytes to a session's PTY (what the user types).
#[tauri::command]
fn send_input(state: tauri::State<AppState>, id: String, data: String) -> Result<(), String> {
    let mut m = state.sups.lock().unwrap();
    let sup = m.get_mut(&id).ok_or("no such workspace")?;
    sup.write(data.as_bytes()).map_err(|e| e.to_string())
}

/// Resize a session's PTY to match the UI terminal (rows/cols).
#[tauri::command]
fn resize_pty(state: tauri::State<AppState>, id: String, rows: u16, cols: u16) -> Result<(), String> {
    let m = state.sups.lock().unwrap();
    let sup = m.get(&id).ok_or("no such workspace")?;
    sup.resize(rows, cols);
    Ok(())
}

/// Full output captured for a session so far (the frontend diffs against its
/// last length to append into xterm).
#[tauri::command]
fn read_output(state: tauri::State<AppState>, id: String) -> Result<String, String> {
    let m = state.sups.lock().unwrap();
    let sup = m.get(&id).ok_or("no such workspace")?;
    Ok(sup.snapshot())
}

#[tauri::command]
fn list_workspaces(state: tauri::State<AppState>) -> Vec<String> {
    state.sups.lock().unwrap().keys().cloned().collect()
}

/// The ranked "who needs you" queue. Only sessions LIVE in this process's
/// registry are shown — stale event files from prior runs are ignored (D7:
/// reattach is within-session only).
#[tauri::command]
fn list_queue(state: tauri::State<AppState>) -> Vec<QueueRow> {
    let live: std::collections::HashSet<String> =
        state.sups.lock().unwrap().keys().cloned().collect();
    current_states(&discover(&state.state_root))
        .into_iter()
        .filter(|(id, _, _)| live.contains(id))
        .map(|(id, h, st)| QueueRow {
            id,
            harness: match h {
                AdapterHarness::Claude => "claude",
                AdapterHarness::Cursor => "cursor",
            }
            .to_string(),
            state: format!("{:?}", st.state).to_lowercase(),
            reason: st
                .waiting_reason
                .map(|r| format!("{:?}", r).to_lowercase())
                .unwrap_or_else(|| "-".to_string()),
            needs_human: st.needs_human,
        })
        .collect()
}

fn default_state_root() -> PathBuf {
    if let Ok(d) = std::env::var("AGENT_TEAMS_STATE_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/agent-teams")
}

fn default_hooks_dir() -> PathBuf {
    if let Ok(d) = std::env::var("AGENT_TEAMS_HOOKS_DIR") {
        return PathBuf::from(d);
    }
    // compile-time fallback: app/src-tauri → ../../core/hooks
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/hooks")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state_root = default_state_root();
    // within-session only (D7): clear stale per-workspace event files from prior
    // runs so the queue reflects only sessions live in THIS process.
    let _ = std::fs::remove_dir_all(&state_root);
    let app_state = AppState {
        sups: Mutex::new(HashMap::new()),
        meta: Mutex::new(HashMap::new()),
        hooks_dir: default_hooks_dir(),
        state_root,
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(app_state)
        .setup(|app| {
            // OS-global ⌘⇧J: raise the window + tell the frontend to jump to the
            // top of the queue (works even when the app is in the background).
            use tauri_plugin_global_shortcut::{
                Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState,
            };
            let handle = app.handle().clone();
            let jump = Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), Code::KeyJ);
            app.global_shortcut().on_shortcut(jump, move |_app, _scut, event| {
                if event.state() == ShortcutState::Pressed {
                    if let Some(w) = handle.get_webview_window("main") {
                        let _ = w.unminimize();
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                    let _ = handle.emit("jump-to-top", ());
                }
            })?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            spawn_workspace,
            close_workspace,
            default_folder,
            capture_region,
            open_external,
            send_input,
            resize_pty,
            read_output,
            list_workspaces,
            list_queue
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
