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

## A. Security crash-reclaim (PR #163 — the HIGH fix) — ✅ DONE (driven 2026-06-09, PASS)

Confirmed a worker worktree recorded at spawn IS reclaimed by the startup sweep after a crash.

- [x] Fired a claude delegate via the dev socket on `flywheel-verify` → worker worktree
      `<repo>/.agent-teams-worktrees/<run>-w0` + a `worktree_registry` line both appeared (#163).
- [x] `kill -9` the app (no DelegateGuard) → the worktree + registry entry SURVIVED, as clean
      one-record-per-line JSONL (#170 — the pre-flight caught + fixed a trailing-newline
      corruption that would have made the entry unparseable → leaked).
- [x] Relaunch → `sweep_orphan_worktrees` reclaimed the CLEAN worker worktree (+ its
      `agent-teams/<run>-w0` branch); registry rewritten without it; `main` untouched at the seed.
      (claude committed on its own branch — cwd honored, no escape.)
- [x] MEDIUM residual confirmed live: the orphaned worker child kept running after the crash
      (reparented to init) — intentionally NOT restart-killed (pid-reuse hazard); its worktree
      IS reclaimed.

## B. cursor write loop — ✅ DONE (operator-verified 2026-06-09: ✓ Verified + real PR)

argv is unit-tested (`--force --trust`); the live write→commit→fold→test→PR loop is confirmed.

- [x] 1-pane workspace, harness = **cursor**, on `flywheel-verify` (bug present). Fire `flywheel_apply`.
- [x] Cursor worker edits `combine()` (a-b → a+b) + commits on `agent-teams/<wid>`.
- [x] Controller folds → `cargo test` PASSES → verdict ✓Verified.
- [x] With `flywheel_ship:true`: a real PR opens on `jtmilan/flywheel-verify` (push integ branch + `gh pr
  ```
  create`, NEVER merges). ⚠️ **§9.2:** cursor `--force` CAN push — this is why it's throwaway-only.
  The throwaway repo's only remote is the safe verify repo; do NOT run cursor write-mode against a repo
  whose remote you care about until §9.2 (env credential strip + scoped pre-push) is built.
  ```

## C. opencode write loop (scoreboard ⬜ → ✅) — isolation VERIFIED, gate LIFTED

✅ **2026-06-09: `--dir` confinement live-verified, write-gate lifted.** History: opencode IGNORED the
spawn cwd (followed the worktree's `.git` file to the parent repo, committed onto `~/flywheel-verify`'s
`main` — sandbox escape). Fixes: `opencode run --dir <worktree>` (#167) + report-only
skip-permissions (#168). A gated report-only run then PROVED confinement: the worker's edit landed as
`M src/lib.rs` **inside its isolated worktree** (run ground-truth diff) while the parent `main` stayed
untouched at the seed → `effective_write_mode` gate removed (the seam stays for future unproven
harnesses).

**Remaining live check (the full write loop):**

- [x] Fire `flywheel_apply` + `flywheel_ship` with harness=opencode on `flywheel-verify` (bug seeded).
- [x] Expect: worker edits + commits on `agent-teams/<wid>` IN the worktree → fold → `cargo test`
  ```
  PASS → ✓ Verified → real PR. Spot-check `~/flywheel-verify` `main` stays at the seed.
  ```
- [x] Same §9.2 caveat (`--dangerously-skip-permissions` can push) → throwaway-only.

> Reminder: a `core/supervisor` change needs a FULL dev restart (`tauri dev` watches only
> `app/src-tauri`). Rebuild the delegate-live dev app before re-testing.

---

## Not in this checklist (build work, not live-fire)

- `**flywheel_tail` extraction (SYNTHESIS P0 other half)** — a `delegate-live`-gated refactor of the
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