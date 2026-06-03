//! Agent Teams — Tauri backend (Plan 02-02).
//!
//! Holds a registry of PTY [`Supervisor`]s and exposes commands the frontend
//! calls: spawn a workspace, send input, read output, and read the ranked
//! "who needs you" queue (from the Phase-01 state adapter).

use serde::{Deserialize, Serialize};
use state_adapter::watch::{current_states, discover};
use state_adapter::Harness as AdapterHarness;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use supervisor::{add_worktree, remove_worktree, Harness, Supervisor, WorkspaceSpec};
use tauri::{Emitter, Manager};

struct AppState {
    sups: Mutex<HashMap<String, Supervisor>>,
    // id -> Some((git_root, worktree_root)) for cleanup on close; None = ran in
    // the folder directly (not a git repo → no worktree to remove).
    meta: Mutex<HashMap<String, Option<(PathBuf, PathBuf)>>>,
    hooks_dir: PathBuf,
    state_root: PathBuf,
    // persistent record of live worktrees (sibling of state_root so it survives
    // the startup wipe) — lets us sweep orphans left by crashes/restarts.
    worktree_registry: PathBuf,
}

/// One persisted worktree record (JSONL line in the registry file).
#[derive(Serialize, Deserialize)]
struct WtEntry {
    id: String,
    repo: PathBuf,
    worktree: PathBuf,
}

/// Append a worktree to the persistent registry (best-effort).
fn registry_add(registry: &std::path::Path, id: &str, repo: &std::path::Path, worktree: &std::path::Path) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(registry) {
        let line = serde_json::json!({ "id": id, "repo": repo, "worktree": worktree }).to_string();
        let _ = writeln!(f, "{line}");
    }
}

/// Drop a worktree from the registry by id (rewrite without that line).
fn registry_remove(registry: &std::path::Path, id: &str) {
    let Ok(content) = std::fs::read_to_string(registry) else { return };
    let kept: Vec<&str> = content
        .lines()
        .filter(|l| serde_json::from_str::<WtEntry>(l).map(|e| e.id != id).unwrap_or(true))
        .collect();
    let _ = std::fs::write(registry, kept.join("\n"));
}

/// On startup, sweep orphan worktrees recorded in the registry (sessions don't
/// survive restart — D7 — so every recorded worktree is now dead). A worktree
/// with uncommitted changes is KEPT (never silently nuke real agent work) and
/// logged; clean/missing ones are removed along with their `agent-teams/*`
/// branch. The registry is rewritten to only the kept (dirty) entries.
fn sweep_orphan_worktrees(registry: &std::path::Path) {
    let Ok(content) = std::fs::read_to_string(registry) else { return };
    let mut kept: Vec<String> = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(e) = serde_json::from_str::<WtEntry>(line) else { continue };
        let dirty = std::process::Command::new("git")
            .arg("-C")
            .arg(&e.worktree)
            .args(["status", "--porcelain"])
            .output()
            .map(|o| o.status.success() && !o.stdout.is_empty())
            .unwrap_or(false);
        if dirty {
            eprintln!(
                "[agent-teams] keeping orphan worktree with uncommitted changes: {} ({})",
                e.id,
                e.worktree.display()
            );
            kept.push(line.to_string());
        } else {
            let _ = remove_worktree(&e.repo, &e.id, &e.worktree);
            let _ = std::process::Command::new("git")
                .arg("-C")
                .arg(&e.repo)
                .args(["worktree", "prune"])
                .output();
        }
    }
    let _ = std::fs::write(registry, kept.join("\n"));
}

/// Registry file path — a sibling of state_root so the startup state-dir wipe
/// doesn't erase it.
fn default_registry_path() -> PathBuf {
    let sr = default_state_root();
    let name = sr
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "agent-teams".to_string());
    sr.parent()
        .map(|p| p.join(format!("{name}-worktrees.jsonl")))
        .unwrap_or_else(|| PathBuf::from("agent-teams-worktrees.jsonl"))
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
    // Plan 04-02: stable conversation id (frontend-owned, persisted in localStorage)
    // and whether this spawn is a reopen (resume) vs a fresh create. Optional so
    // cursor (no settable id) and any older call site still work.
    session_id: Option<String>,
    resume: Option<bool>,
) -> Result<(), String> {
    let h = parse_harness(&harness).ok_or("unknown harness")?;
    let repo_path = PathBuf::from(&repo);
    // isolate in a (sparse-scoped) worktree; fall back to the folder itself if
    // it's not inside a git repo. On reopen this reuses an existing worktree dir.
    let wt = add_worktree(&repo_path, &id).ok();
    let cwd = wt
        .as_ref()
        .map(|w| w.cwd.clone())
        .unwrap_or_else(|| repo_path.clone());
    let spec = WorkspaceSpec {
        id: id.clone(),
        harness: h,
        worktree: cwd,
        session_id,
        resume: resume.unwrap_or(false),
    };
    let sup = match Supervisor::spawn(&spec, &state.hooks_dir, &state.state_root) {
        Ok(s) => s,
        Err(e) => {
            // spawn failed — don't leak the worktree we just created
            if let Some(w) = &wt {
                let _ = remove_worktree(&w.git_root, &id, &w.root);
            }
            return Err(e.to_string());
        }
    };
    // record the worktree (git_root + root) so it can be swept if this session is
    // orphaned by a crash/restart. Only when a real worktree exists — never the
    // fallback, so we never sweep the user's actual repo.
    let wt_meta = wt.map(|w| {
        registry_add(&state.worktree_registry, &id, &w.git_root, &w.root);
        (w.git_root, w.root)
    });
    state.sups.lock().unwrap().insert(id.clone(), sup);
    state.meta.lock().unwrap().insert(id, wt_meta);
    Ok(())
}

