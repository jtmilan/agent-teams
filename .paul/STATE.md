# Agent Teams — STATE

## Current Position

Milestone: v1 — BridgeMind UX — 🟡 IN PROGRESS (Phase 03 ✅; Phase 04 ✅ merged to main PR #4; Phase 05 1/3 — 05-01 HUD ✅ merged PR #5)
Phase: 04 — Team Orchestration ✅ COMPLETE (merged to main, PR #4) · 05 — HUD/Scheduler/Voice 🟡 IN PROGRESS (05-01 ✅ merged PR #5; 05-02 Scheduler next)
Plan: 04-01 ✅ (90ac3f7) · 04-02 persistence/resume ✅ · 04-03 Bridge ✅ (403ee50) · **05-01 HUD ✅ merged → main (commit bf8b8aa, PR #5; main HEAD d837882)** · 05-02 Scheduler next · 05-03 Voice TBD
Status: **Phase 04 implementation COMPLETE** (3/3 plans closed). 04-03 Bridge orchestrator: talk to one bridge → headless claude synthesizes a tailored task per pane → read-only preview → dispatch per-pane (broadcast stays the dumb primitive). Synthesizer mechanic PROVEN headlessly. core 17 + app 5 tests pass; cargo check + node --check green. **Phase 04 merged to main (PR #4, 2026-06-03).** The GUI-verify checklist (04-03-SUMMARY) was the user's pre-merge gate — not separately recorded in docs at merge. Phase-04 work was on `feat/agent-teams-phase04` in EXCLUSIVE worktree `~/Personal/agent-teams-phase04-wt` (a sibling session collided on the shared main checkout — see [[multi-session-worktree-collision]]). Prior: 🚢 v0.1.1 RELEASED 2026-06-03 (D18).
Prior: **v0.1.0 RELEASED 2026-06-03** — tag v0.1.0 + GitHub Release (private repo) with arm64 .dmg. Release-readiness audit (1 blocker/7 warns/8 polish): blocker FIXED (hooks now bundled as app resources + staged at runtime; {{WRITER}} quoted for spaced paths), cleanups applied (mac-only targets, real Cargo metadata, root README+MIT LICENSE, stale ~/Memory sibling retired). core 11 tests pass; bundle verified end-to-end. Phase 04 = 3 plans; 1/3 done.
Last activity: 2026-06-03 — released v0.1.0 then v0.1.1 (GUI-PATH spawn fix); release UNIFY'd → .paul/RELEASE-v0.1.1-SUMMARY.md. STATE/ROADMAP refreshed 2026-06-03 (PR #4 Phase 04 + PR #5 05-01 HUD both merged; main HEAD d837882; 0 open PRs) ahead of the UI/aesthetics pass. Then 🚢 **v0.1.2 RELEASED 2026-06-03** — first-class UI (#6 design tokens/a11y/icons) + polish (#7 D/E/F) + **Bridge fan-in** (#8 round-trip synth); tag v0.1.2, cut from main `4370265`. See .paul/RELEASE-v0.1.2-SUMMARY.md. Then 🚢 **v0.1.3 RELEASED 2026-06-03** — Bridge output → `<workspace folder>/bridge/<timestamp>/` (#9 findable, git-visible); tag v0.1.3 (Latest), arm64 .dmg; cut from main `8001b07`. See .paul/RELEASE-v0.1.3-SUMMARY.md. Then **04-04 cursor-resume follow-up CLOSED 2026-06-03** — planned create-chat→`--resume` REVERTED (cursor rejects empty chats); real fix = **per-pane harness persistence + reopen safety net** → cursor↔claude resume parity (GUI-verified). PR #11 (revert) + PR #12 (the two fixes). See .paul/phases/04-team-orchestration/04-04-SUMMARY.md. Then **PRD improved** — Context Router (MCP) analysis (9-agent validate→critique→synthesize→verify; `.paul/analysis/context-router-mcp.md`) folded into PRD §14 + §11/§12 (PR #13 unify docs, PR #14 PRD). Then 🚢 **v0.1.4 RELEASED 2026-06-03** — cursor-resume parity shipped; tag v0.1.4 (Latest), arm64 .dmg, cut from main `92d2300` (PR #15 bump). See .paul/RELEASE-v0.1.4-SUMMARY.md. Now **05-02 Scheduler PLAN created** — proactive admission cap (D33) + Session Run Log; awaiting APPLY.

Progress:
- Milestone v0.1: [██████████] 100% (Spike ✅, Spine ✅, Supervisor+Queue ✅) — SHIPPED
- Milestone v1: [████████▱▱] ~80% (Phase 03 ✅; Phase 04 ✅ merged PR #4; Phase 05 1/3 — 05-01 ✅; UI overhaul + Bridge fan-in shipped in v0.1.2)
- Phase 04 (Team Orchestration): [██████████] 100% — 04-01 ✅, 04-02 ✅, 04-03 ✅; merged to main (PR #4)
- Phase 05 (HUD/Scheduler/Voice): [███▱▱▱▱▱▱▱] ~33% — 05-01 HUD ✅ merged (PR #5); 05-02 Scheduler / 05-03 Voice remain
- Off-phase ship: 🚢 **v0.1.2** — first-class UI (#6/#7) + Bridge fan-in (#8); unplanned task, no phase transition (cf. v0.1.1)

## Loop Position

```
PLAN ──▶ APPLY ──▶ UNIFY
  ✓        ○        ○     [05-02 Scheduler PLAN created — awaiting APPLY]
```
Phase 00 Spike ✓ · 01 Spine ✓ · 02 Supervisor+Queue ✓ (v0.1) · 03 Workspaces+Browser ✓ · 04 Team Orchestration ✅ (3/3, PR #4; + 04-04 cursor-resume PR #11/#12) · 05 HUD/Scheduler/Voice 🟡 (05-01 HUD ✅ PR #5; **05-02 Scheduler PLANNED**; 05-03 Voice TBD).
PR: #4/#5/#11/#12 merged · #13 (unify docs) · #14 (PRD §14 Context Router) · #15 (v0.1.4 bump) merged. **0 open PRs.** main HEAD `92d2300` (+ unify-docs branch for 05-02 plan pending).

### Git State
Branch: main (`611fa9a`). Merges: PR #1 (Phase 03+04-01), PR #2 (release/v0.1.0 → dca35f8), PR #3 (fix/gui-path-spawn → 869ad20), PR #4 (Phase 04 Team Orchestration; 403ee50 Bridge), PR #5 (Phase 05-01 HUD; bf8b8aa), PR #6 (UI design system; bdb1bcd), PR #7 (UI polish D/E/F + v0.1.2 bump), PR #8 (Bridge fan-in), PR #9 (Bridge output → workspace folder; 963d667), PR #10 (04-04 create-chat resume — BAD, reverted), PR #11 (revert #10; 280fd7f), PR #12 (per-pane harness 44e0603 + safety net a1879f5; merge 611fa9a). **0 open PRs.**
Tags: **v0.1.0** (dca35f8) · **v0.1.1** (869ad20) · **v0.1.2** (4370265) · **v0.1.3** (8001b07) · **v0.1.4** (92d2300, Latest — cursor-resume parity, arm64 .dmg). Older demoted.
Key commits: 618bd63 (bundle hooks + polish) · 16674b0 (GUI PATH fix) · 403ee50 (04-03 Bridge UI) · d837882 (05-01 HUD) · 44e0603 (per-pane harness) · a1879f5 (reopen safety net) · 611fa9a (main HEAD).
Note: `gh` requires `env -u GITHUB_TOKEN`. ⚠️ `gh pr merge` can merge only the FIRST branch commit if later pushes raced — ALWAYS verify `git merge-base --is-ancestor <sha> origin/main` after a PR merge (PR #11 stranded 2 commits this way; recovered via PR #12). Direct `git push origin main` is blocked by the auto-mode classifier (PR-only workflow).

## Decisions

| # | Decision | Source |
|---|---|---|
| D1 | Hook-driven adapter (not headless-stream, not PTY-scrape) | spike |
| D2 | B1 overturned — cursor is hook-driven, zero scraping | spike |
| D3 | B3 = greenfield standalone (reference Vibeyard hooks, don't fork) | user |
| D4 | State struct `{state, waiting_reason∈approval\|question\|turn_end\|rate_limit, needs_human}` | spec (B4) |
| D5 | MVP harnesses = claude + cursor; codex later | spec |
| D6 | State files in app-support dir, never the repo | Tier-6 |
| D7 | B5 reattach = **within-session retention** (PTY in Rust core; survives in-app nav); cross-restart daemon → v1 | RESOLVED (goal 2026-06-02) |
| D8 | **Tauri** stack confirmed (Rust core + web UI + xterm.js) | LOCKED (goal 2026-06-02) |
| D12 | Goal: deliver MVP = Phase 02 (local working app); phases 03/04 (v1/v2) are post-MVP | goal 2026-06-02 |
| D9 | **`needs_human` = the hook's POLICY decision (defer non-allowlisted), NOT the event type** — `beforeShell` fires on every command; auto-allow ⇒ empty queue ⇒ no product | advisor 2026-06-02 |
| D10 | **Model A** (MVP): hook detects + defers → harness's native prompt → human answers in live PTY; **no app-side approval UI** (Model B) until Phase 02+ | advisor 2026-06-02 |
| D11 | Phase 01 build is **Rust** (`core/state-adapter`) — low-regret core under any UI framework; ratify at plan approval | this plan |
| D15 | **Worktree scoping = git-root detect + cone sparse-checkout** (subfolder targets materialize only that subtree); worktree root at `<git_root>/.agent-teams-worktrees/<id>` | Phase 04 / 04-01 |
| D16 | **Hooks ship as Tauri `bundle.resources` (map form → `$RESOURCE/hooks`), staged at runtime to a writable exec-bit-correct dir; `{{WRITER}}` quoted in templates** for spaced bundle paths. Packaged app no longer depends on the source tree. | v0.1.0 release |
| D17 | **First release = unsigned ad-hoc arm64 .dmg**, private GitHub Release; Gatekeeper via `xattr -dr com.apple.quarantine`. Signing/notarization (paid Apple Dev) deferred; universal/Intel deferred. | v0.1.0 release |
| D18 | **GUI launch loses shell PATH** → `Supervisor::spawn` injects a PATH (login-shell PATH + prepend /opt/homebrew/bin, /usr/local/bin, ~/.local/bin, ~/.cargo/bin) so claude/cursor resolve. Login-shell capture alone was insufficient here; the explicit prepend is load-bearing. | v0.1.1 fix |
| D19 | **Resume is CONVERSATION-level, not full git-state persistence.** Harnesses persist transcripts cwd-path-keyed (`~/.claude/projects/`), surviving worktree delete. A CLEAN worktree still resets to committed git state on restart; the existing dirty-keep sweep preserves uncommitted files. Do not over-claim "persistence". | 04-02 |
| D20 | **Session id is frontend-owned + persisted in localStorage; backend stays stateless across restart** (state_root is wiped on startup, D7). Resume = a frontend-driven replay (pass stored id + resume flag), NOT a live-PTY reattach. | 04-02 |
| D21 | **claude resume = dictated `--session-id <uuid>` (create) + `--resume <uuid>` (reopen); cursor = `--continue`** (no settable id; resumes most-recent-in-cwd, 1:1 with the pane). `session_args()` is a pure, unit-tested arg-builder. Proven headless before plumbing (BANANA round-trip incl. worktree delete+recreate). | 04-02 |
| D22 | **Orchestrator synthesizer = headless `claude -p --output-format json --no-session-persistence`** (HOME cwd, injected PATH, stdin nulled). Two-layer parse: envelope JSON → `.result` → inner `[{id,task}]`. Broadcast (⇉) stays the dumb same-to-all primitive; the Bridge is the smart split. | 04-03 |
| D23 | **Preview-then-dispatch, fail-safe.** Backend returns the {id,task} mapping; frontend shows a READ-ONLY preview, then dispatches each task to its own pane via `send_input`. `parse_dispatch` Errs on unparseable/zero-match → UI dispatches NOTHING (no garbage to N agents). | 04-03 |
| D24 | **Per-pane focus is request-only** (Bridge UI inputs, not persisted; no per-pane role in the data model). Synthesis is **claude-only**; cursor panes only RECEIVE dispatched tasks. One-shot synthesize→dispatch; no multi-turn relay (that's ROADMAP v2 Context Router/MCP). | 04-03 |
| D25 | **Phase 05 = 3 plans, HUD-first**: 05-01 HUD → 05-02 Scheduler (429) → 05-03 Voice. HUD leads on lowest new-tech risk + pure leverage over the shipped queue; PRD "pull voice earlier" = v1-not-v2 (already satisfied), not voice-before-HUD within the phase. | Phase 05 / 05-01 |
| D26 | **HUD (05-01) = backend-driven, asset-free, command-free.** Tray badge + notifications run off a 1s backend timer sharing `compute_queue` with `list_queue` (one ranking, correct window-hidden). Tray icon = template `Image` generated in code (no asset; tauri.conf untouched). `invoke_handler![]` untouched. Notifications edge-triggered + focus-suppressed; name workspace **id** not Name (D12); RateLimit excluded (→ Scheduler 05-02, D4). `app/src-tauri` made own `[workspace] resolver=2` (nested-worktree build fix). | Phase 05 / 05-01 |
| D27 | **UI = centralized CSS design-token system** (surfaces/elevation ladder, accent + semantic colors, 4pt spacing, type scale, motion tokens); **icons = inline Lucide SVG sprite** (no emoji, `currentColor`); **`WS_PALETTE` = identity-only ramp** so a workspace's identity dot can never be mistaken for a status color (amber/green/red reserved for status). Sourced from 2 deep design audits. | v0.1.2 (unplanned UI ship) |
| D28 | **a11y baseline:** fix WCAG-AA contrast (`--muted`→#828ea3, dark `--on-accent` ink on accent buttons — white failed at 3.22:1); global `:focus-visible` ring; `prefers-reduced-motion` kills movement. Entrance animations are CSS keyframes that replay on `display`-flip (entrance-only — `.hidden` removes the element so exit can't animate). | v0.1.2 |
| D29 | **Bridge fan-in = file-convention round-trip** (EXTENDS D24, pulls v2 Context Router fan-in forward). Dispatch tells each agent to write `<run-dir>/<pane>.md`; `bridge_synthesize` reads them → headless claude → `<run-dir>/final.md` (save + open). Run persists in localStorage across modal close. **GOTCHA:** `send_input` types raw bytes into the TUI where `\n` submits → task+instruction must be ONE line, single trailing `\n`. | v0.1.2 / PR #8 |
| D30 | **KNOWN BUG (deferred fix):** `send_input` (lib.rs:248) has no `is_alive` gate → dispatch/broadcast to a dead pane (e.g. failed `claude --resume`) writes into a dead PTY silently; dead panes also don't surface as `error` state, so the new error red-dot (D27) never lights for them. Fix = gate on `is_alive` + surface "N panes dead, skipped" + mark dead panes error. Not in v0.1.2. | v0.1.2 testing |
| D31 | **cursor resume = correct per-pane harness + `cursor-agent --continue` + on-disk safety net** (OVERTURNS the 04-04 create-chat idea). `create-chat` makes an EMPTY chat and `--resume <empty-id>` is REJECTED → broke every new cursor pane (reverted, PR #11). Real bug was **per-pane harness not persisted** (`at_workspaces` kept only the workspace default → a mixed workspace reopened its cursor pane as `claude --resume <uuid>` → red error). Fix: persist `harnesses[]`, reopen each pane with its own harness. cursor stores chats at `~/.cursor/chats/<md5(abs-cwd)>/<uuid>/` (cwd-keyed, survives worktree delete); with the right harness, `--continue` resumes it (GUI-verified). | 04-04 |
| D32 | **Reopen safety net** (`spawn_workspace`): resume ONLY if a session exists on disk, else start fresh — claude no `<id>.jsonl` → `--session-id <id>` (fresh, id-stable); cursor no `md5(cwd)` chat dir → no `--continue`. Both downgrades ARE the existing fresh-create arg paths → strictly additive, can't introduce a new spawn failure; touches only reopen-of-missing-session. Kills the red error even on un-migratable pre-fix workspaces. | 04-04 |
| D33 | **Scheduler (05-02) = PROACTIVE admission cap, NOT reactive 429 detection.** Cap concurrent `working` agents to `max_concurrent` (default 3); over-cap spawns QUEUE (no PTY) + auto-admit on the existing 1s HUD timer when a working slot frees; `run_now` overrides; durable **Session Run Log** `runs.jsonl` (sibling of state_root). Chosen because rate_limit detection doesn't exist — it's stderr-text not a hook (SIGNALS.md:50/63), never wired; a cap on the existing `working` signal avoids 429s without fragile per-harness PTY-text parsing. Gates SPAWNS only (can't suspend live agents; transient over-cap when a blocked agent resumes is accepted). The adapter's RateLimit slot stays unfed. | Phase 05 / 05-02 |

## Session Continuity

Last session: 2026-06-03
Stopped at: **05-02 Scheduler PLAN created** (`.paul/phases/05-hud-scheduler-voice/05-02-PLAN.md`), awaiting APPLY. Approach locked by user: **proactive admission cap** (D33) — cap concurrent `working` agents (default 3); over-cap spawns queue + auto-admit on the 1s HUD timer; `run_now` override; durable Session Run Log (`runs.jsonl`, sibling of state_root). Chosen over reactive 429 detection because rate_limit is stderr-text/never-wired (SIGNALS.md:50/63). 3 tasks (run-log core / admission backend / Scheduler UI); autonomous=false (GUI gate AC + the max=1 spawn-3 test). Just before this: 🚢 **v0.1.4 RELEASED** (cursor-resume parity, tag Latest, .dmg from `92d2300`); **PRD improved** with §14 Context Router (MCP) phased plan (grounded analysis at `.paul/analysis/context-router-mcp.md`; PR #13/#14). Per that analysis: finish milestone v1 (05-02 Scheduler → 05-03 Voice) BEFORE opening v2 MCP. Build the Run Log WITH the scheduler (its first consumer) — also feeds the future MCP/Context-Router.
Next action: `/paul:apply .paul/phases/05-hud-scheduler-voice/05-02-PLAN.md` (after user approval). Then 05-03 Voice, then v2 MCP Phase A.
Resume file: `.paul/phases/05-hud-scheduler-voice/05-02-PLAN.md`
--- (prior) ---
Stopped at: **05-01 HUD CLOSED + merged to main** (which also has Phase 04 merged). Commit bf8b8aa, **PR #5 merged → main (HEAD d837882)**. Rebase resolved 2 conflicts: lib.rs (kept BOTH Bridge orchestrator + HUD; invoke_handler has both) + this STATE.md. `cargo check` app ✓ post-merge. Next: `/paul:plan` 05-02 Scheduler.
Resume file (Phase 05): .paul/phases/05-hud-scheduler-voice/05-01-SUMMARY.md
--- (Phase 04, from main) ---
Stopped at: **Phase 04 implementation COMPLETE** (04-01/02/03 all closed). On `feat/agent-teams-phase04` in EXCLUSIVE worktree `~/Personal/agent-teams-phase04-wt`. core 17 + app 5 tests pass; node --check green. GUI-verify pending (resume + Bridge).
Next action: open PR `feat/agent-teams-phase04` → main; user runs the GUI-verify checklist (04-03-SUMMARY) then merges. Then Phase 05 (HUD/Scheduler/Voice).
Resume file: .paul/phases/04-team-orchestration/04-03-SUMMARY.md
Resume context: ⚠️ MULTI-SESSION repo — do NOT work in the shared main checkout; use the dedicated worktree (a sibling session collided once, scattering commits; recovered via reflog — see [[multi-session-worktree-collision]]). `feat/agent-teams-phase04` is locked to the dedicated worktree. Phase 04 = scoped worktrees (04-01) + resumable conversations (04-02, D19–D21) + Bridge orchestrator (04-03, D22–D24). GUI-verify is the user's gate before merge (cannot drive Tauri headlessly). `gh` needs `env -u GITHUB_TOKEN`. Phase 05 = HUD/Scheduler/Voice.
Stopped at: 🚢 v0.1.1 RELEASED (Latest) — GUI-launch agent spawn fixed (PATH injection), user-verified. Release loop UNIFY'd → .paul/RELEASE-v0.1.1-SUMMARY.md. Release was an unplanned ship task atop closed 04-01; NO phase transition (Phase 04 still 1/3).
Next action: `/paul:plan` Phase 04 Plan 04-02 (persistent/resumable sessions — claude --resume on reopen)
Resume file: .paul/RELEASE-v0.1.1-SUMMARY.md (release) · .paul/phases/04-team-orchestration/04-01-SUMMARY.md (last plan)
Resume context: v0.1.1 shipped from main (4c15661). Phase 04 = Team Orchestration (3 plans); 04-01 ✅, next 04-02 persistence/resume, then 04-03 orchestrator (headline). Deferred (see RELEASE summary): signing/notarization, universal/Intel, state-writer python3 dep, needs_human amber dot, ~/Memory source bundle-id (latent), repo private. Gotchas: `gh` needs `env -u GITHUB_TOKEN`; arm64-only + unsigned (xattr). Phase 05 = HUD/Scheduler/Voice.

## Notes

- Flat→scaffold transition: this project ran Phase 00 (spike) as a flat PRD+SUMMARY loop, then graduated to full `.paul/` at Phase 01 (user choice). The flat `SUMMARY.md` at project root IS the Phase 00 summary — not migrated, referenced in place.
- Spike artifacts in `/tmp/at-spike/` are EPHEMERAL — Task 2 of Plan 01-01 ports `state.sh` into `core/hooks/` before they're reaped.
