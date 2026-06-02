//! AC-1 (worktree) + AC-3 (PTY I/O) + AC-4 (lifecycle). Uses the `bash` test
//! harness — no agent quota burned.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use supervisor::*;

fn git(dir: &Path, args: &[&str]) {
    Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("git failed");
}

#[test]
fn worktree_add_then_remove() {
    let repo = std::env::temp_dir().join(format!("at-sup-wt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("README.md"), "x").unwrap();
    git(&repo, &["add", "."]);
    git(
        &repo,
        &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"],
    );

    let (path, branch) = add_worktree(&repo, "wsx").unwrap();
    assert!(path.exists(), "worktree dir created");
    assert_eq!(branch, "agent-teams/wsx");

    remove_worktree(&repo, "wsx", &path).unwrap();
    assert!(!path.exists(), "worktree removed");

    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn pty_io_roundtrip_and_lifecycle() {
    let dir = std::env::temp_dir().join(format!("at-sup-pty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let spec = WorkspaceSpec {
        id: "wsbash".into(),
        harness: Harness::Bash,
        worktree: dir.clone(),
    };
    let hooks = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hooks");
    let state = std::env::temp_dir().join("at-sup-state");

    let mut sup = Supervisor::spawn(&spec, &hooks, &state).unwrap();
    assert!(sup.is_alive(), "session alive after spawn");

    sup.write(b"echo hello-pty-42\n").unwrap();

    let start = Instant::now();
    let mut seen = false;
    while start.elapsed() < Duration::from_secs(5) {
        if sup.snapshot().contains("hello-pty-42") {
            seen = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(seen, "PTY should stream echo output; got: {:?}", sup.snapshot());

    sup.kill();
    let _ = std::fs::remove_dir_all(&dir);
}
