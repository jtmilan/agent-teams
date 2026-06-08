# Delegation Walkthrough — run a real `team_delegate` and watch it work

**Audience:** you, the operator, on a `v0.6.4` app **built with `--features delegate-live`**.
**Goal:** fire one real delegation from a parent claude pane, watch the workers stream, and read the
synthesized result — safely, on a throwaway repo.

> **This doc describes the CURRENT shipped behavior** (branch `fix/bridge-orchestrate`), grounded in
> source. The P0 polish from `SYNTHESIS.md` (verdict word in the digest, a completion card, a clickable
> open-final link, dropping `parent_id`) is **not built on this branch** — where a P0 change *would*
> alter what you see, it's called out inline as **`[P0 — may already be in your build]`**. Trust the
> filesystem (`bridge/<run_id>/`), not the panel link — see Gotchas.

---

## 0. The one precondition you can't skip

Delegation runs only when **all three gates** are open (`AUTONOMOUS-WORKERS-MVP.md`, `trigger-delegate.py:9-13`):

1. **`delegate-live` cargo feature** — the installed `.app` was built with it. A stock release returns
   `DELEGATE_UNAVAILABLE` even with the config armed. This walkthrough assumes you installed a
   `--features delegate-live` build.
2. **`allow_mutations: true`** in `mcp-config.json`.
3. **`autonomy_ceiling >= 1`** in `mcp-config.json` — the one you flip for a test (it ships `0`).

A fresh install structurally cannot delegate. You arm gates 2+3 in Step 3.

---

## The scenario — AUDIT-N over the core crates

> **"Audit `core/mcp`, `core/supervisor`, and `core/ringbuf` for `unwrap()` / `expect()` / `panic!` on
> the hot path. For each crate, report the count, the riskiest call-sites with file:line, and a severity.
> Run `cargo check` on the crate to verify it builds."**

This is the standout **report-only** use case (`SYNTHESIS.md:62-66`): N independent, brief-able slices
(one crate per worker), no shared state, and the deliverable is **judgment, not a diff**. This repo has
real crates to point at — `core/mcp`, `core/supervisor`, `core/ringbuf`, `core/daemon`, `core/roles`,
`core/task`. We name **three** so it's exactly one crate per worker (the server clamps workers to 3 — see
Step (d)); to cover all six, run two delegations or note that each worker takes ~2 crates. The fact that the workers' throwaway worktrees get
swept at the end is the *feature*: you keep the audit report, not a pile of scratch branches.

We run it against a **disposable clone of this repo** so the audit targets your own (trusted) code while
keeping the worktree/`bridge/` churn out of your live checkout.

---

## Step-by-step

### (a) Set up a THROWAWAY repo — and why it must be throwaway

Workers spawn git worktrees off the **parent pane's repo** and run `cargo check` / `cargo test` / `git`
inside them. **`cargo` = arbitrary code execution** — `build.rs`, proc-macros, and test bodies run
unconditionally and are *not* mediated by the worker's permission allowlist
(`.paul/analysis/worker-capability-model.md`, SECURITY BOUNDARY). The allowlist is a *stall-guard, not a
sandbox*. So the rule is: **only delegate in a repo you trust, and one you don't mind being churned.**

A clone of *your own* agent-teams checkout satisfies both — it's your code (trusted) and it's disposable
(crash-orphaned worktrees / a leftover `bridge/` dir land here, not in `~/Personal/agent-teams`):

```bash
git clone ~/Personal/agent-teams ~/delegate-audit
cd ~/delegate-audit
git worktree list   # should show ONLY ~/delegate-audit — confirm a clean base
```

### (b) Open a claude pane in it

In the Agent Teams app, open a pane and point its workspace at **`~/delegate-audit`**. This pane is the
**parent** — its repo is what the workers worktree off of. (A **claude** parent is the natural fit: the
agent that fires `team_delegate` mid-task is a claude agent. The precheck itself only requires the parent
pane to be *live* — `parent_known`, `lib.rs:3293` — not a specific harness; the *workers* are always
headless `claude -p` regardless. For a clean operator test, a claude parent is the path of least
surprise.)

### (c) ARM the gates — edit `mcp-config.json`

The config file is at **`~/Library/Application Support/mcp-config.json`** (confirmed:
`trigger-delegate.py:29,32` → `SUPPORT = ~/Library/Application Support`, `CFG = SUPPORT/mcp-config.json`).
A stock install looks like:

```json
{
  "allow_mutations": true,
  "http_enabled": false,
  "autonomy_ceiling": 0
}
```

Set both delegation gates open — `allow_mutations` to `true` (often already is) and
**`autonomy_ceiling` to `1`**:

