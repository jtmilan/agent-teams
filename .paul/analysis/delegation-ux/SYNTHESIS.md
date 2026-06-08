# Delegation UX — Synthesis: making `team_delegate` intuitive

*Synthesis of 5 deep lenses (A invocation · B ecosystem/web · C use cases · D UX loop · E mental model/guardrails).
Every claim is repo-grounded; web patterns cited in the lens files. Each item tagged
**[ships]** (works today), **[wire]** (backend exists, no UI), **[new]** (net-new), **[future]** (needs merge-back).*

---

## 1. The mental model (put this in the UI copy)

Agent Teams owns a `team_*` verb family. Delegate slots in by **who fires it × who runs the work**:

| Verb | Who fires | Targets | One-liner |
|---|---|---|---|
| **Broadcast** | human | every live pane | "Say the *same* line to everyone." |
| **Bridge** | human | panes **you** opened | "*I* split my goal across the panes *I* opened." |
| **Delegate** | the **agent**, mid-task | **new throwaway workers it spawns** | "*My agent* farms out slices to throwaway workers and brings back one merged result." |

**The load-bearing sentence:** *Bridge fans out over panes the human opened; Delegate spawns panes the
agent owns and sweeps them when done.* Keep the verb **delegate** — it's the only candidate that means
*responsibility retained while work goes to a subordinate* (B + E agree; the field's own noun is
"subagent" — so relabel the panel's **units** "subagents/workers", keep the **verb** "delegate").

How the ecosystem frames the exact same thing (Claude Code docs): a **subagent** spawn (returns a
summary) **monitored like a background agent** — contrast with our separate `team_handoff` (control
transfer, one agent at a time). That's the right doc framing.

## 2. How it should be CALLED

**Agent-facing (primary, near-shippable) — make the minimal call `team_delegate{goal}`:**
- **[new, tiny]** Drop `parent_id` from the tool; auto-fill from `$AGENT_TEAMS_PANE_ID` server-side —
  the established `memory.rs:114` / `task.rs:120` pattern (`supervisor:629` injects the id into every
  pane). `team_delegate` is the *only* caller-stamped tool still forcing a hand-passed id. Removes the
  #1 error (an agent typo-ing its own id → silent `UNKNOWN_WORKSPACE`).
- **[new, small]** A **when-to-delegate nudge** injected into spawned panes (hooks `CLAUDE.md` /
  SessionStart reminder): *"You have `team_delegate{goal}`. Reach for it when a task splits into ≥2
  independent slices you'd otherwise do serially. Results return as one line; you keep working."* This
  is the discovery fix — mirrors how Claude Code's Task tool is discoverable (in the list + a when-to-use nudge).

**Human-facing — a "Delegate" button next to Bridge:**
- **[new, small]** `#delegate-btn` + a thin modal **forked from `openBridge`**, calling a **new
  `#[tauri::command] delegate`** that wraps `socket_delegate(app, activeWs, goal, …)` (the webview uses
  `invoke()` like Bridge → `orchestrate`; it does NOT dial the UDS socket — only out-of-process clients
  like `trigger-delegate.py` do). `parent_id` is free here (`activeWs`). Args minimal: **goal required;
  workers/depth optional + server-clamped**. The Delegations panel already auto-opens on fire.

```
Toolbar:  ⊞ Grid  ⇉ Broadcast  🎙 Speak  ⌖ Bridge  ⑆ Delegate  📡 Delegations[•]
Delegate modal (mirrors Bridge, but spawns throwaway workers):
  Goal:    [ compare LRU vs TTL vs write-through caching … ]
  Workers: ( 2 ) [auto: "looks like 2"]   Model: Haiku ▾ (~cheap fan-out)
  ⚠ ephemeral workers run your repo's build/tests — only delegate in a repo you trust
  [ Cancel ]                                            [ Delegate → ]
```

## 3. Realistic use cases — lead with these

The code shape *selects* the use case: workers start **COLD** (one-line brief, no parent context),
only the **REPORT survives** (worktrees swept), one goal → `orchestrate_sync` splits it. So delegation
wins on **independent, parallelizable, brief-able slices** where you want **judgment, not the diff**.

**Works today (report-only):**
- **Compare K approaches** (the standout): *"spike LRU vs TTL vs write-through caching, each in its own
  worktree; report which compiles + passes `cargo test` + tradeoffs."* The sweep discarding throwaway
  code is the *feature*.
- **Audit N modules in parallel**: *"audit each crate in `core/` for `unwrap()`/panic on the hot path."*
- **Test-gap / spec-vs-code survey**: *"for each of the 5 MCP mutation tools, check the refusal path has
  a test, flag gaps."* / *"reconcile PRD FR-1..14 against the code."*
- **Check M call-sites**: *"every call-site of `write_to_pane` — does it pass through `normalize_input`?"*

**Needs merge-back (near-future, [future]):** autonomous cross-crate fix (PRD UC-1) — workers EDIT +
wave-2 merges to a branch.

**When NOT to delegate:** sequential/dependent subtasks (depth-1, no inter-worker comms), quick lookups
(a `grep` beats a 900s worker + ~15× tokens), **untrusted repos** (`cargo` = arbitrary code exec — own
repo only). Anthropic's #1 heuristic: only delegate *truly independent* work; auto-decompose should be
able to **decline** ("do this inline").

## 4. The end-to-end UX loop — 3 of 4 layers already ship; close the 4th

| Layer | Primitive | State |
|---|---|---|
| Ambient | `#dg-badge` running-count / `✓` | **[ships]** |
| Progress | Delegations modal: per-worker stream-json cards, auto-open | **[ships, strong]** |
| Attention | worker escalation → `needs_human` queue | **[ships]** |
| **Summary/Completion** | only the parent-pane digest line, mis-channeled | **THE GAP** |

**Fixes (priority order):**
1. **[new]** **Completion card** in the panel: verdict pill + digest + open-final link. The loop dead-ends here today.
2. **Split the digest channel — DON'T move it** (reconciles a cross-lens tension: B said "move to
   notification"; D corrected — the digest is **agent-facing first**, the parent LLM needs it to
   continue, so removing the pane write **stalls the agent loop**). Resolution:
   - **agent-facing:** keep writing to the parent pane, but as a **clean, submitted, delimited** result
     turn (`[delegate:done] …`) so it's never read as a stray *human* prompt.
   - **human-facing:** the completion **card** + ambient `✓` (the missing summary layer).
