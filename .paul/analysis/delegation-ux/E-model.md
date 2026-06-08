# E — Mental Model, Naming & Guardrails: making delegation legible + trustworthy

**Lens:** nail the mental model so a user instantly distinguishes **delegate** from **Bridge** from
**broadcast**; design the trust/safety affordances (arming, kill-switch, ephemeral-worker framing,
the trusted-repo caveat) and the failure UX. Every claim below is checked against the repo; each rec
is tagged **[ships]** (works today), **[wire]** (backend exists, no UI), or **[new]** (net-new).

---

## 1. The mental model — three verbs, one sentence each

Agent Teams already owns a coherent `team_*` verb family (`team_orchestrate`, `team_broadcast`,
`team_handoff`, `team_send_input` — see MCP server instructions). The user's mental model must place
`team_delegate` cleanly inside it. The discriminator is **who initiates** × **who runs the work**:

| Verb | Who fires it | What it targets | One-liner |
|---|---|---|---|
| **Broadcast** | human | every live pane | "Say the *same* line to everyone." |
| **Bridge** (orchestrate→fan-in) | human | existing live panes | "*I* split my goal across the panes *I* opened." |
| **Delegate** | the **agent**, mid-task | **new ephemeral workers it spawns** | "*My agent* farms out slices to throwaway workers and brings back one merged result." |

The load-bearing distinction, and the one to put in the UI copy: **Bridge fans out over panes the
human opened; Delegate spawns panes the agent owns and sweeps them when done.** Bridge = human is the
orchestrator. Delegate = the agent takes the orchestrator seat (PRD.md §4: "move the orchestrator
seat"). This is the single sentence that prevents "why do I have two fan-out features?"

## 2. Is "delegate" the right verb? — yes, keep it

It's already shipped as the name across three layers (the `team_delegate` MCP tool, the `delegate_controller`
in lib.rs, the "Delegations" panel in main.js) — renaming has real cost. More importantly it's the
*correct* word among the candidates:

- **delegate** uniquely implies *responsibility retained while work goes to a subordinate* — exactly
  the model (the parent agent stays accountable; it gets one digest back and resumes its own plan).
- **dispatch** is conceptually owned by Bridge ("send a tailored task to a pane") and is a poor fit
  for *spawning* — you dispatch to something that exists.
- **sub-agents** collides head-on with Claude's own Task/subagent vocabulary → ambiguous.
- **spawn / fan-out** name the *mechanism*, not the *relationship* — they describe what the machine
  does, not what the user is deciding. The user is deciding to hand off responsibility.

Keep **delegate**. Lean into the word in copy: "Delegate to N workers" not "Spawn N workers."

## 3. Reasoning about autonomy — don't over-model what's built

PRD.md FR-13 describes a clean L0→L3 ladder (suggest / dispatch-on-approve / auto-within-budget /
full-auto). **Today that ladder is NOT built.** Ground truth: autonomy is a single `u8`
`autonomy_ceiling` in `mcp-config.json` — `0` = off (suggest-only refusal), `>=1` = armed
(`delegate_precheck`, lib.rs:3240). There is no per-task ladder and no in-app control: the trigger
script and the MVP doc both hand-edit the JSON. So the user's autonomy model today is **binary, not a
dial** — and the UI should be honest about that, presenting a future "Autonomy Dial" as *proposed*,
not live.

The thing the user MUST be able to reason about is the **triple gate** (the trust contract):

```
delegate runs  ⟺   allow_mutations: true      ← "agents may write at all"
              AND   autonomy_ceiling >= 1       ← "agents may act unattended"
              AND   built with --features delegate-live   ← "the controller exists in this binary"
```

All three default OFF; a fresh install structurally cannot delegate (refuses with
`DELEGATE_UNAVAILABLE` / `MUTATIONS_DISABLED` / `AUTONOMY_DISABLED`). This maps to the well-supported
**progressive-delegation** pattern (start narrow, widen as trust earns it) and the **Autonomy Dial**
— the right frame is "you are *arming* a capability," not "flipping a setting." Externally validated:
trust is a spectrum, not a binary, and users burned by premature autonomy resist it
(Smashing/UXmatters); autonomy as a *deliberate design level* separable from capability (arXiv 2506.12469).

## 4. The failure UX — TODAY A HOLD IS FUNCTIONALLY SILENT (the centerpiece bug)

The synthesizer is a real gate: `delegate_synthesize` runs `bridge_verdict` → writes **`final.md` on
Pass**, **`final.HELD.md` on Hold/Reject** (lib.rs:3733). That verdict is the most trust-relevant fact
the whole feature produces — and **both user-facing surfaces drop it:**

1. **Parent digest** (lib.rs:3716) is `"[delegate] N worker(s) done — synthesized doc: <path>"` —
   *byte-identical for Pass and Hold.* The only signal is whether the path ends in `.HELD.md`. A user
   skims "done," reads PASS, and merges a HOLD. (The verdict is **run-level** — one `bridge_verdict`
   over all workers — so it belongs in the digest line and a run-summary row, not on each card.)
2. **Delegations panel** (main.js:3403) **hard-codes** `final doc → bridge/<run>/final.md`. On a HOLD
   that path *does not exist*, and the status stream (`delegate-worker-status`) only ever carries
   `running | done | retired` — **no verdict at all.**

