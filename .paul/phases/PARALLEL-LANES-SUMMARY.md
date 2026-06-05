---
phase: parallel-lanes (cross-cutting: 08-daemon Sub-build 1 + 09-surfaces Tier A)
plan: PARALLEL-LANES-PREP.md
subsystem: [daemon, surfaces, core-crates, testing]
tags: [parallel-fan-in, worktree, cargo-workspace, ring-buffer, task-model, kanban, diff-viewer, fuzz]
requires:
  - phase: 06-02/06-03
    provides: the UDS socket seam + Context Router the daemon will role-invert onto
  - phase: 08-01-PLAN (D45)
    provides: the daemon design + Sub-build 1 scope
  - phase: 09-01-PLAN (D46)
    provides: the surfaces scope (Tier A alt-view board + diff viewer)
provides:
  - core/daemon launch-agnostic skeleton (Phase 08 Sub-build 1)
  - core/ringbuf bounded byte ring buffer (Phase 08 Sub-build 2 substrate, built ahead)
  - core/task persisted Task model (Phase 09 prerequisite, option-b)
  - app read-only diff viewer + alt-view board Tier A (Phase 09 Tier A)
  - core/state-adapter ranking/state-machine invariant+fuzz tests; core/mcp security-validator fuzz
  - 3 cursor analysis docs (daemon-launch-spec, sidecar-dial-threat-model, integration-safety)
affects: [08-daemon Sub-builds 2-4, 09-surfaces Tier B + editor, phase-b-sidecar-dial]
tech-stack:
  added: []
  patterns: ["parallel disjoint lanes fanned-in BY FILE off a pre-seed base (never branch-merge)", "merge gated on a real cargo build+test of the integrated tree", "ground-truth audit (git) over pane self-reports before merge"]
