# Deep Review 2026-07-02 — 11-Lens Findings + Execution Plan

11 parallel read-only reviewers (UI-visual, UI-interaction, a11y, security, perf, Rust-correctness, lifecycle, tests/CI, product/docs, FE-architecture, harness/MCP) against `origin/main bd290f3`. ~151 verified findings. This plan executes the recommended fixes as two independent PRs off origin/main, plus an explicit deferred list.

## Vehicles

- **PR-FE** `feat/deep-review-frontend` (worktree `~/agent-teams-deepdive-fe`): app/src only — main.js, styles.css, index.html, sidecars, visual tests.
- **PR-BE** `feat/deep-review-backend` (worktree `~/agent-teams-deepdive`): Rust (app/src-tauri, core/*, agent-teams-mcp), CI, docs.

Both additive/non-breaking; frontend renders new gate fields only when present so PRs merge in any order. Human merges only.

## Workstream A — UI visual (PR-FE, styles.css + index.html)

1. index.html:18 pre-paint skin allowlist += `liquid-glass` (kills flash-of-Nothing).
2. LG pane-head glass: retarget dead `#terminal.grid .pane-head` → `.tile` (+ keep `.grid` for safety).
3. `.tbtn-primary:hover` hardcoded `#FFFFFF` → token-derived (atelier white-on-white kill).
4. Define `--fw-bold: 700` in `:root` (5 broken bold sites).
5. `#active-label::before` permanently-lit live tick: key off real state (JS toggle in F2 batch).
6. `#placeholder::before` retheme resets stale absolute/mask props from base rule.
7. LG modal-scrim blur list += `#delegations` (incl. fallback lists).
8. Launcher mask → paint dot-grid on `::before` layer instead of masking container.
9. Delete dead ID rules (#close-btn/#browser-btn/#speak-btn/#delegations-btn/#history-btn/#diff-btn/#new-btn/#dg-list) + orphan selectors (.ws-add, .ws-rename-btn, .dg-section-toggle, .dg-final, .q-dot, .metric--muted/unit, .dg-result-run/when).
10. De-dupe LG tick-glow rules; extend `overlay-in` to all modal wrappers; dot-grid literals `#2A2A2A` → tokens.
11. A11y markup: role="dialog"/aria-modal/aria-labelledby on #modal/#bridge/#speak; `role="status"` on #toast; `role="alert"` on #f-error/#br-error/#dl-error/#fw-error/#sp-error; aria-labels on glyph-only controls in static HTML; remove inert `#br-loop-schedule`.
12. LG contrast: raise `--muted`/`--disabled` lightness for AA over translucent fills.

## Workstream B — UI interaction + a11y JS + dead code (PR-FE, main.js; single-owner batches)

Batch 1 (correctness + dead code):
1. `dispatchBridge` in-flight latch at entry (double-click double-dispatch).
2. Extract `sendDeferredPrompt(id, prompt)` helper (admitPending + spawnPane): route through `sendTaskSubmit`, `.catch` → noteDeadPanes, named delay const.
3. Replace `window.confirm`/`window.prompt` (force-respawn 3094, loop edit 8758) with two-click arm pattern (wry no-op trap).
4. `openDiff` generation token (stale-reply pane mixing).
5. `admitPending` orphan branches: adopt into recovery workspace instead of invisible zombie `ensureSession`.
6. Dead-pane typing short-circuit in `term.onData` + one-shot hint.
7. `setSchedMax` rollback localStorage on backend reject.
8. Escape chain += #delegate/#flywheel/#history/#loops; Bridge Escape routes through cancel handler (token bump).
9. `.catch` parity: resize_pty (592), single-pane Shift+Enter (537).
10. `onWsMenuKey` stopPropagation.
11. Delete dead code: legacy grid-resize subsystem (~200 lines: buildHandles/positionHandles/startColResize/startRowResize/resetPair/resetRowPair + gridFr persistence), `openModal`, `setArrangement`/`updateArrangeSeg`.
12. Wire orphan `kanban-core.js` into main.js (delete inline duplicates — tests currently exercise non-shipping code).
13. `#active-label` `.no-session` toggle (pairs with A5).
14. Hoist LS_KEYS const map; reuse BRIDGE_PLAN_TTL at 4809; reuse fmtCost at 7961/8146.
15. Bridge manifest write: stop `.catch(() => {})` — await + fail loudly or fall back to bridgePaneIds (pairs with lifecycle 9).
16. Two-wave manual-path guard: synthesizeResults checks bridgeVerifyPending → dispatch verify or confirm skip.
17. Non-dead send_input errors not counted as successful dispatch (5983).

Batch 2 (a11y JS + extractions):
1. Kanban board cards: tabIndex/role/Enter-Space activation + keyboard column move.
2. Browser tabs → real buttons w/ role=tab, aria-selected, labeled close.
3. Shared modal focus trap + focus-restore-on-close (all dialogs).
4. Chip pickers: aria-pressed everywhere `.active` toggles; differentiate active vs hover style (CSS in A).
5. Pane-head status ticks: aria-label/title on state change (mirror ws-dot fix).
6. Context menus: ContextMenu-key/Shift+F10 open, focus-first-item, arrow nav.
7. Remaining glyph-only buttons created in JS get aria-labels.
8. Bridge dock PRD path → button; aria-live polite on #bc-thread.
9. Extract `board-core.js` ("BOARD PURE" block, inject workspaces dep) + vitest.
10. Extract `skin-core.js` (SKINS/isValidSkin/resolve precedence) + vitest.

Batch 3 (tests): visual baselines extended to all 6 skins; `fonts.ready` + double-rAF instead of waitForTimeout(400); vitest green.

## Workstream C — Rust app crate (PR-BE, lib.rs single-owner)

1. Async conversions (repo's own "(async) unless typing-order" policy): run_now, start/stop_dictation, transcribe, list_mcp_tasks, delegate_gate_status, read_text_file, memory_graph.
2. `send_input`: keep typing-order writes sync; move claude first-write 250ms prime + `\r`-tail settle sleeps off the main thread behind a per-pane write serializer (ordering preserved). If serializer risks regression, minimum: payload-scaled settle path made async-safe; document residual.
3. `list_mcp_tasks` + loop/delegate histories + scheduler_tick: `(mtime,len)`-keyed parse caches (watch.rs TailEntry pattern).
4. `dead_pane_ids`: snapshot under lock, try_wait off-lock.
5. `open_external`/`reveal_path`: `.spawn()` not `.status()`; validate `^https?://` or allow-listed path (security L4-1).
6. Mutex poison recovery: `unwrap_or_else(PoisonError::into_inner)` for AppState mutexes (~40 sites, mechanical).
7. `loops.json` lock around read-modify-write pairs.
8. Gate hardening: `loop_iteration` fresh-read `allow_mutations` refusal (closes triple→double gate collapse).
9. Extract pure `gate_socket_request(...)` + table test pinning every deny code per op; fix fake `context_router_ops...` test to route the ops.
10. Extract pure ancestry-walk over injected parent-fn + unit tests (hit/miss/cycle/hop-cap); cache ppid lookups per connection.
11. MCP socket serial accept loop → per-connection bounded thread (fleet-wide starvation fix).
12. Missing worker reports: synthetic "no report (killed/died)" doc per manifest id in both fan-in paths.
13. `gc_stale_integrations`: exempt worktrees referenced by un-shipped run integration.json.
14. Delegate worker pgid persisted in worktree registry line + killed (start-time-checked) in startup sweep + ExitRequested hook.
15. `read_text_file` containment: additionally require known repo/worktree root or App-Support base.
16. `transcribe` path `./` prefix guard.
17. Settings RMW: `#[serde(flatten)] extra` map on McpConfig (stop deleting unknown keys) — lives in core/mcp, coordinate with R2.
18. `delegate_gate_status` extended: flywheel_apply/ship + loop_autonomy fields (frontend renders when present).
19. Wrap-task parity: JS `## CHANGED` subshell phrasing ported to the no-subshell two-step (FE side edits buildTask; BE confirms template match) — single shared wording.

## Workstream D — core crates + sidecar (PR-BE, R2)

1. flywheel/apply.rs: char-boundary-safe PR-title truncate; real `base_vs_main` stamp (fetch + rev-list count) replacing fabricated "fresh"; push-ok-but-PR-fail no longer records clean pass.
2. flywheel/gitwt.rs: genuine-reuse worktree → reset --hard + clean -fd + checkout -B (or run-namespaced ids).
3. flywheel/runctx.rs: wire `sweep_manifest` at run start; worker log files 0600.
4. flywheel/flywheel.rs: `env_remove("GH_TOKEN")` on gh invocations.
5. daemon: SIGTERM handler → kill_all; cold-start sweep (load worktree+live registries, start-time-checked kill, cleanup); registries temp+rename; audit log 0600; handle_close in-flight spawn anchor fix (ok("closed") lie); spawn.rs role → coordinator sidecar selection.
6. supervisor: kill then reap (no zombies); `--approve-mcps` gated on !is_worker; cline per-pane home swept on close + startup.
7. state-adapter: real-folder (non-worktree) injection → skip or back up user files first; cross-crate test parse_latest_line covers every Harness::all() wire.
8. core/task: store writes temp+rename; sidecar task_transition flock around fold-validate-append.
9. core/mcp: McpConfig serde(flatten) extra (with C17).
10. agent-teams-mcp: send_input gate texts name `send_input_enabled`; stale phase-b "not wired" comments rewritten.
11. HarnessDescriptor: `state_blind` capability bit (FE badge later; BE lands the bit + wire).

## Workstream E — CI + tests + docs (PR-BE, DT)

1. ci.yml: app-crate job via `scripts/test-app-crate.sh` (cache model), clippy `-D warnings` + fmt --check jobs.
2. bridge-tests.json += core/agent, core/collision-radar.
3. Daemon coordinator-parity `#[ignore = "coordinator parity owed"]` pin test.
4. Split-submit matrix test iterates Harness::all().
5. README rewrite to v0.9.0 reality (harness list, artifact, features, whisper-model fetch step); tauri beforeBuildCommand → fetch-whisper-model.sh.
6. mcp-config.sample.json regenerated with all ~16 gates + doc strings.
7. app/README: harness list, shipped hotkey, dev-isolated.sh pointer.
8. Stale comments: delegate-live rationale (app Cargo.toml), flywheel crate TODO checklist, opencode report-only downgrade branch removal, occupied_slots + list_harness_models comments, PRD §15 dated delta (Phase 14 shipped).
9. phase05_02 smoke: keep, but add happy-dom DOM test anchoring dispatch write-protocol (grep-test hardening).

## Deferred (explicit, not in these PRs)

| Item | Why deferred |
|---|---|
| Daemon coordinator peer-pid gate parity | Security-review-owed, own PR (docs/REVIEW-FOLLOWUP-daemon-gate.md); daemon default-inert. E3 pins it red-by-design. |
| codex/opencode agent-teams MCP injection | Needs live harness CLI verify (memory lesson: smoke flags before building). False comments fixed now; injection follow-up. |
| Worker-argv `--` separator | Known-deferred; needs per-CLI verify that `--` is supported. |
| ps→sysctl ancestry rewrite | Gate-critical path; caching lands now, syscall rewrite with the parity PR. |
| Live.json two-writer merge-on-write | daemon-spawn gated off; temp+rename lands now, owner-merge design with daemon PR. |
| L4 real-webview E2E | Heavy (WebdriverIO + Tauri plugin), unchanged from #270. |
| Flywheel modal copy driven by gate status | Lands with FE gate-strip work only if C18 merges first; otherwise follow-up. |

## Acceptance

- PR-FE: vitest green (incl. new kanban-core wiring, board-core, skin-core), Playwright 6-skin baselines green locally, no behavior change outside listed fixes.
- PR-BE: `cargo test --workspace` + `scripts/test-app-crate.sh` + `cargo check --features delegate-live` green; new gate/ancestry/table tests green; clippy/fmt green (new CI jobs).
- Both: additive; deferred list documented; GUI-verify owed items called out in PR bodies.
