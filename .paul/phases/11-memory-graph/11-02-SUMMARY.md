---
phase: 11-memory-graph
plan: 02 (backend + MCP; 11-03 UI deferred)
subsystem: memory
tags: [memory-graph, projection, mcp, ungated, single-source]
completed: 2026-06-05
provides:
  - core/memory::build_graph — pure {nodes,edges} projection over the Phase-10 note store (owns no durable file)
  - get_memory_graph ungated MCP read tool
key-decisions:
  - "D50: graph is a read-only PROJECTION (no second store); hard 'link' edges from outbound links[], soft 'suggested' edges from suggest(); UI is a deferred 3rd alt-view"
key-files:
  modified: [core/memory/src/lib.rs, agent-teams-mcp/src/memory.rs, agent-teams-mcp/src/main.rs]
---

# Phase 11 — Memory graph (Mem-2), backend Summary

**`build_graph(&[Note]) -> MemoryGraph{nodes,edges}` — a pure projection over the Phase-10 store (owns no durable file, like `compute_queue`) + the ungated `get_memory_graph` MCP tool. Built + verified + merged (PR #74, main `1eabe55`). The Graph UI (11-03) is DEFERRED — it rides Phase-09 Tier A's view-toggle and needs the operator's hands-on Tauri GUI-verify.**

## Reconciliation vs the 11-01 inferred shape
The plan inferred `Note.backlinks[]`; the real Phase-10 store uses **outbound `Note.links[]`** (the author-made edges) + derived backlinks. Per the plan's own instruction ("the real plan wins"), hard edges come from `links[]` (kind `"link"`), soft edges from `suggest` (kind `"suggested"`).

## Acceptance Criteria Results (backend half)

| AC | Status | Evidence |
|----|--------|----------|
| AC-1 projection, owns no durable state | Pass | `build_graph` is a pure fn over `&[Note]`; writes nothing |
| AC-2 distinct edge classes, de-dup, drop self/dangling | Pass | `build_graph_classifies_links_and_suggested`, `build_graph_drops_self_loops_dangling_and_empty`; a suggested edge duplicating a hard edge is dropped |
| AC-3 ungated MCP tool, object-rooted output | Pass | `get_memory_graph` returns `Json<MemoryGraph>` (object-rooted), no allow_mutations, no socket; deterministic 2-process stdio probe → 2 nodes + a suggested edge |
| AC-6 Phase-10 dependency honest | Pass | builds on the landed `core/memory`; reconciliation noted above |
| **AC-4 / AC-5 (UI)** | **DEFERRED** | the Graph alt-view (3rd toggle segment, token-styled node-link) needs Phase-09 Tier A in the tree + GUI-verify |

## Verification
- 2 new crate tests (graph classify/dedup; self-loop/dangling/empty) — green.
- Deterministic 2-process stdio probe (create in proc 1, `get_memory_graph` in proc 2): 2 nodes + a `"suggested"` edge. (An all-at-once pipe races the async writes — a probe artifact, not a bug.)

## Deferred (11-03)
- Tauri `memory_graph` read command + the Graph alt-view UI (main.js/styles.css). Gated on Phase-09 Tier A GUI-verify.

---
*Phase 11 / 11-02 / D50 — built autonomously, merged PR #74, main `1eabe55`. 2026-06-05.*
