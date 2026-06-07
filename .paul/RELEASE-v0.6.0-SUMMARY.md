---
release: v0.6.0
type: off-phase ship (no formal PLAN — user-driven, like v0.1.2 / v0.3.0 / v0.4.1)
subsystem: bridge, panes, ui
tags: [bridge, dead-pane, is_alive, try_wait, harness-chips, round-robin, haiku, orchestrate]
completed: 2026-06-06
duration: ~1 session
tag: v0.6.0
main: f61fe08
pr: 126
---

# Release v0.6.0 — Deterministic dead-pane detection + harness multi-select chips

**Bridge now registers an agent's death within ~1s (red dot, drops from the team) instead of only when a later send fails; the add/create modal's Harness picker is multi-select chips that round-robin a mixed team (claude/cursor/claude/cursor) in one Add. Folds in the previously-unpublished v0.5.1 bridge fixes.**

## How this loop ran (off-phase)

Started as a **two-phase release plan**: ship v0.5.1 (haiku timeout + warn-on-drop) build-to-verify, then v0.6.0 = the intelligent-orchestration redesign. During execution the user redirected priorities to two concrete bugs/asks that emerged from GUI testing — the "Bridge doesn't warn when an agent dies" gap (verification "item 2") and a request to replace the harness dropdown with combinable chips. v0.6.0 was **redefined** to those two features (+ the folded-in v0.5.1 fixes); the redesign was deferred to v0.6.1. No formal `*-PLAN.md` — gated entirely on packaged-app GUI verification.

## Acceptance Criteria (the GUI-verify checklist) Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: Orchestrate split no longer times out (>120s) | Pass | haiku pin; user verified on the doc-referencing goal that previously crossed the kill (v0.5.1 fix, folded in) |
| AC-2: Two-wave toggle reachable + reset OFF | Pass | v0.5.1 fix, folded in |
| AC-3: Dead agent → red dot ≤1s, no dispatch needed | Pass | `dead_pane_ids` poll sweep |
| AC-4: Dead pane dropped from the Bridge team on reopen | Pass | required the ef445ad follow-up (see Deviations) |
| AC-5: Pane dying while Bridge modal open → row live-prunes | Pass | pollQueue live-prune |
| AC-6: Harness chips multi-select → 4 panes alternate claude/cursor/claude/cursor | Pass | user-verified the actual spawned panes alternate (DOM→spawn chain) |
| AC-7: Role chips single-select | Pass | |

## What shipped

