---
effort: control-plane-integration — P10 InsForge run-history dashboard
plan: PLAN-2026-06-21-p10-insforge-dashboard.md (Option C from 02-integration.md §7)
completed: 2026-06-21 (built + live-smoke-validated + committed; dashboard read deferred on InsForge outage)
loop: APPLY ✓ (P10.0–P10.3) · UNIFY ✓ · P10.4 DEFERRED · committed 99ff3b7 · PR #219 (stacked on #218) · run-history flag OFF
post-build:
  - "Live write-path smoke (real Rust emitter, #[ignore] test) PROVED the running binary POSTs — the previously-unproven hop is now closed (loops+runs landed, verified via MCP)"
  - "Real bug caught + fixed: acp_run_events bigserial PK needed sequence USAGE for project_admin; table INSERT alone 403'd 'permission denied for sequence' and curl -sS (no -f) masked it → EVERY event silently dropped. Granted sequence to project_admin (recorded in 001_acp_schema.sql)"
  - "Emitter hardened: inspect %{http_code}, log non-2xx (closes the silent-failure gap). Full chain re-verified: run record + 5/5 events land"
  - "Dashboard LIVE read could NOT be verified: InsForge sandbox backend went down mid-test — 'Application not found' across SDK + HTTP + MCP run-raw-sql + get-backend-metadata, despite the SAME code writing+reading rows ~30min earlier. InsForge-side outage, NOT our code"
  - "run-history DISABLED (insforge_dashboard=false) — InsForge set low-priority, revisit later"
key-decisions:
  - "Option C: ACP frontend repointed at InsForge, agent-teams Rust emitter sole writer — zero in-Tauri UI risk, no Bun/Neon second engine"
  - "acp_runs = one row per loop FIRE (delegate_controller), not ACP's per-agent rows; per-worker detail in worker_panes jsonb + acp_run_events"
  - "Emitter mirrors emit_consolidated_artifact's 4 invariants: default-OFF flag, env-gated, fire-and-forget thread, failure-swallowed + write-only w.r.t. engine"
  - "Live REST mount is /api/database/records/{table} (verified 200 vs /rest/v1/ 404) — emitter path correct; INSFORGE-SETUP.md curl examples used the wrong /rest/v1/ mount (doc defect, not code)"
