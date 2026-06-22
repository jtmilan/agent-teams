---
effort: control-plane-integration — P10 InsForge run-history dashboard
plan: PLAN-2026-06-21-p10-insforge-dashboard
design: .paul/analysis/control-plane-integration/02-integration.md (Option C → graduate to B) on top of the 01-teardown.md ACP archaeology
status: APPLIED (P10.0–P10.3 ✓ · P10.4 deferred) — integration + verification pass complete, uncommitted
branch: feat/p10-insforge-dashboard
key-decisions:
  - "Option C (ACP frontend repointed at InsForge; agent-teams Rust emitter the sole writer) — lowest blast radius; zero in-Tauri UI risk; no Bun/Neon second engine"
  - "acp_runs = ONE row per loop FIRE (delegate_controller), NOT ACP's per-agent rows — matches agent-teams' natural unit; per-worker detail lives in worker_panes jsonb + acp_run_events"
  - "Emitter mirrors emit_consolidated_artifact's 4 invariants verbatim: default-OFF flag, env-gated, fire-and-forget thread, failure-swallowed + write-only w.r.t. the engine"
  - "Live REST mount is /api/database/records/{table} (verified live) — NOT PostgREST's /rest/v1/; the emitter uses the correct path"
  - "RLS posture: project_admin ALL (emitter writes) + permissive public SELECT (dashboard reads via anon key); anon cannot write — the trust boundary"
---

# P10 — InsForge Run-History Dashboard · PLAN

## Objective

Give agent-teams the **one** thing it lacks (02-integration.md §2): a durable, queryable,
cross-run record of loop fires + a read-only dashboard to read it *after you submit a loop*.
Today each fire writes ephemeral disk dirs (`<repo>/bridge/<run_id>/`) — no index, no DB,
no cross-run list, `last_run` is a single slot. ACP's `loops`/`runs`/`run_events` triad +
React dashboard *is* that missing layer. Adopt **only** ACP's persistence + dashboard
(Option C), keep agent-teams' richer, fail-closed loop engine untouched.

## Decompose (5 parallel builders, disjoint files) — what fed this integration pass

| Agent | Surface | Files (all disjoint) |
|---|---|---|
| **1 — DB** | InsForge schema, RLS, realtime, setup doc | `dashboard/db/001_acp_schema.sql`, `002_acp_realtime.sql`, `INSFORGE-SETUP.md` |
| **2 — Rust emitter** | the only agent-teams code change | `app/src-tauri/src/insforge_emit.rs` + 6 emit-point call sites + `mod` decl in `lib.rs` |
| **3 — FE data layer** | SDK client, types, read API, realtime hook | `dashboard/src/{insforge,types,api,useRealtime}.ts` |
| **4 — FE view** | scaffold + components | `dashboard/{index.html,package.json,vite.config.ts,tsconfig.json}`, `src/{App,main,styles}` + `components/` |
| **5 — integrator (this pass)** | wire seams, env, prove the chain, PAUL docs | `dashboard/.env.local`, this PLAN/SUMMARY/HANDOFF + STATE append |

## Sub-phases (mapped to 02-integration.md §7)

### P10.0 — InsForge schema (design → apply)
Apply §4 DDL via `run-raw-sql` (admin). Three `acp_*` tables, RLS on, `project_admin` ALL
+ permissive public SELECT, realtime channel `acp_run:%` + AFTER UPDATE trigger. Additive
only — the ~21 existing tables (`glika_*`, `sandbox`, `jobs`, `api_key`, …) untouched.
- **AC:** three tables exist with the documented columns/indexes/policies; a fake row reads
  back via the SDK/anon key under RLS.

### P10.1 — the emitter (the only agent-teams code change)
New `insforge_emit` module: blocking `curl` POST/PATCH, behind the default-OFF
`insforge_dashboard` flag (`mcp-config.json`), fire-and-forget thread, failure-swallowed.
Mirror `emit_consolidated_artifact`'s best-effort discipline. `#[cfg(feature="delegate-live")]`
on the `mod` decl. Wire all six emit points (loop upsert, fire-start, dispatch, phase,
worker, verdict/PR).
- **AC:** `cargo check` green for `delegate-live` and non-delegate feature sets; with the
  flag absent/false the emitter is a no-op (no thread, no network) ⇒ the running app is
  byte-for-byte unchanged.

### P10.2 — the dashboard (ACP frontend repointed at InsForge)
Standalone Vite/React app under `dashboard/`, `@insforge/sdk`, anon key, reads
`acp_loops`/`acp_runs`/`acp_run_events`. `bun install` + `tsc --noEmit` + full `bun run build`.
- **AC:** `bun run build` bundles clean; the read API maps every live column; the live row
  is returned to the anon key under RLS.

### P10.3 — remaining emit points + live feed
Orchestration-done, per-worker, and phase-heartbeat events (throttled on phase change) +
InsForge Realtime (channel + AFTER UPDATE trigger) so the live panel is push-based.
- **AC:** an `acp_runs` UPDATE fires the realtime trigger with no error; the FE `useRealtime`
  hook subscribes to `acp_run:<id>` for the `phase` event with `{phase,verdict}` payload.

### P10.4 — in-app history tab (the "B" graduation)  ·  DEFERRED
A JS dashboard panel inside `main.js` next to `dl-hud`, reading `acp_runs` directly. Live HUD
*and* durable history in one window. Not in this pass — pure-frontend follow-on once the
emitter is proven in the wild.

## Acceptance criteria (overall)

1. `dashboard/.env.local` holds the real URL + publishable anon key, and is gitignored.
2. `bun run build` bundles clean (FE acceptance gate).
3. Emitter wire-format (path, body keys, verbs) matches the live `acp_*` schema exactly.
4. A DB write + UPDATE exercises the realtime trigger with no error; jsonb round-trips.
5. The anon key reads the row under RLS; anon writes are rejected.
6. Running app unaffected: `delegate-live` cargo check green; flag-OFF ⇒ no-op.

## Out of scope / explicitly NOT done

- No commit, no push (standing rule).
- No live Rust emitter end-to-end run (needs `INSFORGE_ADMIN_TOKEN` in env + flag flip —
  a human step) and no full flywheel fire.
- No flag flip in the live mcp-config; no run of the app's loop.
- No alteration of non-`acp_` InsForge tables; no credential-table scraping; no secret/service
  key written to any file.

---
*Effort: control-plane-integration · P10 · Plan: this file, on 02-integration.md (Option C)*
