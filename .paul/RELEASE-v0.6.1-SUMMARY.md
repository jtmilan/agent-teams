---
release: v0.6.1
type: off-phase ship (no formal PLAN — composes the deferred v0.6.0 redesign; like v0.1.2 / v0.3.0 / v0.4.1 / v0.6.0)
subsystem: bridge, orchestrate
tags: [bridge, orchestrate, two-wave, harness-routing, auto-role, role-wire, haiku, serde-other, union-test]
completed: 2026-06-07
duration: ~1 session
tag: v0.6.1
main: 8916374
pr: 127
---

# Release v0.6.1 — Intelligent Bridge Orchestration

**The Bridge orchestrator now decides intelligently — it auto-chooses two-wave vs single-wave, routes work to the harness that fits (claude=deep, cursor=fast), and right-sizes + auto-roles the team — instead of full-filling every pane from a manual toggle. Composed onto the v0.5.0 typed-role wire (a pinned role/focus is honored, never idled).**

## How this loop ran (off-phase)

v0.6.0 had deferred the "intelligent orchestration redesign" (`450c8b8` on `fix/bridge-orchestrate`) to v0.6.1 because it was unverified + uncomposed onto role-wire. This loop **composed** it. The redesign branch had diverged from an ancient base (`ff8e844`); of its 5 commits, **4 had already shipped** (preset wizard via v0.5.0, haiku-pin + warn-on-drop via v0.5.1/v0.6.0), so a rebase would have replayed already-applied work and conflicted 5×. Instead the **net-new commit's intent was composed by hand** onto v0.6.0 — which had since gained the 17-01 role-wire (`PaneCtx.role` + backend-authoritative enrichment), dead-pane detection, harness chips, and a 4-arg `run_claude_capture`. No formal `*-PLAN.md`; gated on automated tests + an empirical model-behavior union test + adversarial review (the operator authorized release without a separate interactive GUI pass).

## Acceptance Criteria Results

| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: `orchestrate` returns `{two_wave, tasks}`; model auto-decides two-wave | Pass | object-or-bare-array parse, back-compat → `two_wave:false` |
| AC-2: manual two-wave toggle removed everywhere | Pass | global/migration/showBridgeAutoToggle/openBridge/dispatch/poll/wiring/index.html |
| AC-3: harness-aware routing legend (claude=deep, cursor=fast) | Pass | `harness_capability()` SSOT; de-duped, agent-harnesses only (bash skipped) |
| AC-4: auto-role + right-size (idle surplus with `task:""`) | Pass | union test: research goal → 1-2 panes, no busywork |
| AC-5: honor a pinned role OR focus — never idle a pinned pane | Pass | union test: pinned scout got a recon task in a multi-writer code goal |
| AC-6: composes WITH 17-01 role-wire (not superseding) | Pass | `any_role` mandate block kept; `state.sups` enrichment kept |
| AC-7: idle-pane `{task:"",wave:""}` does not fail the parse | Pass | `Wave` lenient `#[serde(other)]` → Code; regression test added |
| AC-8: empirical haiku union test on the REAL prompt | Pass | coexistence `two_wave=true`; research `two_wave=false` |

## What shipped

| Feature | Where | Detail |
|---------|-------|--------|
| Auto-two-wave | `lib.rs` (`Orchestration`, prompt, `parse_orchestration`) + `main.js` | run-level `two_wave` flag the model decides; frontend `bridgeTwoWaveAuto` derived from the envelope; manual toggle gone |
| Harness-aware routing | `lib.rs` `harness_capability()` + `build_orchestration_prompt` | per-team legend, only for harnesses present; the ONLY place to add a new harness's strengths |
| Auto-role + right-size | `lib.rs` `build_orchestration_prompt` | infer role for UNPINNED panes; right-size; idle surplus with `task:""` (filtered out) |
| Role-wire coexistence | `lib.rs` (the composed instruction) | pinned `PaneCtx.role` OR focus = override, never idled; `any_role` mandate block kept |
| Lenient `Wave` | `lib.rs` `enum Wave` | `#[serde(other)]` → Code; idle-pane empty wave can't nuke the parse |
| Empirical union test | `lib.rs` `#[ignore]` `union_haiku_coexistence_and_two_wave` | builds the REAL prompt, shells to haiku, asserts coexistence + two_wave |

## Files Created/Modified