3. **[wire]** Emit a **completion event `{run_id, verdict, path, digest}`** (run-level — `bridge_verdict`
   computes it once); stop **hard-coding `final.md`** in the panel (`main.js:3403`) — on a HOLD the real
   file is `final.HELD.md`, so today the link points at a nonexistent file.
4. **[new, small]** Make the result **clickable** — `tauri-plugin-opener` is *already bundled + initialized*
   (`Cargo.toml:41`, `lib.rs:4654`); one `#[command]` opens `final.md` in Finder/editor.
5. **[new, tiny]** Emit an early `orchestrating` status on controller-accept so the human sees motion
   immediately, not after the ~120s orchestrate window (kills the "nothing happened" dead window).

## 5. Legibility + guardrails — the centerpiece bug + the trust contract

**Centerpiece bug (D + E independently): the HOLD verdict is functionally SILENT.** The synthesizer is a
real gate (`final.md` on Pass, `final.HELD.md` on Hold/Reject) — the most trust-relevant fact the feature
produces — yet the digest is **byte-identical** for Pass and Hold, and the panel hardcodes `final.md`. A
user skims "done," assumes PASS, merges a HOLD. **Fix first:** put the verdict word in the digest
(`"[delegate] 3 workers — PASS · final.md"` / `"… HOLD (tests unverified) · final.HELD.md"`) — one
format-string change at `lib.rs:3716` — plus the run-level event in §4.3. Also split `retired` into
`killed`/`timed-out`/`retired` so a stalled worker is distinguishable from a clean sweep.

**The trust contract — frame the triple-gate as "Arm autonomous delegation" (a dial, not a checkbox):**
```
delegate runs ⟺ allow_mutations:true  AND  autonomy_ceiling≥1  AND  built --features delegate-live
```
All three default OFF; a fresh install structurally cannot delegate. **[new]** an in-app arming control
is net-new (no setter for `allow_mutations`/`autonomy_ceiling` today — file-only). Present a future
per-task L0–L3 ladder as *proposed*, not live (today autonomy is **binary**, not a dial — be honest).

**Honest trust copy (never claim "sandbox" — `cargo` = arbitrary exec, it's a stall-guard not a jail):**
> ✅ "N ephemeral workers in throwaway git worktrees, swept when done. Workers run your repo's
>     build/tests — only delegate in a repo you trust."

**[wire]** Add the **"Stop all workers"** kill-switch button to the panel — the backend already honors
cancel (`delegate_cancel` + `DelegateGuard`); it's a missing button, not missing logic. Make it the one
loud, always-reachable control.

---

## Prioritized roadmap

**P0 — correctness + the "make it legible" quick wins (small, high-trust):**
1. Verdict in the digest line + stop hard-coding `final.md` (HOLD currently links to a nonexistent file). `[wire]`
2. Completion event `{run_id, verdict, path, digest}` + a completion **card** in the panel. `[new]`
3. Clickable result via the already-bundled `tauri-plugin-opener`. `[new, small]`
4. Drop `parent_id` from `team_delegate` (auto-fill from env) → minimal call is `team_delegate{goal}`. `[new, tiny]`

**P1 — make it callable + safe-feeling:**
5. Human **"Delegate" button + modal** (fork `openBridge`; new `#[command] delegate`). `[new, small]`
6. **"Stop all workers"** button in the panel. `[wire]`
7. **Arm autonomous delegation** control surfacing all three gates + the honest trust line. `[new]`
8. **When-to-delegate nudge** injected into spawned panes (discovery). `[new, small]`

**P2 — polish borrowed from the field:**
9. Worker-count + token-cost **hint** before firing (Anthropic effort-scaling). `[new, small]`
10. Per-subagent **color/role** identity on cards (Claude Code). `[new, small]`
11. Split `retired` → `killed`/`timed-out`/`retired`; early `orchestrating` status. `[wire]`
12. Auto-decompose can **decline** to delegate when slices are dependent. `[new]`

**Future:** two-wave **merge-back** (workers apply changes to a branch) — unlocks the cross-crate-fix
use cases; keep single-wave report-only as the honest default until then.

**Doc fix:** `AUTONOMOUS-WORKERS-MVP.md:82` overclaims a "Delegate N workers" button that's prototype-only.

*Lens files: `A-invocation.md` · `B-ecosystem.md` · `C-usecases.md` · `D-ux.md` · `E-model.md` (this dir).*
