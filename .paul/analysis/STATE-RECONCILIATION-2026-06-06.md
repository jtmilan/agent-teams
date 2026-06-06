---
title: STATE ↔ ROADMAP track reconciliation — phases-10-15 slate vs BridgeSwarm parity
basis: ground-truthed against origin/main @ 09fdf59 (v0.5.0), merged-PR log #66–#117, both .paul/STATE.md and .paul/ROADMAP.md on main
author-session: 525396bc (wizard/UX session) — reconciliation pass
created: 2026-06-06
status: ANALYSIS — does NOT edit STATE.md/ROADMAP.md (parallel-owned, sibling session hot; see §7)
---

> **Local note.** This is an untracked analysis doc on the stale `wip/preset-wizard-checkpoint`
> checkout. It is the single coherent ledger reconciling the two roadmap-bookkeeping tracks; it
> contains the exact STATE.md patch (§6) for whoever owns the canonical doc to apply via a PR off
> real `origin/main`. It deliberately does **not** modify STATE.md or ROADMAP.md (§7).

# TL;DR — the incoherence in one line

**Two roadmap docs on main are each half-right, and neither sees both tracks.** The code on main
is fully coherent (every feature below is present + green); only the *decision ledgers* disagree.

| Doc | Last writer | Has | Missing |
|---|---|---|---|
| **`.paul/STATE.md`** | BridgeSwarm STATE-unify **#114** (06-06) | D1–D48 + **D56–D60** (BridgeSwarm write-side) | **D49–D55** (phases-10-15 + grid) — *0 occurrences in the file*; also blind to #115/#116/#117 + v0.5.0 |
| **`.paul/ROADMAP.md`** | autonomous /goal **#100** (06-05) | full **D48–D54** phases-08-15 v3 ledger | **D56–D60**, v0.5.0; says Phase 14 "PLAN-only default-NO" + Phase 12 "security-gated" + "nothing past v0.4.1 shipped" — all since overtaken |

Root cause: two sibling sessions each updated **one** of the two docs and neither cross-updated
the other. STATE.md advanced on the BridgeSwarm track and rewrote from a base that predated #75/#103
— **commit `10bf257` (merged as #114) is the exact commit that dropped D49–D55** (confirmed via
`git log -S`: D49 was added by #75 `5275e6f` and D55 by #103 `dc52fda`; both were removed by
`10bf257`). ROADMAP.md captured phases-10-15 cleanly but was never touched again after the
BridgeSwarm write-side or the v0.5.0 release landed.

# 1. Ground-truth anchors (verified, not from self-reports)

- `origin/main` HEAD = **`09fdf59`** = Merge #117 = **v0.5.0** (tag `v0.5.0` exists; `7c929d8` release bump).
- `f4046ef` (the phases-10-15 build base) **IS an ancestor** of `09fdf59` → that work survived.
- Crates on main: `core/{state-adapter, supervisor, mcp, daemon, task, ringbuf, memory, roles, hooks}` + `agent-teams-mcp/src/{main.rs, memory.rs, task.rs, phase_b.rs}`. → Phase 10 (`core/memory`), item5 (`core/roles`), D48 fan-in (`daemon`/`task`/`ringbuf`), task-write (`task.rs`) **all present**.
- `agent_teams_developer_guide` prompt present in `agent-teams-mcp/src/main.rs` (Phase 13).
- `memory-notes` feature wired in `scripts/build-mcp-sidecar.sh` + Cargo (the enablement bundle flip, D60).
- Decision numbers present in `STATE.md`: D1–D48, **then D56–D60** (D49–D55 absent). ROADMAP.md has D48–D54.

# 2. The two tracks, mapped

**Track A — phases-10-15 slate** (`PHASES-10-15-SLATE.md`; autonomous /goal session, 06-05). Built the
*read-side* stores + designed the gated phases.

