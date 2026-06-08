# PAUL Session Handoff

**Session:** 2026-06-07 — Phase-16 autonomous workers: capability model → headless redesign → live-verified
**Phase:** 16 (Autonomous Workers / `team_delegate`)
**Context:** Built + LIVE-VALIDATED the `team_delegate` controller end-to-end. Merged the security infra + capability model to main; redesigned workers to run **headless** (`claude -p`) after the PTY model stalled in a live test; added a live **Delegations** observability panel. Feature stays **gated-OFF** (`delegate-live`).

---

## Session Accomplishments

**Merged to main (gated-OFF):**
- **PR #136** (`ca1f1a2`) — B1/B3/B5 infra + the live controller body: `require_worktree`, `delegation_in_flight` + `DELEGATION_IN_FLIGHT`, `worker_registry`, `is_worker`, `delegate_cancel`; RAII `DelegateGuard`; FR-14 kill-switch; sync fan-in (`delegate_synthesize`, NOT `block_on` — advisor caught a tokio re-entry deadlock). Also fixed a pre-existing stale source-grep test (`ac3_fanin`).
- **PR #137** (`3cc4f83`) — worker capability model **Option A**: `core/supervisor::worker_args` = `--permission-mode dontAsk` + tight `--allowedTools` (Read/Grep/Glob/**Write**/Edit + read-only git + cargo) + `--disallowedTools Bash(git push:*)` + `--add-dir <run_dir>`. `WorkspaceSpec += is_worker, extra_dirs`. Rewrote `delegate_wrap_task` to drop the `$()` subshell.

**Built on `feat/delegate-headless` (4 commits, UNPUSHED, gated-OFF):**
- `1032162` — **headless worker model**: `spawn_headless_worker` = `claude -p --output-format stream-json --verbose` in an isolated worktree, prompt via **STDIN** (variadic `--allowedTools` would eat a trailing arg), stdout streamed on a reader thread → `bridge/<run>/<id>.log` + `delegate-worker-log` Tauri events. `AppState.headless_workers` (NOT in `sups` → no stale rail tab). Controller flipped to **orchestrate-first → spawn-with-task** (no `write_to_pane` dispatch). `retire_headless_worker` (kill child + sweep worktree). `headless_run_settled` (report `## BOUNDARIES` OR child exit OR deadline).
- `018491f` — **Delegations observability panel** (5-agent workflow build + 4-lens review): toolbar button + modal, per-worker cards (status pill + live activity feed parsed from stream-json), XSS-safe `textContent`, capped feed. Plus review fixes: readers-before-stdin (deadlock-safe), self-registration (close the guard-leak window), retire snapshot-out-of-lock.
- `21a75b2` — **synthesis grounding fix**: `delegate_synthesize` resolves worker worktrees from `headless_workers` (not `state.meta`) — fixed a false HOLD.
- `bc3799c` — **auto-open** the Delegations panel when a delegation goes live (keyed on run_id).

**Other:**
- **PR #138** OPEN — `scripts/verify-worker-capability.sh` (real-`claude -p` capability smoke) + corrected the `--add-dir` doc claim.
- `scripts/trigger-delegate.py` — dials the app UDS socket to fire `team_delegate` (no MCP wiring needed). [untracked]
- Built + installed the **`delegate-live` packaged app** (3×); install via the built `.app` directly when `bundle_dmg.sh` hangs.

**LIVE Tier-2 verification (user-watched, throwaway repo):**
- **Run 1 (PTY model):** STALLED — worker fired only `SessionStart`, never submitted the task. **Root cause: interactive PTY claude launches with startup dialogs + plan mode; an unattended worker can't dismiss them + a long task doesn't submit via `\n`.** Kill-switch + RAII cleanup VERIFIED live (autonomy→0 → worker killed, worktree swept, no leak).
- **Run 2 (headless):** WORKS — worker added `mul`/`sub`, ran `cargo test` (3 passed), streamed 90K of observable log, wrote a ground-truthed report, swept clean (~56s). Synthesis wrote `final.HELD.md` (false HOLD → grounding fix).
- **Run 3 (headless + grounding fix):** HOLD reason CHANGED to "authoritative tests UNVERIFIED" (grounding fixed; throwaway repo had no test manifest).
- **Run 4 (+ `bridge-tests.json`):** **`final.md` — PASS.** The synthesizer even auto-flagged (CONTRADICTED) that the worker's `mul`/`sub` aren't in the tested target (single-wave = no merge-back) — anti-laundering working.
- **Observability:** the Delegations panel works (user confirmed cards + logs); the only bug was **discoverability** (closed-by-default) → auto-open fix shipped.

---

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| **Headless `claude -p` workers** (not interactive PTY) | PTY stalls unattended (startup dialogs/plan-mode + long-task no-submit), proven live | The load-bearing redesign; makes delegation actually run |
| Capability **Option A** (`dontAsk` + tight allowlist) over acceptEdits/bypass | `dontAsk` auto-DENIES (fail-fast, no stall) — **primary-source verified**; acceptEdits doesn't cover Bash + auto-approves rm/mv/cp; bypass is what P1 gates | Bounded autonomy, honors FR-11 ALLOWLIST |
| Prompt via **STDIN** | the variadic `--allowedTools` swallows a trailing positional prompt | Worker actually receives its task |
| Headless workers NOT in `sups` | they're not PTY Supervisors | No stale empty rail tab; observability via events |
| **Auto-open** the Delegations panel | user saw nothing during a run (badge too subtle) | Live workers are visible without hunting |
| Everything stays **gated-OFF** (`delegate-live`) | unreviewed autonomous exec | Default build unchanged + safe |
| `bridge-tests.json` needed for an authoritative PASS | synthesizer can't test a repo with no recognized manifest | A no-manifest repo correctly HOLDs |

