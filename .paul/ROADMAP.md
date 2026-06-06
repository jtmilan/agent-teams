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

**Phase 07 = ✅ 5/5 COMPLETE** (07-01..05 all landed + summarized).

## Milestone v2 — Protocol + surfaces (Phase 06 ✅ COMPLETE)

| Phase | Name | Delivers | Status |
|---|---|---|---|
| **06** | MCP / Context Router | read-only MCP sidecar (adapter-as-resource) → live-registry liveness → **Phase B** mutations (Unix socket + peer-cred + opt-in loopback HTTP + Keychain) → **Context Router** (orchestrate/broadcast/handoff as MCP tools) | ✅ **COMPLETE (3/3)** — Phase A sidecar ✅ (PR #22) + scaffold ✅ (PR #25); **06-01 SSOT rewrite + live-registry writer ✅ GUI-verified** (D37, PR #42); **06-02 Phase B socket+euid mutation seam ✅** (D38, PR #53 — euid-gated `team_send_input`/`team_focus_workspace`; opt-in loopback HTTP + Keychain DEFERRED to its own security-gated phase); **06-03 Context Router ✅** (D44, the v2 headline, PR #58 — `team_orchestrate`/`team_broadcast`/`team_handoff` over the gated socket, preview-then-dispatch; **live MCP-client end-to-end test PASSED**; router-fix `cb999a3` registered the Phase-B tools). |

**Progress:** milestone v2 — Phase 06 ✅ COMPLETE (3/3); Phase 07 ✅ COMPLETE (5/5). 🚢 **v0.4.0 SHIPPED** (Context Router `team_*` surface — 06-02 socket + 06-03 MCP tools; mutations OFF). 🚢 **v0.4.1 SHIPPED** — **Phase B loopback-HTTP + Bearer transport** (PRD §14 Phase B's HTTP half; opt-in, `http_enabled`+`allow_mutations` both default OFF; 3 security lenses passed; merged from reviewed draft PR #62 → `dc5620c`). `.paul/RELEASE-v0.4.1-SUMMARY.md`. **Operator-authorized design PLANs (not built):** Phase 08 detached daemon (pain #3/B5, `.paul/phases/08-daemon/08-01-PLAN.md`); Phase 09 v2 surfaces — kanban + editor, **PRD §12 cut OVERRIDDEN by operator** (`.paul/phases/09-surfaces/09-01-PLAN.md`, Task-model prerequisite). Remaining v2: Phase B sidecar HTTP dial + Keychain (deferred); execute Phase 08/09 PLANs **(now partially landed — see Milestone v3)**. Operator-only: Apple signing, reactive-429.

## Milestone v3 — BridgeMind fold (daemon durability + memory + surfaces)

The PRD §15 GO-NARROW fold: native Context Router hardening, a headless memory layer, durable-daemon PTYs, and opt-in surfaces — kept disciplined (most parity items stay CUT/gated).

| Phase | Name | Delivers | Status |
|---|---|---|---|
| **08** | Detached daemon | daemon owns the PTYs; GUI = thin re-attaching client (cross-restart durability, pain #3/B5) | 🟡 **Sub-build 1 LANDED** (D48) — `core/daemon` launch-agnostic skeleton + `core/ringbuf` substrate on main `f4046ef`; RUNTIME-UNVERIFIED. `LaunchMechanism::acquire_listener`=`todo!()` (launchd-vs-fork checkpoint D45 open). Sub-builds 2–4 (PTY migration → survive-quit) remain (~3–4.5wk). |
| **09** | v2 surfaces | read-only diff viewer + alt-view board (Tier A) → true-kanban over a Task model (Tier B) | 🟡 **Tier A LANDED** (D48) — diff viewer + state-machine alt-view board + `core/task` crate on main; **needs operator Tauri GUI-verify** (can't drive headless). Tier B → Phase 14 (gated). |
| **10** | BridgeMemory note store (Mem-1) | `core/memory` per-note + atomic-rename + LWW store + 8 ungated MCP note tools (pain #3) | ✅ **BUILT** (D49, PR #74) — inert-first (`--features memory-notes`); 12 tests; on main `f4046ef`. |
| **11** | Memory graph (Mem-2) | `get_memory_graph` projection + graph alt-view | 🟡 **Backend BUILT** (D50, 11-02) — `build_graph` + ungated MCP tool on main; **Graph UI (11-03) deferred** (GUI-verify gate). |
| **12** | Phase-B sidecar dial | verify-before-send HTTP dial + Keychain | 📐 **design (D51)** — **security review LANDED (#101) — verdict `design-needs-changes-then-build`** (H1 single-conn + H2 body-buffer HIGH BLOCKERs, GO explicitly blocked); the review informs the gate but does NOT clear it → **STILL GATED** (build only after H1/H2 folded into the PLAN + proven by tests). |
| **13** | MCP dev-guide prompt | `agent_teams_developer_guide` + native-only naming | ✅ **BUILT** (D52, PR #74) — closes the `prompts/list` gap; on main. |
| **14** | Phase D — Task/Agent store + true-kanban | persisted store + Tier B kanban | ✅ **backend BUILT + shipped** (D59/D60, PR #107/#111, v0.5.0) — the BridgeSwarm-parity locked decision + C1–C8 review **opened D53's two-trigger + security gate** (default-NO opened, not violated); task lifecycle machine + append-only `tasks-log.jsonl` SSOT + `task_*` write tools live. **Tier B true-kanban UI remains** (operator kanban still doesn't surface log-only agent-created tasks). Supersedes 09 Tier B. |
| **15** | Productionization | signing/notarization, universal build, launchd install, signed auto-update | 📐 **PLAN only** (D54) — **operator-gated** (Apple credentials; reactive-429 reverses D33). |

**Progress:** v3 — **BUILT + on main (green):** Phase 10 (memory store, D49) · Phase 11-02 (graph backend, D50) · Phase 13 (MCP prompt, D52) · **Phase 14 task-store backend** (D59/D60 — opened the D53 gate; Tier B kanban UI remains). **Partial-landed, runtime-UNVERIFIED:** Phase 08 Sub-build 1 + Phase 09 Tier A (D48 fan-in). **Still gated:** 12 (security review LANDED #101 — verdict `design-needs-changes-then-build`, H1/H2 BLOCKERs, STILL GATED), 15 (operator credentials, D54). **🚢 v0.5.0 SHIPPED (#117, main `09fdf59`, tag `v0.5.0`)** — agent-write surface (D56–D60) + typed roles wired into orchestrate (D61/D62) + preset/layout wizard (#113/#116); Tier A board/diff + roles/role-wire remain `[GUI-VERIFY GATED]`. Detail: `.paul/phases/{10..15}/*-PLAN.md` + SUMMARYs, slate `PHASES-10-15-SLATE.md`, fan-in `PARALLEL-LANES-SUMMARY.md`, two-track reconciliation `.paul/analysis/STATE-RECONCILIATION-2026-06-06.md`, decisions D48–D62 in STATE.

### BridgeSwarm parity track (write-side — landed into v0.5.0)

The parallel BridgeSwarm-parity effort hardened + **write-enabled** the v3 read-side stores and shipped them. It uses its own item/phase numbering (items 1–5, phases 16-01/17-01/10-02/14-02/07-06); the decisions below are the new tail of the unified ledger (D56–D62), continuing the STATE Decisions table.

| Phase / item | Name | Delivers | Status |
|---|---|---|---|
| **16-01** (item1) | Pane-MCP backbone | bundled read-only stdio sidecar injected ADDITIVELY per pane (Claude `--mcp-config` / Cursor `.cursor/mcp.json`); agents READ the shared ranked queue | ✅ **BUILT + GUI-verified** (D56, PR #108) |
| **07-06** (item3) | Bridge verdict = real GATE | failing authoritative test / `[CONTRADICTED]` pane blocks a clean `final.md` → `final.HELD.md`; `## SECURITY REVIEW` rule; `IntegrationResult.pass` | ✅ **BUILT** (D57, PR #105) |
| **10-02** (item2) | Memory WRITE surface | shared repo-keyed store, ungated-but-CONTAINED (threat-model C1–C8); 2a harden = `valid_note_id` allowlist + byte/count caps + provenance; *hardens the D49 store* | ✅ **BUILT** (D58, PR #106 + enablement) |
| **14-02** (item4) | Task model | lifecycle machine + append-only `tasks-log.jsonl` SSOT + `task_*` MCP write + per-pane scope; the append-only log is the agent-writable concurrency-safe channel; *this is the built half of D53* | ✅ **BUILT** (D59, PR #107 + enablement) |
| **enablement** | Agent-write ENABLEMENT | flip the bundled sidecar to `--features "memory-notes task-tools"` → agents read→WRITE shared memory+tasks (Model-A abandoned for memory+tasks, operator-authorized); C2/C4/C6/C7 + 4c scope controls; LIVE stdio probe 26/26 + 8-lens SEC review (0 blockers) + operator VP3 | ✅ **BUILT + VP3-verified** (D60, PR #111) |
| **17-01** (item5) | Typed agent roles | `core/roles` (Coordinator/Builder/Scout/Reviewer) + persona via claude `--append-system-prompt` / cursor `.cursor/rules/*.mdc` + role picker UI | ✅ **BUILT** (D61, PR #109 — *proposed number, ratify on merge*; `[GUI-VERIFY GATED]`) |
| **17-01** role-wire | Orchestrate role-wire | roles reach `orchestrate` backend-authoritatively (`Supervisor.role`, `PaneCtx` enriched from `state.sups`, not the frontend index); wizard role picker + Bridge role pills | ✅ **BUILT, shipped v0.5.0** (D62, PR #115 — *proposed number, ratify on merge*; `[GUI-VERIFY GATED]`) |

**Off-roadmap feature lane:** the **preset/layout wizard** (#113 + #116 Phase 2/3 — harness catalog + per-pane role picker + grid row-height resize) shipped in v0.5.0; no decision number.

**🚢 v0.5.0 SHIPPED (#117, main `09fdf59`, tag `v0.5.0`)** packages all of the above (agent-write surface D56–D60 + roles into orchestrate D61/D62 + the wizard). **Releases:** v0.4.0 (Context Router) · v0.4.1 (Phase-B HTTP) · **v0.5.0 (current — agent-write + roles + wizard).**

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
