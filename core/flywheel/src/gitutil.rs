//! Shared git/path helpers for the headless core (de-Tauri extraction).
//!
//! `harness_path()` is the inlined replacement for the old `supervisor::harness_path()` — the CLI
//! inherits the user's PATH (where the harness binaries already live). `git_capture()` shells `git`
//! and returns trimmed stdout on success. Pure git/path helpers — NOT LLM calls — so the
//! `orchestrate::run_claude_capture` LLM seam is not implicated.

use std::path::Path;

/// Inlined replacement for `supervisor::harness_path()` — inherit the user's process PATH.
pub(crate) fn harness_path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

/// `git -C <dir> <args>` → trimmed stdout on success, else None. PATH pinned to the inherited
/// harness PATH (a no-op vs default inheritance, kept explicit for parity with the harness env).
pub(crate) fn git_capture(dir: &Path, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("PATH", harness_path())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}
