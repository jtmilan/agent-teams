//! `collision-radar` binary — the runnable pre-flight pass.
//!
//! GATED OFF in production (not in `tauri.conf` `externalBin`): advisory only, owns no
//! PTY, sets no state. It discovers the live fleet and prints — ranked worst-first —
//! the files ≥2 panes are about to fight over, so an operator (or Bridge) can resequence
//! BEFORE the fold turns the overlap into a conflict.
//!
//! ## Usage
//! ```text
//! collision-radar                 # discover live fleet (registry → worktree fallback)
//! collision-radar --base develop  # diff each pane against `develop` instead of `main`
//! collision-radar --json          # emit the CollisionReport as JSON (GUI/MCP feed)
//! collision-radar --strict        # exit non-zero when any High-severity collision exists
//! ```
//!
//! Discovery order: the app's LiveRegistry (`agent_teams_core::read_registry`) first;
//! if the app is down (no registry) it falls back to `git worktree list` from the cwd.

use std::path::PathBuf;

use collision_radar::{
    analyze, discover_from_worktrees, discover_panes, CollisionReport, PaneChanges, Severity,
};

/// Resolve the app's `state_root` (mirrors the daemon/hook convention) so the radar
/// reads the SAME `agent-teams-live.json` sibling the app writes.
fn resolve_state_root() -> PathBuf {
    if let Ok(dir) = std::env::var("AGENT_TEAMS_STATE_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/agent-teams")
}

struct Args {
    base: String,
    json: bool,
    strict: bool,
}

fn parse_args() -> Args {
    let mut base = "main".to_string();
    let mut json = false;
    let mut strict = false;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--base" => base = it.next().unwrap_or_else(|| "main".to_string()),
            "--json" => json = true,
            "--strict" => strict = true,
            other => eprintln!("collision-radar: ignoring unknown arg {other:?}"),
        }
    }
    Args { base, json, strict }
}

fn main() {
    let args = parse_args();

    // Discover live fleet: registry first, then a worktree-list fallback from cwd.
    let state_root = resolve_state_root();
    let mut fleet = discover_panes(&state_root, &args.base);
    if fleet.is_empty() {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        match discover_from_worktrees(&cwd, &args.base) {
            Ok(p) => fleet = p,
            Err(e) => {
                eprintln!("collision-radar: no live registry and worktree scan failed: {e}");
            }
        }
    }

    let report = analyze(&fleet);

    if args.json {
        // The serde-able projection — what a future GUI "radar" panel / MCP tool reads.
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        print_human(&report, &fleet, &args.base);
    }

    // Advisory by default (exit 0). `--strict` makes a High collision a hard failure
    // so a pre-fold CI/hook step can BLOCK on it. TODO(prototype): wire this into the
    // Bridge fold path as a gate the operator can override.
    if args.strict && report.worst() >= Severity::High {
        std::process::exit(2);
    }
}

fn sev_tag(s: Severity) -> &'static str {
    match s {
        Severity::High => "HIGH  ",
        Severity::Medium => "MEDIUM",
        Severity::Low => "LOW   ",
        Severity::Info => "INFO  ",
    }
}

fn print_human(report: &CollisionReport, fleet: &[PaneChanges], base: &str) {
    println!("── Collision Radar ─────────────────────────────────────────");
    println!("base ref : {base}");
    println!("panes    : {}", report.pane_count);
    for p in fleet {
        println!("           · {} ({} file(s))", p.pane_id, p.files.len());
    }

    if report.clean {
        println!("\n✓ CLEAN — no two panes touch the same file. Safe to fold.");
        return;
    }

    println!("\n⚠ {} collision(s):", report.collisions.len());
    for c in &report.collisions {
        println!(
            "  [{}] {:<40} {}",
            sev_tag(c.severity),
            c.path,
            c.panes.join(" ∩ ")
        );
    }

    if !report.pairs.is_empty() {
        println!("\n  pair overlap (do not fold high-overlap pairs concurrently):");
        for p in &report.pairs {
            println!("    {} ∩ {} → {} shared file(s)", p.a, p.b, p.shared);
        }
    }
    println!(
        "\n  worst severity: {}. Resequence or assign one owner per hot file before fold.",
        sev_tag(report.worst()).trim()
    );
}

// A tiny self-check so `cargo test -p collision-radar` exercises the bin's wiring too
// (the heavy logic lives in the lib's tests). Uses the public lib API only.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_print_does_not_panic_on_clean_and_dirty() {
        let clean: Vec<PaneChanges> = vec![PaneChanges::new("p0", ["a.rs".to_string()])];
        let r = analyze(&clean);
        print_human(&r, &clean, "main");

        let dirty = vec![
            PaneChanges::new("p0", ["app/src/main.js".to_string()]),
            PaneChanges::new("p1", ["app/src/main.js".to_string()]),
        ];
        let r = analyze(&dirty);
        assert!(!r.clean);
        print_human(&r, &dirty, "main");
    }

    #[test]
    fn resolve_state_root_honors_env() {
        // Sanity: the override path is respected (no IO).
        std::env::set_var("AGENT_TEAMS_STATE_DIR", "/tmp/cr-state");
        assert_eq!(resolve_state_root(), PathBuf::from("/tmp/cr-state"));
        std::env::remove_var("AGENT_TEAMS_STATE_DIR");
    }
}
