---
phase: 07-bridge-hardening
plan: 01
type: execute
status: complete
loop: PLAN ✓ APPLY ✓ UNIFY ✓
---

# 07-01 SUMMARY — Ground-truth the Bridge fan-in synthesizer

**Delivered:** PR #31 (`feat/bridge-hardening-p1`) → merged to main `d2917ac`. Phase 1 of `.paul/analysis/bridge-synthesis-improvements.md` (the FEASIBLE subset of the 7-agent investigation into why `bridge_synthesize` produced two wrong `final.md` docs).

## What was built
### Backend — `app/src-tauri/src/lib.rs`
- **`gather_pane_truth`** — per-pane machine git truth: HEAD, a **behind-count STALE-BASE stamp** (fresh = 0 commits `HEAD..main`; stale = forked from an old main), `diff --stat` vs merge-base, `status --porcelain`. Worktree resolved from `AppState.meta`.
- **`run_authoritative_tests`** — ONE `cargo test --manifest-path app/src-tauri/Cargo.toml --no-fail-fast` (the `app` crate is a workspace `exclude`, so `-p app` errors). Temp-file output (no pipe deadlock), **240s kill-timeout** (→ "UNVERIFIED", never pass), + a **machine verdict from the exit status** so a compile error/failure can't read as a pass via tail-interpretation.
- **`bridge_synthesize`** — `+ state`; reads `manifest.json` for the authoritative dispatched-id set (P2-B; ignores phantom/off-convention `.md`), falls back to the `*.md` glob; gathers truth + tests in `spawn_blocking` (guard dropped before await; closure captures only Send data); threads into the prompt.
- **`build_synthesis_prompt` (P0-C)** — each pane doc framed as an UNVERIFIED self-report; renders its GROUND TRUTH block + ONE AUTHORITATIVE TEST block; ruleset: `[VERIFIED]` only with evidence, STALE pane claims `[SUSPECT]`, test status from the authoritative block only, VERIFIED/CLAIMED/CONTRADICTED separated.
- **`bridge_write_manifest`** command.

### Frontend — `app/src/main.js`
- `dispatchBridge` writes `manifest.json` (dispatched ids) + replaces the free-form write-instruction with a required **BASE/CHANGED/VERIFIED/CONTRACT/UNVERIFIED/BOUNDARIES** template. One-line dispatch — the `\n`-submit invariant (D29) holds (single-quoted concat so the markdown backticks stay literal).

## Acceptance criteria
AC-1 git truth per pane ✅ · AC-2 time-boxed authoritative test, never false-pass ✅ · AC-3 P0-C prompt (unit-tested) ✅ · AC-4 manifest-authoritative read ✅ · AC-5 structured one-line report ✅ · AC-6 no regression ✅.

## Adversarial review (the value-add)
A 5-agent review (3 lenses + per-finding verify) ran on the diff and caught **2 HIGH bugs** before merge:
1. **STALE discriminator was wrong** — used sha-divergence (`head == main`) instead of behind-count, so it would have stamped **every committed-on-current-base pane** SUSPECT. Fixed → branch on `behind`.
2. **A regressed smoke assertion** — the main.js reword broke a brittle substring in `phase05_02_smoke.rs::ac1`, and the first commit's "6 smoke green" was **stale** (I'd skipped re-running the app suite after the frontend edit). Fixed the assertion to stable tokens + assert the new manifest/structured behavior.
Plus 2 hardening fixes (exit-status verdict; unique log name + timeout-path cleanup). Review **confirmed-not-bugs**: MutexGuard dropped before await, `spawn_blocking` Send-clean, timeout/kill loop correct, `\n` invariant intact.

## Verification
- `cargo test -p app` (via `--manifest-path`): **19 unit + 6 smoke green** (incl. the extended prompt test). `cargo check` + `node --check` clean. supervisor/state-adapter unchanged.
- GUI gate: user merged on the test + adversarial-review confidence (a fresh Bridge run is the live end-to-end check).

## What this prevents (the two real failures)
- Run B's **false "runs.jsonl debt OPEN"** — the authoritative test prints `ok` + the stale pane is stamped STALE BASE → the synthesizer can't propagate it.
- Run A's **p4 "no code edits" mislabel** — the pane's `diff --stat` ground truth exposes the false self-label.

## Deferred (infeasible as drafted — analysis reconciliation)
- **P0-B** run-scoped worktrees — a live pane's cwd is frozen at spawn; worktree id == branch == cursor `md5(cwd)` resume key → needs a spawn-time/identity redesign.
- **P1** two-wave integration — `git checkout <branch> -- paths` silently reverts co-writers (4 files co-written incl. the `lib.rs` mega-file); needs real 3-way `git merge-tree`.
- The claude-synthesis `spawn_blocking` has no timeout (pre-existing; `orchestrate` shares it).

## Process win (shipped alongside)
The 6 stale `ws25346x0-p*` worktrees were force-removed + branches deleted. Next Bridge run forks fresh worktrees from current main (no stacking) AND is ground-truthed at synthesis — the full fix loop.

**Loop:** PLAN ✓ APPLY ✓ UNIFY ✓. Follow-ups: P0-B (spawn-time worktrees), P1 (3-way integration), rewrite the QE voice smoke against real symbols, claude-synthesis timeout.
