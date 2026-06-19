//! Integration tests for cascading cleanup in the supervisor.
//!
//! Exercises the full worktree lifecycle (add → use → freshen → remove) and the
//! bounded PaneBuffer's compaction cascade, verifying that cleanup at each layer
//! propagates correctly:
//!
//! * **Worktree cascading cleanup**: creating and removing multiple worktrees
//!   cleans up both the directory AND the git branch; no orphans remain.
//! * **PaneBuffer compaction**: sustained output triggers compaction that
//!   evicts old bytes and advances the base offset; deltas remain correct.
//! * **freshen_worktree**: discards ALL prior-run state (uncommitted tracked
//!   edits + untracked files) so a Bridge pane never starts on a stale base.
//! * **Full lifecycle**: add → freshen → remove leaves no trace.

use std::path::{Path, PathBuf};
use std::process::Command;
use supervisor::*;

fn git(dir: &Path, args: &[&str]) {
    Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("git failed");
}

fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("git failed");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Create a minimal git repo with one commit; return its path.
fn make_repo(tag: &str) -> PathBuf {
    let repo = std::env::temp_dir().join(format!("at-cleanup-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("README.md"), "initial").unwrap();
    git(&repo, &["add", "."]);
    git(
        &repo,
        &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"],
    );
    repo
}

fn cleanup_repo(repo: &Path) {
    let _ = std::fs::remove_dir_all(repo);
}

// ─────────────────── worktree cascading cleanup ───────────────────

/// Creating and removing multiple worktrees in sequence: each removal cleans up
/// the worktree directory AND the git branch. No orphaned worktrees or branches
/// remain after the full cascade.
#[test]
fn sequential_worktree_add_remove_cleans_up_dir_and_branch() {
    let repo = make_repo("seq");

    // Create 5 worktrees, verify each exists.
    let mut worktrees = Vec::new();
    for i in 0..5 {
        let wt = add_worktree(&repo, &format!("ws-{i}")).unwrap();
        assert!(wt.root.exists(), "worktree ws-{i} dir created");
        assert_eq!(wt.branch, format!("agent-teams/ws-{i}"));
        worktrees.push(wt);
    }

    // Verify all 5 branches exist.
    let branches = git_out(&repo, &["branch", "--list", "agent-teams/*"]);
    assert_eq!(branches.lines().count(), 5, "5 worktree branches created");

    // Remove them one by one (cascading cleanup).
    for wt in &worktrees {
        remove_worktree(&wt.git_root, &wt.branch.strip_prefix("agent-teams/").unwrap(), &wt.root)
            .unwrap();
        assert!(!wt.root.exists(), "worktree dir removed: {:?}", wt.root);
    }

    // All branches must be gone.
    let remaining = git_out(&repo, &["branch", "--list", "agent-teams/*"]);
    assert!(
        remaining.is_empty(),
        "all agent-teams branches removed, got: {remaining}"
    );

    cleanup_repo(&repo);
}

/// Bulk cleanup: remove all worktrees at once (e.g. a "close all" command). Each
/// removal is independent — one failure must not block the others.
#[test]
fn bulk_worktree_remove_cleans_all() {
    let repo = make_repo("bulk");

    let mut worktrees = Vec::new();
    for i in 0..10 {
        let wt = add_worktree(&repo, &format!("bulk-{i}")).unwrap();
        worktrees.push(wt);
    }

    // Remove all.
    for wt in &worktrees {
        let id = wt.branch.strip_prefix("agent-teams/").unwrap();
        remove_worktree(&wt.git_root, id, &wt.root).unwrap();
        assert!(!wt.root.exists());
    }

    // Verify no worktrees remain.
    let wt_list = git_out(&repo, &["worktree", "list"]);
    assert_eq!(
        wt_list.lines().count(),
        1,
        "only the main worktree remains, got: {wt_list}"
    );

    cleanup_repo(&repo);
}

/// Worktree reuse then removal: a worktree that was reused (dir existed) is still
/// cleanly removable. The reuse path must not leave the worktree in a state that
/// blocks cleanup.
#[test]
fn reused_worktree_is_cleanly_removable() {
    let repo = make_repo("reuse");

    // First add.
    let first = add_worktree(&repo, "reuse-ws").unwrap();
    std::fs::write(first.cwd.join("scratch.txt"), "wip").unwrap();

    // Reuse (second add with same id — dir exists).
    let second = add_worktree(&repo, "reuse-ws").unwrap();
    assert_eq!(second.root, first.root, "reuse keeps the same root");
    assert!(second.cwd.join("scratch.txt").exists(), "uncommitted work preserved");

    // Remove.
    remove_worktree(&second.git_root, "reuse-ws", &second.root).unwrap();
    assert!(!second.root.exists(), "reused worktree removed");

    cleanup_repo(&repo);
}

// ─────────────────── PaneBuffer compaction cascade ───────────────────

/// Sustained output triggers compaction: old bytes are evicted, the base offset
/// advances, and the retained window stays bounded. This is the cleanup cascade
/// for pane output — without it, a long-running pane's buffer grows unbounded.
#[test]
fn pane_buffer_compaction_cascades_under_sustained_output() {
    let cap = 64;
    let mut buf = PaneBuffer::new(cap);

    // Push well beyond the cap + hysteresis (cap + cap/2 = 96).
    // Each push is 16 bytes; we push 20 times = 320 bytes total.
    let chunk = b"0123456789abcdef"; // 16 bytes
    for _ in 0..20 {
        buf.push(chunk);
    }

    // The buffer must have compacted: base > 0, retained ≤ cap + slack.
    assert!(buf.base() > 0, "base must advance after compaction: base={}", buf.base());
    assert!(
        buf.retained().len() <= cap + cap / 2,
        "retained window must be bounded: len={}",
        buf.retained().len()
    );
    // The end offset must equal the total bytes pushed.
    assert_eq!(buf.end(), 320, "end must equal total bytes pushed");
}

/// After compaction, the delta contract holds: a delta request for an offset
/// within the retained window returns exact bytes; a request for an evicted
/// offset (before base) returns the whole retained window from base.
#[test]
fn pane_buffer_delta_correct_after_compaction() {
    let cap = 32;
    let mut buf = PaneBuffer::new(cap);

    // Push enough to trigger compaction.
    let chunk = b"AAAA"; // 4 bytes
    for _ in 0..20 {
        buf.push(chunk);
    }
    // Total pushed = 80 bytes. base > 0 after compaction.

    // Delta from base → exact bytes from base to end.
    let (start, bytes) = buf.delta(buf.base());
    assert_eq!(start, buf.base());
    assert_eq!(bytes.len() as u64, buf.end() - buf.base());

    // Delta from an evicted offset (before base) → whole window from base.
    let (start, bytes) = buf.delta(0);
    assert_eq!(start, buf.base(), "evicted offset → start clamped to base");
    assert_eq!(bytes.len() as u64, buf.end() - buf.base());

    // Delta from a stale offset (past end) → whole window from base.
    let (start, bytes) = buf.delta(buf.end() + 1000);
    assert_eq!(start, buf.base(), "stale offset → start clamped to base");
    assert_eq!(bytes.len() as u64, buf.end() - buf.base());
}

/// PaneBuffer with no compaction (under hysteresis threshold): base stays at 0,
/// delta from 0 returns everything, and the retained window equals all pushed bytes.
#[test]
fn pane_buffer_no_compaction_under_threshold() {
    let cap = 64;
    let mut buf = PaneBuffer::new(cap);

    // Push under the hysteresis threshold (cap + cap/2 = 96).
    buf.push(b"hello"); // 5 bytes
    buf.push(b" world"); // 6 bytes

    assert_eq!(buf.base(), 0, "no compaction → base stays at 0");
    assert_eq!(buf.end(), 11);
    assert_eq!(buf.retained().len(), 11);

    let (start, bytes) = buf.delta(0);
    assert_eq!(start, 0);
    assert_eq!(&bytes, b"hello world");
}

/// UTF-8 boundary safety: compaction advances the cut to the next UTF-8 char
/// boundary (≤3 extra bytes) so the retained window never starts mid-codepoint.
#[test]
fn pane_buffer_compaction_respects_utf8_boundary() {
    let cap = 8;
    let mut buf = PaneBuffer::new(cap);

    // Push multibyte UTF-8 content past the compaction threshold.
    // "é" is 2 bytes (0xC3 0xA9); "€" is 3 bytes (0xE2 0x82 0xAC).
    let multibyte = "é€é€é€é€é€é€é€é€"; // 20 bytes
    buf.push(multibyte.as_bytes());
    // Push more to trigger compaction.
    buf.push(multibyte.as_bytes()); // 40 bytes total, cap=8, threshold=12

    assert!(buf.base() > 0, "compaction must have occurred");
    // The retained window must be valid UTF-8 (no mid-codepoint start).
    let retained = String::from_utf8(buf.retained().to_vec());
    assert!(retained.is_ok(), "retained window must be valid UTF-8 after compaction");
}

// ─────────────────── freshen_worktree cleanup ───────────────────

/// freshen_worktree discards ALL prior-run state: uncommitted tracked edits AND
/// untracked files. A Bridge pane must never start on a stale base.
#[test]
fn freshen_discards_uncommitted_edits_and_untracked_files() {
    let repo = make_repo("freshen-dirty");

    let wt = add_worktree(&repo, "freshen-dirty").unwrap();

    // Simulate prior-run state: modify a tracked file + add an untracked file.
    std::fs::write(wt.cwd.join("README.md"), "stale edit").unwrap();
    std::fs::write(wt.cwd.join("untracked.txt"), "stale untracked").unwrap();

    // Verify the dirty state exists.
    let status = git_out(&wt.root, &["status", "--porcelain"]);
    assert!(!status.is_empty(), "worktree must be dirty before freshen");

    // Freshen to the repo's HEAD (the clean base).
    let head = git_out(&repo, &["rev-parse", "HEAD"]);
    freshen_worktree(&wt, &head).unwrap();

    // The worktree must be clean: tracked file restored, untracked file gone.
    let status_after = git_out(&wt.root, &["status", "--porcelain"]);
    assert!(
        status_after.is_empty(),
        "worktree must be clean after freshen, got: {status_after}"
    );
    assert_eq!(
        std::fs::read_to_string(wt.cwd.join("README.md")).unwrap(),
        "initial",
        "tracked file restored to committed content"
    );
    assert!(
        !wt.cwd.join("untracked.txt").exists(),
        "untracked file removed by clean -fd"
    );

    remove_worktree(&wt.git_root, "freshen-dirty", &wt.root).unwrap();
    cleanup_repo(&repo);
}

/// freshen_worktree is a no-op when the worktree is already clean at the target
/// (no destructive op). A freshly-created worktree (already at main) is untouched.
#[test]
fn freshen_is_noop_on_clean_worktree() {
    let repo = make_repo("freshen-clean");

    let wt = add_worktree(&repo, "freshen-clean").unwrap();
    let head = git_out(&repo, &["rev-parse", "HEAD"]);

    // The worktree is already clean at HEAD → freshen is a no-op.
    freshen_worktree(&wt, &head).unwrap();

    // Still clean, still at HEAD.
    let status = git_out(&wt.root, &["status", "--porcelain"]);
    assert!(status.is_empty(), "clean worktree stays clean after no-op freshen");
    let wt_head = git_out(&wt.root, &["rev-parse", "HEAD"]);
    assert_eq!(wt_head, head, "worktree HEAD unchanged after no-op freshen");

    remove_worktree(&wt.git_root, "freshen-clean", &wt.root).unwrap();
    cleanup_repo(&repo);
}

/// freshen_worktree to a specific target SHA (not HEAD): resets the branch to that
/// SHA and cleans. Useful for pinning a Bridge pane to a specific merge-base.
#[test]
fn freshen_to_specific_target_sha() {
    let repo = make_repo("freshen-sha");

    // Create a second commit to have a non-HEAD target.
    std::fs::write(repo.join("second.txt"), "second").unwrap();
    git(&repo, &["add", "."]);
    git(
        &repo,
        &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "second"],
    );
    let second = git_out(&repo, &["rev-parse", "HEAD"]);
    let first = git_out(&repo, &["rev-parse", "HEAD~1"]);

    let wt = add_worktree(&repo, "freshen-sha").unwrap();
    // The worktree starts at `second` (the latest commit).
    assert_eq!(git_out(&wt.root, &["rev-parse", "HEAD"]), second);

    // Dirty the worktree.
    std::fs::write(wt.cwd.join("README.md"), "dirty").unwrap();

    // Freshen to `first` (the earlier commit).
    freshen_worktree(&wt, &first).unwrap();

    // The worktree is now at `first`, clean.
    assert_eq!(git_out(&wt.root, &["rev-parse", "HEAD"]), first);
    let status = git_out(&wt.root, &["status", "--porcelain"]);
    assert!(status.is_empty(), "worktree clean after freshen to target SHA");
    // second.txt should NOT exist (it was added in the second commit).
    assert!(!wt.cwd.join("second.txt").exists(), "second commit's file gone after reset to first");

    remove_worktree(&wt.git_root, "freshen-sha", &wt.root).unwrap();
    cleanup_repo(&repo);
}

// ─────────────────── full lifecycle cascade ───────────────────

/// Full lifecycle: add → use (write files) → freshen (discard) → remove. Each
/// step's cleanup propagates to the next: freshen discards the use-phase state,
/// and remove discards the worktree entirely.
#[test]
fn full_lifecycle_add_use_freshen_remove() {
    let repo = make_repo("lifecycle");

    // Add.
    let wt = add_worktree(&repo, "lifecycle-ws").unwrap();
    assert!(wt.root.exists());

    // Use: write files (simulating an agent's work).
    std::fs::write(wt.cwd.join("agent-output.txt"), "agent wrote this").unwrap();
    std::fs::create_dir_all(wt.cwd.join("subdir")).unwrap();
    std::fs::write(wt.cwd.join("subdir/file.txt"), "nested").unwrap();

    // Freshen: discard all use-phase state.
    let head = git_out(&repo, &["rev-parse", "HEAD"]);
    freshen_worktree(&wt, &head).unwrap();
    assert!(!wt.cwd.join("agent-output.txt").exists(), "use-phase file discarded by freshen");
    assert!(!wt.cwd.join("subdir").exists(), "use-phase dir discarded by freshen");

    // Remove: discard the worktree entirely.
    remove_worktree(&wt.git_root, "lifecycle-ws", &wt.root).unwrap();
    assert!(!wt.root.exists(), "worktree dir removed");

    // Verify no branch remains.
    let branches = git_out(&repo, &["branch", "--list", "agent-teams/lifecycle-ws"]);
    assert!(branches.is_empty(), "branch removed");

    cleanup_repo(&repo);
}

/// workspace_key extraction: the team-shared memory key is correctly derived from
/// pane ids. This is the cleanup-scoping contract — panes in the same team share
/// one memory store, and the key must be stable across add/remove cycles.
#[test]
fn workspace_key_is_stable_for_team_panes() {
    // Pane ids are <workspace>-p<N>; the key is the <workspace> prefix.
    assert_eq!(workspace_key("ws28901x0-p0"), "ws28901x0");
    assert_eq!(workspace_key("ws28901x0-p1"), "ws28901x0");
    assert_eq!(workspace_key("ws28901x0-p10"), "ws28901x0");

    // No -p<digits> suffix → falls back to the whole id (degrades to per-pane).
    assert_eq!(workspace_key("ws28901x0"), "ws28901x0");
    assert_eq!(workspace_key("ws-p"), "ws-p"); // -p but no digits after
    assert_eq!(workspace_key("ws-pabc"), "ws-pabc"); // -p but non-digit suffix
}
