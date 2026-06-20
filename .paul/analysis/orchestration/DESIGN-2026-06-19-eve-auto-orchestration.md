# Auto-Planning Orchestration for agent-teams — Design Document

**Status:** Proposed · **Repo:** `/Users/jeffrymilan/Personal/agent-teams` @ `0728ac4` · **Model floor:** Opus 4.8 @ `xhigh` for planning + adjudication; Haiku for the mechanical split
**Sources:** Vercel **eve** (filesystem-first agent framework, github.com/vercel/eve + eve.dev/docs) + **Earnest Architecture Guardrails v0.7** (esp. Section 07 — Agentic Engineering & the SDLC)
**Produced by:** 10-agent ultracode workflow `wkf7abxc7` (8 readers + design synth + adversarial review), 2026-06-19

---

## 1. Goal

Given **one** idea/goal string plus an armed repo, the Orchestrator automatically **plans a team**: it decomposes the goal into a sized set of roles, and for each pane assigns a **role + focus + model + scoped capabilities + risk-class + dependency order** — modeled on Vercel eve's "a role is a file-authored specialist = instructions + scoped tools/skills + its own model" pattern. This removes the human from the *middle* of the loop (manual role assignment, dispatch wiring, fan-in babysitting), which is the delegate-OK mechanical work, while **preserving exactly the two Section-07 human gates**: (a) requirements + acceptance-criteria at the goal, and (b) deep-review + approve/merge at the PR. The autonomous chain runs goal → plan → role-filled panes → dispatch → role-tagged fan-in (Opus@xhigh) → unforgeable verdict → **one PR**, and *hard-stops at PR-open* — auto-merge is a red line enforced outside the app.

---

## 2. eve → agent-teams mapping

| eve concept | agent-teams construct | Real code anchor |
|---|---|---|
| **Root agent** (decomposes goal, delegates) | `orchestrate_sync` — the ONE synthesizer both GUI + socket call | `app/src-tauri/src/lib.rs:1949` |
| **`defineAgent` model (required per agent)** | per-pane `WorkspaceSpec.model` → `model_args` (`--model`/`-m`); planning model `ORCH_MODEL`; adjudicator `SYNTH_ADJUDICATOR_MODEL` | `core/supervisor/src/lib.rs:273,352`; `lib.rs:1934` (`claude-haiku-4-5`); `lib.rs:3961` (`claude-opus-4-8`) |
| **Subagent `description`** (model-visible routing hint) | the planner-emitted per-pane `role` + `focus` the orchestrator routes on; `Dispatch.role` | `build_orchestration_prompt` `lib.rs:1739`; `Dispatch` `lib.rs:1663` |
| **`instructions.md`** (always-on identity) | role persona injected at spawn via `--append-system-prompt` (claude) / `.cursor/rules/agent-role.mdc` (cursor) | `core/roles/src/lib.rs:87` (`persona`), `:125` (`role_args`); `core/supervisor/src/lib.rs:652` |
| **`tools/`** (always-on execution surface) | the harness's tool surface + `worker_args` allow/deny (claude-only); MCP allow/block per role (new) | `core/supervisor/src/lib.rs:382` (`worker_args`); `core/mcp/src/lib.rs` |
| **`skills/`** (load-on-demand procedures) | per-task tailored instruction (orchestrator-written) + memory/skill pulls (`create_memory`/`search_memories`) | `delegate_wrap_task` `lib.rs:5652`; agent-teams MCP memory tools |
| **Subagent delegation `{message, outputSchema?}`** | `socket_orchestrate` dispatch=true → per-pane tailored line via `write_to_pane`; structured fan-in via report → `manifest.json` | `socket_orchestrate` `lib.rs:4974`; `write_to_pane` `lib.rs:1155` |
| **Durability (session>turn>step, park/resume)** | flywheel fold→test→verdict→PR chain; run dir + `manifest.json` as the (non-durable) step ledger | `flywheel_tail` `lib.rs:7123` |
| **HITL `needsApproval` / `ask_question`** | `team_send_input` (NEVER auto-approves); the two-step Plan→preview→Send phase machine | `setBridgePhase` `app/src/main.js:3504`; D23 preview `dispatch_plan` `lib.rs:4911` |
| **`outputSchema` structured return / fan-in** | `bridge_verdict` (deterministic) + `build_synthesis_prompt` (Opus@xhigh) + `omni-conflicts` manifest | `lib.rs:2462`, `lib.rs:3407`, `apply_conflict_escalation` `lib.rs:3733` |
| **"Identity from path, no registry"** | roles as a typed enum SSOT today (`AgentRole`); proposed role *library* extends the enum (NOT free files) | `core/roles/src/lib.rs:21` |
| **Terminal action = PR open, never merge** | `flywheel_push_and_pr` (explicit refspec, `--base main`, never force/merge) | `lib.rs:6144` |

