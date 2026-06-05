# PHASES 10–15 — SLATE (sequencing doc)

> **Scope.** A sequencing/meta doc over the five just-authored DESIGN-ONLY plans
> (Phase 10–14) + a thin operator-gated Phase-15 productionization BACKLOG note.
> It writes no production code and ratifies no decision — the per-phase plans carry
> their own `checkpoint:decision` (D49–D53). This doc orders them, audits the spine,
> checks the decision numbers, and records why Phase 15 is a backlog not a plan.

---

## 0. REALITY HEADER — these are design docs AHEAD of the real build queue

**Nothing past v0.4.1 has shipped.** Planning ahead ≠ ready to build.

- **What has actually landed:** v0.4.0 + v0.4.1 (Context Router + Phase-B loopback-HTTP
  transport, both gates default OFF), then the parallel-lanes fan-in (D48, origin/main
  `7c78184`) which landed **Phase 08 Sub-build 1** (`core/daemon` launch-agnostic
  skeleton, `LaunchMechanism::acquire_listener` is a `todo!()` stub), `core/ringbuf`,
  `core/task` (the Phase 09 Task-model prerequisite), and **Phase 09 Tier A** (read-only
  diff viewer + alt-view board). **Phases 08 and 09 remain IN PROGRESS** — only Sub-build 1
  / Tier A landed, and both are **runtime-UNVERIFIED**.
- **The meta-gate that overrides everything below:** the real build queue gates on the
  **operator GUI-verifying Phase 09 Tier A + Phase 08 Sub-build 1 by hand in the Tauri app**
  (board toggles, columns auto-place, diff viewer renders). **Tauri cannot be driven
  headlessly** — no agent can clear this gate. Until it clears, every order in this doc is
  **reference design order, not a build-now order.**
- **Tree precondition for ANY apply.** Local HEAD `e130e24` is **BEHIND** origin/main
  `7c78184` (D48). The foundations these plans build on — `core/task`, Phase 09 Tier A, and
  the analysis docs `sidecar-dial-threat-model.md` + `daemon-launch-spec.md` that Phases 12
  and 15 reference — exist **only on `7c78184`**. Getting the working tree to `7c78184` is a
  hard precondition before any 1x-02 APPLY sub-build.

---

## 1. SPINE CHECK — all 5 ride the ONE state-adapter spine

**Verdict: `spine_ok = true`.** Every plan rides the single state-adapter spine and the
established invariants. No plan invents a conflicting interface, a second `rank()`, or a
second SSOT. The four load-bearing invariants (PRD §14 / §15.4) and how each plan honors
them:

| Invariant | How the 5 plans hold it |
|---|---|
| **Single-source `rank()`** (`core/state-adapter/src/lib.rs:158` — the SOLE ranker; `compute_queue` is its only projection) | P10/P11 never enter `rank()` (a note store / a pure projection of it — no agent state). P13's guide only *describes* `rank()`, adds no second ranker. P14 holds `update_task.status` **INCOMPATIBLE** — status is COMPUTED at read time through `rank()`, never client-written; the Task store is human-owned `column`/`order`, status JOINED at read time. P12 touches transport only. |
| **Durable files are SIBLINGS of `state_root`** (survives the D7 startup wipe at `lib.rs:753`) | P10's store is `<state_root>/../<name>-memory/` (mirrors `agent-teams-tasks.jsonl`). P11 owns **no** durable file (pure projection). P14 builds on `tasks_path` (`core/task/src/lib.rs:96`, already sibling). P12 reads sibling token/port files. P13 adds no file. |
| **Model A — MCP notifies/routes, NEVER auto-approves** | P10/P11/P13 are read-only metadata or note surfaces — nothing to auto-approve. P14 is Model-A: cross-column drag is a no-op; the app reflects state, never sets it; D-4 mutation tools are demand-gated. P12 verifies-before-sending the Bearer — it routes a transport, no approval surface. |
| **`core` stays dep-lean** | P10 = NEW **zero-dep** `core/memory` (`serde`+`serde_json`+`std` only — no tokio/rmcp/embeddings → why search/suggest are simple heuristics). P11 adds no dep. P13: `state-adapter` stays zero-dep; prompt lands in `agent-teams-mcp` only. |

