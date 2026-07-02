# PAUL Session Handoff

**Session:** 2026-06-26 → 2026-06-27 — multi-feature session (Cline harness, BridgeAgent MCP, Sentry, UI-armable send-input)
**Phase:** cross-cutting (harness layer · 06-mcp-context-router · app). All work MERGED to `main` `befa7ad`.
**Context:** Four self-contained features built end-to-end (2-agent investigations → multi-agent/solo implementation → adversarial review → tests → PR → merge → both apps rebuilt). Each shipped default-OFF / inert.

---

## Session Accomplishments

- **Cline harness (#265, merged)** — 6th harness, state-blind (modeled on OpenCode). Interactive `cline -i`, headless worker `cline -c <cwd> [-m] <prompt>` (act-mode + auto-approve). Built via 5 disjoint-file agents → shared spec → central compile + adversarial review; closed-match exhaustiveness across ~16 sites (TWO `Harness` enums). Workspace + 65 frontend tests green.
- **Cline MCP injection (#265, merged)** — cline panes get the agent-teams MCP server. cline has NO per-cwd `.mcp.json` → per-pane `--config <root>` + transport-nested `cline_mcp_settings.json` (a state SIBLING, survives the wipe) + `providers.json` auth-seed from `~/.cline`. CLI-smoke-verified.
- **BridgeAgent MCP injection (#265, merged)** — every non-worker pane (claude/cursor/commandcode/cline) gets a 2nd `bridgeagent` MCP server (`bridge mcp serve`) for cross-agent comms. Auto-detected binary (`~/.bridgeagent/bin/bridge` → `~/.local/bin/bridge`, `$AGENT_TEAMS_BRIDGEAGENT_BIN` override), portable + default-off via the `{{BRIDGEAGENT}}` template fragment (kept std-only — no serde in the shipped lib).
- **Sentry crash monitoring (#266, merged)** — GUI-app only. DSN baked at build via `option_env!("AGENT_TEAMS_SENTRY_DSN")` (never committed; `.sentry-dsn` gitignored; `install-app.sh` loads it). `send_default_pii:false`. Default-OFF/inert. Both apps built INERT (no DSN).
- **UI-armable agent→agent send-input (#267, merged)** — `team_send_input` (Coordinator pane → another pane's PTY) made interactive: a 2nd `agent-teams-mcp-coordinator` phase-b sidecar (capability-by-role; pane sidecar stays read-only) + a NARROW `send_input_enabled` gate decoupled from `allow_mutations` (fresh-read in app + daemon) + a confirm-gated Settings toggle. core/mcp 68 · daemon 105 · sidecar 44 · app 271 green.
- **UNIFY (#268, open)** — SUMMARY + STATE reconcile for the send-input loop.
- **Apps**: prod `Agent Teams` + dev `Agent Teams Dev` rebuilt from main (prod-first/dev-last to avoid the updater freeze); dev launched. All 4 features verified present in both bundles (cline strings, bridgeagent template, sentry baked-dsn=0, coordinator sidecar + send_input cmd).
- **BridgeAgent fix (host-side)** — `uv tool install --force 'bridgeagent[mcp]==0.16.4'` installed the missing `mcp` Python SDK into BridgeAgent's uv-tool venv (its "requires the 'mcp' Python SDK" error was BridgeAgent-side, not our config).

---

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| Cline modeled on OpenCode (state-blind, positional prompt, `-m`) | Closest existing template; ground-truthed from real `cline --help` | Clean fit, no new harness machinery |
| Cline MCP via per-pane `--config` root + auth-seed | cline has no per-cwd MCP file; `--config` relocates the auth token | Correct per-pane env; re-seed each spawn (token ~1h) |
| BridgeAgent inject = auto-detect + `{{BRIDGEAGENT}}` template fragment (string, not serde) | Portable/default-off; keep state-adapter lib std-only | No hardcoded path in the public repo |
| Sentry: compile-time `option_env!` DSN, PII off, GUI-only | Public-repo-clean (DSN never committed); privacy | Inert by default; operator arms via `.sentry-dsn` |
| send-input: 2nd coordinator binary (not phase-b in shared sidecar) | Least privilege — non-coordinators never advertise mutation tools | Capability-by-role kept |
| send-input: narrow `send_input_enabled` decoupled from `allow_mutations` | Arming send-input must not widen the whole mutation surface | One-flip arm; small blast radius |
| All merges via gh CLI as jtmilan; agents never merge | Browser session = jtmilanest (no rights); policy hook blocks agent merges | Operator runs each merge one-liner |

---

## Gap Analysis with Decisions

### send-input end-to-end GUI-verify (AC-7)
**Status:** DEFER → operator-owned
**Notes:** Spawn a Coordinator-role pane (gets the phase-b tool) + a target pane → arm the Settings toggle → `team_send_input{id,text}` lands in the target PTY; negatives (off→SEND_INPUT_DISABLED, non-coordinator→FORBIDDEN, dead→DEAD_PANE). Apps are built + dev launched; can't be faked.
**Reference:** `@.paul/phases/06-mcp-context-router/06-send-input-arm-SUMMARY.md`

### send-input hardening (no-self / no-worker-target guards + audit log)
**Status:** DEFER → additive follow-up
**Notes:** Feature is already coordinator-gated + arm-gated + default-off; these harden further (reject self/worker targets; append per-injection JSONL). Plus document/refuse the `AGENT_TEAMS_MCP_BIN` footgun (can hand a phase-b binary to any pane — collapses layer-1, not the coordinator gate).
**Reference:** `@scratchpad/team-send-input-PLAN.md` §Phase D

### Sentry arming
**Status:** INTENTIONAL (inert) → operator flips on
**Notes:** Drop the full DSN into `.sentry-dsn` (repo root, gitignored) → rebuild → bakes in. Verify with a test panic.

### cline MCP auth-refresh robustness
**Status:** DEFER
**Notes:** `providers.json` is a point-in-time copy (re-seeded each spawn); a very long-idle cline pane may need re-auth. Symlink-vs-copy strategy is a follow-up.

---

## Open Questions

- Merge **#268** (UNIFY docs) — operator (gh CLI as jtmilan).
- Run the send-input GUI-verify now (spawn panes in a scratch repo), or leave to operator? (User asked at UNIFY; unanswered.)
- Q4 keystone stack (#257-261) from the PRIOR session — still its own open thread (gated-OFF, not merged); unrelated to this session's features.

---

## Reference Files for Next Session

```
@.paul/phases/06-mcp-context-router/06-send-input-arm-SUMMARY.md   (send-input UNIFY)
@.paul/STATE.md                                                    (LATEST = this session)
@scratchpad/team-send-input-PLAN.md                                (the plan + deferred Phase D)
@scratchpad/cline-spec.md                                          (cline harness canonical spec)
@.paul/phases/cline-mcp-injection-PLAN.md                          (cline MCP design)
@core/state-adapter/src/inject.rs                                  (MCP injection: cline + bridgeagent)
@scripts/build-mcp-sidecar.sh                                      (pane + coordinator sidecar builds)
```

---

## Prioritized Next Actions

| Priority | Action | Owner |
|----------|--------|-------|
| 1 | Merge #268 (UNIFY docs) — gh CLI as jtmilan | Operator |
| 2 | GUI-verify send-input end-to-end (Coordinator → arm → send) | Operator (or agent sets up panes) |
| 3 | send-input hardening: no-self/no-worker-target + audit log + AGENT_TEAMS_MCP_BIN refusal | Agent (when greenlit) |
| 4 | Arm Sentry (`.sentry-dsn`) + rebuild, if desired | Operator |
| 5 | cline MCP auth-refresh robustness | Defer |

---

## State Summary

**Current:** 4 features merged to `main` `befa7ad` (Cline + cline-MCP, BridgeAgent injection, Sentry inert, UI-armable send-input); both apps rebuilt; dev launched. UNIFY #268 open.
**Next:** operator merges #268 → GUI-verify send-input → optional hardening follow-up.
**Resume:** `/paul:resume` → read this handoff.

---

*Handoff created: 2026-06-27*
