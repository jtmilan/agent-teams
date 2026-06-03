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

    let wt = add_worktree(&repo, "wsx").unwrap();
    assert!(wt.root.exists(), "worktree dir created");
    assert_eq!(wt.branch, "agent-teams/wsx");
    // repo-root target → cwd is the worktree root (no sparse subpath)
    assert_eq!(wt.cwd, wt.root);
    assert_eq!(wt.git_root, std::fs::canonicalize(&repo).unwrap_or(repo.clone()));

    remove_worktree(&wt.git_root, "wsx", &wt.root).unwrap();
    assert!(!wt.root.exists(), "worktree removed");

    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn worktree_subfolder_is_sparse() {
    // AC-1: targeting a subfolder of a larger repo materializes ONLY that subtree.
    let repo = std::env::temp_dir().join(format!("at-sup-sparse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(repo.join("apps/proj/src")).unwrap();
    std::fs::create_dir_all(repo.join("other/big")).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("apps/proj/src/main.txt"), "a").unwrap();
    std::fs::write(repo.join("ROOT.md"), "root").unwrap();
    for i in 0..20 {
        std::fs::write(repo.join(format!("other/big/f{i}.txt")), "filler").unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);

    let wt = add_worktree(&repo.join("apps/proj"), "wssub").unwrap();
    // agent cwd is the subfolder inside the worktree
    assert!(wt.cwd.ends_with("apps/proj"), "cwd is the subfolder: {:?}", wt.cwd);
    assert!(wt.cwd.join("src/main.txt").exists(), "subfolder file materialized");
    // the unrelated big subtree must NOT be checked out
    assert!(!wt.root.join("other/big").exists(), "other/big NOT materialized (sparse)");
    assert!(wt.root.join("ROOT.md").exists(), "repo-root files present (cone mode)");

    remove_worktree(&wt.git_root, "wssub", &wt.root).unwrap();
    assert!(!wt.root.exists(), "worktree removed");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn spawn_injects_dev_path() {
    // GUI apps get a minimal PATH; the supervisor must inject Homebrew/.local so
    // claude/cursor resolve. Spawn bash, echo $PATH, assert the prepend landed.
    let dir = std::env::temp_dir().join(format!("at-sup-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let spec = WorkspaceSpec {
        id: "wspath".into(),
        harness: Harness::Bash,
        worktree: dir.clone(),
    };
    let hooks = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hooks");
    let state = std::env::temp_dir().join("at-sup-state");

    let mut sup = Supervisor::spawn(&spec, &hooks, &state).unwrap();
    sup.write(b"printf 'PATHIS:%s\\n' \"$PATH\"\n").unwrap();

    let start = Instant::now();
    let mut ok = false;
    while start.elapsed() < Duration::from_secs(5) {
        if sup.snapshot().contains("/opt/homebrew/bin") {
            ok = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(ok, "injected dev PATH must reach the child; got: {:?}", sup.snapshot());

    sup.kill();
    let _ = std::fs::remove_dir_all(&dir);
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
