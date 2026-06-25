# Agent Teams — ROADMAP

Derived from PRD §11 (pains → phases) + post-spike decomposition. The whole product sequences onto **one state-adapter spine**.

## Milestone v0.1 — MVP (kills pain #1: blocked-state blindness)

| Phase | Name | Delivers | Status |
|---|---|---|---|
| **00** | Spike | spike-gate: is cursor blocked-state reliably detectable? → **PASSED** (hook-driven; B1 overturned) | ✅ Complete (`SUMMARY.md`) |
| **01** | **Spine** | cross-harness **state adapter** — per-workspace hooks (claude+cursor) → state-writer → file-watcher → normalized `{state, waiting_reason, needs_human}` + ranking. The hard 80%; stack-agnostic; headless-provable. | ✅ **Complete** 2026-06-02 (1/1 plan; 8 tests; AC-6 live) |
| **02** | Supervisor + Queue | PTY supervisor + worktree (02-01) · Tauri shell + xterm (02-02) · ranked Queue + modal + ⌘⇧J (02-03) · live-verify + grid/preset/per-tile/cleanup (02-04). | ✅ **Complete** 2026-06-02 — live-verified (claude TUI renders); PR #47 |

**Progress:** milestone v0.1 — ✅ **100% COMPLETE** (Spike ✅, Spine ✅, Supervisor+Queue ✅). MVP shipped; PR #47 merged. Next = v1 (HUD / scheduler / voice) when desired.

**v0.1 done =** ≥3 concurrent pinned sessions, isolated worktrees, blocked-state surfaces <2s in one ranked queue across claude+cursor.

## Milestone v1 — BridgeMind UX ✅ COMPLETE