| Feature | Where | Detail |
|---------|-------|--------|
| Deterministic dead-pane detection (D48) | `lib.rs` + `main.js` | new `dead_pane_ids` command sweeps `sups` for `!is_alive()` (`child.try_wait()`); 1s poll → `deadPanes.add` → red dot ≤1s. `bridgeLivePanes` + `synthesizeBridge` exclude `deadPanes`; open modal live-prunes |
| Harness multi-select chips + role chips (D49) | `index.html` + `main.js` + `styles.css` + `presets.js` | `<select>`s → chip rows; harness multi-select round-robins via pure `expandHarnesses`; role single-select; `addAgentsToWorkspace` takes per-pane `harnesses[]` |
| Folded-in v0.5.1: haiku orchestrate split | `lib.rs` | `run_claude_capture(prompt, deadline, model, repo)` — composed model (haiku) + repo (role-wire); fan-in keeps default model @180s |
| Folded-in v0.5.1: warn-on-drop + two-wave toggle | `main.js` | warn instead of silent shrink; two-wave migration + reachable toggle |

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src-tauri/src/lib.rs` | Modified | `dead_pane_ids` command + handler reg; `run_claude_capture` 4-arg (model+repo); ORCH/SYNTH consts |
| `app/src/main.js` | Modified | poll sweep + live-prune; `bridgeLivePanes`/`synthesizeBridge` deadPanes exclusion; harness/role chip helpers + wiring; `addAgentsToWorkspace` per-pane harnesses; warn-on-drop |
| `app/src/index.html` | Modified | harness/role chip rows + preview line (replaces `<select>`s) |
| `app/src/styles.css` | Modified | `.chip-row` + preview styling |
| `app/src/presets.js` | Modified | `expandHarnesses(selected, count)` pure helper |
| `app/src/presets.test.js` | Modified | +8 `expandHarnesses` tests (73→81) |
| `app/src-tauri/{tauri.conf.json,Cargo.toml,Cargo.lock}`, `app/package.json` | Modified | 0.5.0→0.5.1→0.6.0; Cargo.lock crypto-dep sync |

## Task Commits

| Commit | Type | Description |
|--------|------|-------------|
| `7d65bf9` | release | v0.5.1 — haiku orchestrate split + warn-on-drop (composed model+repo signature) |
| `76cdad0` | feat | deterministic dead-pane detection (`dead_pane_ids` sweep) |
| `e9e15b6` | feat | harness multi-select chips + role chips |
| `ef445ad` | fix | exclude dead panes from the Bridge team list (corpse kept lingering) |
| `f61fe08` | merge | PR #126 release/v0.6.0 → main |

## Decisions Made

| # | Decision | Rationale |
|---|----------|-----------|
| D48 | Dead-pane detection = a per-poll `dead_pane_ids` sweep of `Supervisor::is_alive()` (not a new PTY-exit event channel) | `list_queue`'s `live` set is registry KEYS; a corpse lingers as a key, so death was only seen on a failed send. The spawned child IS the agent binary (no wrapper shell) → `try_wait` is authoritative. Reuses the existing 1s poll — deterministic-within-1s, low-risk. |
| D49 | Add/create-modal harness = multi-select chips + round-robin "alternate" (not a per-pane grid) | User wanted fewer clicks for a mixed team; the engine already spawns per-pane (`createWorkspace` perPane[]). The wizard's per-pane grid stays for fine control. |
| — | v0.6.0 redefined to dead-pane + harness chips; orchestration redesign deferred to v0.6.1 | The redesign (`450c8b8`) is unverified + uncomposed onto role-wire; GUI-verify gate can't pass it yet. |

## Deviations from Plan

| Type | Item | Impact |
|------|------|--------|
| Scope change | v0.6.0 = dead-pane + chips (was: orchestration redesign) | Redesign → v0.6.1; the two shipped features are the user's actual emergent priorities |
| Bug found in GUI-verify | `bridgeLivePanes` filtered only `sessions[id]` → a corpse (keeps its session; tile not disposed) stayed listed even with the dot lit | Fixed `ef445ad` (exclude `deadPanes` + live-prune). **Root lesson: every "is this pane live?" check must test BOTH `sessions[id]` AND `!deadPanes.has(id)`** — the recurring trap. |
| Misdiagnosis (×2, recovered) | First two dead-pane tests "failed" because `/exit` was typed-not-submitted (palette open) — agents were alive | No code impact; sharpened the verify steps (Esc → /exit → Enter) |
| Process | Work landed on local branch `integrate/v0.5.1` (name is now a misnomer — holds v0.6.0); stale `integrate/v0.6` (a07dda6) mis-pushed first, then deleted; correct HEAD pushed to remote `release/v0.6.0` | Cosmetic; release is correct (tag → f61fe08) |

## Verification

- `cargo check -p app` green (v0.6.0); 17 orchestration + dead-pane Rust tests green
- 81 JS tests (vitest), incl. +8 `expandHarnesses`; `node --check` clean
- **GUI-verified in the packaged /Applications app** (the gate): timeout, two-wave toggle, dead-pane (dot + reopen-drop + live-prune), harness alternation — all PASS per the user

## Deferred → v0.6.1 / later

- **Orchestration redesign** (`450c8b8` on `fix/bridge-orchestrate`): auto-two-wave + harness routing + auto-role. Must compose with role-wire (honor BOTH `PaneCtx.role` + `focus`), re-run the union test, GUI-verify. → v0.6.1.
- **codex harness** ([[codex-harness-followup]]): still not a spawnable harness.
- Dev-source pointer points at `/tmp/at-integrate` → in-app "Update Now" breaks after a `/tmp` clear; rebuild from a durable checkout to re-point.

---
*Off-phase release. Completed: 2026-06-06. Tag v0.6.0, main `f61fe08`, PR #126.*
