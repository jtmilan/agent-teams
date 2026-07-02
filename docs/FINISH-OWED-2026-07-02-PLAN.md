# Finish-Owed 2026-07-02 — Plan (from 10-lens triage of main c54bb7a)

10 Opus triage/verify lenses produced the authoritative open/done/obsolete ledger. This plan ships the **safe-now** subset as two PRs; live-verify-owed + operator-owned items stay documented-deferred.

## SHIP — Backend PR (`feat/finish-owed-backend`, worktree `~/agent-teams-owed-be`)

**Headline security (safe-now, default-inert):**
1. **Daemon coordinator-gate parity** — lift `coordinator_gate` + `resolve_role_from_ancestry` (pure) into `core/roles`; make `roles` a hard dep of `core/daemon`; port `socket_peer_pid`/`parent_pid` into `server.rs`; insert fail-closed `FORBIDDEN` for mutating ops (SendInput/Spawn/Close) before the op match; `#[ignore]` red-by-design parity test + shared `roles` unit tests. App `lib.rs` re-points its two copies to `roles::` (= gate_decision/ancestry dedup). Daemon stays default-inert (LaunchAgent off). [Agent A: roles+daemon · Me: lib.rs re-point]

**Atomicity cluster (lens 6/7 — torn-read → fail-closed spurious refusal; app-side live-today):**
2. `mcp-config.json` RMW writers ×3 (`mcp_http_set_enabled`, `set_send_input_enabled`, `delegate_set_autonomy`) → temp+rename. [Me, lib.rs]
3. `socket_synthesize` `final.md` write → temp+rename (now concurrently reachable via #271 threaded accept loop). [Me, lib.rs]
4. App-side `live_registry_write` → temp+rename (was still bare `fs::write` — #271 only did the daemon side). [Me, lib.rs] (owner_pid two-writer merge DEFERRED — armed-only.)

**Security robustness (lens 7):**
5. `reveal_path` → mirror `open_external` validation (reject leading-`-`, require existing path/http(s)). [Me, lib.rs]
6. Serialize `trusted-repos.txt` mutations (trust append vs untrust rewrite race) under a lock. [Me, lib.rs]

**Correctness/robustness (lens 3/8):**
7. Worker-argv: leading-dash **rejection** in `RunContext::spawn_worker` + `supports_end_of_options(Harness)->bool` SSOT (all-false) [Agent B: flywheel/harness]; remove the app path's unconditional blind `cmd.arg("--")` [Me, lib.rs]. (`--`-flip per harness = live-verify-owed.)
8. `ps`→`sysctl(KERN_PROC_PID)` `parent_pid` drop-in + hand-rolled `kinfo_proc` + self-ppid smoke test. Fail-closed. [Me, lib.rs]
9. `core/agent`: enforce `MAX_AGENTS` cap in `create_agent` + unique temp filename in `write_agent_atomic`. [Agent B]

**Test/CI (lens 9):**
10. CI: add `cargo check -p agent-teams-daemon --features daemon-spawn` + `cargo check -p agent-teams-mcp --features phase-b-mutations` (security code never compiled in CI today). [Me, ci.yml]
11. `trust_repo_cmd` → extract pure `validate_trust_repo_path` + unit test. [Me, lib.rs]
12. Gate table exhaustiveness: assert `every_op().len()` ties to SocketRequest variant count (or exhaustive match). [Me, lib.rs]

**Comment fixes (lens 2/8):** codex "gets MCP" false comments (supervisor lib.rs:1066, state-adapter inject.rs:281); stale `create_agent` "not registered" doc. [Agent B]

## SHIP — Frontend PR (`feat/finish-owed-frontend`, worktree `~/agent-teams-owed-fe`) [Agent C]
13. `flywheelPhaseCopy(gate)` gate-driven `#fw-phase` copy (still static/wrong) — extract `flywheel-gate-core.js` + vitest (5 branches). Wire in `refreshFlywheelGate`.
14. Settings modal happy-dom render test (trusted-repos list/empty-state/aria) + extract the two-click `trustedAddPending` decision to a pure helper + unit test.
15. eslint frontend CI job (`no-undef`/`no-unused-vars` min); `package.json` lint script.

## DEFER (documented)
- **codex/opencode MCP injection** — OpenCode inject (fail-soft) buildable, Codex `-c mcp_servers` HARD-fails on reject → both need live-CLI smoke. Live-verify-owed.
- **Worker-argv `--` flip per harness** — needs per-CLI `--` behavior smoke. Live-verify-owed.
- **live.json owner_pid two-writer merge** — armed-only (daemon-spawn off); app-atomic (item 4) closes the live gap.
- **Daemon LaunchAgent opt-in flip** — operator-owned (PTY-transfer security review Q4).
- **state_blind FE badge** — needs a backend payload field (descriptor bit exists); cross-PR coupling → next round.
- **L4 real-webview E2E** — heavy, unchanged.
- **Tier-3 LOW defense-in-depth** (socket 0600 umask, Supervisor::spawn id/model re-validate, delta double-copy, parse_orchestration serde bind) — low value, batch later.
- **`.paul/STATE.md`** — entirely obsolete (predates flywheel/delegate/deep-review arc); not sourcing work from it.

## Acceptance
BE: `cargo test --workspace` + `test-app-crate.sh` + `--features delegate-live` + new daemon-spawn/phase-b-mutations checks green; clippy+fmt clean. FE: vitest green (+ new tests); visual 6/6.