| Phase | Name | Delivers | Status |
|---|---|---|---|
| **03** | Workspaces + Browser/Capture | named **Workspaces** grouping PTY panes (two-section sidebar, create-N + Name, add-agent harness picker, group close, dormant reopen, click-to-focus) · right-side **Browser** iframe (localhost preview, tabs/recents, open-in-OS) · region **Capture** → Preview markup · ⇉ Broadcast (sync-input) | ✅ **Complete** 2026-06-02 (2/2 plans + verify-fixes; live-verified); branch `feat/agent-teams-workspaces-browser` |
| **04** | **Team Orchestration** | **04-01** worktree scoping (git-root + sparse-checkout, kills full-repo bloat) + faster create · **04-02** persistent/resumable sessions (`claude --resume` on reopen) · **04-03** **agent-to-agent orchestrator** (talk to one bridge → synthesizes + dispatches per-pane tasks to claude/cursor; broadcast is the dumb primitive, this is the smart layer) | ✅ **Complete** 2026-06-03 (3/3 plans; core 17 + app 5 tests; mechanics proven headless) — **merged to main (PR #4)**. Follow-up: **04-04 cursor resume** (per-pane harness persistence + reopen safety net → cursor↔claude resume parity, GUI-verified; PR #11/#12, main `611fa9a`; D31–D32). |
| **05** | HUD / Scheduler / Voice | **05-01** menubar HUD + notifications · **05-02** BYO Scheduler — **proactive admission cap** (D33) · **05-03** BridgeVoice (speak top-of-queue reply + inject) | ✅ **Complete** 2026-06-03 (3/3) — 05-01 HUD ✅ (PR #5); 05-02 Scheduler ✅ (PR #20, D33); **05-03 Voice ✅** (PR #24, D35; GUI-verified — audible speak + inject). 05-02/05-03 APPLY'd via 6-pane Bridge runs. |

**Progress:** milestone v1 — ✅ **100% COMPLETE** (Phase 03 ✅; 04 ✅ PR #4; 05 ✅ 3/3 — HUD + Scheduler + Voice). 🚢 **v0.2.0 SHIPPED** (`.paul/RELEASE-v0.2-SUMMARY.md`).

## Phase 07 — Bridge hardening (quality, cross-cutting)

| Plan | Delivers | Status |
|---|---|---|
| **07-01** | Ground-truth the Bridge fan-in synthesizer — stop `bridge_synthesize` laundering stale/false pane self-reports (manifest + git-truth/STALE-stamp + authoritative test + VERIFIED/CLAIMED/CONTRADICTED prompt + structured report). D39. | ✅ **Complete** (PR #31) — 7-agent investigation (`.paul/analysis/bridge-synthesis-improvements.md`) + adversarial review; GUI-verified by canary run. DEFERRED: P0-B run-scoped worktrees, P1 two-wave integration (infeasible as drafted). |
| **07-02** | Bridge **auto-synthesis** — monitor dispatched agents (`bridge_ready` + `pollBridgeReady`), auto-fire fan-in ONCE when reports complete (`## BOUNDARIES` sentinel) + size-stable; Auto toggle, retry cap, stuck-timeout. D40. | ✅ **Complete** (PR #33) — adversarial review caught 4 real bugs (double-fire + 3) pre-merge. |
| **07-03** | **Fresh-from-main worktrees** — `freshen_worktree` at spawn (reset reused worktree base → current main, identity triple preserved); `fresh_from_main` flag default FALSE → **INERT**. D41. | ✅ **Complete** (PR #50; `07-03-SUMMARY.md` backfilled v0.4) — landed inert; opt-in Bridge wiring (AC-5) + UI toggle DEFERRED. |
| **07-04** | **Two-wave Bridge integration** — `Wave{Code,Verify}`; Wave-1 panes commit owned files; `bridge_assemble_integration` real 3-way `git merge-tree` fold; conflicts skip-not-overwrite. **Inert by default** (`localStorage at_bridge_twowave`). D42. | ✅ **Complete** (PR #57) — rebased onto main (caught + fixed the `wave`-field composition break); flip-ON needs a live GUI verify. |
| **07-05** | Claude-synthesis **kill-timeout** — both headless `claude -p` synth calls time-boxed 120s (`run_capture_cmd`, separate stdout/stderr temp files). D43. | ✅ **Complete** (PR #47) — 4 deterministic unit tests. |

**Phase 07 = ✅ 5/5 plans COMPLETE** (07-01..05 all landed + summarized). **Reopened tails (2026-06-25, `feat/phases-waveA`):** 07-T3 two-wave commit-timing race fix + 07-T1 guarded opt-in `fresh_from_main` LANDED; **07-T4 operator two-wave live GUI gate STILL OPEN** (never exercised since v0.4) → phase not truly closeable until that gate runs.

## Milestone v2 — Protocol + surfaces (Phase 06 ✅ COMPLETE)

| Phase | Name | Delivers | Status |
|---|---|---|---|
| **06** | MCP / Context Router | read-only MCP sidecar (adapter-as-resource) → live-registry liveness → **Phase B** mutations (Unix socket + peer-cred + opt-in loopback HTTP + Keychain) → **Context Router** (orchestrate/broadcast/handoff as MCP tools) | ✅ **COMPLETE (3/3)** — Phase A sidecar ✅ (PR #22) + scaffold ✅ (PR #25); **06-01 SSOT rewrite + live-registry writer ✅ GUI-verified** (D37, PR #42); **06-02 Phase B socket+euid mutation seam ✅** (D38, PR #53 — euid-gated `team_send_input`/`team_focus_workspace`; opt-in loopback HTTP + Keychain DEFERRED to its own security-gated phase); **06-03 Context Router ✅** (D44, the v2 headline, PR #58 — `team_orchestrate`/`team_broadcast`/`team_handoff` over the gated socket, preview-then-dispatch; **live MCP-client end-to-end test PASSED**; router-fix `cb999a3` registered the Phase-B tools). |

**Progress:** milestone v2 — Phase 06 ✅ COMPLETE (3/3); Phase 07 ✅ COMPLETE (5/5). 🚢 **v0.4.0 SHIPPED** (Context Router `team_*` surface — 06-02 socket + 06-03 MCP tools; mutations OFF). 🚢 **v0.4.1 SHIPPED** — **Phase B loopback-HTTP + Bearer transport** (PRD §14 Phase B's HTTP half; opt-in, `http_enabled`+`allow_mutations` both default OFF; 3 security lenses passed; merged from reviewed draft PR #62 → `dc5620c`). `.paul/RELEASE-v0.4.1-SUMMARY.md`. **Operator-authorized design PLANs (not built):** Phase 08 detached daemon (pain #3/B5, `.paul/phases/08-daemon/08-01-PLAN.md`); Phase 09 v2 surfaces — kanban + editor, **PRD §12 cut OVERRIDDEN by operator** (`.paul/phases/09-surfaces/09-01-PLAN.md`, Task-model prerequisite). Remaining v2: Phase B sidecar HTTP dial + Keychain (deferred); execute Phase 08/09 PLANs **(now partially landed — see Milestone v3)**. Operator-only: Apple signing, reactive-429.

## Milestone v3 — BridgeMind fold (daemon durability + memory + surfaces)

The PRD §15 GO-NARROW fold: native Context Router hardening, a headless memory layer, durable-daemon PTYs, and opt-in surfaces — kept disciplined (most parity items stay CUT/gated).

| Phase | Name | Delivers | Status |
|---|---|---|---|
| **08** | Detached daemon | daemon owns the PTYs; GUI = thin re-attaching client (cross-restart durability, pain #3/B5) | 🟡 **Sub-builds 1–3 LANDED, gated-OFF** (D45/D48) — `core/daemon` + `core/ringbuf` on main; `acquire_listener` is now a REAL launchd-socket-activation FFI (08-T2, not `todo!()`). **Sub-build 2** (08-T4 sups+ByteRing migration, PR #233) **+ Sub-build 3** (socket role-inversion server + streaming/reattach, MF-A..G closed; slices 1-3, PR #238/#247) MERGED — **daemon binary NOT bundled (gated-OFF), no LaunchAgent**. **Owed (operator):** Q4 spawn/PTY-ownership-transfer (AC-1 production wiring — its own sub-build) + 08-T9 packaged AC-1..6 GUI-verify + throwaway live-verify before arming. `08-SUBBUILD3-SUMMARY.md`. |
| **09** | v2 surfaces | read-only diff viewer + alt-view board (Tier A) → true-kanban over a Task model (Tier B) | 🟡 **Tier A LANDED** (D48) — diff viewer + state-machine alt-view board + `core/task` crate on main; **needs operator Tauri GUI-verify** (can't drive headless). Tier B → Phase 14 (gated). |
| **10** | BridgeMemory note store (Mem-1) | `core/memory` per-note + atomic-rename + LWW store + 8 ungated MCP note tools (pain #3) | ✅ **BUILT** (D49, PR #74) — inert-first (`--features memory-notes`); 12 tests; on main `f4046ef`. |
| **11** | Memory graph (Mem-2) | `get_memory_graph` projection + graph alt-view | 🟡 **Backend BUILT** (D50, 11-02) — `build_graph` + ungated MCP tool on main; **Graph UI (11-03) deferred** (GUI-verify gate). |
| **12** | Phase-B sidecar dial | verify-before-send HTTP dial + Keychain | ✅ **BUILT + CLOSED** (D51, PR #236) — re-review folded H1/H2 → GO (`12-02`); Tasks 2-4 SHIPPED (H1 single-`TcpStream` + H2 body-buffer-before-Bearer + squatter AC-2/AC-9/AC-10, 0-HIGH panel) → **§7 three-lens merge-gate sign-off GO** (`12-03`, 0 CRITICAL/HIGH, 20 blockers green). Opt-in (`http_enabled` default OFF); UDS path byte-unchanged. Keychain (Task 5) DEFERRED under D47 (c3 signing). `12-01-SUMMARY.md`. |
| **13** | MCP dev-guide prompt | `agent_teams_developer_guide` + native-only naming | ✅ **BUILT** (D52, PR #74) — closes the `prompts/list` gap; on main. |
| **14** | Phase D — Task/Agent store + true-kanban | persisted store + Tier B kanban | ✅ **backend BUILT + shipped** (D59/D60, PR #107/#111, v0.5.0) — the BridgeSwarm-parity locked decision + C1–C8 review **opened D53's two-trigger + security gate** (default-NO opened, not violated); task lifecycle machine + append-only `tasks-log.jsonl` SSOT + `task_*` write tools live. **Tier B true-kanban UI remains** (operator kanban still doesn't surface log-only agent-created tasks). Supersedes 09 Tier B. |
| **15** | Productionization | signing/notarization, universal build, launchd install, signed auto-update | 📐 **PLAN only** (D54) — **operator-gated** (Apple credentials; reactive-429 reverses D33). |
| **16** | Autonomous workers (`team_delegate`) | one verb + one controller on the Bridge round-trip: a parent agent delegates to invisible PTY workers → fan-in → one line back. depth-1, UDS-only, triple-gated default-off | 🟡 **Spine LANDED, GATED** (D63, PR #124) — `SocketRequest::Delegate` + `socket_delegate` gated handler (`delegate_precheck` unit-tested) + `team_delegate` dialer + detached fast-ack (no listener wedge). **Default build refuses `DELEGATE_UNAVAILABLE`**; live spawn body = untested scaffold behind default-OFF `delegate-live` feature. **SECURITY-REVIEW-GATED** (P1, `prototype/autonomous-workers/REVIEW-REQUEST.md`) before the flag flips. Plan: `.paul/phases/16-autonomous-workers/`. |

**Progress:** v3 — **BUILT + on main (green):** Phase 10 (memory store, D49) · Phase 11-02 (graph backend, D50) · Phase 13 (MCP prompt, D52) · **Phase 14 task-store backend** (D59/D60 — opened the D53 gate; Tier B kanban UI remains) · **Phase 16 autonomous-workers controller** (spine D63 PR #124 → controller UNIFY'd via #144 + P0/P1 delegate UX via #145/#146; live spawn still behind default-OFF `delegate-live`, P1 security-review-gated). **Partial-landed, runtime-UNVERIFIED:** Phase 08 Sub-build 1 + Phase 09 Tier A (D48 fan-in). **Still gated / design-only:** 15 (operator credentials, D54). **NOW BUILT (2026-06-25 PM):** Phase 12 dial CLOSED (Tasks 2-4, §7 GO, PR #236) + Phase 08 Sub-builds 2+3 LANDED gated-OFF (PR #233/#238/#247) — see the reconcile line below. **🚢 v0.5.0 → v0.6.4 SHIPPED** — agent-write surface (D56–D60) + typed roles into orchestrate + preset/layout wizard (v0.5.0); then dead-pane detection + harness chips (v0.6.0), intelligent Bridge orchestration (D66, v0.6.1), codex (v0.6.2/6.3) + commandcode (D69/D70, v0.6.4) harnesses + agent-teams MCP injection + worktree-aware exclude fix. Detail: `.paul/phases/{10..15}/*-PLAN.md` + SUMMARYs, slate `PHASES-10-15-SLATE.md`, fan-in `PARALLEL-LANES-SUMMARY.md`, decisions D48–D70 in STATE (**D49–D55 restored** — dropped by #114). The contended typed-roles ledger entry (PR #109/#115, proposed D61/D62 in #121) stays DEFERRED — D61 is already Queue-rail motion on main; renumber on a future reconcile.

**Wave A+B delta (2026-06-25, `feat/phases-waveA` → ✅ MERGED PR #232/#233 — `.paul/REMAINING-PHASES-WAVEAB-SUMMARY.md`):** **08** Sub-build 2 partial — real `acquire_listener` FFI + idle-tick driver LANDED (sups/ByteRing migration L2 deferred to own PR); **09** Tier B consolidated into 14 (no new 09 code); **11** `memory_graph` Tauri cmd + graph-overlay UI (11-03) LANDED → closeable on operator GUI-verify (most-closed); **14** Tier-B kanban CRUD + NEW `core/agent` persona crate LANDED → GUI-verify owed, MCP-mutation (14-T5) demand-gated; **16** 16-T2 socket panic-boundary + 16-T3 delegations-digest-UX LANDED (arm 16-T1 + recursion 16-T4 = operator/multi-week). Gates green (cargo workspace + app 252 + vitest 192). STILL GATED unchanged: 12, 15, plus the operator GUI/security tails above.

**Security-gate build (2026-06-25 PM — this session, ALL MERGED to main):** cleared the two security gates with per-slice adversarial-panel review. **Phase 12 dial CLOSED** — unblock artifacts (#234) → re-review GO (`12-02`) → built Tasks 2-4 (H1/H2 + squatter AC-2/9/10) → §7 sign-off GO (`12-03`) → UNIFY → **PR #236**. **Phase 08 Sub-build 3 BUILT (gated-OFF)** across 3 reviewable slices — MF-E write-path lift to `agent_teams_core` (#238) + accept-loop server (MF-A/C/F) + streaming/reattach (§4 push-from-PTY-reader + MF-B bounded queues + Attach/Detach multiplex), re-landed via **#247** after #240/#243 hit the stale-base trap (`08-SUBBUILD3-SUMMARY.md`). Panels caught + fixed the `install-app.sh` socket-collision + the AC-6 cross-connection-key bug. **Apps rebuilt v0.9.0** (prod + dev, gated-OFF daemon, launch clean). UNIFY docs `#249`. **NOTE — concurrent sibling work on main:** the `core/flywheel` + `harness` dep-light extraction (#237, #239-#248) landed in parallel; this ROADMAP does NOT reconcile their flywheel-stage ledger. **Owed (operator):** arm Sub-build 3 (08-T9 GUI-verify + live-verify) · Q4 spawn/PTY-ownership · 16-T1 arm · Phase 15 Apple creds.

## Later milestones (not v0.1 — hold the line)

| Milestone | Theme | Highlights (all reuse the adapter) |
|---|---|---|
| **v1** | Ambient + admission | HUD menubar/notifications · BYO Scheduler (pain #4, 429 admission) · multi-pane view · **BridgeVoice-style voice** (speak the answer to top-of-queue) |
| **v2** | Protocol + surfaces | **BridgeMCP-style MCP layer** = Context Router (broadcast/handoff/relay; adapter-as-MCP-resource) · kanban board view · in-window editor |

**Discipline (PRD §12):** most v1/v2 items are *parity* (Vibeyard/Vibe Kanban already do them) — the ranked Queue + Cursor support is the pitch. Voice is the one worth pulling earliest (it amplifies the "an agent needs you" loop). Don't adopt the full BridgeMind surface day one = rebuilding Vibeyard and losing the wedge.

## Phase dependencies

```
00 Spike ✅ ──▶ 01 Spine ✅ ──▶ 02 Supervisor+Queue ✅ ──▶ [v0.1 MVP ✅] ──▶ 03 Workspaces+Browser ✅ ──▶ 04+ HUD/Scheduler/Voice ──▶ v2
                  (adapter)        (B5 + Tauri here)                              [v1 BridgeMind UX]
```
Phase 01 (adapter) is independent of B5/Tauri — those bite at Phase 02. v1 (Phase 03+) is UX riding the same adapter.