key-files:
  created: [core/daemon/*, core/ringbuf/*, core/task/* (real), .paul/analysis/{daemon-launch-spec,sidecar-dial-threat-model,parallel-lanes-integration-safety}.md, .paul/phases/PARALLEL-LANES-PREP.md]
  modified: [Cargo.toml (7-crate members), app/src-tauri/src/lib.rs, app/src/main.js, app/src/styles.css, core/state-adapter/src/lib.rs, core/mcp/src/lib.rs]
key-decisions:
  - "D48: parallel-lanes fan-in landed 08 Sub-build 1 + 09 Tier A by-file off the pre-seed base, merge gated on green cargo build+test"
patterns-established:
  - "Pre-seed base commit (stub crates + members) → all lanes rebase onto it; ring-buffer's hostile members line reconciled to the UNION, never taken wholesale"
  - "9-lane orchestration: read-only MCP monitor + git-truth audit; held the fan-in until the live sibling session quiesced (avoid two competing integrations)"
duration: ~1 session (orchestration spread across the day)
started: 2026-06-05
completed: 2026-06-05
---

# Parallel-Lanes Fan-In Summary (Phase 08 Sub-build 1 + Phase 09 Tier A)

**A 9-lane parallel run (6 build + 3 cursor analysis) landed on main `7c78184` as a 7-crate workspace — daemon skeleton, ring-buffer, Task model, surfaces Tier A (diff viewer + alt-view board), ranking + security-validator fuzz tests, and 3 analysis docs — folded by-file off a pre-seed base and merge-gated on a green `cargo build` + `cargo test` (71 crate + 69 app tests, 0 failures).**

> **Provenance:** dogfooded through the operator's own Agent Teams app (9 panes, `ws3473x0-p0..p8`). Lanes prepped via a workflow (`.paul/phases/PARALLEL-LANES-PREP.md`); fan-in reconciled by this session after a ground-truth audit. NOT a standard single `/paul:plan` cycle — a cross-cutting batch that advanced TWO phases partially.

## Acceptance Criteria Results (per lane, verified by real cargo test)

| Lane | Deliverable | Status | Evidence |
|------|-------------|--------|----------|
| daemon-core (08 Sub-build 1) | `core/daemon` launch-agnostic skeleton: pure idle-shutdown decision, sibling run-state, `LaunchMechanism` trait (`todo!()` socket-init), empty sups placeholder | Pass | `agent-teams-daemon` 8 tests |
| ring-buffer (08 Sub-build 2 substrate) | `core/ringbuf` bounded byte ring (push/cap/drop-oldest/recent); delta API deferred | Pass | `agent-teams-ringbuf` 6 tests |
| task-model (09 prereq) | `core/task` persisted Task entity, sibling-of-state_root JSONL, full-rewrite mutable store | Pass | `agent-teams-task` 5 tests |
| ranking (test hardening) | `core/state-adapter` rank/needs_human/normalize invariant + hand-rolled fuzz | Pass | state-adapter 10 tests |
| security-fuzz (test hardening) | `core/mcp` bearer/origin/host bypass corpora — **no bypass found** | Pass | agent-teams-core 25 tests |
| frontend (09 Tier A) | read-only diff viewer (3 cmds + containment guard) + alt-view board (state-machine columns, rank() reuse, Model-A no cross-column drag) | Pass | app 58+ tests; `node --check` OK |
| cursor: daemon-launch-spec | launchd-vs-double-fork implementation spec | Landed | doc (informs the 08 checkpoint) |
| cursor: sidecar-dial-threat-model | verify-before-send threat model gating the Phase-B dial | Landed | doc |
| cursor: integration-safety | the fan-in plan this reconciliation followed | Landed | doc |

## Verification

- `cargo build` (7-crate workspace) — clean, 13.75s.
- `cargo test` (workspace) — **71 pass, 0 fail** (core 25 · daemon 8 · ringbuf 6 · task 5 · state-adapter 10 · supervisor 5+5 · normalize 7 · inject 1).
- `cargo test --manifest-path app/src-tauri/Cargo.toml` — **69 pass, 0 fail** (after copying the gitignored `ggml-tiny.en.bin` + `whisper-cli` into the worktree; they're runtime resources, not Rust deps).
- `node --check app/src/main.js` — OK.
- Final state on main: `[workspace].members` = 7 crates; `core/daemon`/`core/task`/`core/ringbuf` present; fan-in commit ancestor-verified on `origin/main`.

## Merge sequence (the audit's safe order, executed)

1. **#68** pre-seed base (registers core/daemon + core/task stubs + members) — merged FIRST → main `692be51`.
2. **#69 + #66** docs (integ-safety + sidecar) — no Cargo impact → main `2cbbfd5`.
3. **security-fuzz committed** (`c51f786`) — was loss-prone unstaged work in a shared worktree.
4. **#70** the verified fan-in of all 6 code lanes off the post-#68 base → main `7c78184`.
5. **#67 closed** (superseded) — it bundled daemon-core CODE + the launch-spec doc on the wrong base (add/add with #68); both are included in #70 on the correct base.

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| **D48** — parallel-lanes fan-in by-file off a pre-seed base, merge-gated on green build+test | The lanes drifted from different bases; folding by-file (not branch-merge) avoids the divergent-Cargo hell, and a real cargo test of the integrated tree is the only trustworthy gate (pane self-reports over-claimed) | 7-crate workspace landed green; daemon Sub-build 1 + surfaces Tier A now on main |
| Held the fan-in until the live sibling session quiesced | A concurrent session was committing/opening PRs for the same lanes; two competing integrations = worse than waiting | Avoided a "reconcile the reconciliations" mess; merged the sibling's PRs in safe order instead |
| Reconcile ring-buffer's Cargo.toml to the members UNION | `4f19da0` dropped core/daemon+core/task from members — a naive merge would unregister them | Workspace stays 7-crate; landmine neutralized |

## Deviations from Plan

- **Not a standard PLAN→APPLY→UNIFY single cycle** — a 9-lane parallel run advancing TWO design plans (08-01, 09-01) PARTIALLY. So this SUMMARY is cross-cutting; the per-phase SUMMARYs are NOT written and the phases are NOT closed.
- **security-fuzz was uncommitted** at audit time (unstaged in a shared worktree, no SHA) — committed defensively before fan-in (data-loss guard).
- **#67 superseded rather than rebased** — cleaner than resolving its add/add + doc-bundling; daemon-core folded fresh from its SHA.

## Next Phase Readiness

**Ready (foundations on main):** daemon Sub-build 1 skeleton (the launch-agnostic core); ring-buffer (the Sub-build 2 substrate, ahead of need); Task model (the 09 Tier B prerequisite); surfaces Tier A (diff viewer + alt-view board); SSOT ranking + auth-validator fuzz coverage; the launchd-vs-fork spec + sidecar threat model docs to inform the next checkpoints.

**Concerns:**
- **Runtime UNVERIFIED** — compile+unit-tests pass, but the daemon skeleton does nothing live yet (Sub-build 1 is a skeleton by design), and the Tier A board/diff-viewer UI needs a hands-on GUI check (Tauri can't be driven headlessly).
- The daemon `LaunchMechanism::acquire_listener` is a `todo!()` stub — the launchd-vs-double-fork checkpoint is still UNRESOLVED (now informed by the launch-spec doc).

**Blockers:** None for what landed.

**Remaining (the real multi-week work, by design):** daemon Sub-builds 2–4 (PTY ownership migration → the survive-quit payoff, GUI-verify); surfaces Tier B true-kanban over the Task model + the embedded editor; the Phase-B sidecar dial implementation (gated by its now-landed threat model); the launchd-vs-double-fork decision.

---
*Cross-cutting fan-in: Phase 08 Sub-build 1 + Phase 09 Tier A. Main `7c78184`.*
*Completed: 2026-06-05*
