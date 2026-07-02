//! Agent Teams — **Collision Radar** (prototype, unrequested feature).
//!
//! ## The problem this fills (nobody asked, everybody bleeds)
//! The Bridge orchestration model fans a goal out to N parallel panes, each in its
//! own git worktree, then folds the committed branches back together. When two panes
//! independently edit the SAME file, the fold/assembler produces a conflict — and the
//! team only discovers it AFTER the expensive work is done. This is the single most
//! repeated footgun in this project's history: shared-main collisions, the fold
//! base/HEAD mismatch, "dispatch over an active fleet", the assembler resetting a
//! pane's branch. Every one of those is the same root cause — *two panes touched
//! overlapping files and nothing warned anyone up front*.
//!
//! The Collision Radar is the missing **pre-flight pass**: given the live fleet, it
//! computes each pane's changed-file set and reports — ranked by severity — exactly
//! which files ≥2 panes are about to fight over, BEFORE the fold runs. Advisory only.
//!
//! ## Architecture: pure core, side-effecting shell
//! Three layers, deliberately separated so the dangerous part (git/IO) never touches
//! the part that must be exhaustively unit-tested (the overlap math):
//!
//! 1. [`analyze`] / [`analyze_with`] — **PURE.** `&[PaneChanges] -> CollisionReport`.
//!    Zero git, zero IO, fully deterministic → the spec gate (RED-first testable
//!    with hand-built file sets). This mirrors core/mcp's "ranking is single-source
//!    and pure; the wire projection lives beside it" discipline.
//! 2. [`changes_for_worktree`] — **git shell.** Derives one pane's `PaneChanges` from
//!    a worktree path + base ref via `std::process::Command` (no git2 native dep).
//!    Crucially bases the diff on `merge-base(HEAD, base)` — encoding the
//!    [[fold-base-head-mismatch]] lesson so the radar reports the pane's OWN delta,
//!    not the whole branch drift.
//! 3. [`discover_panes`] / [`discover_from_worktrees`] — **discovery.** Finds the live
//!    fleet by REUSING `agent_teams_core::read_registry` (the LiveRegistry SSOT — never
//!    redefined here), with a `git worktree list` fallback when the app is down.
//!
//! ## Severity model (deterministic, defensible)
//! A file touched by exactly ONE pane is never a collision. For files touched by ≥2:
//! * **Lockfiles** (`Cargo.lock`, `bun.lock`, …) → [`CollisionKind::LockfileContention`],
//!   always [`Severity::Low`]: expected on parallel adds, mechanically regenerated,
//!   should NOT drown real conflicts. (Memory: `--no-merged` overcounts; lockfiles lie.)
//! * **Hot/SSOT files** (`app/src/main.js`, `Cargo.toml`, the tauri `lib.rs`) →
//!   [`CollisionKind::HotFileOverlap`], always [`Severity::High`]: these are the
//!   load-bearing chokepoints whose overlaps historically cause the worst folds.
//! * **Everything else** → [`CollisionKind::SourceOverlap`]: [`Severity::Medium`] for
//!   2 panes, [`Severity::High`] for ≥3 (a 3-way fight is rarely auto-resolvable).
//!
//! ## What this is NOT (scope guard)
//! It does not block, it does not edit, it does not merge. It is a *radar* — it tells
//! you where the icebergs are; steering is still the operator's (or Bridge's) job.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// One pane's claim on the tree: the set of repo-relative files it has changed.
///
/// `files` is a `BTreeSet` so the set is deduped + deterministically ordered — the
/// report must be byte-stable across runs (it feeds a diff-able JSON projection).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaneChanges {
    /// Stable pane identity (e.g. `ws26576x0-p0`, or the worktree dir name).
    pub pane_id: String,
    /// Repo-relative paths this pane has touched (committed-since-fork ∪ working tree).
    pub files: BTreeSet<String>,
}

impl PaneChanges {
    /// Build from any string id + any iterator of paths. Convenience for tests and
    /// for the git layer alike.
    pub fn new(pane_id: impl Into<String>, files: impl IntoIterator<Item = String>) -> Self {
        PaneChanges {
            pane_id: pane_id.into(),
            files: files.into_iter().collect(),
        }
    }
}

