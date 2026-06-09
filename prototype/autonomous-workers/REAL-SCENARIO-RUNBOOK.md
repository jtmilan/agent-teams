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

## First, a smoke test (prove the loop before a real repo)

On the throwaway `~/flywheel-verify` (it has a seeded `combine()` bug in `src/lib.rs`):
- Flywheel · **harness = claude** · **Workers = 2** · Goal:
  `Fix the bug in combine() in src/lib.rs so the failing test passes — it should add, not subtract.`
- Expect **✓ Verified + PR**. If you get that, the engine is good end-to-end → move to your real repo.

## Run it

1. Press **Flywheel**. You do NOT need to open a workspace first (P3):
  - If no agent is open, the modal shows a **Repo folder** field → enter your real repo path.
  - Goal = your idea/plan — **see "Writing a goal that produces a PR" below** (this is where runs fail).
  - **Harness = claude** (most reliable). Weak models thrash on ambiguity (a deepseek run looped to
    max-turns and produced no commit). Model = default.
  - **Workers = the number of genuinely SEPARABLE sub-tasks** (often just 2). NOT "more = better" —
    see the worker-count rule below.
2. **Start cycle** → first time per repo it asks you to **Arm this repo** (§9.3) — click again to confirm.
  (Workers exec arbitrary code there; arming is the trust decision. Use a repo you own.)

## Writing a goal that produces a PR (the #1 thing that fails)

A real run got **✓ Verified but NO PR** purely from a bad goal. The rules:

1. **Reference only things that EXIST in the repo.** A goal naming a file that isn't there
   (`src/api.rs` on a repo that only has `src/lib.rs`) makes a worker thrash trying to invent it →
   it hits max-turns → **never commits**. Name real files/functions, or describe the change abstractly
   enough that the worker finds the spot.
2. **Match worker count to separable work.** Every dispatched worker MUST end up committing, or the
   **partial-run guard HOLDS the PR** (1 of N committed ≠ a full pass — by design). So:
   - One focused change → **1 worker**.
   - Two clearly-independent changes → **2 workers**.
   - Don't pad with extra workers — a worker with nothing concrete to do thrashes + blocks the PR for
     the others. (The orchestrator right-sizes DOWN when it can, but a multi-ask goal can pin them.)
3. **Make it concrete + testable.** "Fix X in file Y so the tests pass" works; "improve the codebase"
   doesn't (nothing to commit/verify). The cargo gate is the arbiter — give it something to verify.

Good: `Fix the off-by-one in parse_range() in src/scan.rs and add a test for the empty-input case.`
Bad: `Add input validation to src/api.rs` (when there is no src/api.rs) · `Refactor everything`.

## What happens (autonomously)

idea → orchestrator splits into per-worker slices (auto-role) → headless workers fix + **commit** in
isolated worktrees (push-DENIED by §9.2; killable as a group by §9.4) → fold (git fast-path) → **if
they collide on the same lines, the P2 coordinator reconciles** them into one coherent change →
`cargo test` over the merged tree (the only arbiter) → verdict → on a clean Pass, **a PR is opened**
(never merged — you review + merge).

## Read the result (History panel)

- **✓ Verified + PR** → tested merge; review + merge the PR. Re-pressing opens a NEW PR.
- **✓ Verified, NO PR** ("Nothing was merged…") → the tests pass, but the auto-PR was **HELD** because
  **not every worker committed** (the partial-run guard) — typically a worker thrashed on a part of the
  goal that didn't fit the repo. The committed work is real; re-run with a tighter goal / fewer workers
  to get the PR. (This is the case the bad goal above produced.)
- **✓ Report ready (advisory)** → report-only run (no code changed) — read the report.
- **✕ Needs review (Hold/Reject)** → the test gate didn't pass / couldn't reconcile → auto-PR HELD;
open the report (top explains why).
- Each row shows harness · model · ⏱ duration · cost; the **Model benchmarks** rollup compares them.

## Troubleshooting

- **"✓ Verified but no PR / Nothing was merged"** → a worker didn't commit (partial run). Cause is
  almost always the goal asking for work that doesn't fit the repo, or too many workers. Tighten the
  goal to real files + use fewer workers. (Open the report — it names which worker did/didn't, and why.)
- **A worker hits "max conversation turns (30)"** → it's thrashing (usually an impossible/ambiguous
  sub-task, or a weak model). Use claude; make the goal concrete; reduce workers.
- **"isn't armed for autonomous runs — Click again to ARM"** → the §9.3 trusted-repo confirm; click
  Start cycle a second time within 6s. Expected on the first run per repo.
- **"no free capacity"** → the concurrency cap is full (idle panes don't count, but live/working ones
  do). Close some panes or run from a fresh 1-pane / auto-created workspace.
- **The coordinator never shows "coordinating an intelligent merge…"** → normal. It only fires when two
  workers edit the SAME lines; the orchestrator usually slices disjointly (no conflict). Not a failure.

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

