# PAUL Session Handoff

**Session:** 2026-06-03 (→ 16:03 PDT)
**Phase:** 05 — HUD/Scheduler/Voice (milestone v1, in progress)
**Context:** Cursor-resume fix saga → v0.1.4 release → Context-Router (MCP) PRD analysis → 05-02 Scheduler planned
**main HEAD:** `6ca08c6` · **0 open PRs** · **Latest tag:** v0.1.4

---

## Session Accomplishments

- **Fixed cursor↔claude resume parity (04-04 follow-up), end-to-end:**
  - Verified the planned `create-chat`→`--resume` approach **breaks every new cursor pane** (cursor rejects empty chats) — caught it in GUI test (fresh 5-pane cursor workspace erred on all 5). **Reverted** (PR #11, `280fd7f`).
  - Diagnosed the *real* recurring bug: **per-pane harness was never persisted** — `at_workspaces` stored only the workspace default, so a mixed workspace reopened its cursor pane as `claude --resume <uuid>` → red "No conversation found." **Fixed** (PR #12): persist `harnesses[]`, reopen each pane with its own harness (`44e0603`) + **reopen safety net** (`a1879f5`).
  - **GUI-verified by user** (ws25346x0): claude p0–p3 resumed, cursor p4 `--continue` restored its conversation content, zero red errors.
  - Recovered a **botched `gh pr merge`** (PR #11 merged only the first branch commit → 2 commits stranded) via PR #12; codified the `git merge-base --is-ancestor` post-merge check in STATE.
- **UNIFY'd 04-04** — `04-04-SUMMARY.md` + STATE/ROADMAP (PR #13).
- **🚢 Released v0.1.4** — bumped 3 manifests + Cargo.lock (0.1.3→0.1.4), built arm64 `.dmg`, tagged `v0.1.4` (Latest), GitHub Release with asset (PR #15). `.paul/RELEASE-v0.1.4-SUMMARY.md`.
- **Context Router (MCP) deep analysis** — ran a 9-agent workflow (validate→critique→synthesize→adversarial-verify, verdict *ship-with-fixes*) over the bridge-synthesized PRD (`bridge/2026-06-03-121731/final.md`). Wrote `.paul/analysis/context-router-mcp.md`. **Folded into the master PRD** as **§14** + rewritten §11/§12 (PR #14).
- **Planned 05-02 Scheduler** — `.paul/phases/05-hud-scheduler-voice/05-02-PLAN.md`; STATE/ROADMAP updated; D33 recorded (PR #16). **APPLY NOT run** (code not built).
- Multiple local `bun tauri build` → install-to-`/Applications` cycles for GUI verification.
- Delivered a remaining-phases overview + parallelism map + a copy-paste GOAL prompt.

---

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| **D31** cursor resume = correct per-pane harness + `--continue` + on-disk safety net | create-chat makes empty chats → `--resume` rejected; real bug was unpersisted harness | Shipped in v0.1.4 |
| **D32** Reopen safety net — resume only if session exists on disk, else fresh | Both downgrades ARE the fresh-create arg paths → strictly additive, no new failure mode | Kills the red error even on un-migratable workspaces |
| **D33** Scheduler = **proactive admission cap**, NOT reactive 429 detection | rate_limit is stderr-text, never wired (SIGNALS.md:50/63); a cap on the existing `working` signal avoids 429s without fragile PTY parsing | Locks 05-02 scope; adapter's RateLimit slot stays unfed |
| Context Router = **native-first local MCP**, NOT BridgeMind-compat | Native tools deliver the whole value; compat aliases need a Task model we lack (`create_task` unsupportable) | PRD §14; CUT Kanban, DEFER BridgeMCP-compat |
| MCP is **v2, gated behind milestone v1** | PRD §12 warns against leading with parity; finish the wedge (Scheduler+Voice) first | Sequencing in §14 |
| Session Run Log built **with** the Scheduler (its first consumer), not standalone | In-memory admission suffices for one app session (state_root wiped on restart); the log is a 3-consumer enabler, not a hard gate | 05-02 Task 1 |

---

## Gap Analysis with Decisions

### 05-02 Scheduler — APPLY not executed
**Status:** OPEN (next action)
**Notes:** Plan is created + merged (PR #16) but **no code built** — confirmed 0 scheduler code in lib.rs/main.js, no SUMMARY, clean tree. `/paul:unify` was fired prematurely and correctly refused (loop is `PLAN ✓ APPLY ○`).
**Effort:** 3 tasks, autonomous=false (GUI gate).
**Reference:** `@.paul/phases/05-hud-scheduler-voice/05-02-PLAN.md`

### `turnend`/`ratelimit` projection bug
**Status:** CREATE (independent quick fix; also an MCP-Phase-A prereq)
**Notes:** `compute_queue` emits `turnend`/`ratelimit` via `format!("{:?}").to_lowercase()` (lib.rs:373-377) — off-spec vs `turn_end`/`rate_limit` everywhere else. Frontend impact cosmetic (free-text label). Fix BEFORE any MCP golden fixture.
**Effort:** XS. **Reference:** `@.paul/analysis/context-router-mcp.md` (C-2)

### D30 — dead-pane dispatch
**Status:** DEFER (still open)
**Notes:** `send_input` has no `is_alive()` gate → dispatch to a dead pane vanishes silently; dead panes don't surface as `error`. Fix on the mutation path; also relevant to MCP-B.
**Effort:** S. **Reference:** STATE D30

### 05-03 Voice — not started
**Status:** OPEN (needs plan + STT-engine decision)
**Notes:** Speak-the-reply to top-of-queue → inject into the blocked agent's PTY. Decision needed: whisper.cpp sidecar vs macOS Speech.
**Effort:** 1–2wk.

### MCP A→B→C — not started
**Status:** DEFER (v2, after v1)
**Notes:** Phase B is the real underestimate (2–3wk: net-new Unix socket + Keychain + loopback HTTP + gate + Settings UI). SDK = `rmcp` (Rust, tokio; pin 1.x).
**Reference:** `@PRD.md` §14 · `@.paul/analysis/context-router-mcp.md`

---

## Open Questions

The 5 product decisions in PRD §14 / analysis §7 (human-only calls):
1. Accept gating MCP behind milestone v1? (this session's working assumption: yes)
2. Cut BridgeMCP-compat entirely vs defer?
3. stdio-only + euid forever, or HTTP+Bearer at all?
4. Ship the `turnend`→`turn_end` fix standalone now, or fold into MCP-A?
5. Watch Wall companion now, or hold?

Plus: **05-03 Voice STT engine** (whisper.cpp vs macOS Speech) — a checkpoint:decision for that plan.

---

## Reference Files for Next Session

```
@.paul/STATE.md
@.paul/phases/05-hud-scheduler-voice/05-02-PLAN.md     # next: APPLY this
@.paul/analysis/context-router-mcp.md                  # MCP grounding + 5 open decisions
@PRD.md                                                # §14 Context Router phased plan
@.paul/RELEASE-v0.1.4-SUMMARY.md
@app/src-tauri/src/lib.rs                              # AppState:16, compute_queue:359 (turnend bug :373-377), default_registry_path:96, HUD timer ~830-855
@core/state-adapter/src/lib.rs                         # State::Working (the cap counts), rank:158
@core/hooks/SIGNALS.md                                 # rate_limit = stderr-text, never wired (50/63)
```

---

## Prioritized Next Actions

| Priority | Action | Effort | Gate |
|----------|--------|--------|------|
| 1 | **APPLY 05-02 Scheduler** (`/paul:apply` the plan) → build 3 tasks → GUI gate (max=1, spawn 3) → UNIFY | M | GUI |
| 2 | **Quick fix:** `turnend`→`turn_end` projection (lib.rs:373-377) — independent, MCP-A prereq | XS | unit |
| 3 | **D30 fix:** `is_alive()` gate on `send_input` | S | unit |
| 4 | **05-03 Voice** — plan (STT decision) → apply | 1–2wk | GUI |
| 5 | Release **v0.2** for completed v1; then **MCP-A → B → C** | L | — |

**Parallel-safe lanes (disjoint files, own worktree):** quick-fix bundle (#2+#3, surgical lib.rs) · MCP-A new crates (`core/mcp` + `agent-teams-mcp`) · Watch Wall (frontend). Everything else funnels through lib.rs + main.js → serialize.

---

## State Summary

**Current:** Phase 05, Plan 05-02 — `PLAN ✓ APPLY ○ UNIFY ○` (planned, not built). milestone v1 ~85%.
**Next:** `/paul:apply .paul/phases/05-hud-scheduler-voice/05-02-PLAN.md`
**Resume:** `/paul:resume` then read this handoff.

**Workflow gotchas:** `gh` needs `env -u GITHUB_TOKEN`; direct push to main is BLOCKED (PR-only); verify `git merge-base --is-ancestor <sha> origin/main` after every PR merge; build = `bun tauri build` (unsigned arm64 .dmg, `xattr -dr com.apple.quarantine`); GUI verification is the human's gate.

---

*Handoff created: 2026-06-03 16:03 PDT*
