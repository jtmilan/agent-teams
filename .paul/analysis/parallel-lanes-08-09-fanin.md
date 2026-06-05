---
title: "Parallel-Lanes 08/09 — Fan-in Summary"
type: analysis
context: personal
created: 2026-06-05
branch: integration/08-09
base: e130e24 (pre-seed)
related: [[parallel-lanes-integration-safety]], [[sidecar-dial-threat-model]], [[daemon-launch-spec]]
---

# Parallel-Lanes 08/09 — Fan-in Summary

Fan-in of the Phase 08/09 parallel-lane fan-out (option-a) across the 6-claude / 3-cursor
Agent Teams fleet, **reconciled with a concurrent prior run** that had already executed an
overlapping (broader) lane set. Integrated onto a fresh pre-seed base; all Rust + JS surfaces
ground-truthed green. GUI behavior is the one remaining human gate.

## Pre-seed (base = `e130e24`)

`chore(preseed): stub core/daemon + core/ringbuf as workspace members` — stubs both new
crates + registers both `[workspace].members` + regen `Cargo.lock`, **once**, so the two
crate-creating lanes (daemon-core, ring-buffer) never collide on root `Cargo.toml` at fan-in
(the PARALLEL-LANES-PREP §PRE-SEED 1∩4 hazard). Every lane branches off this commit; it
lands on main as part of this PR. A separate task-model pre-seed `d25f462` exists for the
unused option-b lane 3 — **not** included here.

## Lane verdicts (ground-truthed, D39 — git+test truth, not self-reports)

| Lane | Branch | Owns | Base | Verdict | Action |
|------|--------|------|------|---------|--------|
| daemon-core | `agent-teams/daemon-core` | `core/daemon/*` (pkg `agent-teams-daemon`) | e130e24 | builds 18s | **KEEP** |
| ring-buffer | `agent-teams/ring-buffer` | `core/ringbuf/src/lib.rs` (267 lines, `delta_since` stubbed) | e130e24 | builds | **KEEP** |
| security-fuzz | `agent-teams/security-fuzz` | `core/mcp/src/lib.rs` (+26 tests) | e130e24 | 26/26 pass | **KEEP** |
| frontend-surfaces | `agent-teams/frontend-surfaces` | `app/src-tauri/src/lib.rs` + `app/src/main.js` + `app/src/styles.css` (alt-view board + read-only diff viewer, `diff_read_file`) | ff8e844 | check 32s | **KEEP (prior)** |
| ranking-tests | `agent-teams/ranking-tests` | `core/state-adapter/src/lib.rs` (`#[cfg(test)]` invariants) | ff8e844 | tests pass | **KEEP (prior)** |
| sidecar-dial-threat-model | `agent-teams/sidecar-dial-threat-model` | `.paul/analysis/*.md` | ff8e844 | doc | KEEP (bonus) |
| integration-safety | `agent-teams/integration-safety` | `.paul/analysis/*.md` | ff8e844 | doc | KEEP (bonus) |
| daemon-launch-spec | `agent-teams/daemon-launch-spec` | doc + `core/daemon/*` | (no-ringbuf) | — | **DOC ONLY** |
| ranking-invariants | `agent-teams/ranking-invariants` | `core/state-adapter/src/lib.rs` | e130e24 | — | **DROPPED** |
| task-model | — | — | — | not run | excluded (option-b) |

## Duplicate resolutions

- **Ranking** — `ranking-invariants` (this run) and `ranking-tests` (prior) both target
  `core/state-adapter/src/lib.rs`. Kept prior `ranking-tests`; dropped `ranking-invariants`.
- **Daemon** — `daemon-launch-spec` carried both the launchd-vs-fork doc **and** a daemon impl
  in `core/daemon/src/*` **byte-identical** to `daemon-core`. Kept `daemon-core`'s impl (clean
  e130e24 base); lifted only the doc file from `daemon-launch-spec`.

## Fold mechanic

Integration branch off `e130e24`. 3 same-base lanes (daemon-core, ring-buffer, security-fuzz)
merged **clean** (locks auto-merged). Prior lanes (frontend-surfaces, ranking-tests) + the 2
doc branches share ancestor `ff8e844` and touch disjoint paths (`app/*`, `state-adapter`,
`.paul/analysis`) → merged clean, no Cargo touch. `daemon-launch-spec.md` lifted via
`git checkout -- <doc>` (avoids its no-ringbuf Cargo).

## Verification oracle

- `cargo build` (workspace, 76 crates) — ✅
- `cargo test` (workspace) — ✅ **71 pass / 0 fail** (security-fuzz 26 + ranking + daemon + ringbuf + existing)
- `cargo check --manifest-path app/src-tauri/Cargo.toml` — ✅ 32s, 0 errors
- `node --check app/src/main.js` — ✅
- **Anti-silent-drop** — each lane's owned files in the integrated tree byte-match its source
  branch (no D42 last-writer-wins / no phantom revert). All 5 ✅.

## Residual / cleanup

- **GUI-verify (human):** alt-view board + read-only diff viewer behavior — Tauri can't be
  driven headless. ⚠️ Fresh-worktree app build needs the gitignored `ggml-tiny.en.bin` cp'd
  from the main checkout ([[worktree-whisper-model-build-block]]).
- **Cleanup:** drop `lane-ranking-invariants` worktree + branch; remove the other `lane-*`
  worktrees after this PR merges.
