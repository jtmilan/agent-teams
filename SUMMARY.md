---
phase: agent-teams-spike-gate
plan: PRD.md (spike-gated; red-team RETHINK → spike → this UNIFY)
subsystem: orchestration
tags: [agent-teams, multi-harness, cursor, claude, codex, hooks, blocked-state, spike, macos, tauri]
provides:
  - spike-gate verdict — cursor blocked-state is HOOK-DRIVEN, not PTY-scrape (B1 falsified)
  - validated hook-as-approver pattern (detect AND respond) for cursor CLI
  - corrected architecture spine (all three harnesses = hooks; §4 diagram now stale)
  - next-phase agenda: build-vs-fork decision + two re-confirms + spec (B4/B5)
key-files:
  created:
    - apps/agent-teams/SUMMARY.md
    - /tmp/at-spike/.cursor/hooks.json   # ephemeral spike harness
    - /tmp/at-spike/hooks/state.sh
  modified:
    - apps/agent-teams/PRD.md   # red-team verdict + spike recon + SPIKE RESULT appended
key-decisions:
  - "Spike-gate PASSED on its PREMISE (B1 overturned) — architecture is build-ready, not existential"
  - "Cursor = hook-driven (.cursor/hooks.json honored in CLI), zero scraping — flips §4/§5/§10"
  - "hook-as-approver works: beforeShell carries `command`, hook returns {permission:allow} → detect+respond"
  - "B3 build-vs-fork DECIDED: greenfield standalone (user intent) — reference Vibeyard's MIT hook wiring, don't rebuild kanban/editor"
  - "B4 state struct LOCKED (spec): {state, waiting_reason∈approval|question|turn_end|rate_limit, needs_human} — not yet implemented"
  - "B5 reattach OPEN — the remaining spine-shaping gate (detached daemon vs tab-switch retention); resolve in PLAN"
duration: ~1 spike run (cursor-agent --print --trust against project-local .cursor/hooks.json)
completed: 2026-06-02
---

# Agent Teams — Spike-Gate Summary (UNIFY)

**The PRD shipped spike-gated with a RETHINK verdict and ONE GATE: *can blocked-state be reliably detected in a live, interactive Cursor TUI?* The spike ran `cursor-agent --print --trust` against a project-local `.cursor/hooks.json` and the hooks fired *in the CLI* with structured JSON — `sessionStart`, `beforeShellExecution` ×2 (the approval gate, carrying `command`), `afterShellExecution` — and the hook returned `{"permission":"allow"}` and the agent proceeded. The gate's *premise* (B1: "cursor = fragile PTY-scrape, no hook surface") is FALSIFIED. Cursor blocked-state is hook-driven, zero scraping. Architecture is build-ready; remaining blockers are spec + strategy, not existential.**

## What was reconciled

This is a **single-artifact spike loop**, not a PAUL milestone. The "PLAN" is `PRD.md`; the "APPLY" was the spike (artifacts in `/tmp/at-spike/`). There is no `.paul/`, ROADMAP, or phase structure — matching the sibling `apps/bridgespace` flat-SUMMARY convention. Transition machinery is **N/A**.

## Acceptance Criteria Results — per state, not a blanket PASS

THE ONE GATE decomposes into the state enum (`idle│working│blocked│done│error`) + the mode it was tested in. The honest result is **premise-falsified (headline PASS), literal-metric proven-in-principle, two re-confirms open.**

