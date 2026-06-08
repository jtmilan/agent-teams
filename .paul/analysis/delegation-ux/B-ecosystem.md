# Delegation UX — Lens B: Ecosystem patterns

*How the field exposes orchestrator-worker / sub-agent delegation, and what Agent Teams should borrow.*
*Lens B of a multi-lens study. Scope = ecosystem only; internal architecture critique is another lens's job.*

## What our delegate actually is (so we borrow the right analog)

Agent Teams `team_delegate` is **orchestrator-worker**: one parent agent fans independent slices out to N short-lived headless `claude -p` workers running in isolated worktrees, then fans in to ONE synthesized `final.md` + a one-line digest (`app/src-tauri/src/lib.rs` `delegate_controller`/`delegate_synthesize`; `16-01-SUMMARY.md`). That is structurally the **same model** as Anthropic's research system, Claude Code's Task tool / subagents, CrewAI hierarchical, LangGraph supervisor, and AutoGen's Magentic manager. It is **NOT a handoff** (Swarm/AutoGen "transfer control, one agent at a time"); we have a *separate* `team_handoff` MCP tool for that. So: map delegate → orchestrator-worker; treat handoffs as the contrast case, not the model.

---

## Q1 — Naming & mental model: is "delegate" the right word?

The field is split, and the split is informative:

