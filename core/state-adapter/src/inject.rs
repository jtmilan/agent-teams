//! Per-workspace hook injection (Plan 01-01, Task 3).
//!
//! Renders a harness hook config from a template into the workspace, pointing
//! every lifecycle hook at `state-writer.sh`. Event data lands under
//! `$AGENT_TEAMS_STATE_DIR` (app-support) — never the repo (D6) — and the
//! generated config is excluded from the repo's tracked tree so `git status`
//! stays clean (AC-2).
//!
//! std-only (no external deps).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy)]
pub enum InjectHarness {
    Claude,
    Cursor,
}

#[derive(Debug, Clone)]
pub struct InjectConfig {
    pub workspace_id: String,
    /// the target repo / worktree to inject into
    pub repo_dir: PathBuf,
    /// absolute path to the injected `state-writer.sh`
    pub writer_path: PathBuf,
    /// `core/hooks/` — where the `*.tmpl.json` live
    pub templates_dir: PathBuf,
}

impl InjectHarness {
    /// (template filename, path relative to repo_dir where the config is written)
    fn template_and_target(self) -> (&'static str, &'static str) {
        match self {
            // cursor reads project-local .cursor/hooks.json (proven by the spike)
            InjectHarness::Cursor => ("cursor-hooks.tmpl.json", ".cursor/hooks.json"),
            // claude reads .claude/settings.local.json (the gitignored local override)
            InjectHarness::Claude => ("claude-hooks.tmpl.json", ".claude/settings.local.json"),
        }
    }
}

/// Inject the harness hooks into `cfg.repo_dir`. Returns the path written.
///
/// NOTE (Phase 02): for claude this writes `.claude/settings.local.json` whole —
/// if a workspace already has one, Phase 02 must MERGE rather than clobber.
/// For a fresh worktree (the MVP model) clobber is fine.
pub fn inject(cfg: &InjectConfig, harness: InjectHarness) -> io::Result<PathBuf> {
    let (tmpl_name, target_rel) = harness.template_and_target();
    let tmpl = fs::read_to_string(cfg.templates_dir.join(tmpl_name))?;
    let rendered = tmpl
        .replace("{{WSID}}", &cfg.workspace_id)
        .replace("{{WRITER}}", &cfg.writer_path.to_string_lossy());

    let out = cfg.repo_dir.join(target_rel);
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&out, rendered)?;

    // keep `git status` clean — the generated config is tooling, not project source
    exclude_from_git(&cfg.repo_dir, target_rel)?;
    Ok(out)
}

/// Append `rel` to the repo's `.git/info/exclude` (idempotent). No-op if the
/// directory isn't a git repo.
fn exclude_from_git(repo_dir: &Path, rel: &str) -> io::Result<()> {
    let info_dir = repo_dir.join(".git/info");
    if !info_dir.exists() {
        return Ok(()); // not a git repo (or no .git/info) — nothing to exclude
    }
    let exclude = info_dir.join("exclude");
    let mut body = fs::read_to_string(&exclude).unwrap_or_default();
    if body.contains(rel) {
        return Ok(());
    }
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    body.push_str(rel);
    body.push('\n');
    fs::write(&exclude, body)
}