---

## Gap Analysis with Decisions

### Merge-back (single-wave MVP)
**Status:** DEFER (documented, surfaced by the synthesizer itself)
**Notes:** Workers do work in **ephemeral worktrees** (swept after); their code is **NOT merged to the repo**. `grep mul ~/delegate-test-repo/src/lib.rs` → 0. Today delegate is a *parallel-investigate → grounded-synthesis* tool, not an *apply-changes* tool. The synthesizer auto-flags it (CONTRADICTED: deliverable not in tested target). A real fix = **two-wave assembly** (commit + `git merge-tree`, like the GUI Bridge).
**Effort:** multi-step (new feature).

### Parent-pane digest UX
**Status:** DEFER / rework candidate
**Notes:** The `[delegate] … done` digest lands in the **parent agent's input box** (unsubmitted) — the user read it as a stray prompt. The live story belongs in the panel; the parent-pane `write_to_pane` is a confusing channel for human-facing status.
**Effort:** small-medium (route status to panel/notification instead of/in addition to the parent PTY).

### Vestigial PTY scaffolding
**Status:** DEFER (harmless)
**Notes:** `PendingSpawn.require_worktree`/`is_worker`/`extra_dirs` + the B1 guard + `live_pane_ctxs` filter are now never-true for delegates (headless bypasses `do_spawn`). `worker_args` is still used (called directly by the headless spawn). Cleanup = remove the dead PTY-worker fields.
**Effort:** small.

### Synthesis has no top-level deadline
**Status:** INTENTIONAL (acceptable MVP)
**Notes:** Each sub-step is bounded (orchestrate 120s, per-suite test 240s, synth 180s) but not the whole synthesis phase. A hung `cargo test` is capped at 240s/suite. Fine for trusted repos.

### `bundle_dmg.sh` hangs on packaged build
**Status:** WORKAROUND known
**Notes:** Tauri's dmg-layout step (Finder/AppleScript) hangs intermittently. The `.app` builds fine first — install it directly via `scripts/install-app.sh` (no `--build`) after killing the hung dmg.

### Security boundary (cargo = ECA)
**Status:** DOCUMENTED (trusted-repo posture)
**Notes:** `cargo {test,build,check}` runs arbitrary code (build.rs/proc-macros/test bodies) → bypasses the allowlist/scope. The allow set is a stall-guard, NOT a sandbox. Enablement requires a TRUSTED repo + operator goal. Real isolation (container/VM, repo pin, post-run audit) is future work. (`.paul/analysis/worker-capability-model.md`)

---

## Open Questions

- **Push + PR `feat/delegate-headless`?** (recommended — validated end-to-end, gated-OFF). The 4 commits are unpushed.
- **Address merge-back now or defer?** (the biggest product gap — turns delegate from "report" into "apply changes").
- **Rework the parent-pane digest channel?**
- When does `delegate-live` actually flip ON in a shipped build? (needs the PR merged + a final sign-off; the live-verify is now PASSING.)

---

## Reference Files for Next Session

```
@app/src-tauri/src/lib.rs          # spawn_headless_worker / retire_headless_worker / headless_run_settled / delegate_controller / delegate_synthesize / DelegateGuard / AppState.headless_workers
@app/src/main.js                   # Delegations panel (dgWorkers, dgIngestLine, renderDelegations, dgMaybeAutoOpen, the 2 listeners)
@app/src/index.html @app/src/styles.css  # #delegations modal + #delegations-btn
@core/supervisor/src/lib.rs        # worker_args (the permission-flag SSOT)
@.paul/analysis/worker-capability-model.md   # Option A rationale + the verified semantics + the security boundary
@scripts/verify-worker-capability.sh   # capability smoke (PR #138)
@scripts/trigger-delegate.py       # fire team_delegate via the UDS socket (untracked)
@prototype/autonomous-workers/REVIEW-REQUEST.md  # the P1 review questions
```

---

## Prioritized Next Actions

| Priority | Action | Effort |
|----------|--------|--------|
| 1 | Confirm the **auto-open** UX in one more live run (pane → fire → panel auto-pops + streams) | minutes |
| 2 | **Push `feat/delegate-headless` + open a PR** (headless model + panel + grounding + auto-open; gated-OFF, validated) | small |
| 3 | Merge **PR #138** (verify script + doc) | small |
| 4 | Decide **merge-back** (two-wave assembly) — the gap that makes delegate "apply changes to my repo" | multi-step feature |
| 5 | Rework the **parent-pane digest channel** (status → panel, not the agent's input) | small-medium |
| 6 | Clean up the **vestigial PTY worker scaffolding** | small |
| 7 | (operator) Decide when `delegate-live` flips ON in a shipped build | decision |

---

## State Summary

**Current:** Phase 16 autonomous workers — controller + capability model MERGED to main (PR #136/#137, gated-OFF); headless redesign + observability panel built on `feat/delegate-headless` (4 commits, UNPUSHED) and **LIVE-VALIDATED end-to-end** (PASS verdict + observable). `delegate-live` stays OFF.
**Next:** push `feat/delegate-headless` + open a PR; then decide merge-back.
**Resume:** `/paul:resume` then read this handoff.

*Memory updated: `autonomous-workers-mvp.md` carries the full Tier-2 result + the headless redesign + the observability finding. New: `bridge-dispatch-write-protocol-in-mainjs.md`.*

---

*Handoff created: 2026-06-07*
