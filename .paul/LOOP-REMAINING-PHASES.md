# Autonomous Build Loop — Remaining-Phases Ledger

Durable state for the `/loop` driving the agent-codeable remainder of phases 07/08/09/11/14/16.
Survives compaction/restart. Updated every firing. **Loop ends when CODEABLE QUEUE is empty** →
hard-stop at the operator-gate wall (no fake closes).

Integration branch: `feat/phases-waveA` (Wave A+B landed, green). Started: 2026-06-25.

## CODEABLE QUEUE (loop works these, in order)

| # | Lane | Status | Branch | Notes |
|---|------|--------|--------|-------|
| 1 | **L2 / 08-T4** — DaemonSups + Supervisor ByteRing swap + AppState.sups migration | ✅ DONE → **PR #233** (stacked on #232) | `feat/08-t4-sups-migration` | `cargo test --workspace` 297 pass/0 fail; app check clean (default+delegate-live). 1 implementer + 12-lens panel (22 findings, 10 HIGH/MED) + fixer (all addressed). Kept PaneBuffer delta substrate (no read_output_delta regression); whole-window snapshot via ByteRing::recent; 28 AppState.sups sites migrated, no external behavior change. **Operator-owed: AC-1 survive-Cmd+Q (needs Sub-build 3) + live PTY GUI smoke.** |
| 2 | **DOCS** — 09-Tier-A-SUMMARY + 14-01-SUMMARY | ✅ DONE (`54a0b8e`, in PR #232) | feat/phases-waveA | 09 Tier-A landed-state + 14 Phase-D summaries written. |
| 3 | **08-T9 daemon-bundle** — stage `agent-teams-daemon` into the app bundle (bundled-but-inert) so the packaged AC-1..6 GUI-verify is RUNNABLE | ✅ DONE → on `feat/08-t9-daemon-bundle`, **PR owed** (main thread opens it) | `feat/08-t9-daemon-bundle` | Mirrors the `agent-teams-mcp` staging pattern: `agent-teams-daemon` added to `tauri.conf` `externalBin` + new `scripts/build-daemon-sidecar.sh` (release build → committed `binaries/agent-teams-daemon-aarch64-apple-darwin`, 776K). **Inertness preserved:** decoupled `install-app.sh`'s LaunchAgent gate from mere binary-PRESENCE (the old `-x` test would auto-register the moment the binary shipped) — registration now also requires explicit opt-in `AGENT_TEAMS_DAEMON_LAUNCHAGENT=1`; default installs skip. No app spawn of the daemon (only the `DaemonSups` library type is referenced); no `allow_mutations` flip; no-flag run fail-loud-exits 1. Gates: `cargo build -p agent-teams-daemon --release` + `cargo check --workspace` + `tauri.conf.json` parses + `bash -n` all green. **Operator-owed: the packaged 08-T9 AC-1..6 GUI-verify is now runnable (`<App>.app/Contents/MacOS/agent-teams-daemon --dev`).** |

## 🏁 LOOP COMPLETE (2026-06-25)
**CODEABLE QUEUE EMPTY — loop stopped at the operator-gate wall.** All agent-codeable remaining work landed across **PR #232** (Wave A+B → main) + **PR #233** (08-T4 → #232, stacked). Everything below is human-gated (GUI-verify / security review / decision / credential / multi-week) — no agent can clear it. See the OPERATOR-GATE WALL section.

## 📄 UNBLOCK-ARTIFACTS PASS (2026-06-25, post-loop) → PR #234
Operator asked to "land the remaining phases"; the loop can't (all human-gated), so instead authored the agent-producible review/design INPUTS that make the *security* gates fast to clear. Workflow `wf_d6b77c0a-db2` (8 agents: author → adversarial citation-verify → revise). NO source touched — gate inputs only. Branch `docs/unblock-security-artifacts` → **PR #234** (NOT merged; human red line).
- **`08-SECURITY-REVIEW-subbuild3-role-inversion.md`** — rebuilt lost /tmp report, post-08-T4 grounded. **CONDITIONAL GO**, 4 blockers: (2.1) concurrent listener + write-timeout + bounded queue, (1.1) per-request `allow_mutations` read, (write-path) lift `normalize_input`+split-submit into `agent_teams_core` and gate daemon `SendInput`, (3.1) A1-launchd-only/no-A2-fallback. **NEW finding:** 08-T4 `handle_write_to_pane` (core/daemon/src/handlers.rs) writes RAW — bypasses the app's normalize+split hardening.
- **`12-02-SECURITY-REREVIEW.md`** — audited revised 12-01-PLAN vs the 5 required changes (H1/H2/H3/H4 + HMAC-SSOT) → **GO / design-sound-build-can-proceed.** All CLOSED; AC-9 (dynamic-squat) + AC-10 (no-Bearer-mutation-401) present; HMAC key pinned to 32 hex-decoded bytes + KAT'd. **Operator may type `security-approved` to unblock Phase 12 Tasks 2-4.**
- **`08-04-SUBBUILD3-HARDENED-DESIGN.md`** — ground-truths + supersedes the 08-03 draft (55 citations, 0 bad), bakes must-fixes in as design constraints. Build target once 08-T5/T6/T7 gate clears.
- Adversarial verify caught + corrected a stale `acquire_listener is still todo!()` claim (both A1/A2 implemented per 08-T2).

**Operator next:** (1) merge PR #234; (2) Phase 12 — type `security-approved` (re-review is GO) → unblocks the gated dial/listener build; (3) 08-T5/T6/T7 — the gate doc is now CONDITIONAL GO with 4 itemized blockers; closing them in the task spec (as ACs+tests) clears the build.

## ITERATION LOG
- **Firing 1 (2026-06-25):** ledger created. Launched 08-T4 build workflow (implement → adversarial panel → fix → gate) on `feat/08-t4-sups-migration`. Awaiting completion.
- **Firing 2 (2026-06-25):** 08-T4 workflow completed GREEN (implement `ba552bb` + fix `88a8f18`; `cargo test --workspace` 297 pass/0 fail; 10 HIGH/MED review findings fixed). Pushed `feat/phases-waveA` + `feat/08-t4-sups-migration`; opened **PR #232** (Wave A+B → main) + **PR #233** (08-T4 → #232). Next codeable lane = DOCS.
- **Firing 3 (2026-06-25, post-loop add):** **08-T9 daemon-bundle** — the last blocker for the packaged 08-T9 GUI-verify (operator-gate wall) was "daemon binary bundled first," which IS agent-codeable. Built on `feat/08-t9-daemon-bundle` (off `origin/main`): added `agent-teams-daemon` to `tauri.conf` `externalBin`, authored `scripts/build-daemon-sidecar.sh` (mirror of `build-mcp-sidecar.sh`, no features), committed the 776K `binaries/agent-teams-daemon-aarch64-apple-darwin` prebuilt, and DECOUPLED `install-app.sh`'s LaunchAgent gate from binary-presence (added `AGENT_TEAMS_DAEMON_LAUNCHAGENT=1` opt-in) so bundling does NOT auto-register the socket-activation plist. Production stays inert (no auto-run, no LaunchAgent, no `allow_mutations` flip). Gates green. PR owed (main thread). The 08-T9 packaged AC-1..6 GUI-verify is now operator-runnable.

## OPERATOR-GATE WALL (the loop CANNOT clear these — itemized for the human; final report repeats this)

### Operator GUI-verify (hands-on in the packaged Tauri app)
- **11** — open graph overlay with ≥2 notes; confirm nodes + edges (solid=link, dashed=suggested). ← closest to closing a phase.
- **14-T1** — confirm agent-created cards surface in Backlog + lifecycle chips update ≤2s.
- **09-T1** — toggle board; ≥3 panes land in correct columns + auto-move on state change.
- **07-T4** — two-wave live Bridge gate (≥2 code panes + 1 QE on disjoint files + a same-region conflict).
- **08-T9** — packaged AC-1..6 (detached-PTY survives Cmd+Q, no double-spawn, idle-shutdown). 08-T4 ✅ + daemon binary now BUNDLED (`feat/08-t9-daemon-bundle`, bundled-but-inert) → **GUI-verify is now RUNNABLE.** Install via `scripts/install-app.sh` (signs + de-quarantines the new externalBin), then exercise the developer escape hatch `"<App>.app/Contents/MacOS/agent-teams-daemon" --dev` (A2 self-bind). NB: live AC-1 detached-PTY survival still depends on Q4 spawn/PTY-ownership-transfer (deferred) — the bundle unblocks the harness/launch posture verify, not the full role-inversion.

### Security-review-gated (owed human review before build)
- **08-T5/T6/T7** — socket role-inversion (Finding 1.1) + per-conn threads/write-timeout (Finding 2.1) + re-attach (depends T5). `.paul/phases/08-daemon/08-SECURITY-REVIEW-daemon-socket.md`.
- **Phase 12** — sidecar dial: review #101 = `design-needs-changes` (H1/H2 HIGH blockers).

### Operator decision / credential
- **16-T1** — arm the production app (prod mcp-config + flywheel-verify smoke). Autonomous-merge security surface.
- **Phase 15** — productionization signing/notarize/universal/auto-update — Apple credentials.

### Multi-week / don't-build-yet
- **16-T4** — depth>1 delegation recursion (per-feature security gates). XL.
- **14-T5** — MCP task-mutation tools — demand-gated; build only if a named user requires it.

### Pending human action
- Review + merge `feat/phases-waveA` PR (Wave A+B) and the `feat/08-t4-sups-migration` PR (when loop opens it). Human-merge-only red line.