**The single most important gap eve surfaces:** roles are emitted at *plan* time and injected at *spawn* time, but the **fan-in drops the role entirely** (`pane_contributors` `lib.rs:3508` builds only `(id, "harness / model")`; `PaneTruth` `lib.rs:2080` is role-blind). eve's `description` + `outputSchema` discipline tells us the fan-in must be role-aware.

---

## 3. The Team Planner

A **new upstream step** that turns `goal → {roles[]}` *before* the existing Haiku split. eve's lesson: emit a **role descriptor per specialist**, four scoped axes (model, instructions, tools, skills) plus a routing `description`.

### 3.1 Role descriptor schema

One record per planned pane (emitted as JSON by the planner, stored in the run dir, surfaced to the UI):

```jsonc
{
  "name": "implementer",            // path/enum-derived identity (eve: "identity from path")
  "mission": "Implement ONLY scoped files to satisfy the failing tests",  // → persona seed
  "focus": "auth/session refresh path",   // narrow, goal-derived; pins the pane (honored, never idled)
  "model": "claude-opus-4-8",       // per-pane model pin; planner assigns Opus to high-stakes roles
  "effort": "high",                 // claude --effort low|medium|high|xhigh|max (NO "ultracode")
  "capabilities": { "tools": {"allow": ["edit","bash(cargo test:*)"]}, "skills": ["repo-conventions"] },
  "guardrail_tags": ["cqs","yagni","rule-of-three","boy-scout","names-reveal-intent"],
  "risk_class": "delegate-ok",      // delegate-ok | human-design
  "depends_on": ["spec-tests"],     // dependency order → maps to Wave (code vs verify)
  "owns": ["src/auth/**"]           // file-ownership globs → Dispatch.owns (de-risks the fold)
}
```

`mission` (pane-facing behavior) and `focus`/`description` (orchestrator-facing routing) are kept **distinct**, exactly as eve splits subagent `description` vs `instructions.md`.

### 3.2 Role library (starter set)

Maps onto the existing `AgentRole` SSOT (`core/roles/src/lib.rs:21`: Coordinator/Builder/Scout/Reviewer/Tester) and *extends* it. Each has a one-line mission + an inclusion rule the planner applies:

| Role | Model/effort | Mission | Planner includes when… |
|---|---|---|---|
| **Scout** (recon) | sonnet/medium | Map repo conventions + risks; **no code** | goal touches unfamiliar/large surface; default-on for non-trivial goals |
| **Coordinator** (decompose) | opus/high | Decompose into non-overlapping file lanes; unblock; **no production code** | ≥3 builders or cross-cutting goal |
| **Spec/Tests-First** (Tester) | opus/high | Write goal/contract-level tests = the spec (RED); does **not** define the gate | **ALWAYS** (mandatory; §3 / Section-07 tests-as-spec) |
| **Implementer** (Builder) | opus or sonnet/high | Implement ONLY its scoped files to satisfy tests | one per disjoint file lane the Coordinator carves |
| **Reviewer/Adversary** | opus/xhigh | Check correctness/security/cross-file consistency on the **diff**; push style → linter | always for any code-producing run |
| **Performance** | sonnet/high | Profile hot paths, flag N+1 / allocs; advisory diff | goal mentions latency/throughput/scale |
| **Security** | opus/high | SAST-style review, prompt-injection + secrets surface; advisory | goal touches input handling, auth-adjacent, external I/O |
| **DB/Migration** *(human-design)* | — | Draft migration **as a proposal**, never autonomous | goal touches schema/migrations → forced `human-design` |
| **Integrator/Synthesizer** | opus/xhigh | Fan-in, conflict adjudication, consolidated artifact | implicit — IS the existing fan-in (`build_synthesis_prompt`), now role-aware |

### 3.3 How the planner sizes/picks the team

