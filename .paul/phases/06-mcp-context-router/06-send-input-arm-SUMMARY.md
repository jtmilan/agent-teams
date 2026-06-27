---
phase: 06-mcp-context-router
plan: send-input-arm
subsystem: mcp
tags: [phase-b-mutations, team_send_input, capability-by-role, mcp-config, settings-ui]
requires:
  - phase: 06-mcp-context-router
    provides: SocketRequest::SendInput + handle_socket_request + coordinator peer-pid gate (#262)
provides:
  - UI-armable team_send_input (agent→agent PTY prompting), default-off
  - agent-teams-mcp-coordinator phase-b sidecar (capability-by-role)
  - narrow send_input_enabled gate (decoupled from allow_mutations)
tech-stack:
  added: []
  patterns: [second-binary-by-role, narrow-per-op-capability-gate, confirm-gated-danger-toggle]
key-files:
  created: [app/src-tauri/binaries/agent-teams-mcp-coordinator-aarch64-apple-darwin]
  modified: [core/mcp/src/lib.rs, app/src-tauri/src/lib.rs, core/daemon/src/server.rs, agent-teams-mcp/src/main.rs, app/src/main.js, scripts/build-mcp-sidecar.sh, app/src-tauri/tauri.conf.json]
key-decisions:
  - "Build a 2nd coordinator binary (option b) — keep the pane sidecar read-only (least privilege)"
  - "Narrow send_input_enabled axis decoupled from allow_mutations — arm send-input without widening the mutation surface"
  - "send_input_enabled is UI-flippable (confirm-gated); allow_mutations stays file-only"
duration: ~1 session-segment
completed: 2026-06-27T06:40:00Z
---

# Phase 06 Plan send-input-arm: UI-armable agent→agent send-input

**`team_send_input` (a Coordinator pane routes one line into another pane's PTY) shipped as an interactive, UI-armable feature — default-off, behind a new narrow `send_input_enabled` gate + a capability-by-role coordinator sidecar. PR #267, MERGED to main `befa7ad`.**

## Key finding (reshaped the work)
2 deep agents established `team_send_input` was **already fully implemented + double-gated** on main (the "scaffold/not-registered" doc-comments were stale). Only two things were missing: nothing **built** a phase-b sidecar to ship the tool, and there was no **UI** to arm the gate. So the work was "ship + surface," not "build from scratch."

## Acceptance Criteria Results
| Criterion | Status | Notes |
|-----------|--------|-------|
| AC-1: coordinator phase-b sidecar built + bundled | Pass | `agent-teams-mcp-coordinator` (4.1M, phase-b ON); pane sidecar stays read-only (3.7M) |
| AC-2: narrow `send_input_enabled` gate, default-off, fresh-read both handlers | Pass | core/mcp field + app `handle_socket_request` + daemon `server.rs`; `SEND_INPUT_DISABLED` code |
| AC-3: decoupled from `allow_mutations` (arming send-input doesn't widen surface) | Pass | unit-proven: each axis independent |
| AC-4: UI toggle (confirm-gated) + `set_send_input_enabled` cmd + gate-status readback | Pass | cloned the autonomy-arm danger block |
| AC-5: coordinator-only + normalize + live-target invariants unchanged | Pass | existing gates untouched; all prior tests green |
| AC-6: default-off at every layer, read-only pane sidecar byte-unchanged | Pass | McpConfig Default all-off; capability-by-role keeps non-coordinators read-only |
| AC-7: packaged GUI-verify (spawn Coordinator → arm → send → lands in target PTY) | **Operator-owned** | apps rebuilt + launched; end-to-end GUI-verify is the operator gate |

## Accomplishments
- 2-deep-agent investigation reconciled the real (already-wired) state, build-seam blocker, and security model before any code.
- Coordinator binary path (capability-by-role) completed: `build-mcp-sidecar.sh` builds the 2nd binary; tauri.conf externalBin declares it; the app's `resolve_coordinator_sidecar_bin`/spawn routing (pre-existing, #262) now has a binary to route to.
- Narrow `send_input_enabled` gate added to McpConfig (hand-written Default), enforced fresh in app + daemon, mirrored in the sidecar `run_mutation` pre-gate; `SEND_INPUT_DISABLED` response code.
- Settings UI: `set_send_input_enabled` Tauri command (RMW, preserves every other gate) + a confirm-gated danger toggle + live status in `delegate_gate_status`/`refreshDelegateGate`.

## Files Created/Modified
| File | Change | Purpose |
|------|--------|---------|
| `core/mcp/src/lib.rs` | Modified | `send_input_enabled` field + Default + `SEND_INPUT_DISABLED` + unit test |
| `app/src-tauri/src/lib.rs` | Modified | narrow gate in `handle_socket_request` + `set_send_input_enabled` cmd + gate-status + invoke registration |
| `core/daemon/src/server.rs` | Modified | mirror the narrow gate fresh-read; tests retargeted to the new axis |
| `agent-teams-mcp/src/main.rs` | Modified | `run_mutation` per-op pre-gate (SendInput → send_input_enabled) |
| `app/src/main.js` | Modified | confirm-gated send-input toggle + handlers + status paint |
| `scripts/build-mcp-sidecar.sh` | Modified | also build `agent-teams-mcp-coordinator` (phase-b); pane guard kept |
| `app/src-tauri/tauri.conf.json` | Modified | externalBin += coordinator binary |
| `app/src-tauri/binaries/agent-teams-mcp-coordinator-*` | Created | committed phase-b prebuilt |

## Decisions Made
| Decision | Rationale | Impact |
|----------|-----------|--------|
| 2nd coordinator binary (not phase-b in the shared sidecar) | Least privilege — non-coordinator panes never even advertise mutation tools | Capability-by-role kept; build does a 2nd cargo build |
| Narrow `send_input_enabled`, decoupled from `allow_mutations` | Arming send-input must NOT enable orchestrate/broadcast/delegate/spawn | One-flip arm; smaller blast radius |
| `send_input_enabled` UI-flippable; `allow_mutations` stays file-only | allow_mutations has whole-surface blast radius; the narrow axis is safe to surface | Matches the autonomy-arm precedent |

## Deviations from Plan
| Type | Count | Impact |
|------|-------|--------|
| Test retarget | 2 | daemon send_input tests moved from allow_mutations to send_input_enabled (intended behavior change) |
| Deferred | 2 | no-self/no-worker-target guards + per-injection audit log (additive hardening) — logged |

The plan's premise ("turn a scaffold into a feature") was corrected by the investigation to "ship + surface an existing, already-gated tool." The decoupled narrow-gate design was added during planning (not in the original ask) for least-privilege.

## Tests
core/mcp **68** (new axis: default-off, independent, fresh-read) · daemon **105** (retargeted send_input gate tests) · agent-teams-mcp **44** (phase-b) · app lib **271** (all existing gate/coordinator/locked-down/round-trip green). Default-off at every layer.

## Next Phase Readiness
**Ready:** feature merged to main; both apps (prod + dev) rebuilt from main carrying it + cline + bridgeagent + sentry-inert.
**Concerns:** GUI-verify (AC-7) is operator-owned; `AGENT_TEAMS_MCP_BIN` footgun (can hand a phase-b binary to any pane — collapses layer-1, NOT the coordinator gate) documented.
**Blockers:** None.

---
*Phase: 06-mcp-context-router, Plan: send-input-arm*
*Completed: 2026-06-27*
