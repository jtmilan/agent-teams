# GUI live-fire checklist — the one armed dev session

Everything below needs the **armed dev app** (a real PTY + the socket listener + the gates flipped),
so it can't be done headless. Run it ONCE, in order; ~20 min. Tick each box.

## Setup (once)

1. Build + run the isolated dev app **with the live body compiled in**:
   `--features delegate-live` via the `scripts/dev-isolated.sh` pattern (isolated
   `com.jeffrymilan.agentteams.dev`, state at `~/Library/Application Support/agent-teams-dev/state`).
   A `core/supervisor` change needs a FULL dev restart (`tauri dev` watches only `app/src-tauri`).
2. Arm `~/Library/Application Support/agent-teams-dev/mcp-config.json` (SIBLING of state_root, survives
   the startup wipe): `allow_mutations:true`, `autonomy_ceiling:1`, `flywheel_apply:true`. Add
   `flywheel_ship:true` only for the PR steps. The controller reads these FRESH per run — no restart.
3. Target repo `~/flywheel-verify` (GitHub `jtmilan/flywheel-verify`, ssh-alias origin, `combine()` a-b
   bug, `bridge-tests.json`, HEAD==main). Re-seed the bug if a prior run fixed main.
4. **Cap:** use a **1-pane workspace** on the target (or raise the Scheduler cap), else the budget gate
   says "no free capacity". (The P2 fix auto-defaults the cap from cores + frees idle panes, so on a
   ≥4-core box a small workspace should now have headroom — confirm in passing.)

---

## A. Security crash-reclaim (PR #163 — the HIGH fix)

Confirms a worker worktree recorded at spawn IS reclaimed by the startup sweep after a crash.

- [ ] Fire a `flywheel_apply` delegation (claude worker) on `flywheel-verify`.
- [ ] **Mid-run, force-quit the app** (simulate a crash — `kill -9` the app process, do NOT use the in-app Stop).
- [ ] On disk: a worker worktree under `<repo>/.agent-teams-worktrees/<run>-w0` AND a line for it in the
      persistent `worktree_registry` still exist (the in-memory guard never ran).
- [ ] Relaunch the dev app. `sweep_orphan_worktrees` runs at startup → the CLEAN worker worktree is
      git-removed (its `agent-teams/<run>-w0` branch too); a DIRTY one (uncommitted) is KEPT + logged.
      The registry is rewritten without the swept entry.
- [ ] Fire a NORMAL `flywheel_apply` run to completion → worktrees swept by `DelegateGuard`, the
      registry has no leftover worker entry (`registry_remove` ran).

## B. cursor write loop (scoreboard ⬜ → ✅)

argv is unit-tested (`--force --trust`); this confirms the live write→commit→fold→test→PR.

- [ ] 1-pane workspace, harness = **cursor**, on `flywheel-verify` (bug present). Fire `flywheel_apply`.
- [ ] Cursor worker edits `combine()` (a-b → a+b) + commits on `agent-teams/<wid>`.
- [ ] Controller folds → `cargo test` PASSES → verdict ✓Verified.
- [ ] With `flywheel_ship:true`: a real PR opens on `jtmilan/flywheel-verify` (push integ branch + `gh pr
      create`, NEVER merges). ⚠️ **§9.2:** cursor `--force` CAN push — this is why it's throwaway-only.
      The throwaway repo's only remote is the safe verify repo; do NOT run cursor write-mode against a repo
      whose remote you care about until §9.2 (env credential strip + scoped pre-push) is built.

## C. opencode write loop (scoreboard ⬜ → ✅) — GATED, needs isolation verify first

⚠️ **opencode is currently GATED to report-only** (`supervisor::effective_write_mode`). Live-fire on
2026-06-09 found opencode IGNORES the spawn cwd: it followed the worktree's `.git` file to the parent
repo and **committed onto `~/flywheel-verify`'s `main`**, escaping the sandbox + collapsing the PR-gate
diff (→ advisory verdict, no PR). Fix shipped: pass `opencode run --dir <worktree>`. Until you confirm
`--dir` actually confines opencode's edits+commits to the worktree, write-mode stays downgraded to
report-only (the controller says-back a note when it gates).

**Isolation verify (do this FIRST, before flipping opencode write back on):**
- [ ] Fire an opencode run with `flywheel_apply` on `flywheel-verify`. It will run **report-only**
      (gated) — confirm the say-back "opencode write-mode is gated to report-only…".
- [ ] Temporarily flip opencode back to write (remove the `OpenCode` arm from `effective_write_mode`),
      rebuild the dev app, fire again, and **assert in the worker log** that the `apply_patch`/edit
      targets `…/.agent-teams-worktrees/<wid>/src/lib.rs` (NOT `…/flywheel-verify/src/lib.rs`) and the
      commit lands on `agent-teams/<wid>` — `~/flywheel-verify` `main` must stay at the seed.
- [ ] If `--dir` confines it: remove the gate permanently → opencode joins B's write→commit→fold→
      test→PR loop. If it does NOT: keep the gate; opencode needs a full clone (not a git-worktree) to
      isolate. Either way same §9.2 caveat (`--dangerously-skip-permissions` can push) → throwaway-only.

> Reminder: a `core/supervisor` change needs a FULL dev restart (`tauri dev` watches only
> `app/src-tauri`). Rebuild the delegate-live dev app before re-testing.

---

## Not in this checklist (build work, not live-fire)

- **`flywheel_tail` extraction (SYNTHESIS P0 other half)** — a `delegate-live`-gated refactor of the
  controller tail. Deferred precisely because it should be verified IN this armed session right after it's
  written (so its behavior is checked live, not shipped blind). Build it, then re-run step A/B to confirm
  the extracted tail behaves identically.
- **The split&merge coordinator (P2+)** — the headline; gated behind `flywheel_apply`, security-review-owed
  (this is a SUPERSET of the delegate-live review already delivered).
- **§9.2 structural push-denial** — required before ANY non-throwaway non-claude write-mode.

---

## After a green run

Flip `delegate-live` ON is a deliberate human action (a security gate is not self-authorizable). The
automated P1 review (`P1-SECURITY-REVIEW-VERDICT.md`) returned APPROVE conditional on the HIGH fix (landed,
PR #163). With A–C green, the gate is cleared for **throwaway-repo** use; keep `flywheel_ship` to throwaway
repos until §9.2 lands.