/// Collision severity, ordered low→high so callers can `>=` filter and sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
}

/// Why a file is flagged. Drives both severity and how the operator should react.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CollisionKind {
    /// ≥2 panes touch the same ordinary source file → real fold conflict risk.
    SourceOverlap,
    /// ≥2 panes touch a known hot/SSOT file (main.js, Cargo.toml, tauri lib.rs).
    HotFileOverlap,
    /// ≥2 panes touch a lockfile — expected, mechanically regenerable, low fear.
    LockfileContention,
}

/// One flagged file: the panes fighting over it, the kind, the severity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileCollision {
    /// Repo-relative path under contention.
    pub path: String,
    /// The pane ids touching it (sorted, ≥2 by construction).
    pub panes: Vec<String>,
    pub kind: CollisionKind,
    pub severity: Severity,
}

/// Pairwise overlap count — "panes A and B share N files". The pairwise view is the
/// useful one for *sequencing*: high-overlap pairs should not fold concurrently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairOverlap {
    pub a: String,
    pub b: String,
    /// Number of files BOTH panes touch.
    pub shared: usize,
}

/// The full radar reading — the serde-able projection a GUI/MCP panel can render.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CollisionReport {
    /// Per-file collisions, sorted severity-desc then path-asc (worst first).
    pub collisions: Vec<FileCollision>,
    /// Per-pair overlap counts, sorted shared-desc then (a,b)-asc.
    pub pairs: Vec<PairOverlap>,
    /// How many panes were analyzed (denominator for "fleet looks clean").
    pub pane_count: usize,
    /// True iff there are zero collisions — the "safe to fold" green light.
    pub clean: bool,
}

impl CollisionReport {
    /// Highest severity present, or `Info` when clean. Lets a caller gate on
    /// `report.worst() >= Severity::High` for a strict pre-fold check.
    pub fn worst(&self) -> Severity {
        self.collisions
            .iter()
            .map(|c| c.severity)
            .max()
            .unwrap_or(Severity::Info)
    }
}

/// Classification policy: which files are "hot" and which are lockfiles. Seeded from
/// this repo's actual chokepoints, but injectable so the radar is reusable on any repo.
///
/// DESIGN: matching is by exact repo-relative path OR by basename — a lockfile is a
/// lockfile wherever it sits, but a hot SSOT file is path-specific (only the real
/// `app/src/main.js` is the chokepoint, not any `main.js`).
#[derive(Debug, Clone)]
pub struct Policy {
    /// Exact repo-relative paths treated as hot/SSOT.
    pub hot_files: BTreeSet<String>,
    /// Basenames treated as lockfiles wherever they appear.
    pub lockfile_names: BTreeSet<String>,
}

impl Default for Policy {
    fn default() -> Self {
        // Seeded from the files this project's own history flags as load-bearing.
        // TODO(prototype): make this config-driven (read a `.collision-radar.toml`
        // at the repo root) so each repo declares its own SSOT chokepoints.
        let hot_files = [
            "app/src/main.js",
            "app/src-tauri/src/lib.rs",
            "Cargo.toml",
            "tauri.conf.json",
            "app/src-tauri/tauri.conf.json",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let lockfile_names = ["Cargo.lock", "bun.lock", "package-lock.json", "yarn.lock"]
            .into_iter()
            .map(String::from)
            .collect();
        Policy {
            hot_files,
            lockfile_names,
        }
    }
}

impl Policy {
    fn basename(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }

