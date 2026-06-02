//! AC-2: inject() writes a valid per-workspace config and leaves the repo's
//! tracked tree clean. Shells out to `git` (no network).

use state_adapter::inject::{inject, InjectConfig, InjectHarness};
use std::path::PathBuf;
use std::process::Command;

fn hooks_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hooks")
}

#[test]
fn cursor_inject_writes_config_and_keeps_git_clean() {
    let tmp = std::env::temp_dir().join(format!("at-inject-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let ok = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&tmp)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(ok, "git init failed");

    let cfg = InjectConfig {
        workspace_id: "ws-test".into(),
        repo_dir: tmp.clone(),
        writer_path: hooks_dir().join("state-writer.sh"),
        templates_dir: hooks_dir(),
    };
    let out = inject(&cfg, InjectHarness::Cursor).unwrap();

    let rendered = std::fs::read_to_string(&out).unwrap();
    assert!(rendered.contains("ws-test"), "WSID rendered");
    assert!(rendered.contains("beforeShellExecution"), "events wired");
    assert!(
        rendered.contains("state-writer.sh"),
        "writer path rendered"
    );

    let exclude = std::fs::read_to_string(tmp.join(".git/info/exclude")).unwrap();
    assert!(exclude.contains(".cursor/hooks.json"), "config excluded from git");

    let status = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&tmp)
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&status.stdout);
    assert!(
        !s.contains(".cursor"),
        "injected config must NOT appear in git status, got: {s:?}"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
