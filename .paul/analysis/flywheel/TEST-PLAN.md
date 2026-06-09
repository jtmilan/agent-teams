# Flywheel — staged live-verify test plan

The flywheel (Phases 0+2+3) is on main, v0.6.6, **gated default-OFF**. The integrated
flow (delegate → fix+commit → fold → cargo-test → PR) has **never executed once**. This
plan verifies it in TWO stages, gated by the two separate flags, on a THROWAWAY repo.
NEVER run the first arming on a repo you care about.

## Why two stages

`flywheel_apply` = the CONTAINED half (write+commit+fold+test → local integration branch).
`flywheel_ship` = the OUTWARD half (push branch + open a PR). They're separate ON PURPOSE:
prove the contained half across runs first; only then enable the push.

## Setup (satisfies both hard prereqs)

1. **Throwaway repo**, e.g. `~/flywheel-verify`:
   - Its `main` MUST carry `bridge-tests.json` (the model-free `core/*` gate). The integration
     tree is main-based → reads main's copy; without it, the fold tree falls back to the app
     crate → whisper-model build-fail → false REJECT. (`git show main:bridge-tests.json` must succeed.)
   - **`HEAD == main`** before arming. Workers fork from HEAD; the fold pins `--merge-base=main`.
     If they differ the merge pulls the whole HEAD−main delta (the tracked fold-base bug).
     Check: `git rev-parse HEAD == git rev-parse main`.
   - A real GitHub `origin` (only needed for Stage 2's PR).
   - **Seed a deliberate, model-free-crate bug** to fix (e.g. an obvious error-handling gap /
     `.unwrap()` in a `core/*` file that has a test), so workers have a real fix + the cargo
     gate can actually verify it.
2. Use the installed **delegate-live** app (v0.6.6). Open the throwaway repo as a workspace
   with ≥1 claude pane.
3. `mcp-config.json` (state dir): `allow_mutations: true`, `autonomy_ceiling: 1`. (Triple-gate
   = those two + the delegate-live build, already installed.)

## Stage 1 — the CONTAINED half (flywheel_apply ON, flywheel_ship OFF)

Arm `flywheel_apply: true`; leave `flywheel_ship: false`.

1. Press **Flywheel** → goal: *"Fix the error-handling gap in core/<file> — minimal, scoped to that crate."*
2. Watch: workers spawn (Delegations) → fix + commit on `agent-teams/<id>` → controller folds →
   `cargo test` against the MERGED tree → verdict card.
3. **EXPECT:** a verdict card (Pass on a good fix; the gate tests the merged tree). `final.md`
   written. A LOCAL branch `agent-teams/bridge-integ-<run>` holds the merged fix. **No push, no PR.**
4. **VERIFY by hand:** `cd .agent-teams-worktrees/bridge-integ-<run>`; `git diff main` shows ONLY
   the fix; `cargo test` green. Confirm verdict matches reality.
5. **Repeat / negatives:**
   - A *broken* fix goal → expect **HELD/REJECT**, NO integration PR (gate works).
   - Press **Stop** mid-run → workers halt at the next phase (≤3s), no PR, clean sweep.
   - `flywheel_apply: false` → report-only (no commit/fold) — confirm the contained gate is what enables writing.

Only proceed to Stage 2 once clean Passes are trustworthy and broken runs are correctly held.

## Stage 2 — the OUTWARD half (add flywheel_ship)

Arm `flywheel_ship: true` (keep `flywheel_apply`). Ensure the throwaway repo has a GitHub origin.

1. Press **Flywheel** → a fix goal.
2. **EXPECT:** on a CLEAN Pass, the controller pushes `agent-teams/bridge-integ-<run>` + opens a
   PR (base `main`). Completion card shows **"Open PR ↗"**; the parent pane says "PR opened — review + merge."
3. **VERIFY:** the PR exists on GitHub — base=main, head=the integration branch, body=`final.md`,
   diff = ONLY the fix, **NOT merged**. Review + merge it yourself.
4. **Confirm guardrails live:**
   - Re-press → a NEW PR (per-press; fresh run = fresh branch).
   - A HELD/REJECT or degraded-fold run → **NO PR**.
   - Stop mid-run before synthesis → no push.
   - If `gh`/ssh auth trips → fail-soft: the pane prints the manual `git push`/`gh pr create` — run it by hand.

## Guardrail spot-checks (any stage)

- A **default build** (no delegate-live) → Flywheel refuses with `DELEGATE_UNAVAILABLE`.
- A worker can NEVER push (only the controller does) — confirm no stray pushes from worker branches.
- All flags default false → a fresh/un-armed install does nothing autonomous.

## Known limits to respect during the test

- **HEAD == main** is mandatory (fold-base bug — `fold-base-head-mismatch` memory / PLAN prereq).
- Same-file edits across workers → the conflicting pane is **skipped** (scope one file per worker).
- The fold/test/PR flow is unexecuted code — treat the FIRST runs as the verification, not production.
