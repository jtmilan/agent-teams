# Real-scenario runbook — plug in an idea, get a coordinated PR

The end state of Tracks A→B→C: point the autonomous engine at a **real repo** + an **idea/plan**,
and it runs idea → multi-harness workers → intelligent merge → tested → **one PR** for you to review.

## One-time setup

1. **Use the installed app** (`/Applications/Agent Teams.app`) — now built WITH `delegate-live` (Track C).
   It runs on production state, survives restarts, no terminal needed.
2. **Arm it** (the human security decision — it's OFF by default):
   - Settings → Autonomous delegation → **Arm** (sets `autonomy_ceiling=1`).
   - Set `allow_mutations: true` (and, for the PR step, `flywheel_ship: true`) in
     `~/Library/Application Support/agent-teams/mcp-config.json` (SIBLING of state_root; the
     controller reads it FRESH per run — no restart). For write-mode also set `flywheel_apply: true`.
   - These three (`allow_mutations` + `autonomy_ceiling≥1` + the `delegate-live` build) are the triple
     gate. Nothing autonomous runs until all three are on.

## Run it

3. Press **Flywheel**. You do NOT need to open a workspace first (P3):
   - If no agent is open, the modal shows a **Repo folder** field → enter your real repo path.
   - Goal = your idea/plan, e.g.:
     `Add input validation to the public API in src/api.rs and cover it with tests; one merged, tested change.`
   - Workers = 2–4, harness = claude (most reliable), Model = default.
4. **Start cycle** → first time per repo it asks you to **Arm this repo** (§9.3) — click again to confirm.
   (Workers exec arbitrary code there; arming is the trust decision. Use a repo you own.)

## What happens (autonomously)

idea → orchestrator splits into per-worker slices (auto-role) → headless workers fix + **commit** in
isolated worktrees (push-DENIED by §9.2; killable as a group by §9.4) → fold (git fast-path) → **if
they collide on the same lines, the P2 coordinator reconciles** them into one coherent change →
`cargo test` over the merged tree (the only arbiter) → verdict → on a clean Pass, **a PR is opened**
(never merged — you review + merge).

## Read the result (History panel)

- **✓ Verified + PR** → tested merge; review + merge the PR. Re-pressing opens a NEW PR.
- **✓ Report ready (advisory)** → report-only run (nothing changed) — read the report.
- **✕ Needs review (Hold/Reject)** → the test gate didn't pass / couldn't reconcile → auto-PR HELD;
  open the report (top explains why).
- Each row shows harness · model · ⏱ duration · cost; the **Model benchmarks** rollup compares them.

## Safety guarantees (what makes real-repo use OK)

- **Push-denied at the process level** (§9.2): a worker can `git commit` locally but cannot
  authenticate any `git push` — the controller's `flywheel_push_and_pr` is the ONE push path.
- **Worktree-isolated**: workers never touch your working tree; a crash's worktrees are reclaimed on
  next launch (#163/#170). The kill-switch reaps the whole process group (§9.4).
- **Trusted-repo gate** (§9.3): an unarmed repo is refused.
- **Human-merge-only**: the engine opens PRs; it never merges to your main.
- Still: it's **not a sandbox** (cargo build.rs/tests = code exec) — only arm repos you trust.

## Known limits (current)

- The orchestrator AVOIDS conflicts (disjoint slicing) → the P2 coordinator only fires when workers
  genuinely collide on the same lines (rare; it's the safety net). Verified deterministically in tests.
- Non-claude write-mode is push-safe (§9.2) but the coarse auto-approve flags are broad — claude is the
  most predictable worker/coordinator.
- Deferred P3 enhancements: heterogeneous per-slice harness, MCP inter-harness coordination.