/// Close a session: kill the PTY, remove its git worktree (if any), drop state.
#[tauri::command]
fn close_workspace(state: tauri::State<AppState>, id: String) -> Result<(), String> {
    if let Some(mut sup) = state.sups.lock().unwrap().remove(&id) {
        sup.kill();
    }
    if let Some(Some((git_root, wt_root))) = state.meta.lock().unwrap().remove(&id) {
        let _ = remove_worktree(&git_root, &id, &wt_root);
    }
    registry_remove(&state.worktree_registry, &id);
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

/// Staging dir for the bundled hooks — a sibling of `state_root`, so the startup
/// state-dir wipe never touches it. We copy the hooks here and set the exec bit
/// so the generated hook config can invoke `state-writer.sh` regardless of how
/// the bundler copied it (and without mutating the read-only .app bundle).
fn staged_hooks_dir() -> PathBuf {
    let sr = default_state_root();
    let name = sr
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "agent-teams".to_string());
    sr.parent()
        .map(|p| p.join(format!("{name}-hooks")))
        .unwrap_or_else(|| PathBuf::from("agent-teams-hooks"))
}

/// Copy the bundled hook files out of the (read-only, possibly mode-stripped)
/// resource dir into a writable location and ensure `state-writer.sh` is
/// executable. Returns the staging dir, or `None` on any IO error (caller then
/// falls back to using the resource dir in place).
fn stage_hooks(src: &std::path::Path) -> Option<PathBuf> {
    let dest = staged_hooks_dir();
    std::fs::create_dir_all(&dest).ok()?;
    for name in [
        "state-writer.sh",
        "claude-hooks.tmpl.json",
        "cursor-hooks.tmpl.json",
    ] {
        std::fs::copy(src.join(name), dest.join(name)).ok()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let writer = dest.join("state-writer.sh");
        if let Ok(meta) = std::fs::metadata(&writer) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(&writer, perms);
        }
    }
    Some(dest)
}

/// Locate the hooks dir (the two `*.tmpl.json` + `state-writer.sh`). Precedence:
/// 1. `AGENT_TEAMS_HOOKS_DIR` override (dev / tests).
/// 2. Files bundled as Tauri resources (packaged app) → staged to a writable dir.
/// 3. Compile-time source tree (`cargo run` / `tauri dev` without the env var).
fn resolve_hooks_dir(app: &tauri::App) -> PathBuf {
    if let Ok(d) = std::env::var("AGENT_TEAMS_HOOKS_DIR") {
        return PathBuf::from(d);
    }
    if let Ok(res) = app
        .path()
        .resolve("hooks", tauri::path::BaseDirectory::Resource)
    {
        if res.join("state-writer.sh").exists() {
            return stage_hooks(&res).unwrap_or(res);
        }
    }
    // dev fallback: app/src-tauri → ../../core/hooks
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/hooks")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let state_root = default_state_root();
            let worktree_registry = default_registry_path();
            // sweep worktrees orphaned by a prior crash/restart (sessions don't
            // survive restart — D7 — so recorded worktrees are dead). Dirty ones
            // are kept; run before the state-dir wipe (the registry is a sibling,
            // so the wipe spares it).
            sweep_orphan_worktrees(&worktree_registry);
            // within-session only (D7): clear stale per-workspace event files from
            // prior runs so the queue reflects only sessions live in THIS process.
            let _ = std::fs::remove_dir_all(&state_root);
            // hooks_dir needs the app handle (to find bundled resources), so build
            // and register state here rather than before the builder.
            let hooks_dir = resolve_hooks_dir(app);
            eprintln!("[agent-teams] hooks_dir = {}", hooks_dir.display());
            app.manage(AppState {
                sups: Mutex::new(HashMap::new()),
                meta: Mutex::new(HashMap::new()),
                hooks_dir,
                state_root,
                worktree_registry,
            });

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
