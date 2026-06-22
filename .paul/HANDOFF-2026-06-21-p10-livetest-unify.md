# PAUL Session Handoff — P10 InsForge Dashboard: build → live-test → UNIFY

**Session:** 2026-06-21 (PM/evening)
**Effort:** control-plane-integration — P10 InsForge run-history dashboard
**Context:** Built the durable run-history layer agent-teams lacked (adopting agent-control-plane's schema+dashboard, NOT its engine; InsForge as the prototype DB), live-validated the real emitter end-to-end, caught+fixed a real bug, hardened, committed + PR'd, then closed the loop. Dashboard live-read deferred on an InsForge-side outage. Supersedes `HANDOFF-2026-06-21-p10-insforge-dashboard.md` (the build-time handoff).

---

## Session Accomplishments

- **Researched agent-control-plane** (`github.com/coleam00/agent-control-plane`) with 2 deep agents → teardown (`01-teardown.md`) + integration design (`02-integration.md`). Verdict: agent-teams is the richer *engine*; ACP is the richer *observability/persistence*. Adopt ACP's schema + dashboard, **not** its weaker loop engine. **Option C** (ACP frontend repointed at InsForge; agent-teams Rust emitter sole writer; drop ACP's Bun/Neon).
- **Built P10 via a 5-agent decompose** (disjoint subtasks, integrate — the discipline shipped in P9): DB schema (Agent 1), Rust emitter (Agent 2), FE data layer (Agent 3), FE view (Agent 4), integrate+verify+docs (Agent 5).
  - DB: `acp_loops`/`acp_runs`/`acp_run_events` on `insforge-sandbox.up.railway.app` — RLS, realtime trigger.
  - Emitter: `app/src-tauri/src/insforge_emit.rs` + **6 emit points** in `lib.rs`; default-OFF (`insforge_dashboard` flag) + env-gated, fire-and-forget `curl`, write-only, `#[cfg(feature="delegate-live")]`, **no new crate**.
  - Dashboard: standalone read-only Vite/React (`dashboard/`), `@insforge/sdk`, realtime.
- **Live write-path smoke** (`#[ignore]` test driving the REAL emitter, isolated temp config + flag-on) → **proved the running binary POSTs** to InsForge (loops+runs+events landed, verified via MCP).
- **Caught + fixed a real bug** the smoke surfaced: `acp_run_events` bigserial PK needed sequence `USAGE` for `project_admin`; table INSERT alone 403'd `permission denied for sequence`, and `curl -sS` w/o `-f` masks 4xx → **every event was silently dropped**. Granted the sequence (recorded in `001_acp_schema.sql`).
- **Hardened the emitter** to inspect `%{http_code}` and log non-2xx (closes the silent-failure gap that hid the 403).
- **Committed `99ff3b7` + opened PR #219** (stacked on #218 → auto-retargets to main when #218 merges).
- **Wired creds**: found InsForge creds in `~/Memory/.env`; aligned the emitter env var to the user's existing name (`INSFORGE_ADMIN_TOKEN`); confirmed `~/Memory/.env` is gitignored.
- **Closed the loop** (`/paul:unify`): reconciled SUMMARY + STATE to the true post-build state.

---

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| Adopt ACP's schema+dashboard, not its engine (Option C) | agent-teams' engine is strictly richer + fail-closed; ACP's no-auth/full-env Bun backend is an RCE surface | InsForge is the store; agent-teams emitter is the sole writer; zero second engine |
| InsForge as the prototype DB | User: "use our InsForge for our prototype, move to reliable DB later" | `acp_*`-prefixed tables, additive, never touches the 21 existing tables |
| Emitter env var = `INSFORGE_ADMIN_TOKEN` (was `INSFORGE_SERVICE_KEY`) | Match the name already in `~/Memory/.env` | No env change for the user; doc aligned |
| Sequence grant to `project_admin` only (not anon) | anon is read-only by RLS; granting to anon widens it needlessly (classifier-blocked too) | Minimal correct fix; recorded in `001` |
| Non-2xx hardening | `curl -sS` w/o `-f` silently swallowed the 403 → invisible failures | Real write failures now logged (key never echoed) |
| InsForge dashboard = **low-priority, revisit later** | InsForge sandbox backend went down; not worth chasing now | Run-history flag OFF; engine unaffected |
| Commit P10 + stacked PR #219 | User asked: "commit", "push it and open the PR" | Whole P10 diff is one commit on a branch stacked on #218 |

---

## Gap Analysis with Decisions

### InsForge backend outage (dashboard live-read blocker)
**Status:** DEFER (low-priority, user-set)
**Notes:** `404 "Application not found"` on EVERY path (dashboard SDK, HTTP curl, MCP `run-raw-sql`, `get-backend-metadata`, `/`, `/api/health`) — yet the same code wrote+read rows ~30 min earlier. Host responds in 85ms → up but app-registration gone (ephemeral Railway sandbox reset). **InsForge-side, NOT our code.**
**Fix when revisited:** revive/redeploy the InsForge app; re-apply `001_acp_schema.sql` + `002_acp_realtime.sql` if data was wiped.
**Reference:** `@.paul/analysis/control-plane-integration/SUMMARY-2026-06-21-p10-insforge-dashboard.md` (reconciliation table)

