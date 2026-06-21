# agent-teams — Unified Orchestration Engine + One Entry + Schedulable Loops

**Status:** Architecture design (lead-architect synthesis, 2026-06-20) · **rev 2026-06-20** — added the autonomous review→fix→merge cycle (§3.5–3.6), dynamic model/effort sizing (§3.7), worktree-global-skills + ponytail (§3.8), pre-flight repo-map + serena (§3.9), CRAP-score debt gate (§3.10), the `loop_auto_merge` red-line arm (§4.8–4.9); resolved §6; ponytail / repo-map+serena / fallow+CRAP each researched (2 deep agents).
**Goal:** Consolidate BRIDGE + DELEGATE + FLYWHEEL into ONE orchestration engine; expose ONE UI entry with runner/ship/loop toggles; add a schedulable saved-LOOP (routine) system whose CHECK is a TWO-GATE cycle — unforgeable tests + an adversarial "smart PR review" — with an autonomous fix wave between gates and a hand-armed merge at the end (DEFINE → RUN → CHECK → FIX → REMEMBER, repeat-until-pass, bounded), token-efficient by dynamic model/effort sizing — all preserving the existing invariants.

All file:line anchors are against `app/src-tauri/src/lib.rs` unless noted (`core/mcp/src/lib.rs`, `core/daemon/src/install.rs`, `agent-teams-mcp/src/memory.rs`, `app/src/main.js`, `app/src/index.html`).

---

## 0. The problem, stated precisely

There are THREE names but really **TWO runner-experiences + ONE mode**:

- **BRIDGE** — GUI orchestrate→synthesize over the user's **live PTY panes**. `orchestrate` cmd (:2352) → `orchestrate_sync` (:1978) → frontend dispatches to live panes → two-wave (code → `assemble_integration_blocking_with_base` :5354 → verify) → fan-in **`bridge_synthesize`** (:4851) → verdict → optional ship.
- **DELEGATE** — **headless** workers (`claude -p`, no PTY tiles). `delegate` cmd (:6419) → `delegate_controller` (:7437) → `spawn_headless_worker` (:6735) → fan-in **`delegate_synthesize`** (:8497) → verdict → report.
- **FLYWHEEL** ⊂ DELEGATE — delegate in write+ship mode: `delegate_controller` → `flywheel_tail` (:7986) → fold → test → verdict → PR.

**The core redundancy:** TWO fan-in synthesizers — `bridge_synthesize` and `delegate_synthesize` — do nearly the same job. `delegate_synthesize`'s own comment (:8367) says it "Mirrors bridge_synthesize." Because it is a copy, features **drift**: the cross-examination critique (`run_critique_pass` / `critique_verdict_downgrade`, :8584-8615) was added ONLY to `delegate_synthesize`, so GUI two-wave runs never cross-examine — **the live PR #26 bug**.

**Already shared (the safe core):** `orchestrate_sync`, `bridge_verdict` (:2832, pure/unforgeable), `gather_pane_truth` (:2476), `run_authoritative_tests` (:3438), `build_synthesis_prompt` (:3787), `apply_conflict_escalation` (:4609) / `extract_conflict_manifest` (:3940), `route_synthesis` (:3542), `assemble_integration_blocking_with_base` (:5354), `flywheel_push_and_pr` (:7007). The pure verdict + escalation spine is ALREADY factored — only the orchestration *around* it is duplicated.

---

## 1. The unified engine — `synthesize_core`

### 1.1 What stays shared vs adapter-specific

The two synthesizers share the SAME spine, in this order:

```
read per-pane <id>.md docs
  → resolve worktrees + git_root
  → gather_pane_truth per pane              [:2476]
  → pick test_target
  → run_authoritative_tests                 [:3438]
  → bridge_verdict (pure, unforgeable)      [:2832]
  → derive held_reason from verdict
  → build_synthesis_prompt(emit_manifest=true) [:3787]
  → run Opus@xhigh synthesizer
  → PASS? apply_conflict_escalation : extract_conflict_manifest(strip)  [:4609 / :3940]
  → route_synthesis (final.md vs final.HELD.md) [:3542]
  → remove stale opposite file → write
```

They diverge in exactly **FOUR** places:

| # | Divergence | bridge_synthesize | delegate_synthesize | Disposition |
|---|---|---|---|---|
| 1 | doc/worktree source | `state.meta` (live PTY supervisors), `*.md` glob fallback if no manifest (:4872-4906) | `state.headless_workers`, manifest **hard-required** (:8502-8530) | **Adapter** |
| 2 | synthesis-time RE-FOLD | YES — `panes_with_commits` + `assemble_integration_blocking` inside spawn_blocking, retarget test at fresh fold (:4954-4987) | NO — reads `integration.json` only (:8531) | **Adapter** produces `refreshed_fold` |
| 3 | report-only short-circuit + cross-exam critique | NEITHER | report-only advisory (:8552-8577) + critique (:8584-8615) | **Core**, gated by opts |
| 4 | synth-call wrapper | `run_claude_capture` once, no retry/usage/fallback (:5036) | `run_synthesis_capture` — retry-on-inadequate + ClaudeUsage + raw-reports fallback (:8450) | **Core**, gated by opts |

Everything else is byte-identical and moves into the core.

### 1.2 The core signature

```rust
// New: ONE fan-in core. Plain SYNC fn (delegate is already sync; bridge wraps
// the whole call in a single spawn_blocking instead of today's three).
fn synthesize_core(
    docs:  &[(String, String)],   // already-read pane reports (id, body)
    truth: &[PaneTruth],          // already-gathered per-pane git truth
    repo:  RepoTarget,            // { git_root, integ_target: Option<PathBuf>,
                                  //   refreshed_fold: Option<PathBuf> }
    opts:  SynthOpts,
) -> Result<CoreOutcome, String>;

struct SynthOpts<'a> {
    goal:                &'a str,
    contributors:        &'a [(String, String)], // bridge=TEAM block; delegate=&[]
    critique_on:         bool,  // ← state.delegate_critique || mcp.flywheel_critique
    report_only_allowed: bool,  // delegate=true; bridge=false (two-wave always tests)
    retry_inadequate:    bool,  // delegate=true; bridge can flip on for free robustness
    track_usage:         bool,
}

struct CoreOutcome {
    verdict:             BridgeVerdict,
    held_reason:         String,
    held_kind:           HoldKind,        // bridge ignores; delegate maps
    unverified_transient: bool,           // bridge ignores; delegate maps (§6 remediation)
    write_path:          PathBuf,
    body:                String,
    usage:               Option<ClaudeUsage>,
}
```

`CoreOutcome` is a **superset** both callers project from: bridge ignores `usage`/`held_kind`/`unverified_transient`; delegate maps them into `DelegateResult` (:8384-8403).

### 1.3 The core body (lift verbatim, in this order)

1. **report-only check** — `if opts.report_only_allowed && delegate_report_only(truth)` (:2822) → advisory branch (`build_synthesis_prompt` with Pass / no-manifest / empty-contributors, **skip tests**, advisory banner, return early). Bridge opts out via `report_only_allowed=false`.
2. **test_target** = `repo.refreshed_fold ?? repo.integ_target ?? &git_root`; `run_authoritative_tests`.
3. **verdict** = `bridge_verdict(test, truth)`; `held_kind = classify_hold(test, truth)`; `unverified_transient` from body.
4. **critique block** — `if opts.critique_on { run_critique_pass → critique_verdict_downgrade }` (currently delegate-only). **THIS LINE IS THE FIX:** bridge passes `critique_on=true` and instantly cross-examines, killing the PR #26 drift. `critique_verdict_downgrade` is STRICTER-only (Pass→Hold, never forges a pass — :4211), so the invariant holds.
5. **held_reason** match (+ `[REQUIRES-CRITIQUE-FIX]` prefix when a downgrade fired).
6. **tests_for_synth** (+ critique findings block via `render_findings_block`).
7. **build_synthesis_prompt**(goal, docs, truth, tests_for_synth, verdict, contributors, `emit_conflict_manifest=true`).
8. **synth-call wrapper** — gate retry/usage on `opts.retry_inadequate` (delegate=true; bridge flips to true).
9. **PASS?** `apply_conflict_escalation(result, goal, test_outcome.body)` : `extract_conflict_manifest(result).0`.
10. **route_synthesis** + stale-opposite-file removal (core derives the opposite from the chosen path) + write. Return `CoreOutcome`.