| Criterion | Status | Evidence |
|---|---|---|
| **GATE premise** — B1: "cursor = fragile PTY-scrape, no hooks" | **FALSIFIED** (the win) | `.state.log`: `sessionStart` + `beforeShell`×2 + `afterShell`×2 fired *in the CLI* against project-local `.cursor/hooks.json` |
| `blocked(approval)` via `beforeShellExecution` | **PROVEN** | fired ×2 carrying `command` (the "needs-you" payload); hook returned a decision |
| **hook-as-approver** (detect *and* respond) | **PROVEN** | hook returned `{"permission":"allow"}` → agent proceeded → respond-path works mechanically |
| `done` via `stop` | **NOT PROVEN** | **no `stop` line** in `.state.log`; run errored on `resource_exhausted` before a clean finish |
| `question` | **NOT TESTED** | not emitted by any harness (B4); deferred to spec |
| `error` detection | **PARTIAL** | observed only via stderr (`.cursor.out`: `[resource_exhausted]`), **not** via a hook event |
| **GATE literal metric** — reliable detection in a *live interactive TUI* | **PROVEN-IN-PRINCIPLE only** | ran `--print` (one-shot), **not** true PTY/interactive TUI — the gate's literal wording is unmet pending re-confirm |
| pause-and-*wait-for-human* respond path | **NOT EXERCISED** | spike auto-returned `allow`; the actual pause→human→decision loop never ran end-to-end |
| §9 MVP metrics (≥3 concurrent, <2s, zero-missed) | **NOT TESTED** | future criteria; the spike never touched runtime/queue behavior |

**Net:** the existential question is answered (cursor is hooks, not a scraper) → there *is* a wedge → build-ready. The remaining "open" rows are scope/spec, downgraded from blockers.

## Architecture flip (the most valuable thing this loop records)

| | Plan-as-written | Actual (spike) |
|---|---|---|
| Cursor state source | **PTY-scrape** the approval prompt (§4 diagram, §5, §10 row 1) | **hook-driven** — `.cursor/hooks.json` honored in CLI |
| Framed as | "no hook surface" · "the moat *and* the maintenance liability" | zero scraping; a hooks-wiring job |
| The spine | mixed: claude hooks + codex hooks + cursor scrape | **uniform: all three are hooks** (codex weakest) |

➡ **`PRD.md` §4 / §5 / §10-row-1 are now STALE** and must be revised: the cross-harness state adapter is hook-driven for cursor *and* claude; codex is the weak one (only `notify` = turn-end + an approval policy, no rich hook set). The "fragile, perishable per-CLI-version scraper" risk in §10 largely evaporates.

## Decisions Made

| Decision | Rationale | Impact |
|---|---|---|
| Spike-gate **PASSED** (on premise) | B1 falsified empirically; a real wedge exists over the Vibeyard already installed | unblocks build; the project is no longer "don't build as written" |
| Adapter is **hook-driven across all three harnesses** | cursor honors `hooks.json` in CLI; claude already hook-capable; codex via `notify` | simpler, more robust spine than §4's hooks+scrape hybrid |
| **B3 build-vs-fork = greenfield standalone** (user intent) | own interactive-terminal tool; cursor-as-hooks-wiring made a Vibeyard fork *more* viable, but the user chose greenfield — reference Vibeyard's MIT hook configs, don't rebuild kanban/editor | unblocks the spine build; **B5 (reattach) is the remaining spine-shaping gate** |
| **B4 state struct locked** (spec): `{state, waiting_reason, needs_human}` | mapped from real hook events; `waiting_reason ∈ approval|question|turn_end|rate_limit`; queue ranks `needs_human`: approval > question > turn_end; `rate_limit` → scheduler | adapter contract is fixed before the build; not yet implemented |

## Deviations from Plan

| Type | Count | Impact |
|---|---|---|
| Premise overturned | 1 | B1 (cursor=scrape) falsified → §4/§5/§10 stale; **net-positive** — de-risks the whole project |
| Gate mode mismatch | 1 | gate tested in `--print`, not the *interactive TUI* its wording demands → re-confirm needed |
| Caveats surfaced | 2 | `stop` unproven (run errored); `error` seen via stderr not a hook |
| Real-world signal | 1 | hit cursor `resource_exhausted` → **pain #4 (rate limits) is real**, confirmed live |

**Total impact:** the spike did its job — it killed the existential risk and exposed exactly which sub-claims still need a clean run. No scope creep.

## Files