**Two pressure points (named so the verdict isn't blind — both hold):**

1. **P10 deliberately DIVERGES from `core/task`'s concurrency model — and this is sanctioned,
   not a conflict.** `core/task` is single-JSONL with a read-modify-write upsert (last
   full-file write clobbers a concurrent writer's record — fine for human-paced single-session
   kanban). P10 instead uses **file-per-note + atomic-rename + last-writer-wins** because an
   external MCP agent may write concurrently. This is the model PRD §15.4 explicitly mandates
   ("no upstream conflict model to copy; specify before coding") — there is no atomic-rename
   precedent anywhere in `core/` to mirror. **No second SSOT is created:** `find_backlinks` is
   DERIVED (scans notes' `links`), never stored on the target note. The D49 checkpoint ratifies
   exactly these no-upstream-model choices.

2. **P12 is the ONLY plan that pressures "core stays dep-lean" — and it routes the pressure to
   review rather than deciding unilaterally.** The verify-before-send dial needs HMAC-SHA256,
   which means pulling `hmac`+`sha2` into `core/mcp` (a deliberately dep-light crate). The plan
   surfaces this as an **open question** (one SSOT `hmac`+`sha2` re-exported to app+sidecar vs
   hand-roll like the existing `constant_time_eq`) and routes it to the §7 security review, not
   a unilateral merge. Spine holds; this is the watch-point for the 12-02 APPLY.

No plan introduces a conflicting interface or a competing rank/SSOT.

---

## 2. DECISION-NUMBER COLLISION CHECK

**Verdict: `decision_collision = "none"`.**

- Highest decision recorded in `.paul/STATE.md` is **D48** (the parallel-lanes fan-in).
  No D49–D53 exist anywhere in STATE.md yet.
- The five proposed decisions are **exactly** `D49(P10) D50(P11) D51(P12) D52(P13) D53(P14)`
  — sequential, all `> D48`, **no duplicate, no gap, none clashing** with the existing D1–D48.
- Each plan's internally-proposed number matches its phase (verified in-file: D49 @
  `10-01:21,43`; D50 @ `11-01:432`; D51 @ `12-01:48,406`; D52 @ `13-01:319`; D53 @ `14-01:95`).

| Phase | Decision | Records (one line) |
|---|---|---|
| 10 memory-store | **D49** | Ratify the no-upstream-model BridgeMemory design: zero-dep `core/memory`, file-per-note + atomic-rename + LWW, server-minted id, links-by-note-id, 4 ungated tools. |
| 11 memory-graph | **D50** | `get_memory_graph` is a read-only PROJECTION over the Phase-10 store (owns no durable file); ship as a third opt-in alt-view; Queue stays primary. |
| 12 sidecar-dial | **D51** | Sidecar loopback-HTTP dial = **verify-before-send**, GATED (never eager); Bearer never sent before HMAC identity challenge passes. Mints NO Keychain decision. |
| 13 mcp-prompts | **D52** | Ship the `agent_teams_developer_guide` MCP prompt (close the `prompts/list` gap); adopt native-only tool naming, compat aliases demand-gated. |
| 14 phase-d | **D53** | Record the persisted Task/Agent store + Tier B true-kanban DEFAULT-NO two-trigger + security-review gate (records the gate; does not open it). |

> Note: the *existing* STATE.md decision log has a pre-existing gap (D13/D14 are absent from
> D1–D48). That is unrelated to this slate and does not affect the "none" verdict — the
> proposed D49–D53 are clean against the actual highest recorded number (D48).

---

## 3. DEPENDENCY + SEQUENCE — recommended (reference) build order

**Recommended order: `13 → 10 → 11 → 12 → 14`** (reference design order; the §0 meta-gate
overrides it — none of this is build-now).

The discriminating constraints, in priority order:

1. **`10 → 11` is a HARD data dependency.** Non-negotiable. Phase 11's `get_memory_graph` is a
   pure projection that *reads* Phase 10's note-store API (`read_notes(state_root)`); the graph
   nodes/edges key off Phase 10's note `id` + `links` fields. 11-02 APPLY cannot start until
   the real `10-01-PLAN`'s note shape is fixed (the real plan wins over 11's inferred shape).