```json
{
  "allow_mutations": true,
  "http_enabled": false,
  "autonomy_ceiling": 1
}
```

The field names are exactly `allow_mutations` and `autonomy_ceiling` (read back by the app via
`read_mcp_config`, e.g. `lib.rs:3290`). No app restart is needed — the controller re-reads this file from
disk at each phase boundary (that's also what makes the Step-(g) kill-switch work).

### (d) Fire the delegation — `--list` first, then `--parent`

Run the trigger script **by absolute path** (it dials the global app socket
`~/Library/Application Support/agent-teams-mcp.sock`; your shell cwd is the throwaway repo, but the
script doesn't care):

**First, list live panes + confirm gates:**

```bash
python3 /Users/jeffrymilan/Personal/agent-teams/scripts/trigger-delegate.py --list
```

You'll see something like:

```
gates: allow_mutations=True autonomy_ceiling=1 (ARMED)
app_pid=74008  live panes:
  ws17807x1-p0     claude   /Users/you/delegate-audit
```

**Two checks before you fire:**
- The gate line must say **`(ARMED)`**. If it says `(NOT armed — autonomy_ceiling must be >=1)`, your
  edit in Step (c) didn't take — fix it.
- The pane row's **repo column must be your throwaway path** (`~/delegate-audit`). Workers worktree off
  *this* repo — a wrong `--parent` would run `cargo` against your real checkout. Confirm it.

**Then fire**, using the pane id from the list and one worker per crate you want audited (start with 3;
the server clamps to `min(workers, max_concurrent − 1, 3)` and reserves a human slot):

```bash
python3 /Users/jeffrymilan/Personal/agent-teams/scripts/trigger-delegate.py \
  --parent ws17807x1-p0 \
  --goal "Audit core/mcp, core/supervisor, and core/ringbuf for unwrap()/expect()/panic! on the hot path. For each crate report the count, the riskiest call-sites with file:line, and a severity. Run cargo check on the crate to verify it builds." \
  --workers 3
```

> **Why you still pass `--parent`:** on this branch `team_delegate` / the socket `delegate` op still
> requires the parent id (the wire request is `{"op":"delegate","parent_id":…,"goal":…,"max_workers":…,"depth":…}`,
> `trigger-delegate.py:73`). **`[P0 — may already be in your build]`** P0.4 drops `parent_id` from the
> MCP tool (auto-filled from `$AGENT_TEAMS_PANE_ID`); the *script* still sends it either way.

### (e) WHAT YOU SEE

**1. The fast-ack** (immediate — the controller runs detached so the socket replies in milliseconds):

```
>>> dialing /Users/you/Library/Application Support/agent-teams-mcp.sock
>>> {"op": "delegate", "parent_id": "ws17807x1-p0", "goal": "Audit each crate ...", "max_workers": 3, "depth": 1}
<<< {"ok":true,"code":"OK","data":{"kind":"delegate","run_id":"2026-06-07-...","workers":3}}

ACCEPTED: run_id=2026-06-07-...  workers=3
The detached controller is now running. Watch the PARENT pane in the app for a
one-line digest when it finishes, and the <repo>/bridge/<run_id>/ dir for reports.
```

Note the **`run_id`** — it's the directory name under `bridge/` you'll read in Step (f).

**2. The Delegations panel auto-opens.** On the *first* live worker event the app opens the Delegations
modal keyed on this `run_id` (`dgMaybeAutoOpen`, `main.js:3448`; auto-open decision in `16-01-SUMMARY`).
You don't have to hunt for it.

**3. Per-worker stream-json cards.** Each worker is a headless `claude -p --output-format stream-json`
run; its stdout streams line-by-line into a card via the `delegate-worker-log {run_id, worker, line}`
event (`main.js:3285, 3464`), and its lifecycle (`running` → `retired`) via
`delegate-worker-status {run_id?, worker, status, repo?}` (`main.js:3286, 3475`). You watch each
worker think/act in near real-time. (Worker stdout is rendered with `textContent` — untrusted output is
not HTML-injected.)

**4. The digest — IN THE PARENT PANE'S INPUT BOX.** When synthesis finishes, the controller writes one
line back to the parent pane (`say_back`, `lib.rs:3716-3719`):

```
[delegate] 3 worker(s) done — synthesized doc: /Users/you/delegate-audit/bridge/2026-06-07-.../final.md
```

> **Look at the pane's INPUT line, not its output.** On this branch the digest lands **unsubmitted in
> the parent agent's input box** (deferred item, `16-01-SUMMARY`) — it reads like a stray prompt. The
> path it names is the **real** verdict-gated file: `final.md` on PASS, `final.HELD.md` on HOLD.
> **`[P0 — may already be in your build]`** P0.1 adds the **verdict word** (`PASS`/`HOLD`) to this line,
> and P0.2/P0.3 add a **completion card** in the panel (verdict pill + digest + a clickable open-final
> link). On *this* branch there is no card and the panel's link is hardcoded to `final.md` — see Gotchas.

### (f) Read the result — and what each verdict MEANS

The filesystem is ground truth. Everything lives under the throwaway repo's `bridge/<run_id>/`:

```bash
cd ~/delegate-audit
ls bridge/<run_id>/          # <run_id> = the value printed in Step (e)
# final.md  (PASS)   OR   final.HELD.md  (HOLD/REJECT)
# <worker-id>.md     per-worker structured report
# <worker-id>.log    per-worker raw stream-json (what the panel showed)

cat bridge/<run_id>/final.md        # on PASS
cat bridge/<run_id>/final.HELD.md   # on HOLD — opens with a banner stating WHY it was held
```

**The synthesizer is a real gate** (`route_synthesis`, `lib.rs:1973-1979`): a `Pass` verdict ships
`final.md`; `Hold`/`Reject` ship `final.HELD.md` (with a prepended banner) and best-effort *remove* any
stale `final.md`, so the on-disk invariant is "`final.HELD.md` present + `final.md` absent ⇒ it was held"
(`lib.rs:2371-2380`). The decision is a **never-false-pass** gate (`bridge_verdict`, `lib.rs:1768-1780`):

- **PASS (`final.md`)** requires **both** that an authoritative test **succeeded** *and* every pane's git
  truth is clean. The report is git-ground-truthed (the synthesizer doesn't take a worker's word) and held
  up — trustworthy.
- **HOLD (`final.HELD.md`)** — the authoritative test was **`Unverified`** (couldn't be run/confirmed) or a
  worker's report **contradicted** its git truth. The banner says which.
- **REJECT (`final.HELD.md`)** — the authoritative test **`Failed`**. Dominant verdict; can't be rescued.

> **Expect HOLD on the first run of a report-only audit — it's NORMAL, not a failure.** This bites
> exactly here: PASS needs a passing *authoritative test*, but an audit produces **no diff**, and a fresh
> clone has **no recognized test manifest** unless you add one. `resolve_test_manifests` (`lib.rs:1782-1788`)
> looks for `<repo>/bridge-tests.json` or `<repo>/app/src-tauri/Cargo.toml` in the *worktree*; with neither
> resolvable, `run_authoritative_tests` returns `Unverified` → `bridge_verdict` → **HOLD**. This is the
> precise sequence the live-verify hit (`16-01-SUMMARY`: *"HOLD 'tests UNVERIFIED' → added `bridge-tests.json`
> → PASS"*). So for this scenario: a HOLD whose banner says "tests unverified" means *"the audit text may be
> fine, but I couldn't run a test to ground it"* — read the report on its merits. If you want a PASS, drop a
> `bridge/<…>`… actually a top-level `~/delegate-audit/bridge-tests.json` naming a real manifest (e.g.
> `{ "manifests": ["app/src-tauri/Cargo.toml"] }`) before firing, so the synthesizer has an authoritative
> test to run.

> **PASS ≠ applied — this is the headline.** Delegation is **single-wave, report-only** today
> (`16-01-SUMMARY` deferred: merge-back). Even on PASS, the workers' throwaway worktrees are **swept**;
> no code is merged into your repo. PASS means *"the report is trustworthy,"* not *"the change is in."*
> A delegation produces **judgment** (the audit), not a diff. (Sanity check: `git -C ~/delegate-audit
> status` after the run is clean except for the `bridge/` dir.)

### (g) The kill-switch — halt a run mid-flight

The controller honors a kill-switch at **every phase boundary** (orchestrate → spawn → settle →
synthesize). Its `cancelled()` check **re-reads `mcp-config.json` from disk** on each call
(`lib.rs:3595-3599`):

```rust
let cancelled = || {
    st.delegate_cancel.load(Ordering::SeqCst)
        || read_mcp_config(&st.state_root).autonomy_ceiling < 1
};
```

So to halt a run, set `autonomy_ceiling` back to `0` in `~/Library/Application Support/mcp-config.json`:

```json
{ "allow_mutations": true, "http_enabled": false, "autonomy_ceiling": 0 }
```

It takes effect at the **next phase boundary** (not instantly — a worker already mid-`cargo check`
finishes that phase first). At that boundary the controller writes a `[delegate] cancelled …` line to the
parent pane (e.g. `lib.rs:3697` "cancelled — workers stopped"), and the RAII `DelegateGuard` (`lib.rs:3538,
3544`) **kills the workers + sweeps their worktrees + releases the in-flight slot** — zero leak (kill-switch
+ cleanup verified live, `16-01-SUMMARY` FR-14). Human panes are untouched. **Remember to set
`autonomy_ceiling` back to `1` before your next run.**

---

## Expected-output sketch

**Delegations panel (during the run):**

```
┌─ Delegations ─────────────────────────────── run 2026-06-07-... ─┐
│ ● w0  running   audit core/mcp … "scanning for unwrap()/expect()" │
│ ● w1  running   audit core/supervisor … "cargo check: compiling"  │
│ ● w2  running   audit core/ringbuf … "found 3 panic! in hot path" │
└──────────────────────────────────────────────────────────────────┘
        (cards stream stdout line-by-line; status flips running → retired)
```

**Parent pane input box (on completion — unsubmitted):**

```
[delegate] 3 worker(s) done — synthesized doc: /Users/you/delegate-audit/bridge/2026-06-07-.../final.md
```

**`bridge/<run_id>/final.HELD.md` (the LIKELY first-run shape — report-only audit, no test manifest):**

```markdown
> HELD (tests unverified): no authoritative test manifest resolved in the worktree, so the
> per-crate findings below could not be ground-truthed by a test run. Read on their merits.

# Audit: unwrap()/expect()/panic! on the hot path — core/{mcp,supervisor,ringbuf}

## core/mcp        — 4 findings · severity: MEDIUM
  - src/lib.rs:212  unwrap() on socket recv — hot path, MEDIUM
  - ...
## core/supervisor — 7 findings · severity: HIGH
  - src/lib.rs:889  expect("worktree") in spawn loop — HIGH
  - ...
## core/ringbuf    — 0 findings · severity: NONE   (cargo check: clean)
```

**`bridge/<run_id>/final.md` (PASS) — identical content, no banner** — emitted once an authoritative test
runs and succeeds (e.g. after you add `bridge-tests.json`) *and* every worker's git truth is clean. The
final line then reads like: `## Verdict: PASS — claims cross-checked against the tree; cargo check confirmed.`

---

## Gotchas

- **No in-app "Delegate" button yet — use the script.** `team_delegate` is **agent-fired** (an agent
  calls it mid-task); there is no human-facing Delegate button on this branch (the human modal is P1 in
  `SYNTHESIS.md`, and `AUTONOMOUS-WORKERS-MVP.md:82` overclaims one — it's prototype-only). To trigger a
  test *as the operator*, you dial the socket with `trigger-delegate.py`. That's by design.
- **The panel link is hardcoded `final.md` — don't trust it on a HOLD.** `main.js:3403` renders
  `final doc → bridge/<run_id>/final.md` unconditionally. On a HOLD the real file is `final.HELD.md`, so
  the panel link points at a file that doesn't exist. **Trust the `bridge/<run_id>/` directory listing**,
  not the panel link. (`[P0 — may already be in your build]` P0.2/P0.3 replace this with a verdict-aware
  card + a real clickable open. If your build has a completion card showing a `HOLD` pill, believe it.)
- **Report-only — the worker's code is swept.** Even on PASS, nothing is merged. If you expected the
  audit to *fix* the unwraps, it won't — delegate returns a grounded report, not a patch. (Merge-back is
  future work.)
- **Only trust your own repo.** `cargo check`/`test` run the repo's build code = arbitrary execution,
  outside the worker's allowlist. Never point `--parent` at a pane in a repo you didn't write or don't
  trust. The throwaway clone keeps you honest.
- **Forgot to arm? You get a clean refusal, not a crash.** If `autonomy_ceiling` is still `0`, the reply
  is `REFUSED: code=AUTONOMY_DISABLED` and the script tells you to flip it to `1`
  (`trigger-delegate.py:100-102`). Other expected refusals: `MUTATIONS_DISABLED`, `DEPTH_EXCEEDED`
  (depth > 1), `UNKNOWN_WORKSPACE` (dead/bad parent id), `BAD_REQUEST` (empty goal),
  `DELEGATE_UNAVAILABLE` (the build lacks `--features delegate-live`).
- **Empty `--list`?** `agent-teams-live.json` is empty until a pane is open — open the claude pane
  (Step b) first, then re-run `--list` to get its id + repo.
- **Worktree hygiene.** If a run crashes (rare), check `git -C ~/delegate-audit worktree list` for an
  orphaned worktree and `git worktree prune` it. Because you used a clone, the blast radius is the clone.