**Track B — BridgeSwarm parity** (`bridgeswarm/…`; parallel session, 06-06). Hardened + *write-enabled*
those stores and shipped v0.5.0. Uses its own numbering: items 1–5, slices 2a/2b/4a/4b/4c, phases
16-01/17-01/10-02/14-02/07-06.

They are **not conflicting — they are sequential layers**: Track B builds on Track A's crates.

# 3. Unified decision ledger (canonical proposal)

D1–D48 unchanged (in STATE.md already). Below = the full D48→ tail, reconciled. **RESTORE** = present
in ROADMAP but dropped from STATE; **IN STATE** = already canonical; **PROPOSE** = built but never
decisioned anywhere.

| # | Decision (one line) | Built? | PR(s) | STATE.md status |
|---|---|---|---|---|
| D48 | Parallel-lanes fan-in — 08 Sub-build 1 + 09 Tier A + ringbuf/task/fuzz, 7-crate workspace | ✅ | #68→#70 | IN STATE ✓ |
| **D49** | Phase 10 BridgeMemory: zero-dep `core/memory`, file-per-note + atomic-rename + LWW, server-minted id, links-by-id, 8 ungated tools (inert-first) | ✅ | #74 (+#77 hardening) | **RESTORE** — later *hardened* by D58, *write-enabled* by D60 |
| **D50** | Phase 11 `get_memory_graph` = read-only projection over the D49 store (owns no durable file); ungated MCP tool; Graph UI 11-03 deferred | ✅ backend | #74 | **RESTORE** |
| **D51** | Phase 12 sidecar loopback-HTTP dial = verify-before-send, gated; Bearer never sent before HMAC challenge | 📐 design | — | **RESTORE + UPDATE**: security review **LANDED #101**, verdict **`design-needs-changes-then-build`** — 2 HIGH BLOCKERs (H1 same-connection, H2 body-buffer) **block GO** → **still gated**, build only after H1/H2 folded into the PLAN + proven by tests |
| **D52** | Phase 13 `agent_teams_developer_guide` MCP prompt; native-only naming | ✅ | #74 | **RESTORE** |
| **D53** | Phase 14 persisted Task store + Tier B true-kanban; **default-NO** two-trigger + security review | 📐 design | — | **RESTORE + mark SUPERSEDED-IN-PART by D59/D60** (see §4) |
| **D54** | Phase 15 productionization backlog (Apple signing, universal build, launchd plist, reactive-429-reverses-D33) | 📐 design | — | **RESTORE** — operator-gated; launchd analysis landed #101 |
| **D55** | Drag-to-resize grid **columns** (+ row-height resize) | ✅ | #102/#103 (col) · #113 (row) | **RESTORE** |
| D56 | Pane-MCP backbone — bundled read-only stdio sidecar, injected additively (item1/16-01) | ✅ GUI-verified | #108 | IN STATE ✓ |
| D57 | Bridge verdict is a real GATE → `final.HELD.md` (item3/07-06) | ✅ | #105 | IN STATE ✓ |
| D58 | Memory WRITE surface — repo-keyed, contained by threat-model C1–C8; 2a harden (item2/10-02) | ✅ | #106 + enablement | IN STATE ✓ — *hardens the D49 store* |
| D59 | Task model = lifecycle machine + append-only `tasks-log.jsonl` SSOT + `task_*` write + per-pane scope (item4/14-02) | ✅ | #107 + enablement | IN STATE ✓ — *this is the built half of D53* |
| D60 | Agent-write enablement — agents read→WRITE shared memory+tasks (Model-A abandoned for memory+tasks, operator-authorized); bundle `--features "memory-notes task-tools"` | ✅ VP3-verified | #111 | IN STATE ✓ |
| **D61** | Typed agent roles (Coordinator/Builder/Scout/Reviewer) — `core/roles`, persona via claude `--append-system-prompt` / cursor `.cursor/rules/*.mdc`, role picker UI (item5/17-01) | ✅ | #109 | **PROPOSE** — built but **undecisioned** anywhere; `[GUI-VERIFY GATED]` |
| **D62** | Orchestrate role-wire — roles reach `orchestrate` backend-authoritatively (`Supervisor.role`, `PaneCtx` enriched from `state.sups`, not the frontend index); wizard role picker + Bridge role pills | ✅ | #115 | **PROPOSE** — not in STATE; `[GUI-VERIFY GATED]`; shipped in v0.5.0 |
| — | Preset/layout **wizard** Phase 0/1 + 2/3 (off-roadmap feature lane, no D) | ✅ | #113 + #116 | add to Current Position (shipped in v0.5.0) |
| — | 🚢 **v0.5.0 SHIPPED** — agent-write surface + roles into orchestrate + wizard role picker; tag `v0.5.0`, main `09fdf59` | ✅ | #117 | **ADD** to Current Position + Tags |