**Heuristic pre-pass (cheap, deterministic):** count of independent file lanes implied by the goal, presence of risk-class keywords (migration/auth/secrets/infra/public-API → force a `human-design` role + block), and the live pane inventory (right-size to available panes — never idle a pinned pane).

**Planning call (the upgrade):** today role-assignment is buried in the **Haiku** split prompt (`build_orchestration_prompt:1821`), which the codebase repeatedly works around as a weak link. Hoist role-planning into a **separate Opus 4.8 @ xhigh** call (reuse `SYNTH_ADJUDICATOR_MODEL`/`EFFORT` constants, `lib.rs:3961,3969`) that emits the `{roles[]}` descriptor array; keep **Haiku** for the mechanical task-splitting of approved roles into per-pane task text. This is the eve "root decomposes, then delegates" split — strong reasoning for *who's on the team*, fast/cheap for *what each line says*. Cost: one extra LLM call gated behind a deadline like `SYNTH_DEADLINE_SECS`.

**Filling the UI per-pane role fields:** auto-assign is *already* done server-side and *already* returned in `Dispatch.role` — the modal just discards it (`synthesizeBridge` `main.js:4581` renders only id+task at `:4631`). The planner's `{roles[]}` flows back into `renderBridgePaneRows` (`main.js:3685`): repaint each `.br-role-pill` and seed each `.br-focus` `dataset.role` from the returned role, in the existing **preview** phase. A human edit becomes a *pin* on re-synthesize (set `dataset.role`/value so `build_orchestration_prompt:1759` lists it as pinned/honored).

---

## 4. Guardrail enforcement

### 4.1 Injected guardrail preamble (every auto-assigned role)

Appended in `persona()` (`core/roles/src/lib.rs:87`) **after** the role-specific mandate, **before** the existing verbatim untrusted-data clause (locked by `c3_untrusted_data_clause_present_in_every_persona`):

> **EARNEST GUARDRAILS (always):** Optimize for the READER. Design for the consumer — write the call site first, expose the minimum surface, keep each unit at ONE abstraction level. Command-Query Separation: a function CHANGES state or RETURNS data, never both. Names reveal intent; use the repo's existing domain vocabulary — never invent APIs or conventions; if it isn't in the repo, don't assume it exists. Simple over easy: YAGNI, Rule of Three before you abstract, duplication is cheaper than the wrong abstraction. Stay inside your assigned file boundaries; if you find debt outside them, FILE a note — don't silently expand scope (Boy-Scout, not bulldozer). You CANNOT merge and you CANNOT define the test gate — your output is a DIFF a human will deep-review on a branch. If your change would touch a database migration/schema, secrets, auth, infrastructure, a public API, or anything crossing a service boundary, STOP and emit a REQUIRES-HUMAN-DESIGN note instead of implementing. "The AI wrote it" is never a justification — make every change explainable.

This reaches the agent via the existing wire: `role_args` (`:125`) → claude `--append-system-prompt` / cursor `.mdc`. **Harness asymmetry caveat:** codex/commandcode/opencode have *no* persistent persona channel (`append_system_prompt_args` returns `[]` for non-claude), so for those harnesses the preamble must also be **prepended into the dispatched task string** (`delegate_wrap_task` `lib.rs:5652`) or the run restricted to claude/cursor for role-fidelity-critical work. Note `do_spawn:722` already hard-rejects non-claude *workers*, so the autonomous flywheel path is claude-only today — uniform there.

### 4.2 Mandatory tests-first ordering

The **Spec/Tests-First (Tester)** role is always included and sequenced into the **code wave** ahead of or parallel to Builders, with Builders' verify-wave held by the existing two-wave commit barrier (`bridgeTwoWaveAuto` `main.js:3540`; `Wave` in `Dispatch:1669`). Tester writes/commits goal-level test *files* run by the repo's **fixed** authoritative gate (`run_authoritative_tests` `lib.rs:3058`) — agents may **not** author the gate, closing the "agents pass weak tests with weak code" trap. Flaky → `Unverified` → `Hold`, never auto-retried into Pass (`bridge_verdict:2462`).

> **ADVERSARIAL CORRECTION:** tests-first must be enforced by a **deterministic post-plan assertion** (Tester present AND no Builder wave precedes it AND test files committed before the Builder verify-wave), NOT an LLM instruction the Opus planner can quietly violate (e.g. emit a Builder whose `depends_on` omits the Tester, or whose `owns` overlaps a Builder lane). "Plausible is not correct" applies to the planner's own output — treat it as untrusted until the assertion passes.

