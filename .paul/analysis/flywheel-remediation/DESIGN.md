# §6 v2 — Autonomous Flywheel Remediation (the outer re-coordinate loop)

**Status:** implemented on branch `feat/flywheel-autonomous-remediation` (off `main` @ #206). Default-OFF.
**Origin:** the deferred SYNTHESIS §6 v2 ("a semantic Reject routes to final.HELD.md, no outer
re-coordinate — §6 v2", `app/src-tauri/src/lib.rs`). Closes the loop the prior incident did BY HAND.

---

## The incident this fixes

Flywheel run `delegate-1781854615163` (goal: "Security & Performance Review — Agent Teams App")
computed **VERDICT = HOLD** → wrote `final.HELD.md` → **opened no PR**. Cause: all panes were on a
**stale tree** (HEAD 5 commits behind `main`) → `gather_pane_truth` stamped `STALE BASE` →
`pane_truth_contradicted` → `bridge_verdict(Pass, contradicted) = Hold`. A **human/parent** then
manually rebased onto `main`, fixed the CI gates, re-synthesized **PASS**, and opened **PR #207**
(merged). The synthesis even recorded *"w2 Blocked by usage limit; Completed manually by parent."*

**Goal:** make that manual remediation **autonomous** — but never weaken the verdict, and keep the
PR as the human boundary (never auto-merge).

## How the verdict works (ground truth)

`bridge_verdict(test, truth)` (`lib.rs`) is a **pure** 3-arm match, computed **before** the LLM
writes anything (the LLM doc + worker reports feed only the human-readable report, never the
verdict):

```
Fail        -> Reject       (irrecoverable — one authoritative test)
Unverified  -> Hold
Pass        -> Hold if ANY pane truth contradicted, else Pass
```

`route_synthesis` maps `Pass -> final.md`, `Hold/Reject -> final.HELD.md`. The auto-PR
(`flywheel_push_and_pr`) is hard-gated on `final.md` existing → a HOLD halts the pipeline.

## The fix — one bounded outer re-coordinate wave

When armed, a **FIXABLE** `Hold` triggers ONE bounded wave (`FLYWHEEL_REMEDIATE_CAP = 1`) inside
`flywheel_tail` that refreshes the gate's **INPUTS** and re-runs the **UNCHANGED** `bridge_verdict`:

| HoldKind | Auto? | Remediation recipe |
|---|---|---|
| **StaleBase** (Pass test, every contradicted pane SOLELY `STALE BASE`) | ✅ | `git fetch origin main` → resolve SHA → require local `main` is its ancestor → `git rebase <sha>` each worker worktree (abort-on-conflict → HELD) → re-fold pinned to that base → re-synth. The exact incident class. |
| **UncollectedEvidence** (`Unverified` suite) | ✅ | Provision ONLY the env the **trusted** gate already declares (JS deps for a declared JS-runner suite; whisper model for a declared app-crate cargo gate) **or** re-run a transient (cold-compile-timeout / IO) failure → re-synth. **Never** widens/authors the gate. |
| **BaseUnknown** | ❌ | left to human (excluded from v1). |
| **WorktreeGone** | ❌ | no recoverable input — human. |
| **Reject** (real test failure) | ❌ | the never-false-pass red line — terminal. |

A flip to **PASS** happens **only** as the pure `bridge_verdict` return on genuinely re-executed
inputs (rebased fresh tree + real re-run tests). No code constructs `Pass`, renames
`final.HELD.md → final.md`, or sets `wire="pass"` by fiat.

## Safety envelope (every must-fix from the adversarial review)

1. **Never auto-merge.** Zero new push/PR call sites; `flywheel_push_and_pr` stays the sole path
   (`git push -u origin <integ-branch>` + `gh pr create --base main`, never `--force`, never `gh pr
   merge`/`--auto`/`--admin`). The PR is the human boundary. Push fires at most once, after the loop.
2. **Keep the commit.** `git rebase <sha>` (replays the worker's fix), **never** `freshen_worktree`
   (`reset --hard` + `clean -fd`, which would discard the fix → a hollow green PR). Conflict → abort
   → HELD.
3. **Target origin/main, not stale local `main`.** `git fetch origin main`; require local `main` is
   an ancestor (else divergent → HELD). `gather_pane_truth` measures `HEAD..main` vs local main, and
   a worker rebased onto origin/main (⊇ local main) is non-behind → the stamp clears on real re-truth.
4. **Trust-pin the gate.** The authoritative `bridge-tests.json` is read from the **trusted**
   `git show <origin/main-sha>:bridge-tests.json` and must be byte-identical to the folded tree's —
   a worker that added/weakened the gate (e.g. `"commands":[["true"]]` → exit 0 → fake Pass) →
   tampered → HELD. The loop never edits the gate.
5. **Deterministic security scan, not LLM prose.** `diff_touches_security_surface` scans the
   `git diff <trusted-base>..<integ>` for auth / MCP-socket / euid / secret / `unsafe` / process-spawn
   / file-perms / signing / Tauri-capability surfaces (path + token patterns); fail-closed on binary
   hunks. Any hit → HELD for human review. Replaces the attacker-influenceable
   `[SECURITY-REVIEW REQUIRED]` marker.
6. **Bounded + fail-closed.** cap = 1 wave (cannot oscillate, zero new agent quota — committed work
   is reused). Kill-switch (`delegate_cancel` OR `autonomy_ceiling < 1`) re-polled at every loop
   boundary; `flywheel_remediate` re-read each wave. Every error path (fetch fail / rebase conflict /
   gate-tamper / security-surface / nothing-to-provision / cap-exhaust) falls to **terminal HELD**.
7. **Audit.** Each result records `remediated` + `remediation_wave` in `delegate-runs.jsonl` and the
   `delegate-run-result` event, so a HOLD→PASS flip is fully reconstructable.

## Gating (default OFF — the loop is dead until ALL are armed)

```
delegate-live build  ∧  allow_mutations  ∧  autonomy_ceiling>=1  ∧  flywheel_apply
∧  flywheel_ship  ∧  flywheel_remediate          (the NEW gate, mcp-config.json, file-only)
```

`flywheel_remediate` is `#[serde(default)] = false` in `McpConfig` (core/mcp), NOT LLM-settable. With
it off the controller is single-wave and **byte-identical to today**. The loop body is also behind
`#[cfg(feature = "delegate-live")]` (compile-time) — the default ship build cannot run it at all.

## Code map

| File | Change |
|---|---|
| `core/mcp/src/lib.rs` | `McpConfig.flywheel_remediate: bool` (default false) + test. |
| `app/src-tauri/src/lib.rs` | `HoldKind` + `classify_hold`, `diff_touches_security_surface`, `gate_tampered` (pure, tested); `assemble_integration_blocking_with_base`; `DelegateResult.{held_kind,unverified_transient}`; `resolve_remediation_target` / `remediate_stale_base` / `provision_uncollected_evidence` / `flywheel_remediate_wave`; the `flywheel_tail` outer loop; `DelegateRunRecord.{remediated,remediation_wave}` + emit. |
| `scripts/install-app.sh` | `--live` opt-in → `bun tauri build -f delegate-live`. |

## Tests / gates (local, green)

- `cargo test -p agent-teams-core` (mcp) — incl. `mcp_config_flywheel_remediate_defaults_off_and_fails_safe`.
- core workspace (the authoritative `bridge-tests.json` gate, 7 model-free crates): **237 passed, 2 ignored**.
- app crate lib (default + `--features delegate-live`): **137 passed, 2 ignored** each. New pure tests:
  `classify_hold_only_calls_pure_stale_base_fixable`, `diff_security_scanner_flags_sensitive_surfaces_and_clears_boring_ones`,
  `gate_tampered_detects_any_divergence_or_add_remove`.
- `cargo check --features delegate-live` + default — both clean.

## How to arm + verify (operator)

1. Build the live binary: `bash scripts/install-app.sh --live`.
2. In `mcp-config.json` (sibling of state_root), set — IN STAGES, verifying between each:
   `allow_mutations: true`, `autonomy_ceiling: 1`, `flywheel_apply: true`, then `flywheel_ship: true`
   (live-verify a contained write→fold→test→PR first), then finally `flywheel_remediate: true`.
3. **Pre-arm live-verify on a throwaway repo:** prove a StaleBase HOLD flips to PASS→PR on a fresh
   tree; prove cap-exhaust, a tampered `bridge-tests.json`, and a security-surface diff all fall to
   HELD; prove `worker_git_deny_env` still blocks any direct push.

## Targeting + boundary guards (added after live-fire #209/#19)

The live arm-and-fire surfaced two foot-guns the loop alone didn't cover. Both are now gated.

**1. Wrong-branch auto-PR (PR #209).** Firing the flywheel from a workspace whose HEAD is AHEAD of
`main` (a feature branch) made the fold base `merge-base(workers, HEAD)` and the auto-PR re-propose
the WHOLE branch delta + an empty worker commit. The controller only *warned*. Now:
- `delegate_controller` computes `head_ahead_of_main` (`git rev-list --count main..HEAD > 0`) and a
  `posture` line surfaced up front: `[flywheel] target: <repo> @ <branch> · <posture>`.
- **BRANCH-BASE GATE**: ship/remediate are BLOCKED when HEAD is ahead of main (workers still
  fold/test locally, swept; no push/PR). Behind-main is the StaleBase case the loop remediates;
  at-main's-tip is the clean ship base.
- **NO-OP GUARD** (flywheel_tail PR gate): refuse the PR when the integration tree has no net diff
  vs main (`git diff --quiet main HEAD`) — an empty fix can't open a PR.

**2. Agent auto-merge (PR #19).** The flywheel code NEVER merges (only `gh pr create`; the sole
`gh pr merge` token in the tree is the security scanner's allow-list). But a hook-capable
ORCHESTRATOR/MONITOR pane (the one that opened the PR) runs under the operator's gh keyring auth and
ran `gh pr merge` ITSELF — the red line, breached at the harness layer, not the flywheel. Now:
- **MERGE-DENY HOOK** (`core/hooks/state-writer.sh`): the injected PreToolUse path HARD-DENIES any
  `gh pr merge` / `enable-auto-merge` / `gh api …pulls/N/merge` for claude (PreToolUse
  `permissionDecision:deny` — blocks even under acceptEdits/skip-permissions) and cursor
  (`permission:deny`). `gh pr create` is NOT blocked (the flywheel still opens PRs). Denials are
  audit-logged (`decision:deny-merge`). State-blind harnesses (codex/commandcode/opencode/bash) have
  no hook surface — keep mutating delegate work on claude/cursor.

Net: the human is the merge boundary at BOTH layers — the flywheel never merges, and no agent pane can.

**3. Expected-repo pin (wrong-repo accidents).** The repo is bound to the firing pane's workspace
(`lib.rs:6189`) — the orchestrator/goal can NEVER set it — so an un-armed repo is refused and an
ahead-of-main repo is ship-blocked. But firing a goal *written for repo X* on a different *armed*
repo Y (on main) would still proceed. Now a goal may PIN its target:
- **`@repo:<name>` directive** (leading token in the goal) → the controller HARD-REFUSES before
  spawning unless `<name>` matches the workspace repo (exact path or case-insensitive basename). The
  directive is stripped from the goal used downstream. `parse_repo_pin` + `repo_pin_matches` (pure).
- **`flywheel_require_repo_pin`** (McpConfig, default OFF) → when ON, an UNPINNED autonomous run is
  refused too — forcing every run to confirm its target. Opt-in for the strictest posture.

## Out of scope (deliberate)

- Multi-wave / worker re-spawn / re-orchestrate remediation (cap stays 1; quota-burn + thrash risk).
- BaseUnknown / WorktreeGone auto-fix.
- Widening the authoritative gate (the app crate / frontend suites) — that must be a **human** commit
  to `main`'s `bridge-tests.json` (then it is trust-pinned), never loop-authored (the false-PASS trap).
- Auto-merge — permanently a human action (the red line).
