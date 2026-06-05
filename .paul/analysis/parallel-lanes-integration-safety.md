# Parallel lanes — integration safety audit

**Auditor:** CURSOR 9 (`agent-teams/integration-safety`)  
**Repo:** `/Users/jeffrymilan/Personal/agent-teams`  
**Audit time:** 2026-06-05  
**Mode:** read-only git audit — **no branches rebased, no code changed**  
**Purpose:** executable fan-in plan for the live 9-pane Phase 08/09 parallel run

---

## Executive summary

| Signal | Status |
|--------|--------|
| **Current `main`** | `ff8e844` (PR #65 merge — `3e61811` into `3f71ff4`) |
| **Intended pre-seed** | `d25f462` — **1 commit ahead of `main`**, parent = `ff8e844` |
| **Named lane branches** | Only 4 of 9 exist locally; 5 intended names **missing** |
| **Pre-seed adoption** | **1 of 4 build lanes** on `d25f462` (`ws3473x0-p2` / task-model) |
| **Predicted Cargo collision** | **Confirmed** — ring-buffer lane rewrote `Cargo.toml` from raw `main`, not pre-seed |
| **Unpredicted file overlap** | **None** among committed build lanes (docs lanes uncommitted) |
| **Pinned integration base (recommended)** | **`d25f462`** — operator must freeze before fan-in |

**Blockers before fan-in:**

1. **`agent-teams/daemon-core`** — no branch, no implementation commit (stubs only via pre-seed on `p2`).
2. **Ring-buffer** (`ws3473x0-p3`) — branched from `main`, **not** `d25f462`; `Cargo.toml` drops `core/daemon` + `core/task`.
3. **Analysis lanes** — work is **uncommitted** (`daemon-launch-spec.md` in main checkout; `sidecar-dial-threat-model.md` in `p7`).
4. **Validator-fuzz** (`ws3473x0-p5`) — **uncommitted** `+172` lines in `core/mcp/src/lib.rs`.

---

## 1. Base audit

Commands used (representative):

```bash
git rev-parse main                    # ff8e84489d7f1a023a08510a65acfe216b3cc49a
git merge-base <branch> main
git rev-list --count <merge-base>..main    # behind
git rev-list --count <merge-base>..<branch> # ahead
git merge-base --is-ancestor d25f462 <branch>
```

### 1.1 Intended lane branches (named)

| Lane | Named branch exists? | Actual ref audited | Tip SHA | `merge-base` w/ `main` | Behind `main` | Ahead | Base vs `d25f462` |
|------|---------------------|-------------------|---------|------------------------|---------------|-------|-------------------|
| **daemon-core** | **NO** | — | — | — | — | — | — |
| **frontend-surfaces** | YES | `agent-teams/frontend-surfaces` | `34c4eb2` | `ff8e844` | 0 | 1 | **raw `main`** — `d25f462` NOT ancestor |
| **task-model** | **NO** (work on `ws3473x0-p2`) | `agent-teams/ws3473x0-p2` | `e0893de` | `ff8e844` | 0 | 2 | **`d25f462` descendant** ✓ |
| **ring-buffer** | **NO** (work on `ws3473x0-p3`) | `agent-teams/ws3473x0-p3` | `4f19da0` | `ff8e844` | 0 | 1 | **raw `main`** — `d25f462` NOT ancestor |
| **ranking-tests** | YES | `agent-teams/ranking-tests` | `8faf1c3` | `ff8e844` | 0 | 1 | **raw `main`** — `d25f462` NOT ancestor |
| **validator-fuzz** | **NO** | `agent-teams/ws3473x0-p5` | `ff8e844` | `ff8e844` | 0 | 0 | **raw `main`** — WIP uncommitted |
| **daemon-launch-spec** | YES | `agent-teams/daemon-launch-spec` | `ff8e844` | `ff8e844` | 0 | 0 | **raw `main`** — doc uncommitted in main checkout |
| **sidecar-dial-threat-model** | YES | `agent-teams/sidecar-dial-threat-model` | `ff8e844` | `ff8e844` | 0 | 0 | **raw `main`** — doc uncommitted in `p7` |
| **integration-safety** | YES (this audit) | `agent-teams/integration-safety` | `ff8e844` | `ff8e844` | 0 | 0 | **raw `main`** — this file is the deliverable |

### 1.2 Pre-seed commit grounding

```text
$ git log --oneline -1 d25f462
d25f462 chore(pre-seed): stub core/daemon + core/task, register both workspace members

$ git rev-parse d25f462^
ff8e84489d7f1a023a08510a65acfe216b3cc49a   # parent = current main

$ git rev-list --count ff8e844..d25f462
1
```

**Pre-seed is exactly one commit on top of current `main`.** It is **not merged to `main`** yet.

Pre-seed file list (`git show d25f462 --stat`):

```text
 Cargo.lock             |  8 ++++++++
 Cargo.toml             |  4 +++-
 core/daemon/Cargo.toml |  9 +++++++++
 core/daemon/src/lib.rs | 10 ++++++++++
 core/task/Cargo.toml   |  9 +++++++++
 core/task/src/lib.rs   |  7 +++++++
 6 files changed, 46 insertions(+), 1 deletion(-)
```

Pre-seed `[workspace].members` (`git show d25f462:Cargo.toml`):

```toml
members = ["core/state-adapter", "core/supervisor", "core/mcp", "agent-teams-mcp", "core/daemon", "core/task"]
```

**Main** at `ff8e844` still has the **pre-pre-seed** roster (4 members only):

```toml
members = ["core/state-adapter", "core/supervisor", "core/mcp", "agent-teams-mcp"]
```

### 1.3 Flags — lanes NOT on common pre-seed base

| Ref | Issue |
|-----|-------|
| `agent-teams/frontend-surfaces` | Branched `ff8e844`; no `d25f462` in history |
| `agent-teams/ranking-tests` | Same |
| `agent-teams/ws3473x0-p3` (ring-buffer) | Same — **and** rewrites members away from pre-seed shape |
| `agent-teams/ws3473x0-p2` (task-model) | ✓ Contains `d25f462` — **only build lane aligned** |
| All analysis / validator / daemon-core | No committed lane work on `d25f462` yet |

### 1.4 Live worktree map (9-pane run)

| Pane worktree | Branch | Tip | Lane intent |
|---------------|--------|-----|-------------|
| `ws3473x0-p0` | `agent-teams/ws3473x0-p0` | `ff8e844` | (no lane commits) |
| `ws3473x0-p1` | `agent-teams/frontend-surfaces` | `34c4eb2` | frontend-surfaces |
| `ws3473x0-p2` | `agent-teams/ws3473x0-p2` | `e0893de` | task-model (+ pre-seed) |
| `ws3473x0-p3` | `agent-teams/ws3473x0-p3` | `4f19da0` | ring-buffer |
| `ws3473x0-p4` | `agent-teams/ranking-tests` | `8faf1c3` | ranking-tests |
| `ws3473x0-p5` | `agent-teams/ws3473x0-p5` | `ff8e844` | validator-fuzz (dirty) |
| `ws3473x0-p6` | `agent-teams/ws3473x0-p6` | `ff8e844` | daemon-launch-spec |
| `ws3473x0-p7` | `agent-teams/sidecar-dial-threat-model` | `ff8e844` | sidecar-dial-threat-model (dirty) |
| `ws3473x0-p8` | `agent-teams/integration-safety` | `ff8e844` | this audit |

---

## 2. Real conflict matrix

Diffs computed as `git diff --name-only <merge-base-with-main>...<tip>` unless noted.

### 2.1 Per-branch file lists (ground truth)

**`agent-teams/frontend-surfaces`** (`ff8e844...34c4eb2`):

```text
app/src-tauri/src/lib.rs
app/src/main.js
app/src/styles.css
```

**`agent-teams/ranking-tests`** (`ff8e844...8faf1c3`):

```text
core/state-adapter/src/lib.rs
```

**`agent-teams/ws3473x0-p2` / task-model** (`ff8e844...e0893de` — full branch):

```text
Cargo.lock
Cargo.toml
core/daemon/Cargo.toml
core/daemon/src/lib.rs
core/task/Cargo.toml
core/task/src/lib.rs
```

**Task-only delta** (`d25f462...e0893de` — lane work after pre-seed):

```text
Cargo.lock
core/task/Cargo.toml
core/task/src/lib.rs
```

**`agent-teams/ws3473x0-p3` / ring-buffer** (`ff8e844...4f19da0`):

```text
Cargo.lock
Cargo.toml
core/ringbuf/Cargo.toml
core/ringbuf/src/lib.rs
```

**`agent-teams/ws3473x0-p5` / validator-fuzz** (uncommitted):

```text
core/mcp/src/lib.rs    # +172 lines, not committed
```

**Analysis lanes** (uncommitted):

```text
.paul/analysis/daemon-launch-spec.md          # main checkout (??)
.paul/analysis/sidecar-dial-threat-model.md   # p7 worktree (??)
```

### 2.2 File × branch matrix

| File / path | frontend | ranking | task (p2) | ring (p3) | daemon-core | validator (WIP) | daemon-launch | sidecar |
|-------------|:--------:|:-------:|:---------:|:---------:|:-----------:|:-----------------:|:-------------:|:-------:|
| `app/src-tauri/src/lib.rs` | **M** | | | | | | | |
| `app/src/main.js` | **M** | | | | | | | |
| `app/src/styles.css` | **M** | | | | | | | |
| `core/state-adapter/src/lib.rs` | | **M** | | | | | | |
| `core/task/**` | | | **M** | | | | | |
| `core/daemon/**` (stubs) | | | pre-seed only | | *missing* | | | |
| `core/ringbuf/**` | | | | **M** | | | | |
| `core/mcp/src/lib.rs` | | | | | | **M**† | | |
| `Cargo.toml` | | | pre-seed‡ | **M** | | | | |
| `Cargo.lock` | | | ‡ | **M** | | | | |
| `.paul/analysis/daemon-launch-spec.md` | | | | | | | **?** | |
| `.paul/analysis/sidecar-dial-threat-model.md` | | | | | | | | **?** |

† uncommitted  
‡ `Cargo.toml` identical to `d25f462`; `Cargo.lock` adds `agent-teams-task` serde deps only (`git diff d25f462..p2 -- Cargo.toml` is empty)

### 2.3 Cross-check vs PARALLEL-LANES-PREP predicted disjointness

| Predicted owned set | Predicted files | Actual | Match? |
|-------------------|-----------------|--------|--------|
| Lane 1 daemon-core | `core/daemon/*` + optional `Cargo.toml` line | **No lane commit** — stubs at `d25f462` only | ⚠️ **GAP** |
| Lane 2 frontend | `app/...` trio | Exact match | ✓ |
| Lane 3 task-model | `core/task/*` + optional `Cargo.toml` line | Task impl + pre-seed on `p2`; `Cargo.toml` noop vs pre-seed | ✓ |
| Lane 4 ring-buffer | `core/ringbuf/*` + `Cargo.toml` line | Crate files match; **Cargo.toml NOT noop** (replaces members) | ⚠️ **collision as predicted** |
| Lane 5 ranking-tests | `core/state-adapter/src/lib.rs` tests | Exact match | ✓ |
| Lane 6 validator-fuzz | `core/mcp/src/lib.rs` tests | File match; **uncommitted** | ✓ (pending commit) |
| Shared collision surface | root `Cargo.toml` / `Cargo.lock` | **task noop; ring rewrites** | ✓ predicted |

### 2.4 Unpredicted shared files

**Among committed build lanes: none.** Every overlap is the documented `Cargo.toml` / `Cargo.lock` workspace surface (or pre-seed stubs in `core/daemon/` appearing in `p2`'s full diff because pre-seed lives on that branch).

**Latent risks (not in committed diffs yet):**

- Both analysis docs under `.paul/analysis/` — disjoint filenames, no conflict.
- `validator-fuzz` edits `core/mcp` — disjoint from all other committed lanes.

---

## 3. Pre-seed check

### 3.1 Pre-seed contents (confirmed)

- Stub `core/daemon` and `core/task` (`//! stub` libs)
- Both members registered in root `Cargo.toml`
- `Cargo.lock` regenerated with both packages (`+46` lines across 6 files)
- Parent commit = `ff8e844` (current `main`)

### 3.2 Crate-lane `Cargo.toml` / `Cargo.lock` vs pre-seed

| Lane | `git diff d25f462..<tip> -- Cargo.toml` | `Cargo.lock` vs pre-seed | Pre-seed intent |
|------|------------------------------------------|--------------------------|-----------------|
| **task-model (`p2`)** | **empty** (no-op) ✓ | Adds `serde`/`serde_json` on `agent-teams-task` only | **Honors pre-seed** |
| **ring-buffer (`p3`)** | **Replaces** members — drops `core/daemon`, `core/task`; adds `core/ringbuf` only | Removes `agent-teams-daemon` / `agent-teams-task` entries | **Violates pre-seed** — must merge manually |
| **frontend / ranking** | No `Cargo.toml` in lane commits | N/A (lane commits don't touch Cargo) | Neutral — tree at `main` lacks pre-seed until integration |
| **daemon-core** | N/A — not started | N/A | Should be no-op if branched from `d25f462` and only fills `core/daemon/` |

Ring-buffer `Cargo.toml` at tip (`git show ws3473x0-p3:Cargo.toml`):

```toml
members = ["core/state-adapter", "core/supervisor", "core/mcp", "core/ringbuf", "agent-teams-mcp"]
```

**Required fan-in union** (all crates):

```toml
members = [
  "core/state-adapter", "core/supervisor", "core/mcp", "agent-teams-mcp",
  "core/daemon", "core/task", "core/ringbuf"
]
```

---

## 4. Safe fan-in plan

### 4.1 Pin the integration base

| Role | SHA | Notes |
|------|-----|-------|
| **Integration base (pin here)** | **`d25f462`** | Pre-seed on top of `ff8e844`; freeze before any merge |
| **Moving target to avoid** | `main` / `ff8e844`+ | PR #65 already moved `main` once during this run; do not merge lanes directly onto a live `main` checkout |

**Operator steps:**

```bash
# 1. Freeze integration branch (do in dedicated worktree, NOT shared main checkout)
git checkout -b integration/phase08-09 d25f462
# Record pin:
git rev-parse HEAD   # must print d25f462d7a54596efa490af8a6058ccc8acebd5e
```

Optional: merge `d25f462` to `main` first via PR — then pin `main` after merge. **Until then, fan-in targets `d25f462`, not a moving `main`.**

### 4.2 Rebase requirements (before merge)

Lanes **already contain `ff8e844`** in history. None are behind `main` today (`behind = 0`). Rebasing onto **`d25f462`** is required only where the lane **does not** already include pre-seed:

| Lane / ref | Rebase onto `d25f462`? | Reason |
|------------|------------------------|--------|
| `ws3473x0-p2` (task-model) | **No** — already has `d25f462` | Merge commit `e0893de` only |
| `frontend-surfaces` | **Optional** | Commits touch only `app/*`; merge onto `d25f462` is likely clean without rebase |
| `ranking-tests` | **Optional** | Touches only `state-adapter` tests |
| `ws3473x0-p3` (ring-buffer) | **Yes — or manual Cargo fix at merge** | Branch lacks pre-seed; `Cargo.toml` will conflict |
| `daemon-core` (when created) | **Must branch from `d25f462`** | Fill `core/daemon/` only; do not touch `Cargo.toml` |
| Analysis / validator | Commit first, then merge | No rebase needed if based on `ff8e844` (= `d25f462^`) |

**If `main` advances again during the run:** stop fan-in, re-audit `git merge-base`, re-pin integration base (rebase `integration/*` onto new `main` + re-apply `d25f462` or re-run pre-seed).

### 4.3 Merge order (minimize conflict)

Execute on `integration/phase08-09` at **`d25f462`**:

| Step | Merge | Conflict expectation |
|------|-------|---------------------|
| 1 | `ranking-tests` (`8faf1c3`) | None — `core/state-adapter/src/lib.rs` only |
| 2 | `validator-fuzz` (after commit on `p5`) | None — `core/mcp/src/lib.rs` `#[cfg(test)]` only |
| 3 | `frontend-surfaces` (`34c4eb2`) | None — `app/*` only |
| 4 | `task-model` lane commit (`e0893de` **or** cherry-pick task commit onto integration) | None on `Cargo.toml` if base is `d25f462`; brings `core/task` impl |
| 5 | `daemon-core` (when ready) | None if only `core/daemon/` edited |
| 6 | `ring-buffer` (`4f19da0`) | **`Cargo.toml` + `Cargo.lock` CONFLICT** — expected |
| 7 | Analysis docs (commit separately) | None — distinct paths under `.paul/analysis/` |

**Do not** merge `ws3473x0-p2` as a single merge if it re-introduces duplicate pre-seed metadata — prefer cherry-pick `e0893de` onto integration at `d25f462`.

### 4.4 Manual Cargo union + lock regen (step 6 aftermath)

After ring-buffer merge (or when resolving its conflict):

```bash
# Edit Cargo.toml members to FULL union (see §3.2)
# Then ONCE at repo root:
cargo build
# Commit the merged Cargo.toml + regenerated Cargo.lock
```

**Do not** let auto fan-in pick a single lane's `Cargo.toml` — ring-buffer's version **drops** daemon/task members.

### 4.5 Per-lane test gates (run before each merge)

| Lane | Gate command | Notes |
|------|--------------|-------|
| daemon-core | `cargo test -p agent-teams-daemon` | When lane exists |
| frontend-surfaces | `cargo test --manifest-path app/src-tauri/Cargo.toml` | App is workspace **exclude** — not `-p app` |
| task-model | `cargo test -p agent-teams-task` | |
| ring-buffer | `cargo test -p agent-teams-ringbuf` | |
| ranking-tests | `cargo test -p state-adapter` | |
| validator-fuzz | `cargo test -p agent-teams-core` | Package name for `core/mcp` |
| **Post fan-in** | `cargo test` (workspace root) + `cargo test --manifest-path app/src-tauri/Cargo.toml` | Full workspace + app |

### 4.6 Post fan-in checklist

- [ ] `Cargo.toml` members = union of all crates (§3.2)
- [ ] `cargo build` at root succeeds
- [ ] `cargo test` all workspace crates green
- [ ] App manifest tests green
- [ ] No duplicate pre-seed commits
- [ ] `main` fast-forward or PR from `integration/phase08-09` — operator choice

---

## 5. Multi-session hazard

Documented in `.paul/STATE.md` (⚠️ MULTI-SESSION repo; [[multi-session-worktree-collision]]; Bridge stale-base / `freshen_worktree` resets — `.paul/phases/07-bridge-hardening/07-03-SUMMARY.md` AC-1).

### 5.1 Hazards observed in this audit

| Hazard | Evidence | Mitigation |
|--------|----------|------------|
| **`main` moved under live run** | `ff8e844` (PR #65) merged while lanes active | Pin **`d25f462`**; fan-in to integration branch, not live `main` |
| **Lanes on divergent bases** | Only `p2` on `d25f462`; `p3` on raw `main` | Rebase or cherry-pick onto pinned base before merge |
| **Named branches missing** | `daemon-core`, `task-model`, `ring-buffer`, `validator-fuzz` names absent | Track by worktree + tip SHA; rename branches before fan-in for clarity |
| **Uncommitted lane work** | `p5` validator, `p7` sidecar, `daemon-launch-spec.md` in main checkout | Commit + gate before merge |
| **Shared main checkout collision** | STATE.md: sibling session scattered commits | **Never fan-in from shared main checkout** — use dedicated integration worktree |
| **Assembler / freshen resets branch** | 07-03: `freshen_worktree` resets to pinned main SHA | Do not run freshen on lane worktrees mid-run; integration base is **`d25f462`**, not `main` HEAD |

### 5.2 Recommendations

1. **Announce pin** to all panes: `INTEGRATION_BASE=d25f462` — no lane rebases onto `main` until fan-in completes.
2. **Rebase active crate lanes onto `d25f462`** before further work (`p3` ring-buffer, future `daemon-core`).
3. **Commit WIP** on `p5`, `p6`, `p7` before integration window.
4. **Create `integration/phase08-09`** at `d25f462` in a **dedicated worktree** (not `~/Personal/agent-teams` if other sessions use it).
5. **Merge in order** (§4.3); resolve `Cargo.toml` manually once.
6. **After fan-in passes gates**, single PR to `main` — avoids merging against a moving target.

---

## Appendix A — commands to reproduce

```bash
REPO=/Users/jeffrymilan/Personal/agent-teams
cd "$REPO"

# Base audit
git rev-parse main d25f462
git merge-base d25f462 main
git rev-list --count ff8e844..d25f462

for br in agent-teams/frontend-surfaces agent-teams/ranking-tests \
          agent-teams/ws3473x0-p2 agent-teams/ws3473x0-p3; do
  mb=$(git merge-base "$br" main)
  echo "$br mb=$mb behind=$(git rev-list --count $mb..main) ahead=$(git rev-list --count $mb..$br)"
  git merge-base --is-ancestor d25f462 "$br" && echo "  on pre-seed chain" || echo "  NOT on pre-seed chain"
  git diff --name-only "$mb"..."$br"
  echo
done

# Pre-seed noop check
git diff d25f462..agent-teams/ws3473x0-p2 -- Cargo.toml
git diff d25f462..agent-teams/ws3473x0-p3 -- Cargo.toml

# Worktree status
git worktree list
```

---

## Appendix B — commit messages (lane tips)

```text
34c4eb2 feat(surfaces): read-only diff viewer (09-04 S1) + Tier A alt-view board
8faf1c3 test(state-adapter): SSOT ranking + state-machine invariant/fuzz tests
e0893de feat(core/task): persisted Task model — sibling-of-state_root JSONL store
4f19da0 feat(ringbuf): bounded byte ring buffer (Phase 08 Sub-build 2 substrate)
d25f462 chore(pre-seed): stub core/daemon + core/task, register both workspace members
ff8e844 Merge pull request #65 from jtmilan/agent-teams/ws6015x0-p0
```