| File | Change | Purpose |
|---|---|---|
| `apps/agent-teams/PRD.md` | Modified | red-team verdict + spike recon UPDATE + SPIKE RESULT appended (pre-red-team draft kept for reference) |
| `apps/agent-teams/SUMMARY.md` | Created | this reconciliation |
| `/tmp/at-spike/.cursor/hooks.json` | Created (ephemeral) | wired sessionStart/beforeShell/afterShell/stop → `state.sh` |
| `/tmp/at-spike/hooks/state.sh` | Created (ephemeral) | logs `event + payload` to `.state.log`, returns `{permission:allow}` |
| `/tmp/at-spike/{.state.log,.cursor.out}` | Generated | the evidence: hook firings + the `resource_exhausted` stderr |

⚠ Spike harness lives in `/tmp` — **ephemeral, will be reaped.** If the evidence matters, copy `/tmp/at-spike/` into the repo before the next reboot.

## Deferred Items — the next-phase agenda (ordered)

1. **B5 — reattach/daemon** *(the remaining spine-shaping gate — resolve in PLAN)*: app-quit SIGHUP kills all agents; durable reattach needs a detached daemon (tmux/dtach/launchd) **now**, or rename FR-8 to "tab-switch retention." Changes the spine, so decide before/at planning. Pain #3 (context-loss) argues for the daemon.
2. **Re-confirm `stop` on a *clean* finish** — the spike run errored (`resource_exhausted`) before `stop` could fire; `done` detection is unvalidated.
3. **Re-confirm hooks in *true interactive PTY/TUI* mode** — gate was tested in `--print`; prove it in the mode the gate's wording specifies.
4. **B4 — state struct** *(LOCKED at spec, implement in build)*: `{state ∈ idle|working|waiting|done|error, waiting_reason ∈ approval|question|turn_end|rate_limit, needs_human}`; emit `question`; don't rank rate-limit as "blocked" (scheduler's job); claude `Stop` = turn-done ≠ blocked (use `Notification`/`PermissionRequest`).
5. **B2 — re-baseline PRD** to ~10% bridgespace reuse (names + worktree-naming); interactive PTY supervisor is net-new — the hard part. Fold into PRD v2.
6. **Exercise the pause→wait-for-human→decision path end-to-end** (spike only auto-`allow`'d).
7. **codex hook coverage** — only `notify` + approval policy; weakest of the three, needs its own validation.
8. **Worktree cleanup** policy (FR-7 isolation lifecycle).

## Issues Encountered

| Issue | Resolution / Status |
|---|---|
| cursor `[resource_exhausted]` mid-run | not a bug — a **real rate limit** (confirms pain #4); blocked a clean `stop` → re-confirm needed |
| gate tested in `--print` not interactive TUI | docs + global `hooks.json` + the user's RTK `preToolUse` hook strongly imply CLI-interactive honors hooks; **re-confirm** before relying on it |

## Next Phase Readiness

**Ready:** the spine is de-risked — cross-harness state is hook-driven and real for cursor. The adapter (the only durable asset) is now a wiring job, not a research project.
**Concerns:** `stop`/interactive re-confirms outstanding; codex hook set is thin; §4/§5/§10 of the PRD are stale and need a revision pass.
**Blockers:** none *existential*. B3 (build-vs-fork) **decided = greenfield**; B4 struct **locked**. Remaining spine-shaping gate: **B5 reattach** (detached daemon vs tab-switch retention) — resolve in PLAN.

**Next action:** `/paul:plan` — spine MVP (hook-driven adapter + ranked queue, claude+cursor); PLAN resolves **B5**. Then: clean re-confirm run (`stop` + interactive PTY) · revise PRD §4/§5/§10 + re-baseline B2 → v2.

---
*Loop closed (single-artifact spike loop): PLAN (PRD) ✓ → APPLY (spike) ✓ → UNIFY ✓*
*No separate STATE.md — flat project, loop position recorded here (matches sibling `apps/bridgespace`). Transition N/A (no ROADMAP/phase structure).*
*Completed: 2026-06-02*
