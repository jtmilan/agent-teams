# Delegation — Realistic Use Cases (when it earns its keep)

**Lens C.** Grounded in what `team_delegate` can actually do. Verified against
`app/src-tauri/src/lib.rs:3580` (`delegate_controller`), `:3372` (900s worker deadline /
3s poll), `:3735` (`delegate_synthesize`), `scripts/trigger-delegate.py`, and
`.paul/analysis/worker-capability-model.md` (the security boundary). 2026-06-07.

## The shape that picks the use case

Three code-level facts define which tasks delegation is *good at* today — they are
selection criteria, not caveats:

1. **The worker starts COLD.** It receives only the orchestrated goal-substring
   (`delegate_wrap_task(&d.task,…)`, lib.rs:3677), spawned headless (`claude -p`) in a
   *fresh* worktree. It does **not** inherit the parent's conversation. → Delegation fits
   work a competent stranger could do from a one-line brief; it is useless where the value
   is the parent's accumulated understanding.
2. **Only the REPORT survives** (single-wave; worktrees swept by `DelegateGuard` after
   fan-in). → Today every use case must produce value from the synthesized doc alone —
   never from applied code. *The sweep is a feature for investigation tasks: you wanted the
   judgment, not the diff.*
3. **One goal string → `orchestrate_sync` splits it** (lib.rs:3658). The parent never
   writes per-worker tasks. → Goals must decompose cleanly into independent slices
   ("audit each of the 5 auth modules for X" splits; "fix the bug" doesn't).

The **detached controller** is the engine: `socket_delegate` fast-acks the socket, the run
proceeds on a background thread, and exactly ONE `normalize_input`-escaped line lands back
in the parent pane minutes later (lib.rs:3602, 3716). That is literally *"go find out X
while I keep coding."* It is what justifies the orchestration overhead — multi-agent runs
cost ~4–220x the tokens of a single agent ([UIUC, via Augment](https://www.augmentcode.com/guides/single-agent-vs-multi-agent-ai)),
so the win has to come from **wall-clock parallelism on independent slices the parent would
otherwise serialize**, plus a context window it does not have to spend.

## Works TODAY — report-only (mechanism behind `--features delegate-live` + gates)

> Honest framing: a shipped default build REFUSES with `DELEGATE_UNAVAILABLE`. "Works
> today" = the parallel-investigate → ground-truthed-report **mechanism**, enabled with
> `--features delegate-live` + `allow_mutations` + `autonomy_ceiling≥1`, run against a
> **trusted/throwaway repo** (because `cargo {test,build}` in a worker is arbitrary code
> execution — worker-capability-model.md, the CRITICAL finding). All four below merge to
> ONE `final.md` (or `final.HELD.md`) that is git-ground-truthed by `gather_pane_truth` +
> `run_authoritative_tests`, so no worker can self-report "done."

- **UC-A · Compare K approaches (the standout).** *"Spike three caching strategies for the
  registry — LRU, TTL, and write-through — each in its own worktree; report which compiles,
  which passes `cargo test`, and the tradeoffs."* Each worker actually builds + tests its
  option in isolation; the sweep discards the throwaway code and you keep the verdict.
  Inline, the parent would serialize three spikes and pollute its own tree. **Deliverable:**
  a tradeoff matrix grounded in real `cargo test` output.
- **UC-B · Audit N modules in parallel.** *"Audit each crate in `core/` for unwrap()/panic
  on the hot path and missing error context."* Splits one-per-crate; no shared state.
  **Deliverable:** per-module findings folded into one ranked list. Beats inline because the
  parent never loads all N crates into one context window.
- **UC-C · Test-gap / spec-vs-code survey.** *"For each of the 5 MCP mutation tools, check
  whether a unit test exercises the refusal path, and flag the gaps."* Or *"reconcile
  `PRD.md` §6 FR-1..14 against the code and list every FR with no implementation."* Each
  worker owns a disjoint slice; the report is the value. **Deliverable:** a coverage/drift
  table.
- **UC-D · Check M call-sites / own-dependency posture.** *"Find every call-site of
  `write_to_pane` and check it passes through `normalize_input`."* Fan out by directory.
  **Deliverable:** a call-site audit with file:line. (Dependency audits OK **only** on your
  own lockfile/repo — never on an untrusted dep; see anti-patterns.)

Why parallel beats inline for all four: the slices are independent, each needs its own large
read context, and the parent stays unblocked. This is the orchestrator-worker pattern
[Anthropic](https://www.anthropic.com/engineering/multi-agent-research-system) reports at
+90% over single-agent on parallelizable research — and the failure they name (subagents
duplicating work) is pre-empted here because `orchestrate_sync` writes explicit,
non-overlapping slices, not a vague shared goal.

## Needs MERGE-BACK — apply changes (NEW work, near-future)

Today workers' code is swept. A two-wave merge-back (PRD §5 "out") would unlock:

- **UC-E · Autonomous cross-crate fix (PRD UC-1, canonical).** *"Fix the worktree leak —
  touches supervisor + daemon, add a reaper."* Workers edit their slices; wave-2 merges to a
  branch. **Deliverable:** an applied, test-green branch + a one-line digest naming any
  conflict. Requires: merge orchestration, conflict surfacing, and the worker-permission
  model promoted from stall-guard to real isolation.

```text
TODAY (single-wave, report-only)      NEAR-FUTURE (two-wave, merge-back)
 goal → orchestrate → N cold workers   goal → orchestrate → N workers EDIT slices
 each WRITES a report   ──┐            each commits in its worktree   ──┐
 worktrees SWEPT          ├→ final.md  wave-2 MERGE to a branch         ├→ branch + final.md
 you keep the JUDGMENT  ──┘            you keep the CODE              ──┘
```

## When NOT to delegate (app-specific)

- **Sequential/dependent subtasks.** The app is depth-1, no inter-worker comms, no wave-2 —
  it *cannot* chain B-after-A. Sequential decomposition degrades multi-agent setups up to
  -70% ([Augment](https://www.augmentcode.com/guides/single-agent-vs-multi-agent-ai)); here
  it just doesn't work.
- **Quick lookups.** A single `grep` beats a 900s headless worker + ~15x tokens.
- **Untrusted repo / hostile dependency.** `cargo {test,build,check}` runs `build.rs`,
  proc-macros, and test bodies = arbitrary code execution outside claude's permission layer
  (worker-capability-model.md, CRITICAL). Auditing a hostile dep is the exact threat-model
  violation. **Own repo, own behest, only.**
- **Tasks that need applied changes today** — report-only until merge-back ships.
- **Work that hinges on the parent's mid-task context** — the worker can't see it (cold start).

## Recommendations

1. Lead all UX copy/examples with **"compare K approaches" + "audit N modules"** — they turn
   the worktree-sweep limitation into the selling point (you wanted judgment, not code).
2. Surface the cold-start + report-only contract in the trigger affordance so operators
   phrase goals as *independent, brief-able slices*, not "fix X."
3. Gate the in-app trigger to the parent pane's own repo and warn loudly on
   untrusted-repo / dependency-audit goals (mirror `trigger-delegate.py`'s THROWAWAY note).
4. Keep merge-back use cases (UC-E) clearly flagged as near-future in any UI so report-only
   is not mistaken for apply.
5. In the Delegations panel, label the run "investigate (report-only)" vs future "apply" so
   the deliverable type is never ambiguous.