### 1.4 The two thin adapters (< 40 lines each)

```rust
// BRIDGE adapter — async #[tauri::command], keeps today's external contract.
#[tauri::command]
async fn bridge_synthesize(state, dir, goal) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let docs  = read_docs_from_meta(&state, &dir)?;        // *.md glob fallback
        let truth = gather_truth_from_meta(&state, &dir)?;     // state.meta supervisors
        let repo  = resolve_repo_with_refold(&state, &dir)?;   // synthesis-time RE-FOLD → refreshed_fold
        let out = synthesize_core(&docs, &truth, repo, SynthOpts {
            goal: &goal, contributors: &pane_contributors(&state, &ids),
            critique_on: critique_armed(&state), report_only_allowed: false,
            retry_inadequate: true, track_usage: false,
        })?;
        Ok(out.write_path.to_string_lossy().into())
    }).await?
}

// DELEGATE adapter — sync, feature="delegate-live". Projects → DelegateResult.
#[cfg(feature = "delegate-live")]
fn delegate_synthesize(state, dirp, goal) -> Result<DelegateResult, String> {
    let docs  = read_docs_from_workers(state, dirp)?;          // manifest required
    let truth = gather_truth_from_workers(state, dirp)?;       // state.headless_workers
    let repo  = resolve_repo_from_integration_json(dirp)?;     // no re-fold
    let out = synthesize_core(&docs, &truth, repo, SynthOpts {
        goal, contributors: &[],
        critique_on: critique_armed(state), report_only_allowed: true,
        retry_inadequate: true, track_usage: true,
    })?;
    Ok(project_to_delegate_result(out))                        // wire/label/path/usage/held_kind/...
}
```

`critique_armed()` reads `state.delegate_critique` OR `read_mcp_config(...).flywheel_critique` (file-only, not LLM-settable). **Both runners now pass `critique_on=true` → the drift is dead.**

### 1.5 Smallest-diff merge plan

1. `delegate_synthesize` is the **superset** — it already has critique + report-only + retry. Lift its body (minus the worktree-source resolution) into `synthesize_core` as the canonical implementation, parameterizing the four divergences via `SynthOpts`/`RepoTarget`.
2. Reduce `delegate_synthesize` to the thin adapter above (resolve from `headless_workers`, no re-fold, project to `DelegateResult`).
3. Reduce `bridge_synthesize` to the thin async adapter (resolve from `meta` with glob fallback, do the synthesis-time re-fold to produce `refreshed_fold`, map to `Result<String>`).
4. Collapse bridge's THREE `spawn_blocking` calls (:4929/:5031/:5049) into ONE wrapping the whole core call (core is sync; the adapter handles Send-safety).
5. **Net result:** ONE prompt build, ONE verdict, ONE escalation, ONE critique hook, ONE route. Any future fan-in feature wires once. Vision #1 satisfied.

### 1.6 Care-abouts during extraction

- **(a)** Keep `opts.contributors` agnostic (bridge passes a real TEAM block via `pane_contributors`; delegate passes `&[]`). A follow-up can give delegate a headless-worker contributor map.
- **(b)** Preserve bridge's **synthesis-time re-fold** (the late-commit-race fix) inside the bridge adapter — otherwise a green verdict can run against a tree missing real commits. Delegate's commit-before-settle makes the re-fold unnecessary there.
- **(c)** `evidence` for escalation is `test_outcome.body` in both — the core owns `test_outcome`, so this is automatic.
- **(d)** Stale-opposite-file removal differs only by which file; `route_synthesis` returns the chosen path so the core derives the opposite deterministically.
- **(e)** Isolation (Model-A) is preserved by construction — the **core never resolves worktrees** (adapters do), so per-pane isolation is untouched.

---

## 2. One entry — single Orchestrate action + three toggles

### 2.1 Today

Three toolbar buttons + three modals overlap heavily:
- `#bridge-btn` (Orchestrate, ⌘⇧O, index.html:77) → `#bridge` modal (218-257)
- `#delegate-btn` (78) → `#delegate` modal (259-282)
- `#flywheel-btn` (79) → `#flywheel` modal (317-346)

Delegate and Flywheel call the **identical** backend command: `submitDelegate` (main.js:4210) and `submitFlywheel` (:4488) both `invoke('delegate', …)`. So the runner axis is just **live-panes (orchestrate) vs headless (delegate)**; ship and loop are orthogonal modes. The `#bridge` modal ALREADY embodies the one-primary-button, label-by-phase pattern (`setBridgePhase`/`BR_PHASE_LABEL`/`#br-primary` onclick at main.js:5345) and already carries two of three toggles I need: `#br-autoplan` (Eve mode → `bridgeAutoPlan`, also passed as `critique:`) and `#br-unify` (Ship mode → `bridgeUnify`).

### 2.2 The unified modal (one `#bridge` modal, top → bottom)

1. **Goal** textarea (`#br-goal`, unchanged).
2. **NEW Runner segmented toggle** `#br-runner`: `[Live panes] | [Headless]` — default **Live panes** = byte-identical to today's Orchestrate. Live panes shows `#br-panes` rows; Headless swaps in the worker-count/harness/model block (reuse `#fw-*` widgets / `FW_HARNESSES`).
3. **Eve-mode** checkbox (`#br-autoplan`, unchanged — already cross-runner critique switch).
4. **Ship toggle** (`#br-unify` relabeled "Ship — open a PR (off = report only)").
5. **NEW Loop toggle** `#br-loop`: off | on; when on, reveal `#br-loop-config` (interval, max-iters, optional goal-met note) + the loop-autonomy gate strip.
6. **ONE primary button** `#br-primary`, label by (runner × phase × loop): "Plan tasks →" / "Delegate →" / "Start cycle →" / "Save & start loop →".

### 2.3 How the one button routes

`#br-primary` onclick (main.js:5345) is already the single router keyed on `bridgePhase`. Extend it to read three flags at click time — `runner` (`at_orch_runner`), `ship` (`bridgeUnify`), `loop` (`at_orch_loop`):

| runner | ship | loop | Path |
|---|---|---|---|
| panes | off | off | **today's orchestrate → bridge_synthesize (DEFAULT, unchanged)** |
| panes | on | off | orchestrate → synthesize → prd → Open PR |
| headless | off | off | delegate report-only (old Delegate) |
| headless | on | off | delegate + flywheel armed → PR (old Flywheel) |
| any | — | on | wrap the chosen dispatch in DEFINE→RUN→CHECK→REMEMBER→repeat-until-done |

Same onclick switch, three more branches. The two `submitDelegate`/`submitFlywheel` paths collapse into ONE submit parameterized by `{runner, ship, loop, workers, harness, model, critique:bridgeAutoPlan}`.

### 2.4 Back-compat

Defaulting `at_orch_runner='panes'`, `ship=off`, `loop=off` opens the modal **visually and behaviorally identical to today's Orchestrate**, walking the exact existing phase machine. Delegate/Flywheel keep working as the headless branch of the same submit. The old `#delegate`/`#flywheel` modals can be retired or kept hidden as fallback. The dock (`#bridge-dock`/`#bc-unify`) keeps mirroring via the dispatch-event single-source pattern; add `#bc-runner`/`#bc-loop` the same way.

### 2.5 Gate enablement (reused, not new)

`invoke('delegate_gate_status')` (:6392) returns `{allow_mutations, autonomy_ceiling, delegate_live, in_flight}`; `refreshDelegateGate`/`refreshFlywheelGate`/`paintBridgeFlywheelGate` all key on the same four fields. `ready = mut && live && armed && !inFlight`. Arm-write = `delegate_set_autonomy{ceiling}` (:6498), which flips ONLY `autonomy_ceiling`, never `allow_mutations`.

