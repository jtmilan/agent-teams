---
phase: 13-mcp-prompts-polish
plan: 02
subsystem: mcp
tags: [rmcp, prompts, developer-guide, native-naming]
completed: 2026-06-05
provides:
  - agent_teams_developer_guide MCP prompt (closes the prompts/list gap)
key-decisions:
  - "D52 (option-a): ship the prompt + native-only naming (no compat aliases)"
key-files:
  modified: [agent-teams-mcp/src/main.rs]
---

# Phase 13 — MCP developer-guide prompt Summary

**A static, no-argument `agent_teams_developer_guide` MCP prompt that teaches a client to drive the `team_*` surface — closing the `prompts/list` gap. Native-only naming ratified (no compat aliases). Built + verified + merged (PR #74, main `1eabe55`).**

## D52 resolution
- **option-a** — ratify both clauses: ship the prompt + native names only (no `list_agents ≔ list_workspaces` — a workspace is an ephemeral PTY, not a persona). `team_` prefix harmonization deferred (breaking rename, out of scope).

## Acceptance Criteria Results

| AC | Status | Evidence |
|----|--------|----------|
| AC-1 prompts capability advertised | Pass | `initialize` response shows `"prompts"` capability (`.enable_prompts()`) |
| AC-2 `prompts/list` returns the guide | Pass | live stdio probe: one prompt `agent_teams_developer_guide`, no required args |
| AC-3 `prompts/get` returns the guide content | Pass | text covers read tools + QueueRow shape + resources + app-up/down + allow_mutations/Model-A |
| AC-4 native-only naming truth | Pass | guide states "no list_agents", explains the ephemeral-PTY reason |
| AC-5 read surface untouched, invariants hold | Pass | read tools byte-identical; no mutation/write path; default build read-only |
| AC-6 effort stays S | Pass | one static prompt + the capability bit; no new tool, no rename |

## Verification
- Wired via rmcp-1.7 `#[prompt_router]` + `#[prompt_handler(router = self.prompt_router)]` stacked on the existing `ServerHandler` impl + `.enable_prompts()`.
- **Live stdio `initialize`→`prompts/list`→`prompts/get` probe** — the only check that catches a macro-registration no-op (cf. the `#[tool_handler]` router bug `cb999a3`). All sections present.
- Feature build (`phase-b-mutations`) still compiles; clippy clean (the lone `map_or` warning is pre-existing in core/mcp).

---
*Phase 13 / 13-02 / D52 — built autonomously, merged PR #74, main `1eabe55`. 2026-06-05.*