### Dashboard anon key is a generic template
**Status:** DEFER (fix when InsForge is back)
**Notes:** `VITE_INSFORGE_ANON_KEY` (Agent 1's `get-anon-key`) is `anon@insforge.com`/`sub:12345678-…` — differs from the user's real `INSFORGE_ANON_KEY` in `~/Memory/.env`. Neither resolved during the outage, so the correct one is unconfirmed.
**Reference:** `@dashboard/.env.local`, `@~/Memory/.env`

### Browser CORS unverified
**Status:** DEFER
**Notes:** The "Application not found" outage masked whether the browser read is CORS-blocked. If server-side SDK works but the browser fails once InsForge is back, add a Vite dev proxy (`/api` → InsForge).
**Reference:** `@dashboard/vite.config.ts`

### Flag doesn't persist across the app's config rewrites
**Status:** DEFER (fix when revisiting)
**Notes:** Setting `insforge_dashboard:false` worked, but the app's typed `McpConfig` writer then rewrote `mcp-config.json` and **dropped the unknown key** (emitter reads it as raw JSON). Absent ⇒ OFF (fail-safe) → still disabled, but the toggle won't survive app rewrites until added to the `McpConfig` struct.
**Reference:** `@app/src-tauri/src/insforge_emit.rs` (`flag_on`), the core `McpConfig` struct

### Full armed flywheel fire (flag on) not run end-to-end
**Status:** DEFER
**Notes:** Each emit fn is wired + the smoke exercises each, but a complete loop→PR fire with the flag on wasn't performed before InsForge went down.

### Reconciled `.paul` docs uncommitted
**Status:** OPEN (asked; awaiting user)
**Notes:** The UNIFY edits to `SUMMARY` + `STATE.md` are uncommitted; PR #219 carries the build-time versions. Offered to commit to `feat/p10-insforge-dashboard` (updates #219) — no answer yet.

---

## Open Questions

1. Commit the reconciled `.paul` docs (SUMMARY + STATE + this handoff) to `feat/p10-insforge-dashboard` (updates PR #219), or leave local?
2. Merge order to main: **#218 then #219** — when ready?
3. After P10, next PLAN = **P7** (durable launchd) or **P8** (auto-merge)?

---

## Reference Files for Next Session

```
@.paul/analysis/control-plane-integration/SUMMARY-2026-06-21-p10-insforge-dashboard.md   (reconciled — authoritative)
@.paul/analysis/control-plane-integration/PLAN-2026-06-21-p10-insforge-dashboard.md
@.paul/analysis/control-plane-integration/01-teardown.md      (agent-control-plane teardown)
@.paul/analysis/control-plane-integration/02-integration.md   (the design — Option C)
@.paul/STATE.md                                               (newest-first; LATEST = P10 reconciled)
app/src-tauri/src/insforge_emit.rs   (emitter + 6 wiring points + #[ignore] live smoke + non-2xx hardening)
dashboard/db/{001_acp_schema.sql,002_acp_realtime.sql,INSFORGE-SETUP.md}
dashboard/.env.local (gitignored; anon key) · ~/Memory/.env (real INSFORGE_URL/ANON_KEY/ADMIN_TOKEN, gitignored)
```
Branch: `feat/p10-insforge-dashboard` (HEAD `99ff3b7`, off the p9 branch). **PR #219** stacked on **#218**.

---

## Prioritized Next Actions

| Priority | Action | Effort |
|----------|--------|--------|
| 1 | Decide: commit reconciled `.paul` docs to #219, or leave local | trivial (your call) |
| 2 | Merge **#218 → main**, then **#219** | review + merge |
| 3 | **P7** durable launchd (next PLAN) → then **P8** auto-merge | large, careful |
| 4 | (when InsForge back, low-pri) revive backend → anon-key swap → CORS check → re-enable flag (+ persist in `McpConfig`) → host `dashboard/dist` | medium |
| 5 | Carryover from P9: disarm dev gates · decompose reliability · bulk-close flywheel-verify #1–27 | small–medium |

---

## State Summary

**Current:** control-plane-integration P10 — APPLY ✓ UNIFY ✓. Built + live-smoke-validated (real emitter POSTs; sequence bug fixed; non-2xx hardened) + committed `99ff3b7` + PR #219. Dashboard live-read deferred on an InsForge-side outage (low-priority). Run-history flag OFF. All fail-closed invariants intact; running app unchanged with the flag off.
**Next:** decide doc-commit → merge #218 then #219 → P7/P8.
**Resume:** `/paul:resume` then read this handoff.

---

*Handoff created: 2026-06-21 (PM). Code committed (`99ff3b7`, PR #219); reconciled `.paul` docs + this handoff uncommitted (commit-when-asked).*