key-files:
  modified: [app/src-tauri/src/lib.rs]
  created: [app/src-tauri/src/insforge_emit.rs, dashboard/** (db + src + scaffold), dashboard/.env.local (gitignored)]
acceptance: P10.0 ✓ · P10.1 ✓ · P10.2 ✓ · P10.3 ✓ · P10.4 deferred
---

# P10 — InsForge Run-History Dashboard · SUMMARY

**Wired and verified the durable cross-run history layer agent-teams was missing
(02-integration.md §2). A default-OFF, fire-and-forget Rust emitter writes loop/run/event
rows to InsForge at six existing flywheel lifecycle points; a standalone read-only Vite/React
dashboard reads them under RLS via the publishable anon key. Proven in three honest parts:
(a) emitter wire-format statically against the live schema, (b) DB write + realtime trigger
dynamically via admin SQL, (c) the anon dashboard read path dynamically via the anon key.
Frontend builds clean; the running app is byte-for-byte unchanged with the flag off.**

## Live-validation reconciliation (UNIFY — what happened AFTER the build)

The build-time evidence (below) proved the chain seam-by-seam but left one hop unproven:
"does the running emitter binary actually POST?" That hop is now **closed**, and live testing
surfaced one real bug + one InsForge-side outage.

| Event | Outcome |
|---|---|
| **Live write-path smoke** (`#[ignore]` test driving the REAL emitter fns, isolated temp config + flag-on) | **The running binary POSTs to InsForge.** `acp_loops` + `acp_runs` INSERTs landed (verified via MCP). The previously-"unproven hop" is closed. |
| **Bug caught by the smoke** | `acp_run_events` (bigserial PK) needed **sequence `USAGE`** for `project_admin`. Table INSERT alone 403'd `permission denied for sequence acp_run_events_id_seq`, and `curl -sS` without `-f` returns exit 0 on 4xx → **every event was silently dropped**. |
| **Fix** | `grant usage, select on sequence acp_run_events_id_seq to project_admin` (write role only; recorded in `001_acp_schema.sql`). Re-verified full chain: run record + **5/5 events** land. Smoke rows cleaned up. |
| **Hardening** | Emitter now appends `-w "%{http_code}"`, inspects the status, and **logs non-2xx** (with the InsForge error body; key never echoed). Closes the silent-failure gap that hid the 403. `cargo check --features delegate-live` green. |
| **Commit / PR** | `99ff3b7` on `feat/p10-insforge-dashboard`; **PR #219** opened (stacked on #218 → auto-retargets to main when #218 merges). |
| **Dashboard LIVE read** | **Could not be verified.** Dashboard renders (Tier A ✓), SDK configured right — but the **InsForge sandbox backend went down mid-test**: `404 "Application not found"` on EVERY path (dashboard SDK, HTTP curl, MCP `run-raw-sql`, `get-backend-metadata`, even `/` and `/api/health`), despite the same code writing+reading rows ~30 min earlier. Host responds in 85ms → up but its application registration is gone (ephemeral Railway sandbox reset). **InsForge-side outage, NOT our code.** |
| **Disabled** | Per user: InsForge dashboard is **low-priority, revisit later**. Set `insforge_dashboard: false` in the dev `mcp-config.json` → emitter is a no-op (re-read per emit; no restart). Flywheel loop unaffected. |

### Two findings to fix when InsForge is back (currently masked by the outage)
1. **Anon-key mismatch** — the dashboard's `VITE_INSFORGE_ANON_KEY` (Agent 1's `get-anon-key`) is a **generic template** JWT (`anon@insforge.com`, `sub: 12345678-…`), which **differs** from the user's real `INSFORGE_ANON_KEY` in `~/Memory/.env`. Neither resolved during the outage, so the correct one is unconfirmed — swap + verify the app-scoped key once InsForge is back.
2. **CORS unverified** — couldn't confirm browser-side CORS (the "Application not found" outage masked it). If the browser read fails once the backend is up (but server-side SDK works), add a Vite dev proxy (`/api` → InsForge) to sidestep CORS for local testing.

## What was built (by the 4 builders, integrated this pass)

- **DB (Agent 1):** three `acp_*` tables on `https://insforge-sandbox.up.railway.app` —
  `acp_loops` (PK `loop_id`, stable hash), `acp_runs` (PK `run_id`, one row per fire),
  `acp_run_events` (bigserial, append-only). RLS on; `project_admin` ALL + permissive public
  SELECT; realtime channel `acp_run:%` + `AFTER UPDATE` trigger `acp_runs_realtime` →
  `acp_notify_run_change()` → `realtime.publish('acp_run:'||run_id,'phase',{phase,verdict})`.
- **Rust emitter (Agent 2):** `app/src-tauri/src/insforge_emit.rs` + 6 emit points in `lib.rs`,
  `mod` gated `#[cfg(feature="delegate-live")]`. Curl POST/PATCH to
  `/api/database/records/{table}`, `Authorization: Bearer {INSFORGE_ADMIN_TOKEN}`,
  `Prefer: resolution=merge-duplicates,return=minimal`. No new crate (Cargo.toml untouched).
- **FE data (Agent 3):** `dashboard/src/{insforge,types,api,useRealtime}.ts` — `@insforge/sdk`
  client, pinned types mirroring the schema, defensive row→type mappers, realtime subscribe.
- **FE view (Agent 4):** `dashboard/` scaffold + `src/{App,main,styles}` + `components/`
  (`LoopList`, `LiveRunPanel`, `RunHistoryTable`). 2s poll fallback + realtime live row.

## Acceptance Criteria Results

| Criterion | Status | Evidence |
|---|---|---|
| `.env.local` has real URL + anon key, gitignored | **Pass** | `git check-ignore dashboard/.env.local` → ignored; absent from `git status`; anon key is the publishable JWT from INSFORGE-SETUP.md |
| `bun run build` bundles clean | **Pass** | `tsc && vite build` → 126 modules, `dist/` emitted, built in 574ms, 0 errors (only a benign `crypto`-externalized info note from the SDK) |
| Emitter wire-format matches live schema (P10.0/.1) | **Pass** | static review: every column in `insert_run`/`finish_run`/`set_pr_url`/`update_run_dispatch`/`upsert_loop` matches `get-table-schema` verbatim; verbs POST(insert/upsert)/PATCH(update) correct; mount `/api/database/records/` confirmed live (200) |
| DB write + realtime trigger (P10.0/.3) | **Pass** | admin SQL: INSERT loop+run, UPDATE to `verdict=PASS,phase=done,pr_url=…` fired the AFTER UPDATE trigger with **no error**; SELECT round-tripped jsonb (decompose_tasks/worker_panes) + tokens + event_count=1 |
| Anon dashboard read path (P10.2) | **Pass** | anon-key GET `…/acp_runs?run_id=eq.p10-verify-xyz` → HTTP 200, full row returned under RLS |
| Anon cannot write (trust boundary) | **Pass** | anon POST → `42501 new row violates row-level security policy`, HTTP 401; row never landed |
| Cleanup — all 3 tables empty | **Pass** | `count(acp_loops)=0, acp_runs=0, acp_run_events=0` after DELETE |
| Running app unaffected (P10.1) | **Pass** | `cargo check --no-default-features --features delegate-live` green; non-delegate check green; `insforge_dashboard` flag ABSENT in dev mcp-config ⇒ `resolve()` returns None ⇒ no thread, no network |
| P10.4 in-app tab | **Deferred** | pure-FE follow-on; not in this pass |

## Files created / modified

**Created:**
- `app/src-tauri/src/insforge_emit.rs` — the emitter module (392 lines, no new dep).
- `dashboard/db/{001_acp_schema.sql,002_acp_realtime.sql,INSFORGE-SETUP.md}` — schema + setup.
- `dashboard/{index.html,package.json,bun.lock,vite.config.ts,tsconfig.json,.gitignore,.env.example,README.md}` — scaffold.
- `dashboard/src/{insforge,types,api,useRealtime}.ts`, `src/{App.tsx,main.tsx,styles.css,vite-env.d.ts}`, `src/components/{LoopList,LiveRunPanel,RunHistoryTable}.tsx`.
- `dashboard/.env.local` — real URL + publishable anon key (gitignored; no secret).
- `.paul/analysis/control-plane-integration/{PLAN,SUMMARY}-2026-06-21-p10-insforge-dashboard.md`, `.paul/HANDOFF-2026-06-21-p10-insforge-dashboard.md`, STATE.md LATEST entry.

**Modified:**
- `app/src-tauri/src/lib.rs` — `mod insforge_emit;` (gated, line 42) + 6 emit call sites.

### The 6 emit points (file:line in `app/src-tauri/src/lib.rs`)

| When | Call | lib.rs line |
|---|---|---|
| Loop saved (loop_create) | `insforge_emit::upsert_loop(…)` | 7394 |
| Loop updated (loop_update) | `insforge_emit::upsert_loop(…)` | 7444 |
| Phase / heartbeat change | `insforge_emit::emit_phase(…)` | 8561 |
| Loop fire start | `insforge_emit::insert_run(…)` | 10061 |
| Orchestration done (dispatch) | `insforge_emit::update_run_dispatch(…)` | 10197 |
| Worker start | `insforge_emit::emit_worker(… "worker_start")` | 10206 |
| Worker end | `insforge_emit::emit_worker(… "worker_end")` | 11195 |
| Verdict decided | `insforge_emit::finish_run(…)` | 11221 |
| PR opened | `insforge_emit::set_pr_url(…)` | 11240 |

(9 call sites: `upsert_loop` is wired at both loop_create and loop_update; the other six emit
fns are single-site. All inside the `delegate-live`-gated controller path.)

## End-to-end evidence (Task 3 — three honest parts)

**(a) Emitter wire-format — static review against the live schema.** `get-table-schema` for
all three tables returned columns matching `001_acp_schema.sql` verbatim. Cross-check:
- `insert_run` → run_id, loop_id, repo, goal, phase ✓ (loop_id → NULL when empty, satisfies FK)
- `update_run_dispatch` (PATCH) → decompose_tasks, worker_panes, phase, input_tokens, output_tokens ✓
- `finish_run` (PATCH) → verdict, held_kind, calibrated, review_verdict, base_sha, head_sha,
  diff_bytes, input_tokens, output_tokens, cost_usd, report_name, phase, ended_at ✓
- `set_pr_url` (PATCH) → pr_url ✓
- `upsert_loop` (POST + merge-duplicates) → loop_id, name, goal, repo, workspace_id, harness,
  model, workers, merge_target, ship_request, schedule, enabled ✓
**No column-name mismatch.** Endpoint mount `/api/database/records/{table}` confirmed live
(see (c)). Verbs correct (POST insert/upsert, PATCH `?run_id=eq.{id}` update). `cargo check`
already proved it compiles.

**(b) DB write + trigger — dynamic via admin `run-raw-sql`.** INSERT `acp_loops`
(`p10-verify-loop`) → INSERT `acp_runs` (`p10-verify-xyz`, jsonb decompose_tasks/worker_panes)
→ UPDATE to `verdict='PASS', phase='done', pr_url='https://example/pr/1'` (+ tokens, calibrated,
ended_at) — the UPDATE **fired the AFTER UPDATE realtime trigger with no error** (a broken
`realtime.publish` would have raised). SELECT-back confirmed every column + jsonb round-trip +
event_count=1.

**(c) Dashboard read path — dynamic via the publishable anon key.** `curl` GET with
`Authorization: Bearer <anon>` / `apikey: <anon>`:
- `…/api/database/records/acp_runs?run_id=eq.p10-verify-xyz` → **HTTP 200**, full row.
- `…/rest/v1/acp_runs?...` → **HTTP 404** (`Cannot GET`). So the live mount is the emitter's
  `/api/database/records/`, NOT PostgREST's classic `/rest/v1/`.
- anon POST → **HTTP 401 / `42501` RLS violation** — anon cannot write.

**Cleanup:** DELETE the fake `acp_*` rows → `loops=0 runs=0 events=0` (all three tables empty).

### Scope of what was verified (honest boundary)

Verified: (a) the emitter wire-format **statically** against the live schema, (b) DB writes +
the realtime trigger **dynamically** via admin SQL, (c) the anon dashboard read path
**dynamically** via the anon key. **NOT done at build time:** the live Rust emitter end-to-end
+ a full flywheel fire. **UPDATE (post-build):** the live write-path smoke (see the
reconciliation table above) **closed the "running emitter binary actually POSTs" hop** — the
real emitter fns wrote loops+runs+events to InsForge with the admin token. Still NOT run: a full
armed flywheel fire end-to-end (the emit points are wired + the smoke exercises each fn, but a
complete loop→PR fire with the flag on was not performed before InsForge went down). The
dashboard's **live browser read** is also still unverified (blocked by the InsForge outage).

## Deviations from plan

- **REST mount doc defect found + recorded.** `INSFORGE-SETUP.md` (Agent 1) documents the
  emitter HTTP shape using `/rest/v1/acp_runs`, but the live instance serves
  `/api/database/records/{table}` (the emitter code uses the correct path; the doc's curl
  examples 404). Flagged here; the **code is right**, the **doc example is wrong**. No code
  change was needed — left as a follow-on doc fix.
- No trivial integration-seam fixes were required: `bun run build` passed first try; the FE
  types/API/realtime all matched the live schema and channel convention as built.

## Deferred / next required before the dashboard is LIVE

- **Hosting** — the dashboard is a static read-only Vite app (`dist/`); host it (InsForge
  hosting / Railway / `here.now`). Not done.
- **`INSFORGE_ADMIN_TOKEN`** — set the admin/service key in the app's env (the emitter's
  write credential; deliberately NOT in any file). Human step.
- **InsForge backend revival (BLOCKER for the dashboard)** — the sandbox returns
  `Application not found` everywhere; the app must be re-registered/redeployed (and the
  `acp_*` schema re-applied via `001`/`002` if the data was wiped) before any read works.
  **Set low-priority by the user — revisit later.**
- **Anon-key swap + CORS check** — once InsForge is back (the two findings above).
- **Flag flip** — run-history is **OFF**. (Set to `false`, but the app's typed config writer
  then rewrote `mcp-config.json` and **dropped the `insforge_dashboard` key** — it's not in the
  app's `McpConfig` struct, the emitter reads it as raw JSON; **absent ⇒ OFF, fail-safe**, so
  still disabled.) **Gotcha to fix when revisiting:** add `insforge_dashboard` to the app's
  `McpConfig` struct so the toggle persists across the app's config rewrites. Re-enable by
  adding `"insforge_dashboard": true` once InsForge is healthy (classifier-gated human step).
- **P10.4** — graduate the history into an in-app tab next to `dl-hud` (pure-FE follow-on).
- **Commit / PR** — ✅ DONE: committed `99ff3b7`, **PR #219** open (stacked on #218).

## Auth / cost note (from 02-integration.md §6)

Three separate credential domains, no model API key introduced:
- **Loop agents** (orchestrator + synth + reviewer + claude workers) run on the **Claude CLI
  subscription** (`run_claude_capture` sets only `PATH`, never `ANTHROPIC_API_KEY`).
- **Other harnesses** (cursor/codex/opencode/commandcode workers) use **their own CLI creds**.
- **Dashboard/DB layer (InsForge)** = **service/admin creds** — the emitter's
  `INSFORGE_ADMIN_TOKEN` (write) and the publishable anon key (read). Entirely separate from
  any model auth; never a model key. Adopting ACP introduces **no** model API key.

---
*Effort: control-plane-integration · P10 · Plan: PLAN-2026-06-21-p10-insforge-dashboard.md*
*Built + live-smoke-validated + committed (99ff3b7, PR #219) 2026-06-21. APPLY ✓ UNIFY ✓. Dashboard live-read deferred on InsForge outage (low-priority); run-history flag OFF.*