A **stalled / killed / timed-out worker is also invisible**: a kill-switch (FR-14) or per-run timeout
(FR-4) collapses a worker straight to `retired` — indistinguishable from a clean sweep. The only
failure trace is the `✗ ended with error` feed line (from `is_error`), and even that still sets status
`done`. Same theme: the panel renders activity, not *outcome*.

For a "legible + trustworthy" lens this is the headline finding: the system's own safety verdict is
invisible to the human. (See the per-failure digests too — `say_back("[delegate] cancelled…")`,
`"orchestration failed"`, `"no free capacity"` — those are good and honest; the gap is specifically the
**success-vs-HOLD** discrimination.)

## 5. Trust affordances — safe-FEELING without lying

The honesty trap (worker-capability-model.md, CRITICAL finding): the isolated, auto-swept worktree is
**NOT a sandbox**. `cargo {test,build,check}` runs `build.rs`/proc-macros/test bodies = **arbitrary
code execution**, bypassing the allowlist, the `--add-dir` scope, and the `git push` deny. Enablement
is **trusted-repo + operator-composed-goal only**. So the affordance must convey containment of
*accidental* damage without implying safety from a *hostile* repo:

> ✅ "**N ephemeral workers** in throwaway git worktrees, **swept when done**. Workers run your
>    repo's build/tests — **only delegate in a repo you trust.**"
> ❌ "Sandboxed workers — safe to run anything." (a lie)

## 6. What actually ships vs. prototype

- **[ships]** The read-only **Delegations panel** (main.js:3294-3480): toolbar button + badge,
  per-worker cards parsed from stream-json, live status pills (`running/done/retired`),
  auto-open-on-first-event, XSS-safe `textContent`. This is the only wired surface.
- **prototype-only** (`prototype/autonomous-workers/index.html`): the **"Delegate N workers"** button,
  the worker **stepper** (≤ cap−1), **"Stop all workers"** kill-switch, the "Show workers" toggle.
  None are wired into the app.
- **[wire]** The kill-switch *backend* is real (`delegate_cancel` atomic OR `autonomy_ceiling`→L0,
  re-checked each phase, lib.rs:3595-3600; `DelegateGuard` kills+sweeps workers on every exit) — it
  just has **no button**. Dialing autonomy to 0 already halts a run.
- **[new]** Arming UI: there is a Tauri setter for `http_enabled` (`mcp_http_set_enabled`) but **none**
  for `allow_mutations` or `autonomy_ceiling` — both are file-only. So an in-app arming control is
  fully net-new for both gates.

---

## Recommendations

1. **[wire/new]** Put the verdict word in the digest: `"[delegate] N worker(s) — PASS · final.md"` /
   `"… HOLD (tests/tree unverified) · final.HELD.md"`. One format-string change at lib.rs:3716.
2. **[wire]** Emit a new **run-level** `delegate-run-result` event carrying the verdict (the verdict
   is computed *once* per run by `bridge_verdict`, not per worker) so the panel can show ONE
   Pass/Hold/Reject pill on a run-summary row. Today the status stream has no verdict at all.
3. **[ships→fix]** Stop hard-coding `final.md` in the panel (main.js:3403); render the *actual* written
   path (HELD vs final). Also split `retired` into `killed`/`timed-out`/`retired` so a stalled worker
   is distinguishable from a clean sweep. Today it points at a nonexistent file on every HOLD.
4. **[copy]** Adopt the three-verb one-liners (§1); brand the action "Delegate to N workers." Keep the
   verb "delegate" — it's the only candidate that means *retained responsibility*.
5. **[new]** Frame the triple-gate as one "**Arm autonomous delegation**" affordance (a dial, not a
   checkbox), showing all three gates' state; copy = "you are arming a capability." Map a future
   per-task L0–L3 onto this dial; present the ladder as *proposed*, not live.
6. **[new]** Surface the always-honest trust line on the arm/delegate control: "N ephemeral workers in
   throwaway worktrees, swept after — only delegate in a repo you trust" (no "sandbox" claim).
7. **[wire]** Add the **"Stop all workers"** button (kill-switch) to the Delegations panel — the
   backend already honors cancel; it's a missing button, not missing logic. Make it the one loud,
   always-reachable control.
8. **[new]** Tag worker escalations in the existing `needs_human` queue as `worker` (PRD §9) so a
   deferral is legibly "from a robot," not from the parent pane — interleaved, never a hidden race.

## Sketch — armed-state digest + panel verdict (proposed)

```
parent pane ◀  [delegate] 3 workers · PASS — 2 lanes merged, 1 conflict (registry_add)
               → bridge/delegate-1733•/final.md

Delegations ▸  ══ run delegate-1733• ══  [HOLD]  ⚠ tests unverified → final.HELD.md
               ┌ delegate-…-w0   ✓ done    ┐
               ├ delegate-…-w1   ✓ done    │  ← cards keep running/done/retired;
               └ delegate-…-w2   ⚠ retired ┘    the verdict pill is ONE run-level row
               [ Stop all workers ]   gates: mutations✓ autonomy: armed · live✓
```

**Sources (web):** arXiv 2506.12469 *Levels of Autonomy for AI Agents*; Anthropic *Measuring agent
autonomy*; Smashing Magazine *Designing Agentic AI — Control, Consent, Accountability*; UXmatters
*Designing for Autonomy*; Sakura Sky *Kill Switches and Circuit Breakers*; agentic-design.ai *UI/UX patterns*.