- **Claude Code (same vendor) = "subagents" + the Task tool**, and the docs explicitly say *"Claude **delegates** to [the subagent], which works independently and returns results"* ([code.claude.com/docs/sub-agents](https://code.claude.com/docs/en/sub-agents)). So Anthropic's own UX names the *thing* "subagent" but the *verb* "delegate." That validates "delegate" as the action.
- **Anthropic research post = "orchestrator-worker," "lead agent," "subagents"** ([anthropic.com/engineering/multi-agent-research-system](https://www.anthropic.com/engineering/multi-agent-research-system)).
- **CrewAI = "delegation"** (hierarchical process, a manager agent delegates) ([fast.io](https://fast.io/resources/openai-agents-sdk-vs-crewai/)).
- **LangGraph = "supervisor / sub-agent."** **AutoGen = "handoff," explicitly aliased to "routing, triage, transfer, dispatch, or delegation"** ([futureagi.com](https://futureagi.com/blog/multi-agent-systems-2025/)).
- **Swarm = "handoffs"** (control transfer) — the contrast case ([arize.com](https://arize.com/blog/comparing-openai-swarm)).

**Takeaway:** "Delegate" is well-supported and is the right *verb*. But the field's noun is **"subagent" / "worker,"** not "delegation." Our worker ghost-cards should be labeled **"subagent"** (or "worker") — that's the term users arriving from Claude Code already hold. Keep "Delegate N workers" as the action button; relabel the panel's units to **subagents**.

The single most important borrowable distinction is from Claude Code's own docs, which separate three sibling patterns:
> *"Subagents work within a single session. To run many independent sessions in parallel and monitor them from one place, see **background agents**. For sessions that communicate, see **agent teams**."*

Our delegate is a **subagent** spawn (returns a summary) that is **monitored like a background agent** (the Delegations panel). That hybrid is exactly right — we should describe it to users in those terms.

---

## Q2 — Trigger UX: how delegation is invoked

This is our biggest gap. Today invocation is raw: `scripts/trigger-delegate.py` dials the UDS socket, or the gated `team_delegate` MCP tool — **no friendly in-app affordance** (the PRD's "Delegate N workers" button is prototype-only). The field offers three trigger models, in increasing automation:

| Model | Who decides | Ecosystem example | Our analog |
|---|---|---|---|
| **Explicit primitive** | dev wires it | Swarm/AutoGen handoff = a function call; A2A = `tasks/send` to an Agent Card | `team_delegate` MCP tool (works today) |
| **Description-driven auto-delegate** | the LLM, from a `description` field | Claude Code: *"Claude uses each subagent's **description** to decide when to delegate"*; built-ins (Explore/Plan/general-purpose) fire automatically ([sub-agents docs](https://code.claude.com/docs/en/sub-agents)) | needs new work |
| **Orchestrator decomposition** | a lead/supervisor agent | Anthropic lead agent "analyzes, develops a strategy, and spawns subagents"; LangGraph supervisor; CrewAI manager | our `orchestrate_sync` already decomposes — but only after the human/agent *initiates* |

Two concrete borrowable mechanics:
1. **`/agents`-style affordance + @-mention** (Claude Code): users invoke a subagent by typing `@` and picking from a typeahead, or via the `/agents` command. We have nothing equivalent. A slash/`@`-style "delegate this" affordance on the parent pane is the cheapest path to a friendly trigger.
2. **Background / `run_in_background`** (Claude Code Task tool params: `subagent_type`, `description`, `prompt`, `run_in_background`, `model`). Our workers are *always* background + headless — so our trigger should expose the same knobs: **how many** workers, **which model** (Haiku for cheap fan-out), and **the goal**. That's a small form, not new infra.

---

## Q3 — Progress UX: validating the Delegations panel

The field is thin here, and **our Delegations panel is already at or ahead of the norm.**

- The Anthropic research post is silent on end-user progress surfacing — they did NOT solve this for users.
- Claude Code separates concerns: subagents pick **a color** *"to identify which subagent is running in the UI"*; for fleets you switch to the **background-agents "agent-view"** to *"monitor them from one place"* ([sub-agents docs](https://code.claude.com/docs/en/sub-agents)). That two-surface split (color tag inline + a separate monitor view) is exactly our model: an inline state-dot on the parent + the Delegations modal.
- Our panel already does **per-worker live cards parsed from `stream-json`** + an **activity feed** + **auto-open on first event** (`app/src/main.js` `dgIngestLine`/`renderDelegations`/`dgMaybeAutoOpen`, ~L3285-3486). Streaming raw tool-call lines per worker is *more* observability than most frameworks ship.

**Two borrowable refinements the field implies:**
- **Per-subagent color/identity** (Claude Code). Our cards are dashed ghosts keyed by id; adding a stable color/role chip per worker matches the field and aids scanning.
- **A run-level rollup** ("3 lanes done; 1 escalated"), matching AutoGen's manager that *"tracks progress"* and Anthropic's lead that *"saves its plan to memory."* We surface per-worker but the parent only gets a one-line digest — see Q4.

The known wart (`16-01-SUMMARY.md`): the digest lands in the parent's **input box, unsubmitted**, read as a stray prompt. The field's answer is the **monitor surface**, not the chat stream — route status to the panel/notification, which we already have.

---

## Q4 — When-to-delegate heuristics (the highest-signal borrowing)

The Anthropic research post is the goldmine; these are directly quotable and map onto features we already have or owe:

- **Delegate only for independent, parallelizable, breadth-first work.** *"Parallel subagents only help if the subtasks are truly independent"*; multi-agent suits *"breadth-first queries that involve pursuing multiple independent directions."* Avoid when tasks *"require all agents to share the same context or involve many dependencies."* → This is the gating heuristic our **auto-decompose / right-sizing** should encode (and our `orchestrate_sync` already idles a 2nd worker on a small goal — `16-01-SUMMARY.md` "small goal → manifest=[w0]").
- **Scale effort to query complexity.** *"Simple fact-finding requires just 1 agent with 3-10 tool calls, direct comparisons 2-4 subagents, complex research more than 10."* Early bug: *"spawning 50 subagents for simple queries."* → Validates our **cap (≤3, `min(max_workers, cap−1)`)** and right-sizing; we should surface a **worker-count hint** on the trigger ("this looks like a 2-worker job").
- **Token economics are the cost of delegation.** *"Agents use ~4× more tokens than chat; multi-agent ~15× more."* Only delegate when *"the value of the task is high enough to pay."* → Argues for **defaulting workers to Haiku** (we already pin Haiku for orchestrate-split) and showing cost/worker-count before firing.
- **The orchestrator must hand each worker an objective, output format, tool guidance, and clear boundaries** — *"Without detailed task descriptions, agents duplicate work, leave gaps."* The fix to chaos was *"explicit boundaries... 'don't research X, that's another subagent's job.'"* → Our `delegate_wrap_task` writes the `## BOUNDARIES` write-protocol already (memory: bridge-dispatch-write-protocol); this is the field's exact prescription. Keep it; consider surfacing each worker's boundary in its card.

**The maturity caveat the field flags for us:** Anthropic notes *"most coding tasks involve fewer truly parallelizable tasks than research"* and *"agents are not yet great at coordinating in real time."* Our delegate is **single-wave / report-not-apply** today (workers' code is NOT merged back — `16-01-SUMMARY.md`). That is **the correct conservative posture** for the current maturity, and the field agrees coding parallelism is harder. Two-wave merge-back is the right *future*, not a present gap to apologize for.

---

## Recommendations

*Tagged: [today] = works with current code/labels; [new] = scoped new work.*

1. **[today]** Relabel the Delegations panel units from "workers" to **"subagents"** — the term Claude Code users already hold; keep "Delegate N" as the verb.
2. **[new, small]** Add a friendly trigger: a `@`/slash-style **"Delegate…"** affordance on the parent pane that opens a tiny form (goal, worker count, model) — mirror Claude Code's Task params (`prompt`, `run_in_background`, `model`). Replaces `trigger-delegate.py` for humans.
3. **[new, small]** Show a **worker-count + cost hint** before firing ("looks like a 2-worker job; ~Nx tokens"), borrowing Anthropic's effort-scaling rule and our existing right-sizing.
4. **[new, small]** Add **per-subagent color/role identity** to the ghost cards (Claude Code's "color to identify which subagent is running").
5. **[today]** Route the fan-in digest to the **panel/notification**, not the parent's input box — the field's answer is the monitor surface, fixing the "stray prompt" wart.
6. **[today]** In docs, frame delegate as Claude Code does: a **subagent spawn** (returns a summary) **monitored like a background agent** — and contrast it with our separate **handoff** tool.
7. **[new]** Encode the **independence/parallelizability check** into auto-decompose so it can *decline* to delegate (return "do this inline") when slices are dependent — Anthropic's #1 heuristic.
8. **[future]** Keep single-wave report-only as the honest default; gate two-wave merge-back behind the same maturity caveat the field flags for coding parallelism.

---

## Sketch — borrowed trigger + monitor UX

```
Parent pane (mid-task)
  ┌──────────────────────────────────────────────┐
  │ > @delegate  fix worktree leak + add a reaper │   ← @-mention / slash trigger (borrow: Claude Code)
  └──────────────────────────────────────────────┘
        │ opens compact form (borrow: Task tool params)
        ▼
  ┌─ Delegate ───────────────────────────┐
  │ goal:    fix worktree leak…           │
  │ workers: ◉ 2  (auto: "looks like 2")  │   ← effort-scaling hint (borrow: Anthropic)
  │ model:   Haiku ▾  (~3x tokens/worker) │   ← token-economics nudge (borrow: Anthropic)
  │              [ Cancel ]  [ Delegate ] │
  └───────────────────────────────────────┘

Delegations panel (monitor surface = "background-agent" view)
  ● subagent-0  [blue] running · edited lib.rs · cargo test  ▸ boundary: "reaper only"
  ● subagent-1  [teal] running · grep worktree_list          ▸ boundary: "don't touch reaper"
  ─ run rollup: 0/2 done · 0 escalated ─                       ← rollup (borrow: AutoGen manager)
```

## Sources

- https://www.anthropic.com/engineering/multi-agent-research-system
- https://code.claude.com/docs/en/sub-agents
- https://www.anthropic.com/research/building-effective-agents
- https://fast.io/resources/openai-agents-sdk-vs-crewai/
- https://arize.com/blog/comparing-openai-swarm
- https://futureagi.com/blog/multi-agent-systems-2025/
- https://www.mindstudio.ai/blog/mcp-vs-a2a-vs-agui-agent-protocols-compared
