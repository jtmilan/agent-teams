# Flywheel — in-app autonomous fix→PR loop (design + phased plan)

A topbar **Flywheel** button: input a goal → **delegate** (headless workers) → **synthesize**
(ground-truthed fan-in) → **process** (write code + fold) → **verdict** (authoritative
cargo test) → **PR** → stop. Re-runnable per press ("loop/flywheel" = human-paced).

Designed by a 5-agent workflow (`wf_6ac14fa3-001`). Backed by the existing delegate
controller + bridge fold + the verdict primitives.

## Decisions (user-resolved)

- **Ships code fixes** (not report-only). → needs the gated autonomous merge-back (Phases 2-3).
- **Per-press cycle, stops at a PR.** One press = one full cycle ending at a PR for human
  review+merge. NOT an unattended daemon. The "flywheel" is the human merging then re-pressing.
- **Auto-open PR, human-merge-ONLY.** Controller (app process) pushes + opens the PR on
  verdict=Pass; never merges. The PR is the per-cycle human boundary.

## Hard guardrails (non-negotiable for v1)

- **Armed-OFF default** — triple-gate (delegate-live compiled + autonomy_ceiling≥1 +
  allow_mutations) must all be ON. Arm/disarm is a config/feature boolean, never an LLM choice.
- **Worker git-push stays DENIED.** The PR is opened by the controller post-synthesis, a single
  auditable top-level action — workers keep their `--disallowedTools Bash(git push:*)`.
- **fold NEVER auto-merges** (`fold_pane_branches` skips conflicts); controller pushes + opens a
  PR but never merges; no `--skip-checks`/force-push (attempt → halt + alarm).
- **Model-free crate gate** — `bridge-tests.json` scoped to `core/*`. Without it
  `resolve_test_manifests` falls back to the app crate → the gitignored `ggml-tiny.en.bin` is
  absent in a fresh worktree → build-fail → false REJECT every run. **Prereq for any auto-PR.**
- **Budget + cycle caps + kill-switch** — per-cycle iteration cap + per-run wall-clock + token
  ledger checked BEFORE each spawn; kill-switch polled at EVERY cycle boundary.
- **Trusted-repo only** (cargo = arbitrary exec); refuse non-git folders.
- **Security-review-owed + zero exec coverage** — delegate-live is unshipped; the loop is a
  SUPERSET of the owed P1 review (loop non-termination, budget ledger, per-cycle audit,
  worm-via-merged-commit). Extended review + throwaway-repo live-verify MUST clear before
  delegate-live is compiled into any shipped build.

## Reuse (exists today, on feat/delegate-ux-p1 / main)

- `delegate` Tauri command (`lib.rs:3406`) — frontend already calls it; Flywheel calls the same.
- `delegate_gate_status` (`lib.rs:3385`), `delegate_set_autonomy` (`lib.rs:3459`),
  `delegate_stop` (`lib.rs:3444`) — gate readout / arm / kill-switch, reused.
- `delegate_controller` (`lib.rs:3705`) + `delegate_synthesize` (`lib.rs:3918`) — headless
  recon→ground-truth→verdict pipeline, reused under delegate-live.
- `run_authoritative_tests` (`lib.rs:1862`), `bridge_verdict` (`lib.rs:1803`),
  `route_synthesis` (`lib.rs:2001`), `delegate_report_only` (`lib.rs:1793`) — gate primitives.
- `fold_pane_branches` (`lib.rs:2511`) + `bridge_assemble_integration` (`lib.rs:2667`) — the
  fold-but-NEVER-merge primitive (Phase 2 reuses headlessly).
- `delegate-run-result` event + `dgRuns`/`renderDelegations` (`main.js:3512/3575/3830`) —
  completion-card lane with verdict pills.
- `submitDelegate`/`openDelegate`/`refreshDelegateGate`/arm UI (`main.js:2315/2292/2367/2412`) —
  UI templates.
- `scripts/auto-ship.sh` (on feat/ringbuf-evicted, PR #147) — the standalone gate→push→PR; the
  Phase 3 controller-side PR tail is its in-app Rust equivalent.

## Net-new (to build)

- **Phase 2** — headless fold driver (call `fold_pane_branches` from `delegate_controller` w/o
  a Tauri/AppState entry); workers WRITE+commit (keep Write/Edit, keep push denied); per-cycle
  budget/token ledger + kill-switch at every cycle boundary; stale-base sync at dispatch.
- **Phase 3** — controller-side PR tail: on verdict=Pass, push integration branch + `gh pr
  create` (env -u GITHUB_TOKEN; never merge); PR-rate cooldown + branch cap + force-push alarm;
  trusted-repo allowlist.
- **Frontend** — `openFlywheel`/`submitFlywheel`/`closeFlywheel`, `refreshFlywheelGate`,
  per-cycle state, `restoreFlywheelRun` (localStorage resume).

## Phased build

- **Phase 0 — chassis, shippable NOW, DISARMED (this PR).** Flywheel button + modal mirroring
  the delegate modal; rides the existing `delegate` command + gate + completion card; the PR
  step is GUIDED text (link/instructions), no auto-PR. Ships disarmed in the normal build
  (backend self-refuses `DELEGATE_UNAVAILABLE`); live only in an armed delegate-live dev build.
  **Plus `bridge-tests.json` (core/* scoped)** — the model-free gate prereq.
- **Phase 1 — live advisory loop (armed dev build only).** Exercises the real headless path as
  ADVISORY (report-only short-circuit); adds per-cycle '▶ continue' + cycle/wall-clock caps.
  No code written/shipped. Loop-ergonomics + caps shakeout.
- **Phase 2 — gated WRITE + fold + test-gate (no PR yet).** The merge-back half 1 (above).
  Output stops at `final.md`/`final.HELD.md` + an integration branch.
- **Phase 3 — gated PR tail, human-merge-ONLY (full flywheel).** Controller opens a PR on Pass.
  Ships to users ONLY after the extended security review + throwaway-repo live-verify clear.

## Dependency

Stacks on **PR #146** (`feat/delegate-ux-p1` — the delegate UX it reuses). Flywheel can't merge
until #146 lands. Phase 0 branch: `feat/flywheel-phase0`.