> Pre-existing decision-log gaps unrelated to this reconciliation: D13/D14 never existed (noted in the
> slate). The D49–D55 hole is the *new* regression and is the actionable item.

# 4. The overlapping "Phase 14" — resolved

- **Track A says** (D53 / ROADMAP): Phase 14 = "PLAN only, **DEFAULT-NO** behind a two-trigger gate
  (named BridgeMind user + explicit SSOT acceptance) + security review."
- **Track B did** (D59 + D60): **BUILT** the task lifecycle machine, append-only log SSOT, `task_*` MCP
  write tools, C4 atomic create, per-pane scope — bundled + VP3-verified + shipped in v0.5.0.

**Reconciliation:** the operator's BridgeSwarm-parity **locked decision** — *"pane agents get READ AND
WRITE … Model-A deliberately abandoned for memory+tasks"* — **satisfied D53's two-trigger gate** (the
BridgeMind-parity named use case + explicit SSOT acceptance), and the C1–C8 threat-model + 8-lens
adversarial pass **satisfied the security-review gate**. So **D53's "default-NO" was opened, not
violated.** The task-store *backend* is done (D59/D60); **what remains of Phase 14 is the Tier B
true-kanban UI** (the operator kanban still doesn't surface log-only agent-created tasks — D60 seam).

**Net Phase-14 status: backend DONE + shipped (D59/D60); Tier B kanban UI = the only remainder, GUI-gated.**

Analogous but the **opposite outcome: Phase 12 (D51)** — both docs call it "security-gated, design-only,"
and the sidecar-dial **security review landed (#101)** but **rendered `design-needs-changes-then-build`**:
2 HIGH BLOCKERs (**H1** — the identity challenge and the Bearer mutation must ride **one kept-alive TCP
connection**, else a squatter in the inter-request window receives the Bearer; **H2** — the
read-body-before-Bearer refactor must be **proven non-bypassing**) + 3 required changes, with **GO
explicitly blocked** until they are folded into the PLAN and proven by tests. So the review *informs*
the gate; it does **not** clear it — **Phase 12 remains gated** (same posture as the launchd half of
#101: analysis landed, decision still open).

# 5. Unified phase status (the coherent picture, all tracks → main @ 09fdf59 / v0.5.0)

| Phase | What | Status | Evidence |
|---|---|---|---|
| 06 / 07 | Context Router + Bridge hardening | ✅ COMPLETE | v0.4.0/0.4.1 |
| 08 Daemon | detached PTY owner | 🟡 **Sub-build 1 skeleton** (D48); SB2–4 + launchd-vs-fork open (analysis #101) | #70 |
| 09 Surfaces | diff viewer + alt-view board (Tier A) → kanban (Tier B) | 🟡 **Tier A landed** (D48), GUI-verify pending; **Tier B = Phase 14 backend now built** | #70 |
| 10 Memory store | `core/memory` + 8 note tools | ✅ **BUILT** (D49) → hardened (D58) → write-enabled (D60) | #74/#106/#111 |
| 11 Memory graph | `get_memory_graph` | 🟡 **backend BUILT** (D50); Graph UI 11-03 GUI-gated | #74 |
| 12 Sidecar dial | verify-before-send HTTP dial | 📐 **design (D51)** — security review landed #101, verdict *needs-changes-then-build* (H1/H2 HIGH BLOCKERs, GO blocked); **still gated** | #101 |
| 13 MCP prompt | `agent_teams_developer_guide` | ✅ **BUILT** (D52) | #74 |
| 14 Phase-D task store | task store + Tier B kanban | ✅ **backend BUILT + shipped** (D59/D60, opened the D53 gate); Tier B **kanban UI** remains | #107/#111 |
| 15 Productionization | signing/notarization/universal/launchd | 📐 **design (D54)** — operator credentials only | — |
| 16 Pane-MCP backbone | inject sidecar per pane | ✅ **BUILT + GUI-verified** (D56) | #108 |
| 17 Typed roles | roles + orchestrate wire | ✅ **BUILT** (D61/D62 proposed); GUI-verify of role behavior pending | #109/#115 |

**Releases:** v0.4.0 (Context Router) · v0.4.1 (Phase-B HTTP) · **v0.5.0 (current — agent-write + roles + wizard).**

# 6. Exact STATE.md patch (for the canonical-doc owner, via a PR off real main)

1. **Re-insert decision rows D49–D55** into the `## Decisions` table between D48 and D56 (text above /
   verbatim from ROADMAP.md §"Milestone v3" + the slate §2). Annotate D53 "**SUPERSEDED-IN-PART by
   D59/D60**" and D51 "**security review landed #101 — verdict needs-changes-then-build (H1/H2 BLOCKERs), still gated**".
2. **Add D61 + D62** (typed roles #109; orchestrate role-wire #115) — proposed numbers, ratify on insert.
3. **Update Current Position / Loop Position / Tags:** main → `09fdf59`; add **🚢 v0.5.0 SHIPPED**
   (#117) + the wizard (#113/#116) + role-wire (#115); current loop note should read through #117, not #111.
4. **Reconcile ROADMAP.md Milestone v3** the other direction: append D56–D60 (+D61/D62), flip Phase 14
   to "backend built (D59/D60), Tier B UI remains," Phase 12 to "security review landed (#101) —
   verdict needs-changes-then-build, still gated," and replace "nothing past v0.4.1 shipped" with "v0.5.0 shipped."

# 7. What this pass did NOT do (and why)

- **Did not edit `STATE.md` or `ROADMAP.md`.** Both are canonical docs on `origin/main`, which is
  **parallel-session-owned and hot** (the sibling cut v0.5.0 and merged #116 within hours). Editing
  here is inert (stale branch) and a blind PR risks collision ([[shared-main-collision-lesson]]).
  §6 is the patch spec for whoever owns the canonical doc.
- **Did not reassign D-numbers unilaterally** — D61/D62 are proposals to ratify.
- **This checkout is on stale `wip/preset-wizard-checkpoint @ 4bd3e18`** — must be reset off `09fdf59`
  before any build work.

# 8. Correction to my own earlier overview this session

The "where we are" summary I gave earlier (built on the 06-05 handoffs) was stale on three counts now
corrected here: (1) **v0.5.0 shipped** (not "nothing past v0.4.1"); (2) the GUI-verify gate is
**partially cleared** — #108 backbone GUI-verified, #111 enablement VP3-passed — though Tier A
board/diff + roles/role-wire (#105/#109/#115, `[GUI-VERIFY GATED]`) still need a hands-on pass; (3)
**Phase 14 task-write is built + shipped**, not design-only.

---
*Reconciliation by session 525396bc, 2026-06-06. Anchored on origin/main `09fdf59` + merged-PR log #66–#117.*