### 4.3 Risk-class gate

> **ADVERSARIAL CORRECTION — this is mostly ALREADY BUILT.** `diff_touches_security_surface` (`lib.rs:2538`) is a pure, fail-closed, git-truth diff scanner that already force-HELDs on auth / MCP-socket / euid / secrets / process-spawn / signing / Tauri-capability surfaces, and `gate_tampered` (`lib.rs:2602`) already blocks weakened test gates. The denylist already includes `gh pr merge` / `enable-auto-merge` / `--admin` (`lib.rs:2573`) so an agent diff trying to enable auto-merge self-HELDs. **Two real gaps, not a missing mechanism:**
>
> 1. **Coverage axis mismatch.** The scanner is tuned to *this app's own* surface (Rust crates, codesign, Keychain). Section-07's match-rigor-to-risk wants **DB-migration / public-API / cross-service-boundary** detection on the **TARGET repo's** diff. Fix = add risk-class markers to the existing classifier + make its path set **repo-relative**, not write a second classifier (two drifting gates = anti-pattern).
> 2. **It runs only inside the optional, default-OFF `flywheel_remediate` loop.** So the "always-on" claim is currently false. Fix = move the classifier OUT of the remediation loop into the **unconditional ship path** (`route_synthesis:3162`) so a migration/auth diff can't reach `bridge_verdict`→Pass→PR with no human-design hold even in the non-flywheel orchestrate path.

Two enforcement points (once relocated + repo-relative):

1. **At plan time:** any role tagged `risk_class: human-design` is **blocked from autonomous dispatch** into the flywheel — routes to a human-authored path, never a Builder pane.
2. **At verdict time:** the classifier runs on the folded diff before ship; a high-risk surface yields `final.HELD.md` with a distinct `[REQUIRES-HUMAN-DESIGN]` banner (mirrors `route_synthesis:3162`), independent of `bridge_verdict`, so a green test can never auto-open a "clean" PR for a migration. Must **fail safe (over-hold)**; GitHub CODEOWNERS remains the real backstop — the in-app classifier is defense-in-depth, not the merge gate.

### 4.4 How unforgeable-verdict + branch-only + no-auto-merge satisfy Section 07

- **Unforgeable verdict** (`bridge_verdict:2462`): pure, computed *before* the LLM from authoritative test outcome + per-pane git truth (3 arms over `TestVerdict`×`PaneTruth`, no LLM input). The Opus@xhigh document is advisory narrative; it can describe but **cannot manufacture** a Pass. In-app realization of "plausible is not correct / review the diff not the prompt." Preserve the **trust boundary**: `consolidated.patch`/`artifact.json` (`emit_consolidated_artifact:6211`) are evidence records `shipped_from:"in-process-verdict"` — **never re-read** to re-derive a verdict (re-reading would make Pass forgeable). Role tags enrich the *narrative/adjudication* layer only.
- **Branch-only:** `worker_args` (`core/supervisor:382`) always `--disallowedTools Bash(git push:*)`; the fold/push is the controller's single auditable action; flywheel branches `agent-teams/bridge-integ-<run>`, `--base main`.
- **No-auto-merge (RED LINE):** the app only ever runs `gh pr create`, never `gh pr merge` (`flywheel_push_and_pr:6144`). The merge prohibition lives **outside** the app — GitHub branch protection + required CODEOWNERS review + required status checks (full suite, coverage hard-fail, SAST, CVE, mutation-test on AI-touched files).

**Role-aware fan-in (the half-built wedge, 3 concrete STRICTER-only changes):**
1. Extend `pane_contributors` (`:3508`) to `(id, harness, model, role)`; render TEAM/CONTRIBUTORS as `p2 (reviewer · claude/Opus 4.8)`.
2. Add a synthesis rule: a **Reviewer BLOCK** biases toward Hold; a **Scout** report is context not a deliverable; a **Tester** report is the contract surface — instead of today's symmetric treatment.
3. Add role attribution to `Pass1Conflict` (`:3532`) so the independent fresh-Opus adversary weights Reviewer-vs-Builder ≠ Builder-vs-Builder.