2. **Gated phases (12, 14) follow the ungated ones (10, 11, 13).** Gate map below.
3. **14 is strictly LAST.** It carries the heaviest gate (two unmet demand triggers + no
   security review + needs the Tier A GUI-verify) — see gate table.
4. **13 is independent, effort S, read-only, no Tauri surface → it FLOATS; lead with it.** The
   static developer-guide prompt has no data dep on 10/11/12/14 and adds no write/mutation path.
   It is the cheapest, lowest-risk item and can run alongside or ahead of the operator's 08/09
   GUI-verify pass (the operator's scheduling call, not a build-now default).

| Order | Phase | Dep | Gate | Why here |
|---|---|---|---|---|
| 1 | **13** mcp-prompts | none | **ungated** | S, read-only, independent — floats to front; lowest risk. |
| 2 | **10** memory-store | none | **ungated** | The note store; foundation for 11. Targets pain #3. |
| 3 | **11** memory-graph | **10** (note-store API) | **ungated** | Pure projection over 10; reconcile inferred note shape against real 10-01 before 11-02. |
| 4 | **12** sidecar-dial | landed `sidecar-dial-threat-model.md` (on `7c78184`) | **security-gated** | 12-02+ blocked on §7 BLOCKER sign-off (no HIGH/CRITICAL) AND the 08/09 GUI-verify gate. |
| 5 | **14** phase-d | **landed `09-02 core/task`**; **supersedes `09-03b` Tier B** | **default-NO two-trigger** | Heaviest gate; build only on operator trigger. Strictly last. |

**Dependency notes (correcting one common misstatement):**

- **14 builds ON the landed `09-02 core/task`** (sibling-of-state_root JSONL, landed via D48) and
  **EXPLICITLY SUPERSEDES `09-03b` (Tier B / true-kanban only)** — it does **NOT** supersede
  09-02. 09-02 (the persisted Task model) stays; Phase 14 adds the reads/mutations + Tier B
  kanban on top of it. (Per `14-01-PLAN.md:19,24,127`.)
- **12 builds on the landed `sidecar-dial-threat-model.md`** (Lens A/B/C/D §7 BLOCKER checklist);
  Keychain Bearer stays DEFERRED under the existing **D47** (NOT a D51 item).
- **13 is small/independent** — no data dep on any sibling phase.

**Gate summary:** 10 / 11 / 13 are **ungated** (file I/O + read-only metadata). 12 is
**security-gated** (§7 threat-model sign-off). 14 is **default-NO behind a two-trigger gate**
(named BridgeMind user + explicit operator SSOT acceptance) **plus** a security review of the
mutation surface. The operator's 08/09 hands-on Tauri GUI-verify gates the whole queue.

---

## 4. PHASE 15 — PRODUCTIONIZATION BACKLOG (operator-gated, deliberately thin)

> **This is a backlog NOTE, not a design plan, and lives as this section — NOT a new file in
> `.paul/phases/15-productionization/`.**
>
> **Why a backlog and not a phase plan:** the critical-path items here are either (a)
> **operator-only / external** — they need credentials and a paid account the assistant cannot
> obtain (Apple signing), or (b) **reverse a standing decision** that needs explicit operator
> authorization (reactive-429 reverses D33), or (c) **follow-ons to in-progress, not-yet-
> GUI-verified phases** (the daemon plist install rides Phase 08 Sub-builds that aren't runtime-
> verified). None of it is something the assistant can decompose into a buildable, decision-
> ratified arc right now. A full PLAN would be premature precision over a checklist whose gates
> are all held by the operator or the outside world.

**Checklist (each item is operator-gated; not a build-now ticket):**

- [ ] **Apple signing + notarization — OPERATOR-ONLY.** Needs the operator's **paid Apple
      Developer account** + Apple ID credentials (app-specific password / notarytool profile).
      **The assistant cannot do this** — no credentials, no account. This also unblocks the
      deferred **Keychain Bearer** (D47) and the c3 cert/TCC fix (a stable signing identity
      replaces the churning ad-hoc `codesign -s -`).
- [ ] **Universal / Intel build matrix.** Today's `.dmg` is arm64-only. A `universal2` (or a
      separate x86_64) target for Intel Macs + a build matrix. Mechanical once signing exists.