| File | Change | Purpose |
|------|--------|---------|
| `app/src-tauri/src/lib.rs` | Modified (+294) | `Orchestration` struct; `harness_capability`; composed prompt; `parse_orchestration` (object-or-array) + `#[cfg(test)] parse_dispatch` wrapper; lenient `Wave`; `orchestrate_sync`/`orchestrate`/`socket_orchestrate` return `Orchestration`; 6 new tests (5 unit + 1 ignored union) |
| `app/src/main.js` | Modified (−66 net) | `bridgeTwoWaveAuto` derived from envelope; toggle removal (global/sync/wiring); `synthesizeBridge` reads `{two_wave,tasks}`; `dispatchBridge`/`pollBridgeReady` use auto flag; `openBridge` drops harness focus pre-fill (keeps role pill + dataset.role) |
| `app/src/index.html` | Modified (−1) | removed the two-wave checkbox |
| `app/src-tauri/{tauri.conf.json,Cargo.toml,Cargo.lock}`, `app/package.json` | Modified | 0.6.0 → 0.6.1 |

## Task Commits

| Commit | Type | Description |
|--------|------|-------------|
| `a7bbb5c` | feat | intelligent orchestration v0.6.1 — composed onto role-wire |
| `8916374` | merge | PR #127 release/v0.6.1 → main |

## Decisions Made

| # | Decision | Rationale |
|---|----------|-----------|
| D66 | Intelligent orchestration = auto-two-wave + harness routing + auto-role, **composed onto** 17-01 role-wire (not superseding) | main had SHIPPED manual role-wire after the redesign branched; the task is the coexistence — honor a pinned role/focus, infer the rest |
| — | `Wave` made lenient (`#[serde(other)]` → Code) | serde validates EVERY array element before the empty-task filter runs; an idle pane's `{wave:""}` must not fail a good orchestration |
| — | Compose (cherry-pick intent) NOT rebase | 4 of the redesign branch's 5 commits already shipped; a rebase would replay + conflict 5× |
| — | Union test runs the REAL prompt (not a mimic), `#[ignore]`d | after fusing two validated instruction blocks, only the actual shipped prompt against the weak model proves behavior |

## Deviations from Plan

| Type | Item | Impact |
|------|------|--------|
| Robustness bug found in the union test | a right-sized idle pane emits `{task:"",wave:""}`; the redesign's `Wave` deserialize rejected `""` → the WHOLE parse died → UI dispatches nothing | Fixed with lenient `Wave` + a regression test. The redesign's own union validation predated role-wire and got lucky here. |
| Process | the redesign branch was on an ancient base; STATE.md on it was an inferior 118-line copy | Discarded it; reconciled v0.6.0 + v0.6.1 onto main's canonical 138-line STATE; renumbered the v0.6.0 D48/D49 → D64/D65 (collision with parallel-lanes D48) |
| Release | no separate interactive GUI-verify (operator authorized "proceed to release") | Rests on the empirical haiku union test (real model behavior) + the 4-lens adversarial review (0 findings) + all unit/JS gates; the v0.6.1 app is installed + running if a manual pass is wanted |

## Verification

- `cargo check -p app` clean; **84 lib unit tests, 0 failed** (6 new: 4 prompt/parse + 1 wave-leniency regression + 1 `#[ignore]` union)
- **81 JS tests** (vitest); `node --check app/src/main.js` clean
- **Empirical haiku union test** (`cargo test -- --ignored union`): coexistence `two_wave=true` with the pinned scout NOT idled (got a recon task) + unpinned panes inferred builder/reviewer + sane routing; research goal `two_wave=false`
- **4-lens adversarial review** (backend contract / frontend wire / role-wire coexistence / fidelity-vs-redesign): **0 findings**, verify phase empty
- Pre-existing red `ac3_fanin` (stale source-grep) is unrelated — proven absent on pristine v0.6.0; this diff never touches `bridge_synthesize`

## Deferred → later

- **codex harness** (`codex-harness-followup`): still not a 4th spawnable harness; the `harness_capability` codex blurb is a commented one-liner ready to enable alongside the enum/CommandBuilder/parse_harness/KNOWN_HARNESSES surface.
- Surfacing the orchestrator's INFERRED role in the Bridge UI (serde drops `Dispatch.role` today; only PINNED roles show as pills).
- D-ledger reconcile: main double-uses D63 (autonomous-workers + close-reopen); v0.6.0's shipped D48/D49 ↔ canonical D64/D65 alias.

---
*Off-phase release. Completed: 2026-06-07. Tag v0.6.1, main `8916374`, PR #127.*