> **HARD WALL:** role tags may only make the verdict **STRICTER**, never more lenient. Open-Question #5 (role-aware `PaneTruth` marking non-writer roles "expected-clean") is **FORBIDDEN as written** — it creates a new path to Pass (a mistagged Scout's empty diff stops contradicting → run can flip Hold→Pass).

---

## 5. Less-human-in-loop boundary

| Stage | Owner | Section-07 mapping | Anchor |
|---|---|---|---|
| Write requirements + **acceptance criteria** (goal string) | **HUMAN** | "HUMAN: Define requirements" | `#br-goal` `main.js:3945` |
| **Arm the repo** (folder-trust = readiness-before-access) | **HUMAN** | "Readiness before access" | `trust_repo` `lib.rs:287` |
| Plan the team / assign roles+models+focus+capabilities | AUTONOMOUS | delegate-OK mechanical step | new planner @ `orchestrate_sync` seam `lib.rs:2017/4887` |
| Dispatch wiring (per-pane tailored task fan-out) | AUTONOMOUS | delegate-OK | `socket_orchestrate` dispatch=true `lib.rs:4974` |
| **Tests-first** authoring (HUMAN+AGENT — human set criteria, agent writes tests) | AGENT under human criteria | "HUMAN+AGENT: Tests first" | Tester role `core/roles:114` |
| Implement on isolated worktrees | AGENT | "AGENT: Implement" | `do_spawn` `lib.rs:716` |
| CI quality gates (fixed test gate, agents can't weaken) | CI | "CI: Quality gates" | `run_authoritative_tests` `lib.rs:3058` |
| Fan-in synthesis (Opus@xhigh) + deterministic verdict | AUTONOMOUS | — | `build_synthesis_prompt:3407`, `bridge_verdict:2462` |
| Branch + commit + push + **PR open** | AUTONOMOUS (**terminal**) | "agents on branches, never main" | `flywheel_push_and_pr:6144` |
| **Deep-review the DIFF** (correctness/security/fit) | **HUMAN** | "HUMAN: Deep review" | the opened PR |
| **Approve & merge** (named CODEOWNER) | **HUMAN** | "HUMAN: Approve & merge" | GitHub branch protection (external) |

The autonomous chain **terminates at PR-open** — the design's hard stop.

---

## 6. Data flow

```
HUMAN goal + acceptance criteria  ──►  [PLANNER]  (Opus 4.8 @ xhigh)
   (#br-goal, draft-persisted)            decompose → {roles[]} descriptors
                                          (mission, focus, model, effort,
                                           capabilities, guardrail_tags,
                                           risk_class, depends_on, owns)
                                                │
                                                ▼
                              role-class gate: human-design roles
                              BLOCKED from autonomous dispatch
                                                │
                                                ▼
        ┌──────────  ROLE-FILLED PANES (preview phase)  ──────────┐
        │  renderBridgePaneRows: role pill + focus repainted       │
        │  ◄── HUMAN GATE #1: review / edit roles, then "Send →"   │   (D23: nothing dispatched until click)
        └──────────────────────────┬──────────────────────────────┘
                                    ▼
                    [HAIKU SPLIT]  approved roles → per-pane task lines
                    + guardrail preamble injected (persona / task string)
                                    │
                                    ▼
        DISPATCH (dispatch=true) ──►  per-role work on isolated worktrees
          Wave 1 (code): Tester(spec) + Builders          (commit-before-report)
          ── two-wave commit barrier ──
          Wave 2 (verify): Reviewer/Adversary, Security, Performance
                                    │  panes write <id>.md → manifest.json
                                    ▼
        FAN-IN (Opus 4.8 @ xhigh)  ── role-tagged TEAM/CONTRIBUTORS
          + per-pane GROUND TRUTH (git) + ONE authoritative test
          + omni-conflicts manifest → independent fresh-Opus adversary→decide
                                    │
                                    ▼
        bridge_verdict (PURE, never-false-pass)  +  risk-surface classifier
          Pass ⇔ test SUCCEEDED ∧ every PaneTruth clean ∧ no high-risk surface
                                    │
                  ┌─────────────────┴─────────────────┐
              Pass│                               Hold/Reject│
                  ▼                                          ▼
        consolidated.patch + artifact.json          final.HELD.md
        (evidence, never re-read)                   [BRIDGE HOLD / REQUIRES-HUMAN-DESIGN]
                  │
                  ▼
        flywheel_push_and_pr ──►  ONE PR (--base main, never force, never merge)
                  │
                  ▼
        ◄── HUMAN GATE #2: deep-review diff → approve & merge (CODEOWNER, external branch protection)
```

Base-SHA discipline: the fold transiently advances local `main`, so the consolidated diff is computed against a **captured `origin/main` base**, never live local main (`flywheel_tail:7123`).

---

## 7. Implementation anchors (smallest-diff path)

**Phase 0 — surface what already exists (frontend-only, zero backend risk):**
- `app/src/main.js:synthesizeBridge:4581` — after the plan returns, back-populate each `.br-focus` `dataset.role` and repaint `.br-role-pill` from `d.role`; render role into `#br-preview-list` (`:3598`/`:4631`, today id+task only). The role is *already* in `Dispatch.role`; this is pure surfacing. (`formatRoleBadge` already imported `main.js:14`, proven in dock card `:3803`.)
- Make the previewed role **editable**; treat an edit as a pin on re-synthesize (mirror the existing stale-plan reset `main.js:5268`). Maintain dock/modal parity (`bcSyncAction` only mirrors the primary button).

**Phase 1 — role-aware fan-in (backend, additive, no verdict change):**
- `lib.rs:pane_contributors:3508` — return `(id, harness, model, role)`; source role from the run's `manifest.json`/`Dispatch` mapping or live `PaneCtx.role`.
- `lib.rs:build_synthesis_prompt:3407` — render role in TEAM + rule-7 CONTRIBUTORS; add the role-weighted evidence rule (Reviewer-block-biases-Hold, Scout=context, Tester=contract).
- `lib.rs:Pass1Conflict:3532` — add contributing pane(s)+role.

**Phase 2 — the planner (new upstream step at the existing seam):**
- New `fn plan_team(goal, panes, repo) -> Vec<RoleDescriptor>` called at the **PaneCtx-enrichment seam** — GUI `orchestrate` `lib.rs:2017`, socket `live_pane_ctxs` `lib.rs:4887` — *before* `orchestrate_sync:1949`. Filling `PaneCtx.role` for unpinned panes there makes the existing prompt builder treat them as pinned (one code path, both surfaces, preserves AC-5).
- Model: reuse `SYNTH_ADJUDICATOR_MODEL`=`"claude-opus-4-8"` (`:3961`) @ `SYNTH_ADJUDICATOR_EFFORT`=`"xhigh"` (`:3969`); `--effort` only appended when `claude_supports_effort()` (memoized probe). **`--effort` ∈ {low,medium,high,xhigh,max}; "ultracode" is NOT a value** — map any "ultracode" intent to `xhigh`. Keep `ORCH_MODEL`=Haiku (`:1934`) for the mechanical split of approved roles. Add a separate `PLAN_DEADLINE_SECS` so the planning call can't starve the synth window.
- `Dispatch` (`lib.rs:1663`) already reserves `role`/`harness`/`model`/`owns` ("Nothing READS role/harness/model/owns yet") — the planner *populates* this contract; lower-risk path to change pane behavior = **prepend persona text into the dispatched task string** (`delegate_wrap_task:5652`) since panes are already live, rather than re-spawning.

**Phase 3 — guardrail preamble + risk gate (the only safety-critical change):**
- `core/roles/src/lib.rs:persona:87` — append the §4.1 preamble before the untrusted-data clause; keep the C3 clause verbatim (locked by test).
- **Extend** `diff_touches_security_surface` (`lib.rs:2538`) with repo-relative risk-class markers (DB migration dirs, schema/migration tool sigs, OpenAPI/public-API paths, cross-service import patterns); **relocate** it (+`gate_tampered`) from the `flywheel_remediate` loop into the unconditional ship path (`route_synthesis:3162`) so it is genuinely always-on. Force a `[REQUIRES-HUMAN-DESIGN]` hold *independent of `bridge_verdict`*.
- Plan-time: planner tags `human-design` roles and the dispatch path skips them for autonomous flywheel.

**Phase 4 — gates + observability (config, fail-closed):**
- `core/mcp/src/lib.rs:569` — no new always-on autonomy. Any planner-autonomy lever defaults **off** (mirror `allow_mutations`/`autonomy_ceiling`/`flywheel_apply`/`flywheel_ship`/`flywheel_remediate`, all default false/0, file-only, not LLM-settable). The risk gate is **always-on** (a safety tightening, not an autonomy grant).
- Extend the per-run audit artifact (`artifact.json` / `delegate-runs.jsonl`) with role-per-pane, risk-class, verdict, test outcome, PR url — correlation-id'd, **never secrets**; measure **escape-rate-to-prod, not PR throughput**.

**Invariants to respect (hard):** never diff fold-mutated local `main` (use captured `origin/main` base, `flywheel_tail:7123`); all autonomy gates default-off & file-only; the PR is the sole human merge boundary (never `gh pr merge`); artifact never re-read to derive a verdict; `--effort` value ⊂ {low,medium,high,xhigh,max}.

---

## 8. Open questions / risks

1. **Two LLM calls vs one.** Hoisting role-planning to a separate Opus@xhigh call adds latency + a second deadline. Alternative: strengthen the in-Haiku role-assignment (cheaper, weaker). Recommendation: separate Opus call (Haiku is a documented weak link; team composition is high-leverage) with its own `PLAN_DEADLINE_SECS`.
2. **Harness role-fidelity asymmetry.** codex/commandcode/opencode have no persistent persona channel → preamble only via task string. BUT the autonomous flywheel is claude-only (`do_spawn` rejects non-claude workers), so the asymmetry is **moot on the autonomous path**; it only matters on the non-autonomous preview-dispatch path (which can target cursor/codex). Lowest-risk fix: always inline the full mandate into every dispatched task for non-claude harnesses.
3. **Risk classifier precision.** Repo-relative markers will have false-positives (over-holding) and false-negatives (novel migration tools). Must fail **safe** (over-hold); GitHub CODEOWNERS is the real backstop — in-app classifier is defense-in-depth, not the merge gate.
4. **Editable-role round-trip.** Editing a role post-plan requires either re-synthesize (existing stale-plan pattern, second planning call) or threading the edited role into the dispatch envelope. Re-synthesize is cleaner.
5. **Role into ground-truth — FORBIDDEN as written.** `PaneTruth` (`:2080`) is role-blind. Making non-writer roles "expected-clean" would let a mistagged role flip Hold→Pass. Role tags may only ever make the verdict STRICTER. Do not implement.
6. **`Dispatch.owns` is captured-but-unused.** Wiring `owns` globs into `assemble_integration`/`coordinate_merge` to pre-check Builder ownership overlap would reduce LLM-coordinated merge conflicts — follow-up, out of scope for the minimal path.
7. **Durability.** agent-teams relies on live PTYs + a socket synth window (no Workflow-SDK-style step ledger); a multi-agent run does not survive `/compact`/restart the way eve's durable parking does. The planner doesn't fix this; it's the largest remaining architectural gap vs eve.

---

## Appendix A — Adversarial critique (principal-reviewer pass)

1. **OVERREACH** — the "one new safety control" (§4.3 risk classifier) is largely ALREADY BUILT (`diff_touches_security_surface` lib.rs:2538 + `gate_tampered` lib.rs:2602). Real gap is a coverage-axis mismatch + it being gated, not a missing mechanism. Frame as "extend + relocate," not "add a new classifier."
2. **GUARDRAIL GAP** — that scanner runs only inside the optional default-OFF `flywheel_remediate` loop. The §4.3 "always-on" claim is false until the classifier is moved into the unconditional ship path. Without that, a migration/auth diff can reach `bridge_verdict`→Pass→PR with no human-design hold in the non-flywheel orchestrate path the design targets.
3. **EVE MISREAD** — importing "identity from path, no registry" then proposing a filesystem role library (Variant C) downgrades a TEST-LOCKED invariant (`c3_untrusted_data_clause_present_in_every_persona`) to a runtime check on user-authored = attacker-influenceable files. Exactly the "context files as lore not code" failure Section-07 names. Keep roles typed.
4. **HARNESS-FIDELITY framing inverted** — `role_args_non_claude_is_empty` confirms non-claude gets no persona channel, BUT the autonomous flywheel is claude-only (`do_spawn`), so the asymmetry is moot there and only real on the non-autonomous preview path. The design overstated it as a top risk on the path where it doesn't apply.
5. **TESTS-FIRST not mechanically enforced** — §4.2 trusts the planner to sequence the Tester. Needs a deterministic post-plan assertion (Tester present, no Builder wave precedes, test files committed first). The planner's own output is untrusted.
6. **VERDICT INPUTS** — role-weighted synthesis "Reviewer-block-biases-Hold" is safe (tightening). But OQ#5 (role-aware PaneTruth, non-writers expected-clean) is a NEW path to Pass — must be hard-walled out.
7. **AUTONOMY-GAIN OVERSTATED for prompt-only** — `Dispatch.role` is already returned + discarded, so "surface it" is real but small. Real autonomy needs the Opus planner hoist (Phase 2); rendering Haiku's weak role guesses alone gives near-zero gain.

## Appendix B — Implementation variants

### Variant A — Prompt-only planner hoist *(effort M)*
Replace Haiku's buried role-guessing with a dedicated Opus@xhigh `plan_team` call that fills the already-existing-but-discarded `Dispatch.role`/`PaneCtx.role`/focus fields — zero schema, zero file changes. Frontend Phase 0 surfaces them. Tests-first via deterministic post-plan assertion. Preamble appended in `persona()` before the locked C3 clause.
- **Pros:** lowest blast radius; keeps `AgentRole` enum as tested SSOT; reuses existing constants + preview→Send phase machine; surfaces an already-computed-and-thrown-away capability; verdict path untouched.
- **Cons:** +1 LLM call + second deadline; non-claude fidelity only via task-string (acceptable — flywheel is claude-only); no persisted role library; editable-role round-trip needs re-synthesize.
- **Guardrail fit:** strong, but the risk-class gate still needs §4.3 to be non-vacuous — **A alone does not satisfy match-rigor-to-risk.**

### Variant B — Declarative role library + repo-relative risk gate *(effort L — RECOMMENDED)*
Everything in A, plus: (1) role descriptors as a **typed, code-reviewed table extending `AgentRole`** (NOT free files) — adds Performance/Security/DB-Migration(human-design), so the C3-clause test invariant still covers them. (2) **Relocate** the existing `diff_touches_security_surface` + `gate_tampered` out of the optional `flywheel_remediate` loop into the unconditional ship path + **add repo-relative risk-class markers** (migration dirs, public-API paths, cross-service imports). (3) Plan-time: `human-design` roles blocked from autonomous dispatch. (4) Verdict-time: high-risk surface → distinct `[REQUIRES-HUMAN-DESIGN]` HELD independent of `bridge_verdict`. (5) Role-aware fan-in (STRICTER-only; OQ#5 forbidden).
- **Pros:** closes the real Section-07 gap by reusing a hardened unit-tested classifier (no drifting gates); makes the risk gate truly always-on; roles stay typed/tested (C3 preserved); human-design blocked at plan-time AND verdict-time; role-aware fan-in keeps verdict pure.
- **Cons:** more backend surface than A (must be fail-closed + unit-tested); repo-relative markers risk false-negatives → must over-hold; editing the role table is a PR not a runtime edit (by design).
- **Guardrail fit:** strongest on Section 07. Both human gates preserved; risk gate real + always-on; lore-as-code avoided.

### Variant C — Full filesystem-first per-workspace `subagents/` registry *(effort XL — NOT recommended)*
Mirror eve literally: per-workspace `subagents/<role>/` authored files (instructions + scoped tools/skills + model); planner selects by path-identity. Roles become editable lore.
- **Pros:** max authoring flexibility; closest to eve; per-workspace specialization; natural home for per-role skills.
- **Cons:** converts the TEST-LOCKED C3 untrusted-data invariant into a runtime check on user-authored (attacker-influenceable) files — the exact lore-as-code failure Section-07 names; large new surface (loader/validator/trust-model/scoping) for flexibility nobody asked for (YAGNI / Rule-of-Three); highest blast radius for the smallest incremental autonomy over B.
- **Guardrail fit:** weakest. Downgrades a proven persona invariant to "validated if the loader runs." Not recommended under these guardrails.

### Recommendation: **B** (build **A** first as its first increment)
B is the only variant that actually delivers the design's stated Section-07 promise. A is the right first increment; B builds on it. If forced to ship only one, ship B — A without the risk axis can let a green-test migration diff reach a "clean" PR. **Hard constraints in B:** (1) `bridge_verdict` stays pure — role tags may only tighten; OQ#5 forbidden. (2) tests-first via deterministic post-plan assertion, not LLM trust. (3) no-auto-merge stays external (GitHub branch protection + CODEOWNERS); the app already self-HELDs on `gh pr merge`/`enable-auto-merge`/`--admin` (lib.rs:2573).
