# Delegation UX — the end-to-end loop (discovery → progress → result → digest)

**Lens:** the full observability loop for `team_delegate`, tied to the *shipped* Delegations panel
(`app/src/main.js:3281–3489`, `app/src/index.html:167–177`). Ground truth read from the repo;
"works today" vs "needs new work" called out throughout.

## The loop today, layer by layer

The web's "layered status" model for agent UIs is four layers — **ambient** (a persistent badge),
**progress** (a glanceable panel), **attention** (interrupts only on input-needed), **summary**
(a completion report). Mapping it onto what already ships:

| Layer | Today's primitive | State |
|---|---|---|
| Ambient | `#dg-badge` running-count / `✓` (`main.js:3414`) | works |
| Progress | Delegations modal: per-worker cards + live stream-json feed + status pills, auto-opens on first event (`renderDelegations` 3358, `dgMaybeAutoOpen` 3448) | works, strong |
| Attention | worker escalation → `needs_human` queue tagged `worker` (FR-11 → `worker_args` auto-DENY) | works |
| **Summary** | — the parent-pane digest line is the *only* completion signal, and it's mis-channeled | **the gap** |

So three of four layers ship. **The redesign target is the summary/completion layer**, plus its
discovery and result-link affordances. Everything below stays grounded in code that exists.

## Discovery & trigger feedback

- **Discovery works** once a worker emits: log lines accumulate into `dgWorkers` even with the panel
  closed (`main.js:3461` — listeners at module load), the badge shows a count, and the panel
  auto-opens once per `run_id` (`dgAutoOpenedRun`, manual-close sticks). Good, idiomatic.
- **Trigger feedback is the hole *before* the first event.** There is no in-app trigger
  (`AUTONOMOUS-WORKERS-MVP.md:82` promises a "Delegate N workers" button that does not exist;
  invocation today is `scripts/trigger-delegate.py` or the MCP tool). The parent agent calls the MCP
  tool; the human watching the pane sees nothing until orchestrate finishes and the first
  `delegate-worker-log` fires (orchestrate is bounded at 120s). That dead window reads as "nothing
  happened." Cheap fix: have the controller emit a `delegate-worker-status {status:"orchestrating"}`
  the instant `delegate_controller` accepts (before `orchestrate_sync`, `lib.rs:3658`), so the badge
  pulses and an empty "planning lanes…" card appears immediately.

## The digest channel — a role conflict, not a placement bug

The known problem is usually framed as "the one-line digest lands in the parent's input box
(unsubmitted) and reads as a stray prompt." The deeper diagnosis: **`say_back` (`lib.rs:3602`) is one
channel serving two audiences.** The digest is **agent-facing first** — the parent is an LLM mid-task,
and that `write_to_pane` line is the *signal that the delegation finished and where `final.md` is*, so
the agent can read it and continue. Relocate it wholesale to a human notification (as
`16-01-SUMMARY.md:132` suggests) and **the agent loop stalls** — the parent never learns it's done.

The redesign is to **split the channel, not move it**:

- **Agent-facing return** — keep writing to the parent pane, but make it a *clean, submitted result
  turn*, not a stray fragment. `normalize_input` already appends `\n`; pair it with the project's
  known TUI-submit discipline so the line is delivered as a delegate-result turn the agent parses,
  delimited (e.g. `[delegate:done] …`) so it never reads as a spurious *human* turn.
- **Human-facing summary** — a completion **card in the panel** + an ambient `✓` (already there), NOT
  the agent's terminal. This is the missing summary layer.

## Result delivery — and the two latent bugs the result path must fix

