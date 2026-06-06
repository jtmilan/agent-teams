# Autonomous Workers PRD — Integration Feasibility Synthesis

**Run:** ws19178x0 (4 panes) · **Base:** all panes fresh at `78bef8e`, 0 behind `main` (`ff8e844`) · **Machine verdict:** PASS

## Status at a glance

The feature is **not built**. It is **designed + prototyped**. Four panes produced: two analysis docs (classification + architecture-compat), one interactive HTML prototype, one JS simulation engine. The authoritative `cargo test` PASS means the **existing app still compiles and its 54 tests pass** — it does **not** test any delegation code, because no delegation code was added to tracked source.

The proposed feature collapses to a small net-new spine on top of the proven Bridge round-trip: **one MCP verb (`team_delegate`) + one socket variant (`SocketRequest::Delegate`) + one controller await-loop (`socket_delegate`) + spawn-first glue + a fairness sub-budget + a caller-stamp safety floor.** Everything else reuses existing orchestrate → fan-out → synthesize → write-back machinery.

---

## SECURITY REVIEW

The tracked `diff --stat` (identical across all four panes' ground truth) touches a security-sensitive file:

- **[SECURITY-REVIEW REQUIRED] `app/src-tauri/src/lib.rs` (+40 lines)** — this file owns the UDS mutation socket, `peer_allowed` euid check, `mutation_gate`, `normalize_input`, and `claude` process spawning. The change in the tracked diff is **pre-existing branch delta** (preset/layout-wizard + daemon/ringbuf stubs per pane self-reports), **not** delegation work — but it lands in the credential/socket file and tests rarely cover the threat surface, so do not mark it VERIFIED on the green test run alone.

Forward-looking (the proposed, not-yet-written feature): `SocketRequest::Delegate` + `socket_delegate` would add a **new mutating socket op that itself spawns child agents recursively**. Before any implementation this needs explicit review of: recursion/cycle guard (`depth`, `parent_id`), the fairness sub-budget vs human-pane preemption, `mutation_gate`/`allow_mutations` gating of the new op, and per-worker spawn limits. Treat as net-new attack surface.

The panes' own changes (markdown analysis docs outside the worktree; untracked `prototype/` HTML+JS) touch **no** security surface.

---

## VERIFIED (ground truth or authoritative test)

- **All four worktrees are real and fresh** — `worktree_found: true`, HEAD `78bef8e`, 0 commits behind `main`. No pane is STALE. [VERIFIED]
- **Existing app builds and passes** — `cargo test` (app/src-tauri): **54 passed, 0 failed, 1 ignored**; plus `phase05_02_smoke` (6/6), `phase06_01_qe` (5/5). Process exit SUCCESS. [VERIFIED]
- **Existing subsystems the feature reuses are real and tested** — authoritative test names corroborate the presence and behavior of: `mutation_gate` (`mutation_gate_blocks_when_off_allows_when_on`), `peer_allowed` (`peer_allowed_only_when_euids_match`), `normalize_input` (`normalize_rejects_interior_newlines`, `normalize_rejects_control_chars`), orchestrate preview/dispatch seam (`dispatch_plan_preview_dispatches_nothing_dispatch_writes_all`, `orchestrate_preview_response_carries_the_mapping_payload`), the socket capability gate, the scheduler/admit path, and bridge fan-in (`ac3_fanin_reads_agent_markdown_and_writes_final_markdown`). [VERIFIED]
- **No delegation code is in tracked source** — the tracked `diff --stat` is identical pre-existing branch delta on every pane; it contains **no** `Delegate`/`team_delegate`/`socket_delegate` additions. [VERIFIED — feature absent from committed tree]
- **Prototype artifacts exist on disk (untracked)** — p2 status shows `?? prototype/`; p3 status shows `?? prototype/` + `?? bridge/`. The directories exist; they are not committed. [VERIFIED]

---

## CLAIMED (pane self-reports; plausible, consistent, but NOT in a ground-truth/test block)

Keep these as working assumptions; do not assert as proven.

- **`team_delegate` / `SocketRequest::Delegate` / `socket_delegate` confirmed absent today** — grep self-reports from p0 and p1 (consistent with each other and with the tracked diff showing no such additions). [CLAIMED — strongly corroborated]
- **§7 reuse map symbols present** — `orchestrate_sync@1042`, `bridge_synthesize@1487`, `bridge_ready@1450`, `bridge_new_run@1076`, `bridge_write_manifest@1429`, `run_claude_capture@1348`, `write_to_pane@757`, supervisor `spawn@255`/`add_worktree@140`/`freshen_worktree@365`. Grep-reported by p0/p1. [CLAIMED]
- **`max_concurrent` default = 3** (`Mutex::new(3)` @ lib.rs:3188). [CLAIMED]
- **`SocketRequest` enum lives in `core/mcp`** with arms SendInput/Focus/Orchestrate/Broadcast/Handoff — no Delegate. [CLAIMED]
- **MCP sidecar mutation tools** = `team_send_input`, `team_focus_workspace`, `team_orchestrate`, `team_broadcast`, `team_handoff`; `allow_mutations` gate present. [CLAIMED]
- **Workspace = 6 crates, no `core/task`; `core/daemon` + `core/ringbuf` are 3-line stubs.** [CLAIMED — partly corroborated: stub crates appear in the tracked diff]
- **HTML prototype** `prototype/autonomous-workers/index.html` = 731 lines, exposes `window.delegateEngine` + DOM ids (`delegate-btn`, `kill-btn`, `toggle-workers`, `queue`, `workers`, `terminal`, `needs-count`). [CLAIMED — file dir VERIFIED present, contents not machine-checked]
- **JS sim engine** `prototype/autonomous-workers/engine.js` — `delegateEngine.verify({fast:true})` → "pass: true, results: 15" (kill-switch leaves human pane untouched; no-wedge timeout path records timed-out worker and still fan-ins parent line). **This is a pane-reported node test, NOT the authoritative suite — do not cite as test status.** [CLAIMED]

---

## Feature classification (analysis — CLAIMED reasoning)

**Must-have (the load-bearing spine, net-new):**
- `team_delegate{goal, max_workers, depth=1}` — MCP dialer, `allow_mutations`-gated, UDS-only.
- `SocketRequest::Delegate{parent_id, goal, max_workers, depth}` + `socket_delegate` controller await-loop.
- **Spawn-first** glue (existing `orchestrate_sync` errors on empty panes / unknown ids — workers must exist before dispatch).
- **Fairness sub-budget** under the existing `max_concurrent` cap so autonomous workers cannot starve human-driven panes.
- **Caller-stamp safety floor** — `parent_id` + `depth` in `manifest.json` for DAG/cycle-guard.

**Nice-to-have (reuse, low risk):** invisible-workers panel (show/hide), worker escalations folded into the existing `needs_human` queue (tagged as worker), one-line fan-in write-back into the parent terminal via `write_to_pane`, kill-switch / stop-all-workers.

**Not-good / conflicting:** the panes report **no proposed feature is itself conflicting** — the "conflict bucket" is the PRD's own correctly-rejected non-goals. The real risks are architectural, not feature collisions: (a) a `socket_delegate` await-loop must not wedge the **serial** socket accept loop; (b) recursion without a depth/cycle guard; (c) autonomous spawns bypassing the human-preempt fairness rule. All three are design constraints, not contradictions.

**Architecture compatibility (CLAIMED):** judged compatible — the feature is additive (`manifest.json` gains `parent_id`/`depth`; existing readers use only `"panes"`). Note the PTY-vs-headless split: real workers spawn via `Supervisor::spawn` (true PTY); orchestration/synthesis runs headless `claude -p`. The feature rides the existing seam.

---

## CONTRADICTED / corrections (needs human note, no cross-pane conflict)

- **PRD line-number drift** — PRD §7 cites symbols at lines that have shifted (`orchestrate_sync` 1018→1042, `bridge_synthesize` 1457→1487, `max_concurrent` 3158→3188). Symbols present; lines stale. [CLAIMED correction]
- **One genuinely wrong PRD citation** — PRD attributes `manifest.json` writing to `bridge_new_run`; p1 reports the manifest is actually written by `bridge_write_manifest@1429`. [CLAIMED correction — fix the PRD]
- No contradictions **between** panes. No item is unresolvable.

---

## Deliverables produced

| Artifact | Pane | Location | Status |
|---|---|---|---|
| `FEATURE-CLASSIFICATION.md` | p0 | shared bridge FS (gitignored, outside worktree) | [CLAIMED — not machine-visible] |
| `ARCHITECTURE-COMPAT.md` | p1 | shared bridge FS (gitignored, outside worktree) | [CLAIMED — not machine-visible] |
| `prototype/autonomous-workers/index.html` (UX) | p2 | untracked in worktree | dir [VERIFIED], contents [CLAIMED] |
| `prototype/autonomous-workers/engine.js` + `FEASIBILITY.md` (sim) | p3 | untracked in worktree | dir [VERIFIED], contents [CLAIMED] |

Two of four deliverables (the analysis docs) live on a gitignored shared filesystem **outside** the worktrees, so they cannot be machine-verified from git state and the panes' clean `git status` is expected, not empty output.

---

## Recommendation

1. **As a prototype review: viable and low-risk to evaluate.** The design reuses proven machinery and adds a small, well-bounded spine. The interactive prototype + sim engine give you something to click through. Confirm the prototype manually in a browser (not done by any pane).
2. **Do not treat as shippable.** No delegation code is committed; the green test run only proves the existing app is intact. HOLD on the prototype contents — verify the two analysis docs and the prototype files on disk before relying on their specifics.
3. **Before any implementation:** route the net-new `SocketRequest::Delegate` / `socket_delegate` / `team_delegate` surface through security review (recursion guard, fairness preemption, mutation-gating, spawn caps) — it adds a recursive, self-spawning mutating socket op.
4. **Fix the PRD** line drift and the `bridge_new_run`→`bridge_write_manifest` citation error before it guides a build.