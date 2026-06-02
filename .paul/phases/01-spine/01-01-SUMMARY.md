---
phase: 01-spine
plan: 01
subsystem: orchestration
tags: [multi-harness, hooks, blocked-state, cursor, claude, rust, state-adapter, queue]

requires:
  - phase: 00-spike
    provides: hook-driven architecture proven (B1 overturned); cursor fires hooks in CLI
provides:
  - cross-harness state adapter — normalize(harness, event, decision) → {state, waiting_reason, needs_human}
  - ranked "who needs me" comparator (approval > question > turn_end; rate_limit/done never block you)
  - per-workspace hook injection (claude + cursor) + thin allow/defer policy writer (Model A)
  - headless `adapter` CLI (watch | once | inject) — the Phase-02 Queue UI binds to current_states()
  - SIGNALS.md — primary-source verified per-harness block-signal contract
affects: [02-supervisor-queue, queue-ui, scheduler, hud]

tech-stack:
  added: [rust crate `state-adapter` (dependency-free)]
  patterns:
    - "needs_human = the hook's POLICY decision (defer), not the event type (D9)"
    - "Model A: detect+defer → harness native prompt → human answers in live PTY"
    - "core is clock-free + I/O-free → unit-testable offline, zero deps"

key-files:
  created:
    - core/hooks/SIGNALS.md
    - core/hooks/state-writer.sh
    - core/hooks/{cursor,claude}-hooks.tmpl.json
    - core/state-adapter/src/{lib,inject,watch}.rs
    - core/state-adapter/src/bin/adapter.rs
    - core/state-adapter/tests/{normalize,inject}.rs

key-decisions:
  - "claude block signal = PermissionRequest (Vibeyard installed config maps it → input); Notification secondary"
  - "std-only polling watcher instead of `notify` crate — keeps crate dep-free + tests offline"
  - "added `adapter inject` CLI subcommand (scope+) to make AC-6 checkpoint copy-paste simple"

patterns-established:
  - "Per-harness signal asymmetry captured in SIGNALS.md; normalizer encodes it"
  - "Generated hook configs excluded via .git/info/exclude — repo tree stays clean (D6)"

duration: ~1 session (4 auto tasks + recon + live checkpoint)
started: 2026-06-02
completed: 2026-06-02
---

# Phase 01 Plan 01: Spine — Cross-Harness State Adapter

**Built the project's one durable asset: a dependency-free Rust `state-adapter` crate that injects per-workspace hooks into claude + cursor, applies a thin allow/defer policy (Model A — defer non-allowlisted commands so the harness shows its native prompt), normalizes every hook event to `{state, waiting_reason, needs_human}`, and exposes a ranked "who needs you" CLI. The genuine block-signal was verified from primary sources (Vibeyard's installed config maps claude `PermissionRequest → input`; cursor defers via the spike-proven `beforeShellExecution`), not guessed. 8/8 tests, clean build, AC-6 live-approved on real interactive claude + cursor.**

## Performance

| Metric | Value |
|--------|-------|
| Tasks | 5 (4 auto + 1 human-verify), all complete |
| Tests | 8/8 pass (7 normalize + 1 inject) |
| Build | clean, no warnings |
| Files created | ~13 (crate + hooks + scaffold) |
| Completed | 2026-06-02 |

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|---|---|---|
| AC-0: block-signal established per harness | **Pass** | SIGNALS.md — claude `PermissionRequest`→input `[installed Vibeyard]`; cursor defer `[spike+by-design]` |
| AC-1: state struct + policy-aware normalize() | **Pass** | 7 unit tests; allow⇒working, defer⇒waiting/approval, every harness row |
| AC-2: hook injection, no tracked repo changes | **Pass** | inject test + live fire: configs written, events in app-support, `git status` empty |
| AC-3: watcher reflects events <1s | **Pass** | live: appended event reorders the table within poll interval (250ms) |
| AC-4: ranking comparator | **Pass** | `ranking_*` test: needs_human → approval>question>turn_end → longest wait; rate_limit & clean-done never block |
| AC-5: headless ranked-table CLI | **Pass** | `adapter once/watch`: ►waiting/approval row jumps to top across 2 workspaces |
| AC-6: live GENUINE block (real interactive) | **Pass** | user-approved: real claude+cursor, defer→native prompt→block surfaced; routine `ls` stayed working; clean `stop`→done |

## Accomplishments