- [ ] **Daemon launchd plist install — the Phase 08 Sub-build follow-on.** Install a
      `~/Library/LaunchAgents/com.agent-teams.daemon.plist` (socket-activation primary;
      `KeepAlive` always-on escape hatch). The plist `SockPathName` must be mirrored from the
      runtime `socket_path(state_root)` at install time (same pattern as the HTTP-port sibling
      file) — `install-app.sh` computes `STATE_DIR` and sed-substitutes the absolute path before
      `launchctl bootstrap`; a non-default `AGENT_TEAMS_STATE_DIR` requires a re-install. **Point
      to `.paul/analysis/daemon-launch-spec.md`** (on `7c78184`) for the exact plist + mirror
      flow — do not reproduce it here. Gated on Phase 08 un-stubbing `LaunchMechanism::acquire_listener`
      (the launchd-vs-double-fork checkpoint) + the SB2–4 PTY-ownership migration.
- [ ] **Cross-platform port note.** Phase 08 is **macOS-first** (LaunchAgent, App-Support
      sibling, `.app` install). A Linux/systemd socket-activation unit (the A2 double-fork path is
      reasonable there) and a Windows story are explicitly out of scope until a non-mac user
      appears — recorded here so the macOS-first assumption is a deliberate, revisitable choice.
- [ ] **Reactive 429 — REVERSES D33, needs explicit operator authorization.** D33 chose a
      PROACTIVE admission cap (cap concurrent `working` agents) precisely because rate-limit
      detection is stderr-text not a hook and was never wired. Building reactive-429 (parsing
      per-harness PTY text to detect a real 429) **reverses that decision** and reopens the
      fragile-text-parsing path D33 deliberately avoided. Build only on the operator's explicit
      say-so; it is not a default.

**Not in this backlog (already tracked elsewhere):** cloud Streamable-HTTP parity is PRD §15.4
**"Never"**; the Keychain Bearer is folded above (gated on signing identity, D47).

---

## Appendix — plan index

| Phase | Plan | Decision | Gate | Depends on |
|---|---|---|---|---|
| 10 memory-store | `.paul/phases/10-memory-store/10-01-PLAN.md` | D49 | ungated | — |
| 11 memory-graph | `.paul/phases/11-memory-graph/11-01-PLAN.md` | D50 | ungated | 10 (note-store API) |
| 12 sidecar-dial | `.paul/phases/12-sidecar-dial/12-01-PLAN.md` | D51 | security-gated | `sidecar-dial-threat-model.md` |
| 13 mcp-prompts-polish | `.paul/phases/13-mcp-prompts-polish/13-01-PLAN.md` | D52 | ungated | — |
| 14 phase-d-task-store | `.paul/phases/14-phase-d-task-store/14-01-PLAN.md` | D53 | default-NO two-trigger | landed `09-02 core/task`; supersedes `09-03b` Tier B |
| 15 productionization | (this doc, §4 — backlog, no plan) | — | operator-gated | Phases 08 SB2–4 + signing |

*Drafted 2026-06-05 as a sequencing/meta pass over the five just-authored DESIGN-ONLY plans.
Verdicts: `spine_ok=true`, `decision_collision=none`. Reference design order, not a build-now
order — the operator's hands-on Tauri GUI-verify of Phase 08 SB1 + Phase 09 Tier A gates the
whole queue, and the working tree must reach origin/main `7c78184` before any APPLY.*
