# Remaining-Phases Build — Wave A + B Summary (phases 07/08/11/14/16)

**Session:** 2026-06-25 — operator asked to "complete remaining phases 7, 8, 9, 11, 14, 16" via a 20-agent fan-out. Deep-reviewed all six (14-agent review `wf_fa02bb10-f24`), then implemented the codeable tasks across collision-disjoint worktree lanes.
**Branch:** `feat/phases-waveA` (off main `7bd6f50`) — 11 lane commits + steward + L6 + lockfile. **NOT merged to main** (direct push blocked → PR owed).
**Loop:** APPLY ✓ (this doc). UNIFY = this summary + STATE/ROADMAP rows.

## Hard reality (verified, not hand-waved)
NONE of the six phases can be fully *closed* by agents — each ends in an operator-GUI-verify, a product decision, an owed security review, or Apple credentials. Of 32 remaining tasks, **13 landed via fan-out** (this wave); the rest are operator-owned. The gate status was verified from primary docs: **08 D45 RESOLVED** (daemon buildable), 11/14/16 backend gates resolved, 07/09 have open GUI tails.

## What LANDED (all gated green)

| Lane | Task | Delivered | Gate |
|---|---|---|---|
| L1 | 08-T2/T8/T1 | daemon `acquire_listener` real FFI (launchd socket-activation + dev double-fork self-bind) + idle-tick driver + spec audit | `cargo test -p agent_teams_daemon` 31 pass |
| L3 | 08-T3 | install: `install.rs` plist SSOT (+StandardErrorPath) + `install-app.sh` LaunchAgent block. **daemon externalBin DEFERRED** (binary not built — needs build-daemon.sh) | cargo build green; plist/bash lint |
| L4 | 07-T3 | Bridge two-wave commit-timing race fix — `PaneReady.committed` + `isPaneSettled` (BOUNDARIES **and** actually-committed); `bridge-settle.js` | vitest +13; cargo check |
| L4b | 07-T1 (guarded) | opt-in `fresh_from_main` toggle (**default OFF**) + uncommitted-work guard (`UNCOMMITTED_WORK` sentinel → confirm before destructive reset). Default-off = argv byte-identical | cargo check; vitest |
| L5 | 11-T1 | `memory_graph` Tauri read command (+ `agent-teams-memory` dep) | cargo check |
| L6 | 11-T2/T3/T4 | graph overlay frontend — `#view-graph`/`#graph-overlay`, `graph-core.js` ring layout (link=solid/suggested=dashed), opt-in (Queue stays default) | vitest 192; node --check |
| L7 | 14-T2 | Tier B true-kanban — `kanban-core.js` + 5 CRUD commands over `core/task`; AC7 `deny_unknown_fields` guard; fixed a pre-existing broken `DelegateRunRecord` test | cargo test -p task 21; vitest |
| L8 | 14-T4 | `core/agent` persona crate (NEW, sibling-of-state_root, wipe-survival) + `create_agent`/`list_agents` | cargo test -p agent-teams-agent 20 |
| L10 | 16-T2 | socket-listener panic-boundary (`catch_unwind` on `serve_socket_conn` — a handler panic no longer kills the listener) | cargo check default + delegate-live |
| L11 | 16-T3 | delegations digest UX — completion routes to a Delegations panel card, NOT typed into the parent pane's PTY input | cargo check delegate-live; vitest |
| L9 | steward | registered the 8 new commands in `generate_handler![]` + `core/agent` dep; deferred daemon externalBin | — |

**Integration gates (whole branch):** `cargo check` default + `--features delegate-live` green · `cargo test --workspace` clean · app crate **241 + 6 + 5 pass, 0 fail** · **vitest 192 pass**.

## What was DEFERRED / still gated (NOT in this wave)
- **L2 / 08-T4** (DaemonSups + Supervisor ByteRing swap + AppState.sups migration) — **deferred to its own PR**: it rewires PTY ownership, its AC-1 (harness survives Cmd+Q) is headless-unverifiable, and bundling a half-verifiable architectural change would jeopardize this branch.
- **08-T5/T6/T7/T9** — socket role-inversion (owed security review, `08-SECURITY-REVIEW`), re-attach (depends on T5), packaged-app AC-1..6 GUI gate.
- **07-T4** two-wave live GUI gate · **09-T1** Tier A GUI-verify · **11 / 14-T1** rendered-result GUI-verify · **14-T5** MCP mutation (demand-gated, don't build speculatively).
- **16-T1** production-arm (operator) · **16-T4** depth>1 recursion (XL, per-feature security gates).

## Phase status after this wave
- **07** — race-fix + guarded fresh landed; **open:** operator two-wave GUI gate (07-T4).
- **08** — daemon pure modules (FFI listener + idle-tick) + install plist landed; **open:** L2 sups migration, socket role-inversion (review), packaged GUI gate.
- **09** — no new code (Tier B consolidated into 14); **open:** Tier A GUI-verify.
- **11** — command + UI landed → **closeable on operator visual eyeball** (most-closed of the six).
- **14** — kanban CRUD + agent crate landed; **open:** GUI-verify; MCP mutation demand-gated.
- **16** — panic-boundary + delegations-UX landed; **open:** arm (operator) + recursion (multi-week).

## Provenance
Deep review: `wf_fa02bb10-f24`. Wave A impl: `wf_913ed8d0-14b` (9 worktree-isolated lanes → `agent-teams/wA-*` branches, folded sequentially; same-anchor lib.rs conflicts resolved keep-both). Wave B L6: in-place agent. Steward + fold + gates: orchestrator (main session).

## Post-verification fixes (dev GUI smoke, 2026-06-25)
Rebuilt the isolated **"Agent Teams Dev"** app (`install-app.sh --testing`, release + delegate-live, bundle `com.jeffrymilan.agentteams.dev`, prod untouched) from `feat/08-t4-sups-migration` so the operator could exercise the new surfaces. Two real defects found + fixed (commit `0053a36`, in PR #233):
- **Kanban drag did nothing** — the Tier-B cards (14-T2) used native HTML5 `draggable`/`dragstart`/`drop`, which WKWebView intercepts (the same reason the pane-drag is pointer-based, main.js ~L313). Ported to the mouse-tracked pattern: one delegated `mousedown` on `#board-overlay`, 6px click/drag threshold, release over a column; `onBoardDrop` → `boardMove(id, sourceCol, targetCol, isMcp, overCardEl)`; all native dnd removed from the 3 card renderers + columns; `user-select` guard during drag.
- **Checkbox tick off-center** — `:checked::after` was absolute-positioned (`left:4px top:1px`) → top-left. Now `display:grid; place-content:center` + opacity-toggled tick (box 16px, top-aligned to the label's first line).
- **Graph seeded** — 3 connected dev notes (Agent Teams · Bridge · Flywheel) written to the live dev memory dir (`agent-teams-dev-memory/repo_af63a24c860189fe/`, repo_key = `repo_key_for("/")`); `build_graph` verified → 3 nodes / 6 link edges. Survives the state-root startup wipe (sibling of state_root).

Gates: vitest **192 pass**, `node --check` clean. **Still operator-owed (GUI eyeball):** the live drag feel + checkbox render + graph nodes — confirm in the rebuilt dev app before merging #232/#233.

*Recorded 2026-06-25.*