- **Resolved the advisor's blocking concern empirically:** the spike proved hooks *fire*, not that a *block* exists. Recon nailed the genuine block-signal from installed configs — claude `PermissionRequest` (Vibeyard → `input`), cursor's deferred `beforeShellExecution` — so the normalizer was written on verified ground, not guesses.
- **No false-positive queue:** `beforeShell`+allow stays `working`; only a *deferred* command (non-allowlisted) raises `needs_human`. Confirmed live (routine `ls` did not flicker).
- **Discharged both spike re-confirms** at AC-6: cursor `stop` on a clean finish → `done/turn_end`; true interactive PTY (not `--print`).
- **Dependency-free core** — `cargo test` runs offline in <0.1s; 8 tests cover every signal + ranking + the two non-cases (claude `Stop` ≠ block, `rate_limit` ≠ needs_human).

## Task Commits

**None yet — uncommitted.** Per standing rule (commit-on-ask), the phase commit is offered at transition, not auto-run. All work is on the working tree under `apps/agent-teams/` (currently untracked).

## Files Created/Modified

| File | Change | Purpose |
|---|---|---|
| `core/hooks/SIGNALS.md` | Created | verified per-harness block-signal contract (the normalizer's spec) |
| `core/hooks/state-writer.sh` | Created | injected per-workspace writer + thin allow/defer allowlist policy |
| `core/hooks/{cursor,claude}-hooks.tmpl.json` | Created | per-workspace hook config templates ({{WSID}}/{{WRITER}}) |
| `core/hooks/spike-evidence/*` | Created | preserved the ephemeral `/tmp/at-spike` proof in-repo |
| `core/state-adapter/src/lib.rs` | Created | State/WaitingReason/Decision/AgentState + normalize() + rank() |
| `core/state-adapter/src/inject.rs` | Created | render templates into a workspace; exclude from git |
| `core/state-adapter/src/watch.rs` | Created | discover workspaces, parse latest event, current ranked states |
| `core/state-adapter/src/bin/adapter.rs` | Created | CLI: watch / once / inject |
| `core/state-adapter/tests/{normalize,inject}.rs` | Created | AC-1/AC-4 + AC-2 coverage |
| `.paul/{PROJECT,ROADMAP,STATE}.md` | Created | full PAUL scaffold (graduated from flat at Phase 01) |

## Decisions Made

| Decision | Rationale | Impact |
|---|---|---|
| claude block = `PermissionRequest` | Vibeyard's installed config maps it → `input` (primary source) | normalizer keys on it; `Notification` kept as secondary `question` signal |
| std-only polling watcher (not `notify`) | keeps the crate dependency-free → offline tests, no heavy tree for a 4-task slice | swap to `notify` at Phase 02 when the Tauri core already pulls a watcher |
| `adapter inject` CLI subcommand | make the AC-6 live checkpoint copy-paste simple; dogfoods `inject()` | minor scope+, net-positive |

## Deviations from Plan

| Type | Count | Impact |
|---|---|---|
| Scope additions | 1 | `adapter inject` subcommand — convenience, used to drive AC-6 |
| Approach changes | 1 | polling instead of `notify` — dep-free; logged, swap later |
| Trivial | 1 | `cargo test` not `cargo test -p` (standalone crate, no workspace) |
| Escalations | 1 | Task 1 reported DONE_WITH_CONCERNS (live items) → resolved at AC-6 |

**Total impact:** net-positive; no scope creep off the adapter wedge. Polling is the one judgment call worth revisiting at Phase 02.

## Issues Encountered

| Issue | Resolution |
|---|---|
| RTK rewrote `grep`/`cargo` output during qualify | used `rtk proxy` for raw output to confirm warnings/test tallies |
| cursor `resource_exhausted` is stderr, not a hook | documented in SIGNALS.md — Phase-02 supervisor must tail output; out of Phase-01 hook-only scope |

## Next Phase Readiness

**Ready:**
- `state-adapter` lib API (`normalize`, `rank`, `inject`, `watch::current_states`) + `adapter` CLI — the Phase-02 Queue UI binds directly to `current_states()`.
- SIGNALS.md contract; 8-test regression net.

**Concerns (Phase 02 must handle):**
- claude injection writes `.claude/settings.local.json` whole — must **merge** not clobber if one exists.
- cursor `rate_limit` needs an stderr tail (the PTY supervisor), not a hook.
- polling → swap to `notify` once the Tauri core lands.
- **B5 (reattach: daemon vs tab-retention)** and **Tauri stack confirm** — still open, decided at Phase 02 (D7/D8).

**Blockers:** None.

---
*Phase: 01-spine, Plan: 01 — Spine adapter*
*Completed: 2026-06-02*
