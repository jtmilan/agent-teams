---
phase: 07-bridge-hardening
plan: 04
type: execute
status: HELD (implemented; awaiting human review + the blocking GUI human-verify checkpoint)
loop: PLAN ✓ APPLY ✓ UNIFY (pending review)
---

# 07-04 SUMMARY — Two-wave Bridge integration (real 3-way merge)

**Delivered:** branch `feat/07-04-bridge-two-wave` (off `f7ae373`) → PR marked **[HELD: review before merge]**. Fixes **cross-pane invisibility (RC-3)** — the base-INDEPENDENT defect (the real `say_args` fabrication: a QE pane inventing `Option<Vec<String>>` because it physically cannot read a sibling's uncommitted `fn say_args(&str) -> Vec<String>`) that neither 07-01 ground-truth nor 07-03 fresh-worktrees can cure. Reworks the P1 mechanism DEFERRED from 07-01 — drops the WRONG `git checkout <branch> -- <paths>` (silent last-writer-wins) for an honest 3-way merge that **surfaces conflicts**.

## What was built

### Backend — `app/src-tauri/src/lib.rs`
- **`enum Wave { Code, Verify }`** (`Serialize`/`Deserialize`, `rename_all="lowercase"`, `#[derive(Default)]`→`Code`) + **`wave: Wave`** field on `Dispatch` with `#[serde(default)]` → a missing field parses as `Code` (back-compat with the 07-01/07-02 `{id,task}` envelope). `build_orchestration_prompt` now asks the orchestrator to tag each pane `code|verify` (QE / tests / review / security / coordination → verify) and emit it in the JSON.
- **`bridge_assemble_integration(state, dir, code_panes) -> IntegrationResult`** — folds each wave-1 CODE pane's committed branch `agent-teams/<id>` into ONE integration worktree via a real 3-way merge. `IntegrationResult { worktree: Option<String>, conflicts: Vec<{file, panes}>, skipped: Vec<{pane, why}>, ok, note }`.
  - **`fold_pane_branches(git_root, base, panes)`** — the pure, unit-tested core. Pins `main`→SHA once; iteratively `merge-tree --write-tree`s each branch onto a running accumulator; a precomputed `git diff --name-only main..<branch>` map per pane attributes any conflict to BOTH writers; a conflicting pane is SKIPPED (left for human), never overwritten; a pane with no commit beyond base (`rev-list main..branch` empty) is skipped `{pane,"no bridge commit"}`.
  - **Version gate** `git_supports_merge_tree` (parse `git --version` → need ≥2.38) + `parse_git_minor`; below it → `ok=false`, typed note "merge-tree unsupported (git <2.38)".
  - Materializes via `add_worktree` (forks from main) + `git reset --hard <merged-commit>`; **`gc_stale_integrations` sweeps EVERY prior `bridge-integ-*` worktree** (not just this run's unique-label one — each is a full checkout, so cross-run accumulation must be reclaimed; plan Task-2 "no un-GC'd integration worktree across runs") before minting; writes an `integration.json` marker so synth/frontend find the tree.
- **`run_authoritative_tests`** gains a retarget: `bridge_synthesize` reads `integration.json`; when present it targets `<integ>/app/src-tauri/Cargo.toml` (AC-5 — CONFIRMS the merged work), absent → main exactly as 07-01. The 240s kill + exit-status verdict / never-false-pass logic is untouched.

### Frontend — `app/src/main.js` + `index.html`
- **Two-wave toggle** (`br-twowave`, `at_bridge_twowave`, **default OFF**). OFF ⇒ byte-for-byte the single-wave 07-01/07-02 path: no commit barrier, dispatch all panes, synth vs main.
- `dispatchBridge`: in two-wave mode, CODE-wave panes get the **commit-barrier** appended (`THEN git add -A && git commit -m 'bridge:<label>:<id>'`, one-line, `\n`-submit invariant D29 preserved); VERIFY-wave panes are HELD (`bridgeVerifyPending`).
- `assembleAndDispatchVerify` (fires on the 07-02 code-wave settle sentinel): calls `bridge_assemble_integration`, surfaces conflicts loudly (toast + verify-task note), then dispatches the held verify panes with task text pointing each at the assembled tree's ABSOLUTE path (`grep <integ>`, `cargo test --manifest-path <integ>/app/src-tauri/Cargo.toml`), appends their ids to the manifest+monitor, and lets the NEXT settle synthesize (now retargeted at the integration tree).

## The git-plumbing sequence — VERIFIED EMPIRICALLY before any Rust was written
Built + tested in a throwaway repo with real conflicting / non-conflicting edits. **The landmine: `git merge-tree --write-tree` requires COMMIT-ish args, NOT tree-ish.** Each fold emits a TREE; the next fold's "side 1" must be a commit, so the tree is wrapped with `commit-tree` between folds. `--merge-base` is ALWAYS the pinned `main` (the common ancestor of every pane), never the accumulator:

```
MAIN=$(git rev-parse main)                                                  # pin once
T=$(git merge-tree --write-tree --name-only --merge-base=$MAIN <accum-or-$MAIN> agent-teams/<id>)
C=$(git commit-tree $T -p <accum-or-$MAIN> -m bridge-integ-<id>)            # wrap before next fold
# … repeat per code pane; accum := C only on a clean fold …
git worktree add --no-checkout -B bridge-integ-<label> <integ> main; git -C <integ> checkout
git -C <integ> reset --hard $C_final                                        # materialize
```
- **exit 0** = clean → whole stdout is the merged tree OID; **exit 1** = conflict → line 1 is the (best-effort) tree OID, lines 2..first-blank are the conflicted file paths (`--name-only`, deduped); **exit >1** = a real git error (skip, not a conflict). Conflict is driven off **exit status**, never a stdout grep.
- Verified: disjoint edits → exit 0 AND both changes present in the materialized worktree (no co-writer dropped); same-region edits → exit 1, conflicting file named, the conflicting pane skipped (NOT silently merged). `merge-tree` operates purely on the object DB (confirmed working-tree-independent: a dirty main checkout doesn't leak into the fold).

## Acceptance criteria
AC-1 wave classified + parse back-compat (missing→Code) ✅ (unit) · AC-2 code-wave commit barrier ✅ · AC-3 real 3-way merge, conflicts named (file + both panes), never overwritten ✅ (unit, real git) · AC-4 verify panes read the assembled tree ✅ via absolute-path task text (see deviation) · AC-5 authoritative test retargets at the integration tree ✅ · AC-6 typed graceful failure (version gate / no-commit / conflict) + single-wave back-compat ✅.

## Deviation from the plan (honest)
**AC-4 literal "cwd = the integration worktree" is infeasible for the same reason 07-01 deferred P0-B:** a verify pane is an already-LIVE PTY whose cwd was frozen at process spawn (`dispatchBridge` `send_input`s into the existing session, never spawns). You cannot relocate a live pane. The plan's INTENT — verify panes read the assembled tree — is fully met by pointing them at the integration worktree's ABSOLUTE path via TASK TEXT (the QE pane greps + tests the real merged tree). This stays out of `send_input`/`write_to_pane` (PR #53's regions). This wiring is **unit/compile-verified + human-gated**; the live end-to-end (QE reads the real `say_args` signature, the authoritative test CONFIRMS new work) is the plan's blocking human-verify checkpoint, NOT agent-verified here.

**Known commit-timing race (degrades visibly, watch for it at the GUI gate):** the wave-1 settle sentinel is `## BOUNDARIES` present + byte-stable — i.e. the `.md` is written, which the agent does BEFORE its `git commit`. If `assembleAndDispatchVerify` fires before the commit lands (agent pauses/narrates, or a slow pre-commit hook), `fold_pane_branches` sees `main..agent-teams/<id>` empty and SKIPS that pane (`skipped: "no bridge commit"`) — its work is excluded from the integration tree. It surfaces in `skipped` (not silent), so it does not corrupt the merge, but a reviewer should treat "no bridge commit" skips that are really LATE commits as a known flake. Robust follow-up (not built here): gate the code-wave settle on `main..agent-teams/<id>` being non-empty, not the `.md` sentinel alone.

## Verification (what's verified vs assumed)
- **VERIFIED:** `cargo test --manifest-path app/src-tauri/Cargo.toml` → 36 unit (+8 new) + 6 smoke + 5 phase-smoke, 1 ignored, 0 failed. `node --check app/src/main.js` clean. `cargo build` 0 warnings. The fold + conflict + skip + retarget logic is tested against REAL git plumbing (throwaway repos), not mocks. The merge-tree/commit-tree sequence was reproduced in a temp repo before wiring.
- **ASSUMED / HUMAN-GATED:** the live two-wave GUI run (code commits → assembly → verify reads the tree → synthesis CONFIRMS) — the plan's blocking checkpoint. The orchestrator reliably emitting correct `wave` tags is best-effort (defaults to Code; a mis-tag degrades gracefully, never errors).

## Deferred / follow-ups
- Manual "Synthesize Results" during wave-1 (verify still held) fans in code reports only and skips the verify wave — an intentional escape hatch; auto drives the two-wave chain.
- New `bridge_assemble_integration` has no direct command-level integration test (the fold core is fully tested; the command is a thin async wrapper + worktree materialization). Live GUI is the end-to-end check.

**Loop:** PLAN ✓ APPLY ✓ UNIFY (pending the human-verify checkpoint + review). HELD — do not merge without the GUI gate.
