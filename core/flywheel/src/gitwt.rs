//! Shared git-worktree primitives — single home for the de-duped Worktree/add_worktree/remove_worktree
//! (was duplicated in runctx.rs + synthesize::fold_support).

use std::path::{Path, PathBuf};

/// An isolated git worktree off a parent repo.
#[allow(dead_code)] // `branch` is recorded for parity with the source; not read by current callers.
pub(crate) struct Worktree {
    pub cwd: PathBuf,
    pub root: PathBuf,
    pub git_root: PathBuf,
    pub branch: String,
}

fn git_out(dir: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    std::process::Command::new("git").current_dir(dir).args(args).output()
}
fn io_err<E: std::fmt::Display>(e: E) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

/// Create an isolated git worktree for `selected` on branch `agent-teams/<id>` (no-checkout →
/// sparse/checkout). Mirror of `supervisor::add_worktree`.
pub(crate) fn add_worktree(selected: &Path, id: &str) -> std::io::Result<Worktree> {
    let branch = format!("agent-teams/{id}");
    let top = git_out(selected, &["rev-parse", "--show-toplevel"])?;
    if !top.status.success() {
        return Err(io_err(format!("not a git repo: {}", String::from_utf8_lossy(&top.stderr))));
    }
    let git_root = PathBuf::from(String::from_utf8_lossy(&top.stdout).trim().to_string());

    let canon_sel = std::fs::canonicalize(selected).unwrap_or_else(|_| selected.to_path_buf());
    let canon_root = std::fs::canonicalize(&git_root).unwrap_or_else(|_| git_root.clone());
    let subpath = canon_sel.strip_prefix(&canon_root).map(|p| p.to_path_buf()).unwrap_or_default();

    let root = git_root.join(".agent-teams-worktrees").join(id);
    if root.exists() {
        let canon_wt = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let is_genuine = git_out(&root, &["rev-parse", "--show-toplevel"])
            .ok()
            .filter(|o| o.status.success())
            .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim().to_string()))
            .and_then(|tl| std::fs::canonicalize(&tl).ok())
            .map(|tl| tl == canon_wt)
            .unwrap_or(false);
        if is_genuine {
            let cwd = if subpath.as_os_str().is_empty() { root.clone() } else { root.join(&subpath) };
            return Ok(Worktree { cwd, root, git_root, branch });
        }
        return Err(io_err(format!(
            "worktree path occupied by a non-worktree dir: {} (remove it or use another id)",
            root.display()
        )));
    }
    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let add = git_out(&git_root, &["worktree", "add", "--no-checkout", "-B", &branch, &root.to_string_lossy()])?;
    if !add.status.success() {
        if let Some(parent) = root.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        return Err(io_err(format!("git worktree add failed: {}", String::from_utf8_lossy(&add.stderr))));
    }
    let run = |args: &[&str]| -> std::io::Result<()> {
        let r = git_out(&root, args)?;
        if !r.status.success() {
            let _ = remove_worktree(&git_root, id, &root);
            return Err(io_err(format!("git {:?} failed: {}", args, String::from_utf8_lossy(&r.stderr))));
        }
        Ok(())
    };
    let cwd = if subpath.as_os_str().is_empty() {
        run(&["checkout"])?;
        root.clone()
    } else {
        let sub = subpath.to_string_lossy().to_string();
        run(&["sparse-checkout", "init", "--cone"])?;
        run(&["sparse-checkout", "set", sub.as_str()])?;
        run(&["checkout"])?;
        root.join(&subpath)
    };
    Ok(Worktree { cwd, root, git_root, branch })
}

/// Remove a worktree and its `agent-teams/<id>` branch (best-effort).
pub(crate) fn remove_worktree(repo: &Path, id: &str, path: &Path) -> std::io::Result<()> {
    let branch = format!("agent-teams/{id}");
    std::process::Command::new("git").current_dir(repo).args(["worktree", "remove", "--force"]).arg(path).output()?;
    std::process::Command::new("git").current_dir(repo).args(["branch", "-D", &branch]).output()?;
    Ok(())
}