### 2.6 UI anchors

- `app/src/index.html:218-257` — `#bridge` modal becomes the ONE entry. Add `#br-runner` above `#br-panes`; add `#br-loop` + `#br-loop-config` below `#br-unify`.
- `app/src/index.html:259-346` — fold `#delegate`/`#flywheel` widgets into the runner=headless branch.
- `app/src/main.js:5342-5350` — `#br-primary` onclick = THE single router. Extend with runner/loop branches.
- `app/src/main.js:4197-4218 / 4445-4499` — collapse `submitDelegate`/`submitFlywheel` into one parameterized submit.
- `app/src/main.js:6854-6888` — `delegate-run-result` listener = the loop's CHECK hook (carries the unforgeable `verdict` + `pr_url`).

---

## 3. The LOOP / ROUTINE system

The loop is a **thin, bounded outer-loop driver** on top of the consolidated engine. It introduces NO new execution path — it RE-FIRES the unified controller on a schedule, branches on the existing unforgeable `bridge_verdict`, persists state via the memory MCP, and stops at PASS / max-iters / goal-met. It is the **generalization of the existing `flywheel_remediate` outer-loop** (PR #208, `FLYWHEEL_REMEDIATE_CAP: u32 = 1` at :7765), promoted from cap=1 single-shot to cap=N scheduled.

### 3.1 Saved-loop config schema

`LoopConfig`, persisted as JSON, mirroring `DelegateRunRecord`'s serde-default discipline for forward/backward compat:

```rust
struct LoopConfig {
    id:            String,              // server-minted (append-only genesis, never agent-chosen)
    name:          String,              // "Keep release/next green"
    goal:          String,             // the DEFINE; may carry @repo:<name> pin
    repo:          String,
    workspace_id:  String,
    runner:        Runner,             // Bridge (live panes) | Delegate (headless)
    ship:          bool,               // request, NOT a grant — still gated by flywheel_ship
    harness:       String,
    model:         Option<String>,
    workers:       u32,                // capped at 10
    concurrency:   Concurrency,         // Serialized (default) | Parallel — user-selectable (§3.5 / §6)
    preflight:     Preflight,           // repo-map (default on) + serena (default off) — DEFINE enrichment (§3.9)
    merge_target:  String,              // fixed "loop-integration"; NEVER main (§4.9)
    schedule:      Schedule,
    stop:          StopCondition,
    gates_required: Vec<String>,       // advisory/UX only; enforcement is always read_mcp_config at fire
    created_at:    u64,
    updated_at:    u64,
    enabled:       bool,               // pause/resume (Claude Code enable/disable)
    last_run:      Option<LoopRunSummary>, // {run_id, ts_ms, verdict, iters, pr_url}
}

enum Schedule {
    Manual,                                   // Run-Now only (no timer)
    Interval { every_secs: u64 },             // /loop 5m analog; rounds to >=60s
    Cron { expr: String, durable: bool },     // 5-field "M H DoM Mon DoW", local-tz, vixie either-match
}

enum StopCondition {                          // EVERY variant carries max_iters — no unbounded form
    UntilPass { max_iters: u32 },             // loop while verdict != Pass
    MaxIters  { n: u32 },                     // fixed N passes regardless of verdict (nightly sweep)
    GoalMet   { check_goal: String, max_iters: u32 }, // explicit goal-met probe, backstopped
}

enum Concurrency { Serialized, Parallel }     // Serialized = single-flight across ALL loops (default, bounds burn);
                                              // Parallel = per-loop in-flight slot + worktree pool (more burn/RAM — §6)
struct Preflight {                            // "map before agents look" (§3.9)
    repo_map: bool,                           // default TRUE  — cheap deterministic aider-style map, cached by repo SHA
    serena:   bool,                           // default FALSE — per-worktree LSP-MCP for drill-down + symbol-accurate edits
}
```

Defaults: `enabled=false`, `ship=false`, `runner=Bridge`, `max_iters` small (3-5), interval >=60s (>=1h recommended for ship loops).

### 3.2 Persistence + managed list (CRUD)

Saved loops live in `loops.json`, a SIBLING of state_root via `state_sibling(state_root, "loops.json")` (:249) — so they **survive the startup state-dir wipe** exactly as `delegate-runs.jsonl`, the trusted-repos allowlist, and `mcp-config.json` do. It is a small managed array of `LoopConfig`, read/written whole (read-modify-write preserving unknown fields, like `mcp_http_set_enabled` :1027 / `delegate_set_autonomy` :6490+). Five new Tauri commands, mirroring existing command style:

- `loop_list() -> Vec<LoopConfig>`
- `loop_create(cfg) -> id` (server-mints the id, append-only — never trusts a client id, same posture as `task_create`)
- `loop_update(id, patch)`
- `loop_delete(id)`
- `loop_run_now(id)` (Run-Now / manual-fire → enqueues an immediate iteration)
- `loop_set_enabled(id, bool)` (pause/resume)

**Run history:** loop iterations append to `delegate-runs.jsonl` as-is, tagged with a new `#[serde(default)] loop_id: String` field on `DelegateRunRecord` (:6274; byte-compatible). `delegate-runs.jsonl` filtered by `loop_id` = the per-loop run-history view (mirrors Claude Code routine run history). `append_delegate_run_record` (:6332, atomic-trim 500) + `parse_run_history` (:6367) are reused as-is.

This is a thin file-backed registry, NOT a database. A "Loops" surface (sibling to Runs/History, reusing the `#history` list pattern) lists / edits / pauses them.

### 3.3 The scheduler — recommendation: two tiers, choose by `Schedule.durable`

| Tier | Mechanism | When fires | Survives app exit? | Survives reboot? | Use for |
|---|---|---|---|---|---|
| **In-app timer** (default) | reuse the existing **1s HUD timer thread** (:537-541, the D33 admission cap) | only while app runs (Claude Code `/loop` semantics — no missed-fire catch-up) | NO | NO | `Manual`, `Interval`, non-durable `Cron` |
| **Durable launchd** | reuse `generate_daemon_plist` (core/daemon/src/install.rs:36) → per-loop `~/Library/LaunchAgents/com.agent-teams.loop.<id>.plist` with `StartCalendarInterval` | per the cron expr, even with no session open | YES | YES | `Cron { durable: true }` (Desktop-scheduled-task tier) |

**Tradeoffs / why this split:**
- In-app timer is **zero new infra** (the tick already runs) and matches the lowest-consequence UX (`/loop` only fires while you're around). No daemon, no plist, no socket round-trip.
- launchd is the durable, unattended tier; the daemon already proves the plist-generate + `launchctl bootstrap` pattern. The launchd `ProgramArguments` invoke a small CLI entry that POSTs `loop_run_now(<id>)` to the running app's **Unix socket** (the same socket the MCP mutation tools use, `agent-teams-mcp/src/phase_b/socket.rs`).
- **OS cron (crontab) rejected:** no per-user plist isolation on macOS the way launchd gives, no easy enable/disable per loop, and the daemon already standardizes on launchd. Reusing one scheduler substrate is the point.

A fire in **either** tier funnels to the SAME chokepoint: `loop_iteration(loop_id)` → resolves `LoopConfig` → calls the unified controller (`delegate_controller` for headless; the orchestrate path for bridge) with the loop's goal/runner/ship/harness. **The scheduler NEVER has its own orchestration; it only re-triggers the consolidated engine.**

For ship loops adopt **1h minimum interval** (Cloud Routines' floor — each iteration can open a PR + burn Opus@xhigh tokens) and **off-:00/:30 cron jitter** (Claude Code `/loop` wisdom) to avoid token-burst alignment.

### 3.4 DEFINE → RUN → CHECK → REMEMBER, mapped

```
DEFINE   = goal assembly:  base goal  +  REMEMBER preamble from search_memories(query=goal, tags=[loop:<id>])
RUN      = dispatch:       the unified controller fans out + two-wave
                           code → assemble_integration_blocking_with_base (:5354) → run_authoritative_tests (:3438)
CHECK    = bridge_verdict(test, truth)  (:2832)  ← the PURE, unforgeable signal
REMEMBER = memory MCP:     create_memory(title='loop <id> iter <n>: <verdict>',
                                         body=<held reason + diffstat + what workers tried + test tail>,
                                         tags=['loop:<id>', '<verdict>'],
                                         links=[prev_iter_note_id])
```

The REMEMBER node is `create_memory`/`search_memories` (`agent-teams-mcp/src/memory.rs:154/:169`). It is **UNGATED per-repo local file I/O** (no app, no `allow_mutations` — memory.rs:5-8), so it works identically for headless delegate loops and live bridge loops. Feeding the prior held-reason into the next iteration's DEFINE is what makes the loop **converge instead of thrash** ("prior attempt N held because STALE-BASE; the fix tried X — do not repeat it"). The note graph (`find_backlinks`/`get_memory_graph`) is the human-inspectable audit trail of the loop's reasoning trajectory; `delegate-runs.jsonl` is the machine record (verdict/pr_url/usage). jsonl = WHAT happened, memory notes = WHY.

**Trust boundary for REMEMBER:** memory stores only NON-AUTHORITATIVE provenance (goal, iter count, last verdict, last PR url, base SHA). A later iteration NEVER trusts a stored verdict in lieu of re-running `bridge_verdict`. (Mirrors the consolidated artifact's `"shipped_from":"in-process-verdict"`, :7074 — evidence byproduct, never re-read to re-derive a verdict.)

### 3.5 Repeat-until-PASS termination — the review→fix→merge cycle

The loop body generalizes the existing `flywheel_remediate` outer-loop (:8069-8161, `remediation_wave < FLYWHEEL_REMEDIATE_CAP`) from cap=1 to cap=`max_iters`, AND extends CHECK from a single test-verdict to a **two-gate cycle**: tests THEN an adversarial "smart PR review", with an autonomous fix wave between gates and a hand-armed merge at the end. Every gate is fail-closed; every cap is hard.

**Multi-gate CHECK (ALL green to merge):**

- **Gate 1 — tests (existing, unforgeable):** `bridge_verdict(test, truth)` (:2832). PASS only on real test execution; Reject = terminal; Hold = fixable/non-fixable. Nothing downstream can forge it. **Tests run UNDER coverage instrumentation** (`cargo llvm-cov`/`c8`) so this one run yields the verdict AND the coverage artifact CRAP needs (§3.10).
- **Gate 1.5 — CRAP delta veto (NEW, deterministic — §3.10):** reads Gate-1's coverage; blocks if the diff RAISES `CRAP=CC²(1−Cov)³+CC` on a touched method above baseline, or adds a new method with CRAP > 30. Delta-scoped vs a captured `origin/main` (never whole-repo, never live main). STRICTER-only — can never forge a pass.
- **Gate 2 — smart PR review (NEW, adversarial — §3.6):** a review agent reads the folded diff + PR and emits a strict-JSON verdict `{decision: APPROVE | REQUEST_CHANGES, findings:[{severity,domain,why,cite}]}`. APPROVE requires ZERO `block`/`major` findings (= zero High/Critical). **Before its decision counts the reviewer must pass a self-test calibration probe** (the ponytail steal, §3.6): rank a known-BAD fixture strictly below a known-GOOD one; fail → gate UNTRUSTED → coerced to REQUEST_CHANGES (fail-closed) + logged. The review verdict, like the test verdict, is never trusted on the bare word of a possibly-degraded model.

**The cycle (bounded by `max_iters`):**

```
loop iter in 0..max_iters {
  re-read FULL gate stack + is_trusted_repo + kill-switch          ← per-iteration, fail-closed
  if any STOP condition → break

  RUN   = unified controller fans out → open/advance a PR (flywheel_push_and_pr :7007, gated)
  GATE1 = bridge_verdict(test, truth)   [tests run UNDER coverage instrumentation → verdict + cov artifact, one run §3.10]
    Reject              => STOP (terminal — real failure, never retried)
    Hold(non-fixable)   => STOP (WorktreeGone / BaseUnknown)
    Hold(fixable)/Pass  => continue
  CRAP  = crap_delta(touched, base = captured origin/main)   [§3.10 — reads GATE1's cov; STRICTER-only veto]
    raises CRAP on a touched method, OR new method CRAP>30 => treat as block => FIX WAVE → REMEMBER → continue
  GATE2 = smart_pr_review (calibrated; sees the CRAP delta + hunts coverage-padding)
    REQUEST_CHANGES w/ High/Critical => FIX WAVE → REMEMBER → continue (next iter re-runs GATE1+CRAP+GATE2)
    APPROVE (0 High/Critical) && GATE1==Pass && CRAP-clean => MERGE-IF-ARMED → STOP (done)
  REMEMBER (memory MCP: verdict + review findings + CRAP delta + what the fix tried)
}
on max_iters without APPROVE => STOP HELD [REQUIRES-REVIEW-FIX], do NOT merge
```

**FIX WAVE (the previously-deferred auto-revision, now in the loop):** REQUEST_CHANGES with High/Critical → spawn ONE fix delegate scoped to exactly those findings → fix in the worktree → re-fold (`assemble_integration_blocking_with_base` :5354); the next iteration re-runs GATE1 (re-test) + the always-on `gate_tampered` + `diff_touches_security_surface` on the POST-fix tree (§4, fail-closed) + GATE2 (re-review). The fix worker runs at the **dynamically-sized model/effort** (§3.7) and references the **global skills** in its worktree (§3.8) — `cavecrew-builder` for surgical edits, `ponytail` for minimal diffs — so a small fix burns a small model on a small diff.

**MERGE-IF-ARMED (the red-line step — §4.8):** merge fires ONLY when ALL hold: GATE1==Pass AND GATE2==APPROVE(calibrated) AND `loop_auto_merge` armed (file-only, default OFF) AND `loop_autonomy` armed AND repo-pin matches AND `!cancelled()` AND single-flight held AND the PR is the loop's OWN (`head == loop/<id>/<base_sha[:8]>`). Default merge target = a long-lived integration branch, NOT main (§4.9). Without the arm, the loop STOPS at APPROVE+PR-open (today's behavior).

**"Does not stop until it passes" — the bounded form:** the cycle re-reviews-and-fixes until APPROVE, but NEVER unbounded — `max_iters` is the hard ceiling; hitting it → STOP HELD. **"Continuous / multiple loops":** the registry holds N loops and the scheduler re-fires them. Concurrency is **user-selectable** via the `concurrency` field (§3.1): **Serialized** (default) = `delegation_in_flight` (:6233) lets at most one iteration run across ALL loops — a producer loop (opens PRs) and reviewer/fixer loops (review→fix→merge) interleave one-at-a-time (bounds token burn + prevents worktree races); **Parallel** = per-loop in-flight slots + a worktree pool so loops run truly concurrently (faster, but more token/RAM burn + new race surface — and serena's one-project-per-server rule §3.9 forces one LSP server per worktree). Default Serialized.

STOP conditions (checked before AND after each iteration): (a) GATE1==Pass AND GATE2==APPROVE (done); (b) `max_iters` reached (hard cap); (c) any gate now OFF; (d) `delegate_cancel`; (e) Reject (terminal); (f) non-fixable Hold. No unbounded variant by construction.

### 3.6 The smart PR review gate (adversarial, calibrated)

Gate 2 reuses the cross-examination machinery shipped in PR #217 (`Severity` Info/Minor/Major/Block, `CritiqueDomain`, `Finding`, `parse_findings`, `render_findings_block`, `domain_can_block`, `clamp_severity_for_role`) and adds a PR-level reviewer + a calibration probe.

**Reviewer.** A headless review worker reads the folded diff + the PR body and emits ONLY this JSON (temp 0 — ponytail's machine-gateable contract):

```json
{ "decision": "APPROVE | REQUEST_CHANGES",
  "findings": [ {"severity":"info|minor|major|block","domain":"correctness|security|contract|tests|perf|simplify","why":"...","cite":"path:line"} ],
  "most_important": <index | null> }
```

- APPROVE iff zero `major`/`block`. `block`/`major` = your "High/Critical → must fix".
- `domain_can_block` (security/contract/tests) keeps existing block scope; the `simplify` lane (ponytail over-engineering findings, §3.8) is ADVISORY — never blocks, but feeds the fix wave's minimize pass; a "Lean already. Ship." sentinel stops the simplify pass cleanly (no fix fired when nothing to shrink).
- Verdict gated by CODE, not prose-scraping. Reuses tolerant `parse_findings`.
- **CRAP-aware (§3.10):** the per-method CRAP delta is injected as EVIDENCE (a logic change inside a CRAP-60 method reads higher-severity). The reviewer MUST hunt coverage-padding — if CRAP dropped, verify new tests carry meaningful ASSERTIONS, not bare invocations; assertion-light tests → REQUEST_CHANGES `block`. This is the load-bearing anti-gaming defense the arithmetic alone can't provide.

**Calibration — the ponytail `--selftest` steal (the one genuinely good idea from that repo).** ponytail's `benchmarks/agentic/judge.py` refuses to score until it proves the judge ranks a known-over-engineered solution strictly ABOVE a known-minimal one. Applied to the reviewer: before its APPROVE on a real PR is trusted, run it on a fixed `(known_bad, known_good)` pair and require `review(bad).has_block && review(good).decision==APPROVE`. Fail → reviewer UNTRUSTED this iteration → coerce REQUEST_CHANGES (fail-closed) + log. This makes reviewer competence itself TESTABLE — the unforgeable-verdict principle applied to gate 2, catching a flaky/degraded review model before it rubber-stamps a real merge. Cheap (one fixture pass), deterministic, default ON when the review gate is armed.

**Trust posture:** gate 2 can only ever make the outcome STRICTER (Pass→HELD), never forge a merge — same monotonicity as the existing `critique_verdict_downgrade` (:4211). A merge needs BOTH the pure test Pass AND a calibrated APPROVE; neither gate alone, and no LLM, can synthesize a merge.

### 3.7 Dynamic model/effort sizing (token efficiency — the Efficiency axis)

Every agent invocation in the loop (fix worker, reviewer, synthesizer) picks model + `--effort` from a **deterministic, file-only sizer** — NOT an LLM choosing its own budget. "Output per dollar; small task = small spend."

| Tier | Trigger (deterministic) | Model / effort |
|---|---|---|
| **Trivial** | ≤ ~15 LOC, single file, finding ≤ Minor, mechanical (rename/typo/format) | Haiku 4.5 / `--effort low` |
| **Standard** | moderate diff, Major finding, ordinary fix | Sonnet 4.6 / `--effort medium` |
| **Hard** | Block finding, conflict adjudication, large/multi-file diff, max touched-method CRAP > 30 (§3.10), OR `diff_touches_security_surface`==true | Opus 4.8 / `--effort xhigh` |

- `diff_touches_security_surface` (already extended) is an **override**: any risky surface (auth/migrations/IaC/public-API/cross-service) forces Hard regardless of size — efficiency never trumps the §07 risk gate.
- Thresholds live in `mcp-config.json` (file-only, tunable, NOT LLM-settable), same posture as the gate stack.
- The conflict adjudicator + adversary stay Opus@xhigh (the established two-Opus pattern). Sizing only ever picks DOWN for genuinely small work; it never weakens a safety-critical pass.
- `claude --effort` = low|medium|high|xhigh|max. Mirrors ponytail's lite/full/ultra dial.

### 3.8 Worktree references global skills + ponytail (Tooling Breadth + Efficiency)

The rubric's Tooling Breadth = "distinct MCP tools + real skills you reach for." Loop workers must REACH FOR real Claude Code skills, not reinvent. Mechanism: when a worktree is created for isolation, link the global skills dir into it so the headless `claude -p` worker can invoke them — one source of truth, referenced not copied (the Skill Symlink Convention):

```
<worktree>/.claude/skills  →  symlink → ~/.claude/skills
```

- **Fix workers** reach for `cavecrew-builder` (surgical 1–2 file edits) + `ponytail` (YAGNI minimal-diff ladder) → smaller diffs → cheaper review → fewer revision waves (compounding token savings).
- **Reviewers** reach for `cavecrew-reviewer` / `code-review` (severity-tagged findings) → the gate-2 verdict.
- **`verify`** drives runtime observation when the test target is a runnable surface.

**Ponytail (researched 2026-06-20, 2 deep agents).** ponytail (github.com/DietrichGebert/ponytail, 43.5k★, MIT, zero-dep Node) is NOT an orchestration system — no PR loop, no worktrees, no delegation. It is a YAGNI prompt-skill (decision ladder: need-it? → stdlib → native → existing-dep → one-liner → minimal) + a lite/full/ultra intensity dial + `/ponytail-review` over-engineering pass. **Adopt:** (a) install ponytail as a real skill in `~/.claude/skills` → fix-workers reference it for minimal diffs (token win; self-reported ~20% cheaper / ~54% less code — methodology useful, numbers self-judged/unverified, do NOT cite as evidence); (b) STEAL its self-test-gated judge for our review calibration (§3.6); (c) mirror lite/full/ultra → §3.7 sizing tiers; (d) add ponytail's `simplify` finding lane to gate 2 (advisory). **Skip:** the 14-platform portability layer, the `.mjs` per-turn hook runtime (wrong granularity for headless workers), `/ponytail-debt` (human-workflow noise in an autonomous loop), the persona flavor text (token cost, zero behavioral lift). Net: a real skill we install + one good gating idea, not an architecture.

### 3.9 Pre-flight repo understanding — "map before agents look" (DEFINE enrichment)

Before any worker touches code, enrich DEFINE with a repo-understanding layer so agents NAVIGATE instead of grep-thrash (Tooling Breadth + Efficiency). Two complementary tools, researched 2026-06-20 (2 deep agents):

**(A) aider repo-map — cheap, deterministic, upfront ORIENTATION (no LLM).** A ranked symbol map: tree-sitter symbol extraction → a file reference graph → `networkx` PageRank → binary-search token budget. LLM-FREE, mtime-diskcached, covers Rust + JS. Generation paths cheapest-first: `aider --show-repo-map --map-tokens N` (CLI prints + exits, no edit session — but instantiates a tokenizer); the `RepoMap` Python class; or vendor the standalone port `pdavis68/RepoMapper` (~600 LOC: grep-ast + tree-sitter-language-pack + networkx + diskcache) to carry NO aider runtime — recommended for prod.
- **Integration:** prepend a `<repo-map>` block to the worker's investigate prompt. **Cache by repo SHA** (`git rev-parse HEAD` + a porcelain-dirty hash if workers mutate mid-loop), regenerate only on SHA change → each iteration's pre-flight cost is ~0 once warm, and the stable block pairs with Anthropic prompt caching. Also append a **top-N CRAP hotspot list** (§3.10) to the same block so the worker sees the riskiest touched methods before writing — the same one-per-iteration CRAP scan that feeds the sizer (§3.7) + the delta gate (§3.10-3).
- **Gotcha:** headless workers have no "chat files" → aider auto-inflates the budget via `map_mul_no_files` (default 8). **Pin an explicit `--map-tokens`** (e.g. 1500) so context size is predictable. If the task names target files/symbols, pass them as chat-files/mentions to bias the map toward the work area (sharper, smaller map at the same budget).

**(B) serena (LSP-MCP) — on-demand semantic DRILL-DOWN + symbol-accurate edits.** A real Language Server (rust-analyzer for Rust, typescript-language-server for JS) exposed as MCP tools: `get_symbols_overview` / `find_symbol` / `find_referencing_symbols` (navigation, token-cheap — pull ONE symbol body, not a whole file) + `replace_symbol_body` / `insert_after_symbol` (symbol-accurate edits, no line-offset drift). Wire: `claude mcp add serena -- uvx --from git+https://github.com/oraios/serena serena start-mcp-server --context ide-assistant --project "$(pwd)"`.
- **The sharp edge — serena is ONE active project per server process.** A single global server does NOT fan out across worktrees; concurrent worktrees would thrash/contaminate the active project + LSP state. **RULE: one serena server PER worktree, project-pinned** (stdio subprocess, dies with the session). The *skill* ("how to wire serena") is global (§3.8); the *instance* is per-worktree. `serena project index` each worktree to hide rust-analyzer cold-start (tens of seconds → minutes on first activation). Cap concurrency — rust-analyzer is RAM-hungry (ties to the §3.1 `concurrency` selector).

**Composition (they solve different halves):** repo-map = cheap whole-repo orientation injected once (where to look, offline, zero latency); serena = expensive precise queries + surgical edits on demand (who calls X, ground-truth references). Map points; serena drills. **Token posture:** repo-map is the default-ON cheap layer for EVERY worker; serena is opt-in for the FIX worker (symbol-accurate edits) + reviewers needing reference truth, gated by the concurrency cap. Both honor the rubric — fewer blind reads, more real-tool reach.

### 3.10 CRAP-score quality signal (Change Risk Anti-Patterns — deterministic debt gate)

`CRAP(m) = CC(m)² × (1 − Cov(m))³ + CC(m)` — complexity squared, uncovered fraction cubed; threshold **30** (CC≥31 can't pass at ANY coverage → forces a refactor, not just more tests). LLM-free, deterministic. Researched 2026-06-20 (2 deep agents).

**⚠️ Tool reality — `fallow` is Rust-BUILT but analyzes TS/JS ONLY (does NOT read Rust).** Our codebase is Rust core (the high-risk half) + vanilla JS. So:
- **Rust core → `cargo-crap` (minikin/cargo-crap)** — Rust-native, identical formula + threshold, baseline/delta mode, ingests `cargo llvm-cov` lcov. The tool that actually guards the risky half.
- **Vanilla JS → `fallow audit --max-crap 30`** — ingests Istanbul/c8/nyc coverage. Covers the thinner half.
- Same formula + threshold both sides → ONE gate logic across languages. Gating fallow alone leaves the Rust core CRAP-blind = false safety.

**Neither tool runs tests — both ingest a coverage report.** So **GATE-1 IS the coverage run:** execute the authoritative tests UNDER instrumentation (`cargo llvm-cov --json` / `c8 --reporter=json`) so ONE run yields BOTH the unforgeable verdict AND the coverage artifact; CRAP then reads it at ~zero extra test runtime (pure arithmetic). For tight loops, instrument only on the FINAL pre-merge iteration; plain-fast tests on intermediate fix loops — **CRAP is a MERGE gate, not an every-fix gate.**

**Compute ONCE per iteration; three consumers read it:**
1. **Pre-flight hotspot list (§3.9 repo-map)** — append top-N CRAP methods to DEFINE so the worker sees risky methods BEFORE writing. Unblockable, ungameable (nothing gates on it).
2. **Dynamic sizer input (§3.7)** — `max_touched_CRAP > 30 → bump one effort tier`. Better risk proxy than raw LOC (a 5-line edit to a CC-25/0%-cov method outranks 200 lines of tested glue). Routes Opus tokens to danger.
3. **DELTA gate (the ONLY hard CRAP gate)** — after GATE-1 passes, block the merge iff the diff RAISES CRAP on a touched method above its baseline, OR introduces a new method with CRAP > 30. **NEVER an absolute whole-repo gate** (punishes the loop for pre-existing debt it didn't author → unwinnable iterations + scope creep). Diff against a **captured `origin/main` base ref, NOT live local main** (fold transiently mutates main — the established gotcha). Native delta: cargo-crap `--baseline --fail-regression`; fallow `--changed-since <ref> --fail-on-regression`.

**Composition + the stricter-only invariant.** CRAP is a PURE VETO downstream of GATE-1: flips APPROVE→BLOCK, NEVER a test FAIL→pass, and is NEVER itself the pass signal (same monotonicity as `critique_verdict_downgrade` :4211). ANDed with the reviewer (§3.6), independent. The CRAP-delta JSON is ALSO fed to the reviewer as EVIDENCE (a logic change inside a CRAP-60 method reads higher-severity) — evidence, not auto-verdict.

**⚠️ Anti-gaming (LOAD-BEARING — an autonomous loop WILL game a naive metric).** Coverage rewards EXECUTION, not ASSERTION — a fix worker can drop CRAP by adding assertion-free tests that merely call a method. Guardrails:
- **CRAP is NEVER a worker success TARGET** — only a gate the reviewer enforces. The debt loop's goal is "reduce risk," checked BY the reviewer, never self-reported "lower CRAP below N."
- **The adversarial reviewer (§3.6) explicitly hunts coverage-padding** — "if CRAP dropped, verify new tests carry MEANINGFUL ASSERTIONS, not bare invocations; assertion-light tests → REQUEST_CHANGES `block`." The defense the arithmetic can't give.
- **Cheap deterministic assertion-density floor** — AST/grep: covered lines rose but per-test assertion count below a floor → reject. Catches the dumbest padding for free.
- **Cap CC-reduction-by-splitting** — a fix that lowers CRAP only by fragmenting a method must have the reviewer confirm readability improved, not just the number.
- **Delta-gate (not absolute)** structurally removes the incentive to mass-pad legacy coverage.

**Debt-reduction loop (the "regularly reduce CRAP" mandate)** = a SEPARATE scheduled loop (§3), goal "reduce risk in the highest-CRAP file," output gated through the NORMAL PR loop's review (coverage-padding hunt ON). The debt loop PROPOSES; the standard gates DISPOSE. Quarantined OFF the merge critical path.

---

## 4. Safety — how a scheduled autonomous ship loop stays inside Section-07

A scheduled, autonomous, repeat-until-done shipper is the **highest-consequence feature yet**. It adds NO new trust: the cron trigger only *fires*; every existing gate is re-enforced inside the unchanged controller at fire time. A loop iteration is byte-equivalent to a manual fire + an outer DEFINE→RUN→CHECK→REMEMBER wrapper.

### 4.1 Per-iteration gate re-read (Rule 1)

Re-read the WHOLE gate stack from disk every fire — caching across iterations is **forbidden** (a config flip mid-loop must take effect at the next iteration). The stack, fail-closed, in order:

1. `allow_mutations` (core/mcp:573, default false) — `mutation_gate` (:5686) Errs on false. `read_mcp_config` (core/mcp:670) returns all-off default on absent/malformed file — **never fails open**.
2. `autonomy_ceiling >= 1` (core/mcp:585, default 0=L0) — `delegate_precheck` (:6150) refuses `AUTONOMY_DISABLED` if <1; depth>1 hard-rejected.
3. `flywheel_apply` / `flywheel_ship` / `flywheel_remediate` (core/mcp:594/603/621, all default false) — STRICTLY ADDITIVE + NESTED: `ship_mode = flywheel_ship && write_mode` (:7634); `remediate_mode = flywheel_remediate && ship_mode` (:7648). File-only, NOT LLM-settable.
4. Orthogonal **trusted-repo** gate: `is_trusted_repo` (:7486) — human arms a repo once; the agent/MCP path cannot self-arm. Plus `flywheel_require_repo_pin` (:7526) so a goal fired on the wrong workspace HARD-refuses.

The controller already re-reads at every phase boundary (:7617) and the `cancelled()` closure (:7457) re-reads `autonomy_ceiling` from disk; the loop driver adds an OUTER iteration boundary that re-reads too.

### 4.2 Unforgeable verdict as the CHECK (Rule 2)

The loop's CHECK is the pure `bridge_verdict` (:2832) — exhaustive, never-false-pass: Pass ONLY when `TestVerdict::Pass` AND no `PaneTruth` contradicted; Fail→Reject (dominates, never rescued); Unverified→Hold. Nothing in the loop can construct a Pass. The cross-examination critique (now in the shared core, §1.3 step 4) is STRICTER-only (Pass→Hold). PASS is reachable only as this function's return on genuinely re-executed inputs.

### 4.3 No-auto-merge red line (Rule 4)

The loop's ship step calls the unchanged `flywheel_push_and_pr` (:7007): `git push -u` (explicit refspec, never `--force`, never main) then `gh pr create --base main` — comment :7046 "NEVER merges; the human reviews + merges." A scheduled loop that reaches Pass **STOPS at PR-open**. The loop must NOT add a merge step, must NOT poll-and-merge its own PR. The security-command denylist (:2951) includes `gh pr merge` and `enable-auto-merge`. **PR-spam mitigation:** an idempotency key on `(goal, run_base_sha)` — skip the iteration if an open PR already exists for the goal/base (extend the within-run `gh pr list` dedup to within-loop); plus STOP the whole loop on the first Pass (goal met — do not keep firing).

### 4.4 Kill-switch

`delegate_stop` (:6483) sets `delegate_cancel`; `delegate_set_autonomy(0)` (:6498) writes autonomy→L0. The `cancelled()` closure (:7457) = `delegate_cancel OR autonomy_ceiling<1`, re-read at every phase boundary AND immediately before the push (:8254). `DelegateGuard` (RAII, :7452) kills every child + sweeps worktrees + releases the single in-flight slot on every exit path including panic. The loop driver checks the same condition between iterations.

### 4.5 Bounded loops + single-flight (Rule 5)

Reuse `delegation_in_flight` (:6233-6240) so two scheduled iterations (or a manual + a scheduled fire) can never run concurrently — an overlapping tick **skips, not queues-and-piles**. The §6-v2 inner remediation cap (`FLYWHEEL_REMEDIATE_CAP=1`) stays inside each iteration; the OUTER loop gets its own `max_iters` cap. Every `StopCondition` carries `max_iters`.

### 4.6 A NEW per-loop autonomy gate (Rule 3)

Add ONE new field `loop_autonomy: bool` to `McpConfig` (core/mcp:569; default false at :663), identical pattern to `flywheel_apply`/`ship`/`remediate` — **file-only, NOT LLM-settable**, re-read each iteration so flipping it off terminates the loop at the next boundary. Rationale: "a human pressed Flywheel once" (today's `autonomy_ceiling` intent) is categorically different from "a loop ships unattended every night." The **durable-launchd tier** (which runs with NO session open) should additionally require `loop_autonomy` AND a non-empty repo-pin (`flywheel_require_repo_pin`) to prevent an unattended loop firing on the wrong repo. This gate gates the SCHEDULER's ability to auto-fire — not any in-controller capability (those stay enforced as today).

### 4.7 Pre-push conjunction (unchanged)

The exact pre-push gate a loop iteration must satisfy (`flywheel_tail` :8254): `write_mode && ship_mode && wire==pass && integ_clean && all_committed && !cancelled()`, plus the always-on security-surface risk gate (:8266) and no-op-diff guard (:8284). The HEAD-ahead-of-main feature-branch guard (:7640, the PR #209 incident) blocks shipping a drifted branch. The scheduler stores repo identity; the gate re-validates it at fire time.

### 4.8 NEW: `loop_auto_merge` — the conscious red-line arm

⚠️ **This inverts §4.3 (the no-auto-merge red line) and is the highest-consequence capability in the system.** It exists ONLY because the human explicitly requested autonomous merge ("less human in the loop"), and ONLY as a hand-armed, default-OFF, file-only arm — never silently, never agent-settable, never executed by the assistant.

`loop_auto_merge: bool` on `McpConfig` (core/mcp:569; default false), identical pattern to `flywheel_apply`/`ship`/`remediate`, re-read every iteration. The MERGE step fires ONLY under the full conjunction:

```
GATE1 == Pass            (bridge_verdict, unforgeable real test execution)
 && GATE2 == APPROVE     (calibrated reviewer, zero High/Critical — §3.6)
 && loop_auto_merge armed (file-only, default off)
 && loop_autonomy armed   (the scheduler arm — §4.6)
 && repo-pin matches      (flywheel_require_repo_pin)
 && !cancelled() && single-flight held
 && PR head == loop/<id>/<base_sha[:8]>   (merge ONLY the loop's OWN PR — never an arbitrary one)
```

- Merge command: `gh pr merge --squash <own-pr>` — NEVER `--admin` (never bypass branch protection), NEVER `main` (merge-to-main NOT wired — §4.9). The security denylist's `gh pr merge` / `enable-auto-merge` block is lifted ONLY inside this armed, own-PR, integration-branch path; everywhere else it stays denied.
- **Branch protection is mandatory** on the merge target (require CI green) so an armed loop still cannot merge red CI — the loop merges THROUGH protection, never around it.
- Disarming `loop_auto_merge` mid-loop reverts to STOP-at-PR-open at the next iteration boundary.

### 4.9 Recommended: integration-branch target keeps the main red line

**DECIDED (user, 2026-06-20): integration-branch ONLY.** `loop_merge_target` is fixed to a long-lived integration branch (e.g. `loop-integration`), NEVER `main`. The loop auto-merges its APPROVED own-PR into that branch; a HUMAN does the one cheap `integration → main` merge — the main red line + Earnest §07 ("HUMAN approve+merge" for the canonical branch) stay intact. **Merge-to-main is NOT wired** (no `loop_merge_to_main` arm built). If ever wanted, it would be a separate, explicit, default-OFF second arm — out of scope by the user's call.

---

## 5. Phased implementation plan

Ordered smallest-risk-first; each phase independently shippable; autonomy escalates **monotonically**; every new capability lands **default-OFF + file-only**. **Auto-merge is DEAD LAST.**

### P1 — Consolidate the fan-in (fixes PR #26; "wire once")
- Extract `synthesize_core` from `delegate_synthesize` (the superset); reduce both synthesizers to thin adapters (§1.4). Both runners pass `critique_on=true` → GUI two-wave now cross-examines.
- **Differential gate (non-determinism-aware):** the synth call is Opus → its prose body is NON-deterministic, so the test CANNOT assert byte-identical bodies. Inject a deterministic fake synth (or recorded fixture) and assert equality only on the CONTROL-FLOW outputs: `verdict`, `held_reason`, `held_kind`, `test_target`, `write_path`, conflict-manifest decision. Body treated as opaque.
- **Re-fold fixture (the false-pass vector):** a fixture with a LATE commit the re-fold must pick up — assert the re-fold path's verdict reflects the late commit and a no-refold path does NOT. This is exactly where a dropped/mis-ordered re-fold would silently FALSE-PASS; test it specifically.
- *No UI change, pure de-risking refactor. Shippable + soakable ALONE — **recommend shipping P1 by itself first**, then reassess.*

### P2 — Unify the entry + toggles
- Fold `#delegate`/`#flywheel` into `#bridge`; add `#br-runner` + `#br-loop`; collapse two submits into one; extend `#br-primary` router (loop branch = stub "coming soon"). Default `panes/ship-off/loop-off` = behaviorally identical to today. **First VISIBLE change → soak P1 before this.**
- **Ship gate:** the four matrix cells (panes/headless × ship off/on) all reach pre-refactor outcomes; old modals hidden but in-DOM as fallback.

### P3 — Loop config + manual run + dynamic sizing
- `LoopConfig` + `loops.json` (`state_sibling`); CRUD + `loop_set_enabled`; `loop_id` serde-default on `DelegateRunRecord`; "Loops" UI; `loop_run_now` → single `loop_iteration(loop_id)` chokepoint → unified controller; bounded outer-loop (generalize `flywheel_remediate` cap=1→max_iters) + memory REMEMBER + DEFINE preamble.
- **Dynamic model/effort sizer (§3.7)** lands here (file-only thresholds) — fix/review workers need it.
- **Pre-flight repo-map (§3.9-A)** lands here — cheap, deterministic, no-LLM, cached by repo SHA, prepended to every worker's investigate prompt (default ON). Add the `concurrency` (Serialized/Parallel, default Serialized) + `preflight` + `merge_target` fields to `LoopConfig`.
- **CRAP pre-flight + sizer input (§3.10):** wire `cargo-crap` (Rust) + `fallow` (JS); make GATE-1 run tests UNDER coverage instrumentation; compute CRAP once/iter from that artifact → feed the hotspot list to the repo-map + `max_touched_CRAP>30` to the sizer. (No gating yet — signal only in this phase.)
- Schedule = **Manual only**. `loop_autonomy` gate added (default off).
- **Ship gate:** a saved Manual `UntilPass{max_iters:3}` loop runs, REMEMBERs between iters, stops on Pass/cap; jsonl filtered by `loop_id` shows history.

### P4 — In-app interval scheduler
- Hook the 1s HUD timer (:537) to scan `loops.json` for due+enabled loops whose prior iteration returned; enqueue; respect single-flight. `Interval` + non-durable `Cron`. **1h-min for ship loops (reject sub-1h at `loop_create`)**; off-:00/:30 jitter.
- **Ship gate:** an `Interval{300}` non-ship loop fires repeatedly while the app runs, skips overlapping ticks, stops at cap.

### P5 — Smart PR review gate (gate 2) + worktree global-skills + ponytail
- Adversarial reviewer (§3.6) emitting the JSON verdict; reuse the #217 cross-exam machinery; the **self-test calibration probe** (ponytail steal) default-ON when armed; `simplify` lane.
- Worktree → `~/.claude/skills` symlink (§3.8); install ponytail skill; fix/review workers reach for cavecrew-builder/-reviewer/code-review/verify/ponytail.
- **serena (§3.9-B)** opt-in: ONE LSP-MCP server PER worktree (project-pinned, stdio), `serena project index` to warm; fix worker uses symbol-accurate edits, reviewer uses find-references truth. Per-worktree RAM cap ties to the concurrency selector.
- **Default ADVISORY first:** the review gate LOGS its verdict + findings but does NOT block/merge — prove calibration + signal quality on real runs before it gates anything.
- **CRAP delta gate (§3.10):** block on a CRAP regression on touched methods / new method >30 (delta vs captured origin/main, NEVER whole-repo); STRICTER-only veto downstream of GATE-1. Reviewer sees the CRAP delta + **hunts coverage-padding** (assertion-light tests → `block`); add the cheap deterministic assertion-density floor. This anti-gaming pair is mandatory before the fix wave (P6) can autonomously touch coverage.
- **Ship gate:** review verdict logged on a real two-wave run; calibration probe correctly flags a deliberately-degraded reviewer; `simplify` lane fires "Lean already. Ship." on a clean diff; a planted coverage-padding diff (assertion-free test dropping CRAP) is caught → `block`.

### P6 — Auto-revision (fix) wave
- REQUEST_CHANGES w/ High/Critical → ONE scoped fix delegate (dynamically sized §3.7) → re-fold → re-run `gate_tampered` + `diff_touches_security_surface` on the POST-fix tree (fail-closed) → re-test (GATE1) → re-review (GATE2). ONE shared run-level revision counter with the inner `flywheel_remediate_wave` (no stacking; bounded by `max_iters`).
- **Ship gate:** a planted High finding → fix wave fires → re-review flips to APPROVE → loop STOPS at PR-open (no merge yet). An unfixable finding → max_iters → STOP HELD `[REQUIRES-REVIEW-FIX]`.

### P7 — Durable launchd tier
- `generate_daemon_plist` → per-loop plist; CLI entry POSTs `loop_run_now` over the Unix socket. **Behind `loop_autonomy` AND a non-empty repo-pin.**
- **Enable/disable manages the plist lifecycle:** `loop_set_enabled(false)` on a durable loop must `launchctl bootout` the plist (not just flip JSON), else launchd keeps firing no-op CLI calls; enable must `bootstrap`. App-down at fire = no-op + log.
- **Ship gate:** a `Cron{durable:true}` loop fires app-closed, refuses fail-closed on a disarmed repo, never merges.

### P8 — Auto-merge (`loop_auto_merge`) — LAST, most carefully
- §4.8 conjunction; merge target = integration branch ONLY (§4.9, user-decided); merge-to-main NOT wired. Branch protection mandatory on the integration branch; OWN-PR only; never `--admin`.
- **Ship gate:** an armed loop merges its OWN APPROVED PR into the integration branch only; red CI cannot merge (protection holds); disarming reverts to STOP-at-PR-open next iteration; no main-merge path exists.

---

## 6. Decisions (resolved) + remaining open questions

### Resolved (user-confirmed 2026-06-20)
- **Bridge in autonomous loop → HARD CONSTRAINT:** scheduled/durable loops = `runner=Delegate` only; `runner=Bridge` only for `Schedule::Manual` (no operator/panes when unattended). Enforced in `loop_create`.
- **PR-spam branch key:** `loop/<loop_id>/<base_sha[:8]>` (server-minted unique loop_id → no cross-loop collision even on shared goals; base moves → new branch is correct). Dedup `gh pr list --head 'loop/<loop_id>/*'`.
- **Auto-merge target → INTEGRATION-BRANCH ONLY** (§4.9). Loop merges its APPROVED own-PR into `loop-integration`; human does `integration → main`. **Merge-to-main NOT wired** — main red line + Earnest §07 preserved.
- **Multi-loop concurrency → USER-SELECTABLE** `concurrency: Serialized | Parallel` field (§3.1/§3.5), default **Serialized** (single-flight across all loops, bounds burn). Parallel = per-loop slots + worktree pool (opt-in).
- **Pre-flight repo understanding (§3.9):** repo-map (aider-style, deterministic/no-LLM, cached by repo SHA, default ON, prepended to every worker) + serena (LSP-MCP, opt-in, ONE server per worktree — never one shared server multiplexing projects).
- **CRAP score (§3.10):** `fallow` is **JS/TS-only** → use **`cargo-crap` for the Rust core** + `fallow` for JS (same formula, threshold 30). Wire as a **DELTA gate** (regression on touched methods / new method >30), **NEVER absolute/whole-repo**, delta vs captured `origin/main`. **GATE-1 runs under coverage instrumentation** (one run = verdict + coverage). CRAP is STRICTER-only, computed once/iter, feeds repo-map + sizer + gate. **Anti-gaming is load-bearing:** reviewer hunts coverage-padding, CRAP is never a worker target, assertion-density floor. Debt-reduction = a SEPARATE scheduled loop off the merge path.
- **Reviewer calibration fixtures:** generic `(known_bad, known_good)` pair shipped with the app + optional per-repo override (default).
- **Missed-fire → SKIP, never catch up.**
- **Min-interval → reject sub-1h ship schedules at `loop_create`.**
- **Flapping → N-consecutive-Pass default OFF** (STOP-on-Pass + STOP-on-Reject already bound it; never trust more than `bridge_verdict`).
- **Differential test → control-flow-only assertions** (synth body non-deterministic — §5 P1).
- **Re-fold → late-commit fixture required** (§5 P1).
- **Durable enable/disable → manages the plist lifecycle** (`bootout`/`bootstrap` — §5 P7).
- **Scope → ship P1 alone first**, soak, then reassess P2+.

### Still open (minor / non-blocking)
1. **Calibration fixture upkeep** — who refreshes a per-repo `(bad, good)` pair as the codebase evolves (the generic default works out-of-box; per-repo is the override).
2. **serena concurrency cap under Parallel mode** — rust-analyzer is RAM-hungry; how many per-worktree LSP servers run before pressure. Tune the worktree-pool size empirically.
3. **Contributors for delegate** (low priority) — headless-worker contributor map for the synthesis TEAM block.
4. **launchd CLI + socket auth** — app-not-running at fire = no-op + log; decide whether the plist `launchctl`-launches the app or only signals a running instance.
