---
phase: 10-memory-store
plan: 01 (APPLY'd as 10-02 crate + 10-03 sidecar)
subsystem: memory
tags: [bridgememory, note-store, atomic-rename, last-writer-wins, mcp, ungated, pain-3]
completed: 2026-06-05
duration: ~1 session (autonomous build)
provides:
  - core/memory crate (zero-dep): per-note-file + atomic-rename + LWW note store, sibling-of-state_root + repo-keyed
  - 8 ungated MCP note tools wired inert-first into agent-teams-mcp (create/search/find_backlinks/suggest_connections + get/list/update/delete)
key-decisions:
  - "D49 (option-a): full CRUD in Mem-1; server-minted ids; links-by-id; FNV-1a repo-key; zero-dep suggest heuristic"
key-files:
  created: [core/memory/Cargo.toml, core/memory/src/lib.rs, agent-teams-mcp/src/memory.rs]
  modified: [Cargo.toml, agent-teams-mcp/Cargo.toml, agent-teams-mcp/src/main.rs]
---

# Phase 10 — BridgeMemory note store (Mem-1) Summary

**A NEW zero-dep `core/memory` crate (directory-of-per-note-files + atomic temp→rename + last-writer-wins, sibling-of-state_root, repo-keyed) + 8 ungated note tools wired inert-first into the MCP sidecar. Targets pain #3 (context loss). Built, verified, merged to main `1eabe55` (PR #74).**

## D49 resolution (defaults auto-answered per the autonomous goal)
- **option-a** — full CRUD in Mem-1 (update/delete included).
- Server-minted ids (`mem_<unix_ms>_<pid>_<counter>`, zero-dep, no uuid/ulid/rand).
- Links **by note-id** (rename-safe); backlinks **derived**, never stored.
- Repo-key = **FNV-1a** of the canonicalized repo path (stable forever, zero-dep), `$AGENT_TEAMS_MEMORY_REPO_KEY` override.
- `suggest` = zero-dep heuristic (shared tags ×3 + shared link-targets ×2 + token overlap ×1); **no embeddings**.

## Acceptance Criteria Results

| AC | Status | Evidence |
|----|--------|----------|
| AC-1 per-note dir, sibling of state_root, survives D7 wipe | Pass | `survives_state_root_wipe` test; note files at `<state_root>/../<name>-memory/<repo-key>/<id>.json` |
| AC-2 atomic writes; distinct notes never contend | Pass | `interrupted_write_temp_is_skipped`, `distinct_notes_both_survive`, `per_note_files_no_shared_jsonl` |
| AC-3 same-note LWW by rename, no lock | Pass | `same_note_last_writer_wins_whole` |
| AC-4 backlinks derived, links-by-id, suggest zero-dep | Pass | `backlinks_derived_links_by_id_stable_across_retitle`, `suggest_ranks_zero_dep`; no ML dep |
| AC-5 8 tools ungated + inert-first | Pass | stdio `tools/list` probe (8 tools under `--features memory-notes`; default build advertises **none**); no `read_mcp_config` |
| AC-6 off the wedge; Model A; zero-dep core | Pass | core/memory = serde + std (schemars only under optional `schema` feature); no PTY/rank/state |

## Verification
- `cargo test -p agent-teams-memory` — **8 → 10 tests** (graph added in Phase 11), 0 fail.
- Live stdio probe: 8 tools register; `create_memory`→`search_memories` round-trip; note written to the repo-keyed sibling dir; default build inert.
- Full workspace `cargo test` green; clippy clean.

## Deviations
- Added an optional `schema` feature to `core/memory` (Note/Suggestion derive `JsonSchema` only when the sidecar enables it) so the crate's **default** build stays zero-dep — mirrors core/mcp's pattern.

## Next
- The store is ungated + inert-first; enable in a shipped config when desired (`--features memory-notes`). Phase 11 (`get_memory_graph`) consumes the Note shape (built — see 11-02-SUMMARY). A persisted-Task/Agent store stays Phase 14 (gated).

---
*Phase 10 / D49 — built autonomously, merged PR #74, main `1eabe55`. 2026-06-05.*