"Open the result like Bridge's final.md modal" is a **false premise**: an empty grep confirms Bridge
has *no* result viewer either — `openBridge` (`main.js:2234`) is a dispatch/*preview* modal; Bridge
writes `final.md` to disk and back to a pane, never rendering it in-app. Today `dg-final` prints
`final doc → bridge/<runId>/final.md` as a dead **path string with no opener** (the comment at
`main.js:3399` admits it). So a result viewer / clickable link is **new work** — but cheap: the
`tauri-plugin-opener` plugin is *already bundled and initialized* (`Cargo.toml:41`,
`lib.rs:4654`), with no frontend command wired yet. One small `#[command]` + `invoke` makes the path
open in Finder/editor.

Two correctness bugs the result path must close:

1. **The panel hardcodes `final.md` and ignores the verdict.** `delegate_synthesize`/`route_synthesis`
   write `final.md` on **Pass** but `final.HELD.md` on **Hold/Reject** (`lib.rs:1973`, 3733). The card
   always says `final.md` → on a HELD run the link is wrong. Fix: a **completion event** carrying
   `{verdict, path, digest}` (new Tauri event, or extend `delegate-worker-status`). That event is the
   backbone of both the human summary card and a correct link.
2. **Single-wave = report, not apply.** Worker code stays in swept worktrees and is *not* merged
   (`16-01-SUMMARY.md:131`). The summary card must say so plainly ("reviewed N lanes — changes are in
   the report, not applied") so a user never assumes the repo changed. Two-wave merge-back is future.

## Recommendations

1. **Close the summary layer:** add a per-run **completion card** to the panel (verdict pill + digest
   + open-final link). Top priority; it's where the loop currently dead-ends.
2. **Split the digest channel:** keep an agent-facing *submitted, delimited* result turn to the parent
   pane; route the human summary to the card + ambient `✓`. Do NOT remove the pane write (agent needs it).
3. **Emit a completion event `{run_id, verdict, path, digest}`** (new, or extend
   `delegate-worker-status`); stop hardcoding `final.md` so HELD runs link correctly.
4. **Make the result path clickable** via the already-bundled `tauri-plugin-opener` (small wire-up,
   not new infra). Reveal `final.md`/`final.HELD.md` in Finder or open it.
5. **Emit an early `orchestrating` status** on controller-accept so trigger feedback is instant, not
   after the ~120s orchestrate window.
6. **Label single-wave honestly** on the completion card ("report, not applied") until two-wave lands.
7. **Ship the missing in-app trigger** (the promised "Delegate N workers" button) so the human, not
   just an MCP client, can see/initiate — closing the discovery loop the docs already advertise.

## Panel sketch (a diff to the shipped DOM, not a greenfield mock)

```
┌─ Delegations — live workers ───────────────────────[✕]┐  #delegations modal (exists)
│ Headless delegate workers stream their activity here. │  .modal-sub (exists)
│                                                       │
│ ╭─ delegate-2a7f · 3 lanes ─────────── [synthesizing]╮│  NEW run-group header
│ │  ◆ run-w0   [done]  added mul/sub; cargo test 3 ✓  ││  .dg-worker (exists) + pill
│ │     🔧 Edit src/lib.rs   ↳ tool result   ✓ done    ││  .dg-feed / .dg-line (exists)
│ │  ◆ run-w1   [running] writing report…              ││
│ ╰─────────────────────────────────────────────────────╯│
│                                                       │
│ ╭─ ✓ Completion ───────────────────── [PASS] ◀ NEW ─╮│  NEW summary card (the gap)
│ │  3 lanes reviewed · 1 conflict in registry_add     ││  ← the digest, human-readable
│ │  ⚠ report only — changes are NOT applied to repo   ││  ← single-wave honesty
│ │  [ Open final.md ↗ ]   bridge/<run>/final.md       ││  ← opener (plugin already bundled)
│ ╰─────────────────────────────────────────────────────╯│  (verdict-aware: HELD → final.HELD.md)
└───────────────────────────────────────────────────────┘
   ambient: #dg-badge "✓" on the toolbar button (exists)
   agent pane (separate channel): "[delegate:done] 3 lanes → bridge/<run>/final.md" (submitted turn)
```

The completion card is the one new section; the run-group header just clusters existing per-worker
cards by `run_id`. Both render via `textContent` (worker stdout is most-untrusted), preserving the
panel's existing XSS invariant (`main.js:3291`).