    /// Classify a path that is ALREADY known to be shared by ≥2 panes.
    /// Precedence: lockfile → hot → ordinary source.
    fn classify(&self, path: &str, pane_count: usize) -> (CollisionKind, Severity) {
        if self.lockfile_names.contains(Self::basename(path)) {
            return (CollisionKind::LockfileContention, Severity::Low);
        }
        if self.hot_files.contains(path) {
            return (CollisionKind::HotFileOverlap, Severity::High);
        }
        let sev = if pane_count >= 3 {
            Severity::High
        } else {
            Severity::Medium
        };
        (CollisionKind::SourceOverlap, sev)
    }
}

/// Analyze a fleet with the default [`Policy`]. The headline entry point.
pub fn analyze(panes: &[PaneChanges]) -> CollisionReport {
    analyze_with(panes, &Policy::default())
}

/// Pure overlap analysis with an explicit policy. No git, no IO — deterministic.
pub fn analyze_with(panes: &[PaneChanges], policy: &Policy) -> CollisionReport {
    // file -> set of panes touching it (BTreeSet keeps pane lists sorted+deduped;
    // a pane listing the same file twice must not inflate the count).
    let mut by_file: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for p in panes {
        for f in &p.files {
            by_file
                .entry(f.as_str())
                .or_default()
                .insert(p.pane_id.as_str());
        }
    }

    // A collision is any file claimed by ≥2 DISTINCT panes.
    let mut collisions: Vec<FileCollision> = by_file
        .iter()
        .filter(|(_, panes)| panes.len() >= 2)
        .map(|(path, panes)| {
            let (kind, severity) = policy.classify(path, panes.len());
            FileCollision {
                path: (*path).to_string(),
                panes: panes.iter().map(|s| s.to_string()).collect(),
                kind,
                severity,
            }
        })
        .collect();
    // Worst first; stable tie-break by path so the report is byte-deterministic.
    collisions.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.path.cmp(&b.path))
    });

    // Pairwise overlap counts, derived from the same `by_file` index.
    let mut pair_counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for panes_on_file in by_file.values().filter(|s| s.len() >= 2) {
        let ids: Vec<&str> = panes_on_file.iter().copied().collect();
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                // ids are already sorted (BTreeSet) so (a,b) is canonical a<b.
                *pair_counts.entry((ids[i], ids[j])).or_default() += 1;
            }
        }
    }
    let mut pairs: Vec<PairOverlap> = pair_counts
        .into_iter()
        .map(|((a, b), shared)| PairOverlap {
            a: a.to_string(),
            b: b.to_string(),
            shared,
        })
        .collect();
    pairs.sort_by(|x, y| {
        y.shared
            .cmp(&x.shared)
            .then_with(|| (&x.a, &x.b).cmp(&(&y.a, &y.b)))
    });

    CollisionReport {
        clean: collisions.is_empty(),
        pane_count: panes.len(),
        collisions,
        pairs,
    }
}

// ─────────────────────────── git shell (side-effecting) ───────────────────────────

/// Derive one pane's [`PaneChanges`] from a worktree path and a base ref.
///
/// The changed-file set is the UNION of:
///   * committed-since-fork: `git diff --name-only <merge-base(HEAD,base)>..HEAD`
///   * uncommitted working tree: `git status --porcelain` (staged + unstaged + untracked)
///
/// We base on `merge-base(HEAD, base)` — NOT raw `base` — so a pane that forked from
/// an older `main` is not blamed for the whole branch drift (the [[fold-base-head-mismatch]]
/// lesson, encoded). The `pane_id` defaults to the worktree's directory name.
///
/// Returns an `io::Error` only when git itself cannot run; a repo with no changes
/// yields an empty (non-error) `PaneChanges`.
pub fn changes_for_worktree(worktree: &Path, base_ref: &str) -> std::io::Result<PaneChanges> {
    let pane_id = worktree
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let merge_base = run_git(worktree, &["merge-base", "HEAD", base_ref])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut files: BTreeSet<String> = BTreeSet::new();

    // Committed delta since the fork point (skip if merge-base is unknown — e.g. an
    // orphan branch with no common ancestor; the working-tree pass still applies).
    if let Some(base) = merge_base {
        if let Ok(out) = run_git(worktree, &["diff", "--name-only", &format!("{base}..HEAD")]) {
            files.extend(
                out.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(String::from),
            );
        }
    }

    // Uncommitted working tree. `--porcelain` is `XY <path>`; we take the path,
    // handling rename arrows (`old -> new`) by keeping the destination.
    if let Ok(out) = run_git(worktree, &["status", "--porcelain"]) {
        for line in out.lines() {
            if line.len() < 4 {
                continue;
            }
            let path_part = line[3..].trim();
            let path = path_part.rsplit(" -> ").next().unwrap_or(path_part);
            if !path.is_empty() {
                files.insert(path.to_string());
            }
        }
    }

    Ok(PaneChanges { pane_id, files })
}

