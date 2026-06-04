# Bridge Fan-In Synthesis — Root-Cause Model & Fix Plan

**Status:** ANALYSIS (ready to become a PAUL phase plan)
**Scope:** why `bridge_synthesize` produced two wrong `final.md` documents (Run A `2026-06-03-164926`, Run B `2026-06-03-175140`) and the prioritized fix set.
**Evidence base:** all claims below are grounded in `file:line`, a git SHA, or a command run against this checkout (main `881180e`). Keystone facts were re-verified live, not taken from the pane self-reports.

---

## ⚠️ Adversarial-verification reconciliation (READ FIRST — overrides §2/§3 where they conflict)

A skeptic agent re-checked every fix against the real code. **The diagnosis (§0–§1) is SOUND and fully verified.** But two of the headline *structural* fixes are **infeasible as the architect wrote them** and are corrected/downgraded here:

- **P0-A (ground-truth the synthesizer) — FEASIBLE, ship it.** Highest leverage, lowest risk; **alone catches BOTH observed failures** (the false `runs.jsonl` blocker → one authoritative test run prints `ok`; Run A's p4 mislabel → its `diff --stat +527/-27` exposes the "no code edits" self-label). One caveat: `run_authoritative_tests` MUST run under `spawn_blocking` with a **hard kill-timeout** (first run is a COLD compile, minutes) and treat timeout/missing-toolchain as **"tests not run — UNVERIFIED", never pass**. Use `--manifest-path app/src-tauri/Cargo.toml` (the `app` crate is a workspace `exclude`, so `cargo test -p app` errors).
- **P0-B (run-scoped fresh worktrees) — INFEASIBLE as written; DEFER (needs a spawn-time/identity redesign).** The Bridge dispatches into **already-live** long-running panes (`dispatchBridge` skips panes without a live session and `send_input`s into the existing PTY — it never spawns). A live agent's cwd is **frozen at process-spawn time** (`Supervisor::spawn` `cmd.cwd(&spec.worktree)`), so a running TUI cannot be relocated to a fresh worktree — it keeps writing its `<pane>.md` and edits in the OLD stale tree while ground-truth would read the NEW empty one (strictly worse). Worse: the worktree id **IS** the pane session id **IS** the branch `agent-teams/<id>` **IS** the cursor-resume key `md5(cwd)`, so re-id'ing orphans every cursor conversation and breaks claude resume (04-02). Run-scoping must happen at **spawn time** (before the pane exists), which collides with the long-lived resume model (RC-4). → **Interim mitigation lives in P0-A + the §4 process checklist** (refuse/loudly-flag any pane whose `HEAD != main`); the real fix is a separate "fresh worktree per run at spawn" redesign.
- **P1 (two-wave integration) — mechanism is WRONG; rework before use.** `git checkout <branch> -- <paths>` **silently overwrites** (no 3-way merge, no conflict) — the exact silent-revert class P1 exists to kill. And single-writer disjointness **does NOT hold**: across the six real worktrees, **4 files are co-written by 2+ panes** (`lib.rs`, `main.js`, `index.html`, `styles.css`) — `lib.rs` is structurally co-written (say_args + scheduler + voice all live in that one mega-file). → If P1 is pursued, use a **real 3-way merge** (`git merge-tree` / `read-tree`) that **surfaces conflicts**, not `checkout -- path`. The committed-work barrier (wave-1 panes commit) is still the only thing that fixes the `say_args` cross-pane blindness (RC-3).
- **P2-C (`/compact` panes) — INFEASIBLE as phrased.** There is **no `/compact` wiring** in the codebase and **cursor-agent has no `/compact`**. Rescope: claude panes only (fresh-session for cursor), and claude `/compact` is itself non-trivial (sent via `send_input` into a live TUI — timing/echo/ordering). Low priority.
- **P2-A — SAFE (preserves the `\n`-submit invariant);** the H2 sections are agent-authored into the `.md`, not sent through the PTY. **P2-B / manifest — sound** (`bridge_synthesize` globs only `*.md`; manifest reading kills phantom panes). The repeated **"sparse cone preserved" wording is moot here** — the selected folder is the repo root, so `add_worktree` took the FULL-checkout branch, not the cone branch (`git sparse-checkout list` → "not sparse").

**Net shippable Phase 1 (revised):** **manifest.json + P0-A + P0-C + P2-A + P2-B** — one cohesive PR that makes the synthesizer ground-truthed and the pane reports structured/filename-authoritative. This would have produced a **correct** `final.md` for Run B and a correctly-labeled p4 in Run A. **P0-B and P1 are deferred** (each needs a small redesign); the §4 process checklist is the interim guard until they land.

---

## 0. The two real failures (what actually shipped)

- **Run A — `bridge/2026-06-03-164926/final.md`** mislabeled pane **p4** as a *"READ-ONLY (no code edits)"* review (its self-report literally says `**Mode:** READ-ONLY (no code edits)` — `ws25346x0-p4.md:5`, closing line `:178` *"no tests executed in p4 pane"*) when p4's worktree (`ws25346x0-p4` @ base `4b52fee`) was in fact the p0+p1 **integration** tree. The synthesizer had no way to know what the tree contained, so it copied the self-label.
- **Run B — `bridge/2026-06-03-175140/final.md`** declared (`:6`, `:95`) *"One real 05-02 debt remains OPEN (`runs.jsonl`)… Release stays **gated**"* and reproduced a verbatim test panic (`:98-100` `ac5_runs_jsonl_is_a_sibling_of_state_root … expected a durable runs.jsonl registry`). **This is false.** I re-ran the test on real main:

  ```
  $ cargo test --manifest-path app/src-tauri/Cargo.toml --test phase05_02_smoke
  test ac5_runs_jsonl_is_a_sibling_of_state_root ... ok
  test result: ok. 1 passed; 0 failed
  ```

  The FAIL came from pane **p5**, whose worktree is forked at `44e0603` ("fix(cursor reopen)…"), **37 commits behind main** and **before** the scheduler/runs.jsonl merge (`git grep -c runs.jsonl 44e0603 -- app/src-tauri/src/lib.rs` → none; main has 4). It was a *stale-tree artifact*, laundered into the final doc as a release blocker. The same run's QE pane (p5) also **fabricated an API** it could not see: its smoke test asserts `say_args(text) -> Option<Vec<String>>` (`ws25346x0-p5.md:130`), while main ships `fn say_args(text: &str) -> Vec<String>` plus a separate `fn should_speak(text: &str) -> bool` (`app/src-tauri/src/lib.rs:1104,1110`).

Both failures share one final pathway: **a pane self-report became a confident `final.md` claim with no ground truth in between.**

---

## 1. Root-cause model (unified across all five facets)

Five named causes. Two are co-primary, one is an independent structural defect, two are contributing. The operator's *"old context / stale worktrees"* hypothesis is judged explicitly at the end of this section.

### RC-1 (CO-PRIMARY) — The synthesizer has zero ground truth; it arbitrates self-reports as if they were facts
`build_synthesis_prompt(goal, docs)` builds the **entire** prompt from the goal plus the concatenated `<pane>.md` bodies (`lib.rs:944-960`) and closes with *"Merge overlaps, resolve contradictions, keep the best of each"* (`:954-957`). `bridge_synthesize` runs `claude -p` with `current_dir(&home)` (`lib.rs:997`) — **no repo, no git, no test, no worktree access**, even though every worktree is one `git -C` call away. With no oracle, "resolve contradictions" degenerates to *text arbitration*: a confident pane sentence and a true fact are indistinguishable inputs, so every claim enters `final.md` at the pane's own confidence. This is the **last line of defense and the common final pathway** — both Run A's mislabel and Run B's false blocker passed through here. **Severity: critical.**

A second-order trap inside RC-1: text-level contradiction resolution only fires when pane *texts* disagree. The dangerous case is **correlated false consensus** — p4 and p5 both forked the same stale base, both "saw" runs.jsonl fail, so they *agree*, and the synthesizer emits the false blocker with **full confidence and no hedge** (`final.md:93-100`). It cannot tell two independent confirmations from two copies of one blind spot.

### RC-2 (CO-PRIMARY) — Worktrees are keyed by the long-lived WORKSPACE id, never reset/rebased; every run reuses the same six stale trees
`newWsId()` mints `ws<Date.now()%100000>x<seq>` **once per workspace** (`main.js:67`); `do_spawn` calls `add_worktree(&repo_path, &ps.id)` with that id (`core/supervisor/src/lib.rs:140`, root = `.agent-teams-worktrees/{id}`, branch = `agent-teams/{id}`). The Bridge **run label** only names the fan-in *output* dir (`bridge_new_run`, `lib.rs:905-930`) and never touches a worktree. So Run A and Run B both dispatched into the **identical six** `ws25346x0-p0..p5` trees (both bridge dirs contain `ws25346x0-p*.md`). `add_worktree`'s **reuse guard** (`core/supervisor/src/lib.rs:167-178`) checks only `root.exists()` + `is-inside-work-tree`, then returns the tree **at whatever HEAD and dirty state it had** — there is no `reset`/`rebase`/`fetch`/`clean`/`stash` anywhere in the spawn path. Result, verified:
- bases never converge on main: `p0/p4=4b52fee` (23 behind), `p1/p2/p3=1a972d9` (22 behind), `p5=44e0603` (37 behind) — **none equal main `881180e`**;
- prior-run work **stacks**: p0's single uncommitted diff (`git diff HEAD` = +527/-27 in `lib.rs`) contains **57 scheduler markers** (`runs.jsonl|run_now|admit|queued|scheduler`) from Run A **and 30 voice markers** (`say_args|should_speak|speak`) from Run B, on a base (`4b52fee`) that has **zero committed runs.jsonl**. A wholesale copy of such a tree onto main would silently revert any post-`4b52fee` fix (e.g. the admitPending reload-desync fix).

RC-2 is the **source** of the false data Run B laundered. **Severity: critical.**

### RC-3 (INDEPENDENT STRUCTURAL) — Cross-pane invisibility: verify lanes physically cannot see code lanes' work, so QE/review speculates
Each pane runs in its **own** git worktree on its **own** branch, and code is written **UNCOMMITTED** into that tree (p0 HEAD == its merge-base with main → the voice diff is working-tree-only, never committed). A git worktree can only read its own branch's committed history plus its own working tree; it **physically cannot** read another worktree's uncommitted edits. So **even on a perfectly fresh common base, p4/p5 would still be blind to p0's voice work.** The dispatch hands each pane only `{id, task}` (`struct Dispatch { id, task }`, `lib.rs:801`; `dispatchBridge` sends task-only, `main.js:1147`) — no sibling signatures, no owned-file list. A QE pane asked to test "the voice helper" gets no signature, so it invents one (`say_args -> Option<Vec<String>>`). **This is the one failure RC-1 and RC-2 fixes do NOT cover** — it is base-independent. **Severity: high (critical for the say_args class).**

### RC-4 (CONTRIBUTING) — Long-running agent panes carry the previous run's conversation; dispatch has no run-scoping or context reset
Run A and Run B ran on the **same in-memory workspace `ws25346x0`** (identical id ⇒ same live PTYs, never killed/recreated; an earlier run used a different id `ws19614x0`). `reopenWorkspace` deliberately **resumes** each pane's prior conversation (`main.js:625-628`, Plan 04-02). The dispatch task is just `d.task` + a write-path sentence (`main.js:1142-1147`) — nothing says *"new run, ignore your previous task."* **Empirical bleed:** Run B's p4 cites *"the prior 05-02 pair review"* (`175140/ws25346x0-p4.md:15`) — a document that exists **only** in Run A's output dir, never in any worktree — so it can only know it from conversation carried across runs.
**Judgment:** this caused **narration conflation** (an agent narrating scheduler work inside a voice run), NOT the false test-status or the release gate. It is real but is the **weakest** contributor to the two hard failures. **Severity: medium.**

### RC-5 (CONTRIBUTING) — The `<pane>.md` self-report has no schema and no base-SHA, so a stale/guessed report is indistinguishable from a current one
The dispatch write-instruction is **one free-form sentence** (`main.js:1144-1145`): *"write your COMPLETE result as Markdown to … `${bridgeRunDir}/${d.id}.md`"*. No required `BASE`/`CHANGED`/`VERIFIED`/`CONTRACT`/`UNVERIFIED` sections, no `git merge-base`. So panes write unfalsifiable prose at uniform visual weight, and a stale-tree `cargo test` failure looks identical to a current one. Two sub-defects: (a) **no filename integrity** — `bridge_synthesize` globs **every** `*.md` (`lib.rs:972-976`), so one agent writing both `ws25346x0-p4.md` (141 lines) and an off-convention `p4.md` (258 lines, **different content**) registers as **two phantom panes** the synthesizer treats as real; (b) the synthesis prompt has **no VERIFIED-vs-CLAIMED instruction**, so even a structured report would be flattened back to confident prose. **Severity: high (it is the cheap, broad amplifier of RC-1).**

### Verdict on the operator's "old context / stale worktrees" hypothesis
Apportioning the **hard failures** (false runs.jsonl blocker, p4 mislabel, speculative QE, admitPending near-revert):

| Suspected cause | Share of the hard failures | Why |
|---|---|---|
| **Synthesizer missing ground truth (RC-1)** | **~45%** | The common final pathway. *Every* wrong claim reached `final.md` because nothing checked it. Cheapest single fix, one function. |
| **Worktree staleness (RC-2)** | **~35%** | The *source* of Run B's false data (p5 @ `44e0603`) and the stacking blob. But stale data is harmless if the synthesizer verifies it. |
| **Cross-pane invisibility (RC-3)** | **~15%** | Owns the `say_args` fabrication outright; base-independent, so neither RC-1 nor RC-2 cures it. |
| **Old conversational context (RC-4)** | **~5%** | Caused *narration conflation* only (p4 citing a prior review). Did **not** cause the false test status or the release gate. |

**Bottom line:** "stale worktrees" is real and roughly co-equal with the synthesizer gap as a *source*, but **"old context" is the smallest contributor** — the operator's instinct over-weights conversation bleed. The decisive levers are: **(1) ground-truth the synthesizer, (2) make worktrees fresh-per-run.** Compacting panes is a useful but minor hygiene fix.

---

## 2. Prioritized fix set

Ordered by leverage. P0s make the synthesizer **ground-truthed** and the worktrees **fresh-per-run** — together they kill the two co-primary causes. P1 closes the independent structural gap (cross-pane blindness). P2s are cheap defense-in-depth.

| # | Fix | Kind | Effort | Risk | Kills |
|---|---|---|---|---|---|
| **P0-A** | Inject per-pane **git ground truth** + run the authoritative test ONCE into the synthesis prompt | code | M | git/cargo latency; time-box & best-effort | RC-1, amplifies RC-2/RC-5 |
| **P0-B** | **Run-scoped-fresh worktrees**: key worktree id by `${wsId}--${runLabel}` so every run forks from current main | code+process | M | disk growth (mitigated by GC) | RC-2 |
| **P0-C** | Reframe `build_synthesis_prompt` to **VERIFIED / CLAIMED / CONTRADICTED** consuming the injected truth | code | S | INERT alone — ship coupled with P0-A | RC-1 (the "use it" half) |
| **P1** | **Two-wave lifecycle**: code panes commit → per-run-fresh **read-only integration worktree** → verify panes read it | code+process | L | serializes verify after code | RC-3 (incl. `say_args`) |
| **P2-A** | Required structured `<pane>.md` template (BASE/CHANGED/VERIFIED/CONTRACT/UNVERIFIED) | code+process | S | agent compliance | RC-5 |
| **P2-B** | **Filename-authoritative** read: synthesizer reads only dispatched `${id}.md`, not a blind `*.md` glob | code | M | plumb id-set through | RC-5(a) phantom panes |
| **P2-C** | Bridge-scoped `/compact` (or fresh-session) per claude pane before dispatch + run-scoping preamble | code | S | slash-command timing; resume design | RC-4 |

**Lead with P0-A + P0-C as a single shippable unit** (the prompt reframe is inert without the injection — see warning below). P0-B is the highest-leverage *structural* fix and should land in the same phase. P1 is the only thing that fixes the `say_args` speculation and must not be skipped.

> ⚠️ **Two over-claim traps to resist:**
> 1. **P0-C (VERIFIED/CLAIMED reframe) is INERT shipped alone.** With no injected truth to anchor `[VERIFIED]`, the model degrades to blanket hedging — *"re-verify required"* on every line, which is exactly the Run B voice failure generalized (`final.md:6,22,79`). **Never ship P0-C without P0-A.**
> 2. **The `say_args` fabrication is NOT fixed by P0-A or P0-B.** It is base-independent cross-pane blindness: p0's voice work is uncommitted, so even a fresh, ground-truthed QE pane authoring its test concurrently **cannot see it**. Only **P1** (commit barrier + integration tree) fixes it. The mapping in §5 attributes it to P1, not the P0s.

---

## 3. Code-change sketches (paste-ready enough to plan an APPLY)

### P0-A — `bridge_synthesize` gathers git ground truth + runs the authoritative test
**Targets:** `app/src-tauri/src/lib.rs` — new `gather_pane_truth()` + `run_authoritative_tests()`, called from `bridge_synthesize` (~966), threaded into `build_synthesis_prompt` (~944).

Mapping (verified): `dir` = `<repo>/bridge/<label>` ⇒ `git_root = dirp.parent().parent()`; each pane's worktree = `git_root/.agent-teams-worktrees/<id>` (id == worktree dir name; see `add_worktree` root derivation `core/supervisor/src/lib.rs:161`).

> ⚠️ **Seam bug between P0-A and P0-B — resolve worktree paths via a manifest, NOT the `.md` stem.** Today the worktree dir name equals the `.md` stem (`ws25346x0-p4`), so naive `join(stem)` works. But the moment **P0-B** renames the dir to `${id}--${runLabel}` (`ws25346x0-p4--<label>`), the `.md` stem stays `ws25346x0-p4` and `join(stem)` resolves to a **nonexistent or leftover-stale** tree — silently reintroducing the exact failure class this whole plan fixes, at the seam between the two headline fixes (and invisible to each phase's own tests). **Fix:** `dispatchBridge` writes a `manifest.json` into the run dir mapping `pane-id → absolute worktree path`; `bridge_synthesize` reads it. This single artifact **collapses three fixes**: P0-A path resolution, **P2-B**'s authoritative id-set (read only manifest panes ⇒ phantom `p4.md` ignored for free), and it removes the fragile stem↔dir naming coupling. Manifest shape: `{ "panes": [ { "id": "ws25346x0-p4", "worktree": "/abs/.agent-teams-worktrees/ws25346x0-p4--<label>" }, ... ] }`. `gather_pane_truth` then takes the absolute `worktree` path directly instead of deriving it.

```rust
/// Machine-collected truth for one pane's worktree. Best-effort: a missing/torn-down
/// worktree degrades to `worktree_found=false`, never errors the whole synthesis.
struct PaneTruth {
    pane: String,
    worktree_found: bool,
    head: String,        // `git -C wt rev-parse --short HEAD`
    base_vs_main: String,// merge-base + "N behind main" / "STALE BASE"
    diff_stat: String,   // `git -C wt diff --stat <merge-base>`
    status: String,      // `git -C wt status --porcelain`
}

fn git_capture(wt: &Path, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("git").arg("-C").arg(wt).args(args)
        .env("PATH", supervisor::harness_path()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

// `wt_path` comes from the run-dir manifest.json (pane-id → abs worktree path), NOT
// from joining the .md stem — see the seam warning above (P0-B renames the dir).
fn gather_pane_truth(git_root: &Path, pane: &str, wt_path: &Path) -> PaneTruth {
    let wt = wt_path.to_path_buf();
    if !wt.exists() || git_capture(&wt, &["rev-parse", "--is-inside-work-tree"]).is_none() {
        return PaneTruth { pane: pane.into(), worktree_found: false,
            head: "—".into(), base_vs_main: "worktree NOT FOUND — claims UNVERIFIABLE".into(),
            diff_stat: "—".into(), status: "—".into() };
    }
    let head = git_capture(&wt, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let mb   = git_capture(&wt, &["merge-base", "HEAD", "main"]).unwrap_or_default();
    let main = git_capture(git_root, &["rev-parse", "--short", "main"]).unwrap_or_default();
    let behind = git_capture(&wt, &["rev-list", "--count", "HEAD..main"]).unwrap_or_default();
    let base_vs_main = if head == main {
        "base == current main (fresh)".into()
    } else {
        format!("STALE BASE — HEAD {head}, merge-base {mb}, {behind} commits behind main {main}; \
                 this pane's file/test claims are SUSPECT")
    };
    PaneTruth { pane: pane.into(), worktree_found: true, head, base_vs_main,
        diff_stat: git_capture(&wt, &["diff", "--stat", &mb]).unwrap_or_default(),
        status:    git_capture(&wt, &["status", "--porcelain"]).unwrap_or_default() }
}

/// Run the integration test suite ONCE against the real repo. NOTE: `app` is its own
/// EXCLUDED cargo workspace (root Cargo.toml `exclude = ["app"]`), so `cargo test -p app`
/// from repo root FAILS with "package ID specification `app` did not match any packages".
/// MUST use --manifest-path. Time-boxed; on timeout/absence → "tests not run".
fn run_authoritative_tests(git_root: &Path) -> String {
    let manifest = git_root.join("app/src-tauri/Cargo.toml");
    let child = std::process::Command::new("cargo")
        .args(["test", "--manifest-path"]).arg(&manifest).arg("--no-fail-fast")
        .env("PATH", supervisor::harness_path()).output();
    match child {
        Ok(o) => format!("cmd: cargo test --manifest-path app/src-tauri/Cargo.toml --no-fail-fast\n{}\n{}",
            String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        Err(e) => format!("tests not run ({e}) — pane test claims remain UNVERIFIED"),
    }
    // wrap the real impl in spawn_blocking + a kill timeout (e.g. 240s).
}
```

`build_synthesis_prompt` gains `truth: &[PaneTruth]` and `tests: &str`, emitting after each pane body:

```
----- GROUND TRUTH for <pane> (machine-collected, AUTHORITATIVE) -----
worktree: found | HEAD <sha> | <base_vs_main>
diff --stat (vs merge-base): <stat>
status --porcelain: <status>
----------------------------------------------------------------------
```
…and ONE block at the end:
```
===== AUTHORITATIVE TEST RESULTS (run by the synthesizer against the integration target,
NOT pane-reported — use ONLY this for any test/build status) =====
<run_authoritative_tests output>
```

> In Run B this single block prints `ac5_runs_jsonl_is_a_sibling_of_state_root ... ok`, and stamps p4/p5 **STALE BASE 44e0603/4b52fee**, killing the false §3 blocker outright.
>
> **Scope of the authoritative test in Phase 1:** it runs against `git_root/app/src-tauri/Cargo.toml` = **main HEAD**, which does NOT include the panes' uncommitted work. So in Phase 1 it can *refute false-negatives* (the runs.jsonl stale FAIL — exactly the keystone) but cannot *confirm genuinely new* pane work. That is honest and correct for Phase 1. **Post-P1**, retarget `run_authoritative_tests` at the assembled **integration worktree** so it can also confirm new features — otherwise an operator may over-trust the block for not-yet-merged work.

### P0-C — new closing instruction for `build_synthesis_prompt` (ships WITH P0-A)
Replace the *"Merge overlaps, resolve contradictions, keep the best of each…"* text (`lib.rs:954-957`) with:

```
Each agent document below is an UNVERIFIED SELF-REPORT and may be stale or wrong. After each
report is a machine-collected GROUND TRUTH block (HEAD sha, base-vs-main, diff --stat, status)
and there is ONE AUTHORITATIVE TEST RESULTS block — these are the ONLY facts you may treat as
established. Rules:
(1) Mark a claim [VERIFIED] only if a GROUND-TRUTH or TEST block supports it.
(2) A claim with no supporting evidence is [CLAIMED] — keep it, but never assert it as
    done/passing/blocking.
(3) If a pane is stamped STALE BASE, treat ALL its file/test claims as [SUSPECT — stale tree]
    and do NOT propagate them as repo state.
(4) Resolve conflicts using the GROUND-TRUTH/TEST blocks, not by which prose sounds better;
    if evidence cannot settle it, mark [CONTRADICTED — needs human].
(5) For ANY test or build status, cite ONLY the AUTHORITATIVE TEST RESULTS block; IGNORE
    pane-pasted test output.
Structure the final document so VERIFIED, CLAIMED, and CONTRADICTED items are visibly separated.
Output ONLY the final document as clean Markdown.
```
Extend the existing pure-function test `synthesis_prompt_includes_goal_and_every_doc` (~1437):
`assert!(p.contains("[VERIFIED]") && p.contains("STALE BASE"));`

### P0-B — run-scoped-fresh worktrees  · ⛔ DEFERRED (infeasible as written — see reconciliation at top)
> The sketch below assumes a fresh worktree can be minted for a pane at dispatch. It cannot: the pane is already a LIVE process whose cwd is frozen at spawn, and the worktree id is load-bearing for branch + cursor-resume identity. Run-scoping must move to **spawn time** in a separate redesign. Kept for reference only.

**Targets:** `app/src/main.js` `dispatchBridge` (~1121); a new `bridge_spawn` Tauri command in `lib.rs` that calls `supervisor::add_worktree` with a **run-scoped id**; `core/supervisor/src/lib.rs add_worktree` is **unchanged** (a new id naturally hits the fresh `worktree add -B` path at `:185-188`, forking the branch from the repo's current HEAD = main, and re-running the sparse cone at `:218-220`).

```js
// dispatchBridge: derive a per-RUN worktree id so each run forks fresh from main.
const runLabel = bridgeRunLabel();                 // already exists
const runWtId  = `${d.id}--${runLabel}`;           // ws25346x0-p4--2026-06-03-175140
await invoke("bridge_spawn", { wsId: d.id, worktreeId: runWtId, repo });
// ...then dispatch the task to that pane as today.
```
Because `add_worktree`'s reuse guard (`:167-178`) only fires when `root.exists()`, a brand-new id always takes the `worktree add -B <branch> <root>` branch (`:187`) → fresh fork from main, **no stacking, no stale base, sparse cone preserved**. Prior runs' worktrees are left in place and GC'd lazily: before minting the new set, call `remove_worktree` (exists, `core/supervisor/src/lib.rs:228`) for any `<wsId>--<oldLabel>` whose run already has a `final.md`.

### P1 — two-wave lifecycle + read-only integration worktree (fixes `say_args` blindness)  · ⚠️ REWORK MERGE MECHANISM (see reconciliation)
> The commit-barrier (wave-1 panes commit) is the right idea and the ONLY fix for cross-pane blindness. But step 2's `git checkout <branch> -- <paths>` is WRONG — it silently overwrites with no conflict, and 4 files are genuinely co-written (lib.rs/main.js/index.html/styles.css), so it would last-writer-wins-revert co-writers. Use a real 3-way merge (`git merge-tree`/`read-tree`) that surfaces conflicts. Deferred until reworked.

**Targets:** `lib.rs` (`Dispatch` +`wave` field `:801`; `build_orchestration_prompt` `:808` to classify QE/review/coordination as `wave=verify`; new `bridge_assemble_integration` command); `main.js dispatchBridge`.

1. **Wave-1 (code)** panes are instructed to `git add -A && git commit -m 'bridge:<label>:<pane>'` their owned files after writing `<pane>.md` (so there is something to assemble — p0's voice work being *uncommitted* is exactly why nothing was visible).
2. `bridge_assemble_integration` builds a **per-run-fresh** worktree (id derived from the run label so it is never a reused stale tree) and, per code pane, `git checkout <pane-branch> -- <owned-paths>`. **Disjoint single-writer ownership makes this conflict-free by construction** — overlapping writes surface a loud checkout conflict instead of a silent revert.
3. **Wave-2 (verify)** panes are dispatched with `cwd` = that integration tree, **read-only** for source, writing only to test/report paths. p5 would now grep a tree that actually contains `fn say_args(&str) -> Vec<String>` + `should_speak` and stop guessing `Option<Vec<String>>`.

### P2-A — required `<pane>.md` template (replace the free-form sentence)
`main.js dispatchBridge` (~1144), keep the one-line `\n`-submit invariant (the `.md` body is normal multi-line Markdown the agent writes itself):

```js
if (bridgeRunDir) {
  task += `  —  When finished, write your COMPLETE result as Markdown to this EXACT path`
    + ` (create parent dirs; overwrite; use EXACTLY this filename, do not invent another):`
    + ` ${bridgeRunDir}/${d.id}.md . It MUST contain these H2 sections in order:`
    + ` "## BASE" paste verbatim \`git rev-parse HEAD\`, \`git rev-parse main\`, \`git merge-base HEAD main\`;`
    + ` "## CHANGED" paste \`git diff --stat $(git merge-base HEAD main)\` + \`git status --short\`;`
    + ` "## VERIFIED" for each check the exact command + its verbatim tail output (never a result you did not run);`
    + ` "## CONTRACT" every public symbol/command/event/type signature other panes depend on, exact, one per line;`
    + ` "## UNVERIFIED" every claim you could NOT check and WHY (e.g. could not see a sibling worktree);`
    + ` "## BOUNDARIES" the files you touched. Empty section → heading + "none".`;
}
```

---

## 4. Process checklist (operator, per Bridge run)

**Before a run**
- [ ] If reusing a workspace, confirm worktrees are run-scoped-fresh (P0-B). Until P0-B lands, manually: `for p in p0 p1 p2 p3 p4 p5; do git -C .agent-teams-worktrees/<wsId>-$p log -1 --format='%h %s'; done` — every base **must equal `git rev-parse --short main`**. If any is behind, the run is poisoned; recreate the worktrees.
- [ ] `/compact` (or fresh-session) each claude pane before dispatching a *new* goal into a reused workspace (P2-C), to avoid prior-goal narration bleed.
- [ ] One goal per workspace session where practical — do not run goal B into the workspace that just ran goal A without a reset.

**After synthesis, before trusting `final.md`**
- [ ] Re-run the authoritative suite yourself: `cargo test --manifest-path app/src-tauri/Cargo.toml --no-fail-fast` (NOT `cargo test -p app` — `app` is an excluded workspace and that command errors). Any "FAILS/blocked/OPEN" claim in `final.md` must match this output.
- [ ] Diff each pane's claimed base against main: a pane whose worktree HEAD ≠ main produced SUSPECT claims — discount its test/file assertions.
- [ ] Check the run dir for **phantom panes**: `ls bridge/<label>/*.md` should contain exactly one file per dispatched id. Stray `pN.md` (no `ws` prefix) = off-convention double-write; ignore it (until P2-B lands).
- [ ] For any cross-pane contract (a QE pane asserting a writer's signature), confirm the signature against the writer's actual worktree/main before believing the verdict.

---

## 5. What each fix would have prevented (mapped to the two real failures)

| Real failure | Root cause | Fix that prevents it |
|---|---|---|
| **Run A: p4 mislabeled "READ-ONLY review"** when its tree was the p0+p1 integration tree (`164926/ws25346x0-p4.md:5`) | RC-1 (no truth) + RC-4 (cwd/identity unknown) | **P0-A** stamps p4's GROUND TRUTH (`diff --stat` shows the integration changes), exposing the "no code edits" self-label as false. **P2-C** preamble names the pane's worktree so it stops mis-inferring its own role. |
| **Run B: false "runs.jsonl debt OPEN / release gated"** (`175140/final.md:6,95-100`) | RC-2 (p5 @ stale `44e0603`) → RC-1 (laundered) | **P0-A** runs the test once → `ac5… ok`, and stamps p5 **STALE BASE 44e0603**; **P0-C** rule (3) forbids propagating a stale pane's claim as repo state; **P0-B** prevents p5 from being on a 37-behind base at all. |
| **Run B: speculative QE — `say_args -> Option<Vec<String>>`** invented (`175140/ws25346x0-p5.md:130`) vs real `-> Vec<String>` + `should_speak` (`lib.rs:1104,1110`) | RC-3 (cross-pane blindness; p0's voice work uncommitted & unreadable by p5) | **P1** only — commit barrier + read-only integration tree lets p5 read the real signature. (P0-A/P0-B do NOT fix this: it is base-independent.) |
| **Latent: admitPending reload-desync near-revert** — a wholesale copy of p1's stale tree would silently revert a post-base fix | RC-2 (stacking on a pre-fix base) | **P0-B** (fresh fork from main carries the fix) + P0-A's `diff --stat`/STALE-BASE flag surfaces that the tree predates main. |
| **Phantom extra pane** (`p4.md` 258 lines vs `ws25346x0-p4.md` 141 lines, different content) inflating the input | RC-5(a) (blind `*.md` glob, `lib.rs:972-976`) | **P2-B** reads only dispatched `${id}.md`; **P2-A**'s "use EXACTLY this filename" clause stops the double-write. |

---

## 6. Suggested phase sequencing (for a PAUL APPLY)

0. **Phase 0 (manifest seam, fold into Phase 1):** `dispatchBridge` writes `manifest.json` (pane-id → abs worktree path) into the run dir; `bridge_synthesize`/`gather_pane_truth` resolve worktrees from it. **Land this in Phase 1 so P0-A is path-correct before P0-B renames the dirs** — otherwise the ground-truth block silently breaks at the P0-A↔P0-B seam (see §3 warning). Also delivers P2-B's authoritative id-set for free.
1. **Phase 1 (manifest + P0-A + P0-C, one PR):** ground-truth injection + VERIFIED/CLAIMED reframe, reading worktree paths from the manifest. Highest leverage, one function family, lowest risk. Ship P0-A+P0-C together (P0-C is inert alone).
2. **Phase 2 (P0-B + GC):** run-scoped-fresh worktrees (id = `${wsId}--${runLabel}`) + lazy prune. Kills the stale-base source. Safe because Phase 1 already resolves worktrees via the manifest, not the renamed dir.
3. **Phase 3 (P1):** two-wave lifecycle + integration worktree. The only fix for speculative QE; largest change.
4. **Phase 4 (P2-A/B/C):** structured report template, filename-authoritative read, bridge-scoped compact. Cheap defense-in-depth; land last.

Phases 1+2 alone would have produced a **correct** `final.md` for Run B (no false blocker, no stale data) and a correctly-labeled p4 in Run A. Phase 3 is required to stop the QE pane from ever again asserting an API it cannot see.