/// Run a git subcommand in `cwd`, returning stdout as a `String`. Errors if git is
/// absent or exits non-zero (caller decides whether that is fatal or just "no data").
fn run_git(cwd: &Path, args: &[&str]) -> std::io::Result<String> {
    let out = Command::new("git").current_dir(cwd).args(args).output()?;
    if !out.status.success() {
        return Err(std::io::Error::other(format!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

// ─────────────────────────────── discovery layer ──────────────────────────────────

/// Discover the live fleet from the app's LiveRegistry and compute each pane's changes.
///
/// REUSES `agent_teams_core::read_registry` (the registry SSOT) — never redefines the
/// sibling path. Each [`agent_teams_core::LiveWorkspace`] that records a `repo`
/// (worktree path) becomes one [`PaneChanges`]. Workspaces without a repo path, or
/// whose worktree git read fails, are silently skipped (radar is best-effort).
///
/// Returns `Vec::new()` when the app is down (no registry) — the caller should then
/// fall back to [`discover_from_worktrees`].
pub fn discover_panes(state_root: &Path, base_ref: &str) -> Vec<PaneChanges> {
    let Some(reg) = agent_teams_core::read_registry(state_root) else {
        return Vec::new();
    };
    reg.workspaces
        .iter()
        .filter_map(|ws| {
            let repo = ws.repo.as_ref()?;
            let mut pc = changes_for_worktree(Path::new(repo), base_ref).ok()?;
            // Prefer the registry's stable workspace id over the dir name.
            pc.pane_id = ws.id.clone();
            Some(pc)
        })
        .collect()
}

/// Fallback discovery (app-down): enumerate `git worktree list --porcelain` for `repo`
/// and compute each linked worktree's changes. The main checkout is INCLUDED — a pane
/// that committed onto the shared main checkout is itself a collision source.
pub fn discover_from_worktrees(repo: &Path, base_ref: &str) -> std::io::Result<Vec<PaneChanges>> {
    let out = run_git(repo, &["worktree", "list", "--porcelain"])?;
    let mut panes = Vec::new();
    for line in out.lines() {
        // Porcelain blocks start with `worktree <abs-path>`.
        if let Some(path) = line.strip_prefix("worktree ") {
            let wt = Path::new(path.trim());
            if let Ok(pc) = changes_for_worktree(wt, base_ref) {
                // Only keep panes that actually touched something — a clean worktree
                // cannot collide and would just be noise in the report.
                if !pc.files.is_empty() {
                    panes.push(pc);
                }
            }
        }
    }
    Ok(panes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(id: &str, files: &[&str]) -> PaneChanges {
        PaneChanges::new(id, files.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_overlap_is_clean() {
        let fleet = [pc("p0", &["a.rs", "b.rs"]), pc("p1", &["c.rs", "d.rs"])];
        let r = analyze(&fleet);
        assert!(r.clean);
        assert_eq!(r.pane_count, 2);
        assert!(r.collisions.is_empty());
        assert!(r.pairs.is_empty());
        assert_eq!(r.worst(), Severity::Info);
    }

    #[test]
    fn two_pane_source_overlap_is_medium() {
        let fleet = [pc("p0", &["src/x.rs"]), pc("p1", &["src/x.rs"])];
        let r = analyze(&fleet);
        assert!(!r.clean);
        assert_eq!(r.collisions.len(), 1);
        let c = &r.collisions[0];
        assert_eq!(c.path, "src/x.rs");
        assert_eq!(c.kind, CollisionKind::SourceOverlap);
        assert_eq!(c.severity, Severity::Medium);
        assert_eq!(c.panes, vec!["p0".to_string(), "p1".to_string()]);
    }

    #[test]
    fn three_pane_source_overlap_escalates_to_high() {
        let fleet = [
            pc("p0", &["src/x.rs"]),
            pc("p1", &["src/x.rs"]),
            pc("p2", &["src/x.rs"]),
        ];
        let r = analyze(&fleet);
        assert_eq!(r.collisions[0].severity, Severity::High);
        assert_eq!(r.collisions[0].panes.len(), 3);
    }

    #[test]
    fn hot_file_overlap_is_high_even_for_two_panes() {
        let fleet = [
            pc("p0", &["app/src/main.js"]),
            pc("p1", &["app/src/main.js"]),
        ];
        let r = analyze(&fleet);
        assert_eq!(r.collisions[0].kind, CollisionKind::HotFileOverlap);
        assert_eq!(r.collisions[0].severity, Severity::High);
    }

    #[test]
    fn lockfile_contention_is_low_not_scary() {
        let fleet = [pc("p0", &["Cargo.lock"]), pc("p1", &["Cargo.lock"])];
        let r = analyze(&fleet);
        assert_eq!(r.collisions[0].kind, CollisionKind::LockfileContention);
        assert_eq!(r.collisions[0].severity, Severity::Low);
    }

    #[test]
    fn single_pane_file_never_collides() {
        let fleet = [
            pc("p0", &["solo.rs", "shared.rs"]),
            pc("p1", &["shared.rs"]),
        ];
        let r = analyze(&fleet);
        // Only shared.rs collides; solo.rs is the lone-pane file.
        assert_eq!(r.collisions.len(), 1);
        assert_eq!(r.collisions[0].path, "shared.rs");
    }

    #[test]
    fn collisions_sorted_worst_first() {
        let fleet = [
            pc("p0", &["Cargo.lock", "app/src/main.js", "src/z.rs"]),
            pc("p1", &["Cargo.lock", "app/src/main.js", "src/z.rs"]),
        ];
        let r = analyze(&fleet);
        // High (main.js) → Medium (z.rs) → Low (Cargo.lock).
        let sevs: Vec<Severity> = r.collisions.iter().map(|c| c.severity).collect();
        assert_eq!(sevs, vec![Severity::High, Severity::Medium, Severity::Low]);
        assert_eq!(r.worst(), Severity::High);
    }

    #[test]
    fn pairwise_overlap_counts_shared_files() {
        let fleet = [
            pc("p0", &["a.rs", "b.rs", "c.rs"]),
            pc("p1", &["a.rs", "b.rs"]),
            pc("p2", &["c.rs"]),
        ];
        let r = analyze(&fleet);
        // p0+p1 share {a,b}=2; p0+p2 share {c}=1; p1+p2 share nothing.
        assert_eq!(
            r.pairs[0],
            PairOverlap {
                a: "p0".into(),
                b: "p1".into(),
                shared: 2
            }
        );
        assert_eq!(
            r.pairs[1],
            PairOverlap {
                a: "p0".into(),
                b: "p2".into(),
                shared: 1
            }
        );
        assert_eq!(r.pairs.len(), 2);
    }

    #[test]
    fn duplicate_file_in_one_pane_does_not_self_collide() {
        // A pane listing the same file twice must not register as 2 panes.
        let one = pc("p0", &["dup.rs", "dup.rs"]);
        let r = analyze(&[one]);
        assert!(r.clean);
    }

    // ── git integration (real repo). `#[ignore]`d to keep the workspace gate fast +
    // hermetic — it shells to `git`, matching the codebase convention of marking
    // external/slow tests `#[ignore]` (e.g. the haiku/PTY tests). Run explicitly with
    // `cargo test -p collision-radar -- --ignored`.
    #[test]
    #[ignore = "needs a real `git`; run with --ignored"]
    fn changes_for_worktree_reads_committed_and_working_files() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NONCE: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cr-git-{}-{}",
            std::process::id(),
            NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let g = |args: &[&str]| run_git(&dir, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "t"]);
        std::fs::write(dir.join("base.txt"), "base").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "base"]);
        // A committed change on a feature branch + an uncommitted edit.
        g(&["checkout", "-q", "-b", "feat"]);
        std::fs::write(dir.join("committed.rs"), "x").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "feat"]);
        std::fs::write(dir.join("dirty.rs"), "y").unwrap();

        let pc = changes_for_worktree(&dir, "main").unwrap();
        assert!(
            pc.files.contains("committed.rs"),
            "committed delta missing: {:?}",
            pc.files
        );
        assert!(
            pc.files.contains("dirty.rs"),
            "working-tree change missing: {:?}",
            pc.files
        );
        assert!(
            !pc.files.contains("base.txt"),
            "pre-fork file must not appear: {:?}",
            pc.files
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
