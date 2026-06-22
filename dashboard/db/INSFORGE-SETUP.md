# InsForge Setup — agent-teams Dashboard (P10.0)

Connection + auth reference for the agent-teams loop-history dashboard. This is the
prototype DB the design (`.paul/analysis/control-plane-integration/02-integration.md`)
calls for: InsForge (Postgres BaaS, PostgREST + Realtime) holding the durable
`acp_loops` / `acp_runs` / `acp_run_events` triad.

Applied 2026-06-21 via the InsForge MCP `run-raw-sql` tool. Reference SQL lives next
to this file: `001_acp_schema.sql` (tables + indexes + RLS), `002_acp_realtime.sql`
(channel + trigger). Both are idempotent — re-running them is safe.

---

## Project base URL

```
https://insforge-sandbox.up.railway.app
```

Same instance as the `glika_*` / `sandbox` / `jobs` tables. Our objects are all
`acp_`-prefixed and additive — nothing existing was touched.

## Anon key (client-publishable — read-side)

InsForge anon keys are a non-expiring JWT (`role: anon`) and are **publishable to the
client** — they are gated by RLS, not by secrecy. The dashboard ships this in the
frontend env. Current value:

```
INSFORGE_ANON_KEY=eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3OC0xMjM0LTU2NzgtOTBhYi1jZGVmMTIzNDU2NzgiLCJlbWFpbCI6ImFub25AaW5zZm9yZ2UuY29tIiwicm9sZSI6ImFub24iLCJpYXQiOjE3ODIwNjQ5OTR9.i9uu0T3QUwtN_n2A8CqORta6eNHm6JNGEoyDCBqRd7c
```

To regenerate: InsForge MCP `get-anon-key` (requires the admin API key). The token
never expires. If you'd rather not hardcode it, set it as `VITE_INSFORGE_ANON_KEY`
in the dashboard's build env.

---

## Auth: two distinct roles

| Side | Who | Role | What it can do | How it authenticates |
|---|---|---|---|---|
| **Client read** (dashboard) | the React/Vite dashboard | `anon` (the JWT above) | `SELECT` on `acp_loops`/`acp_runs`/`acp_run_events` (permissive `for select to public using(true)` policies); subscribe to realtime `acp_run:%` | `createClient({ baseUrl, anonKey })` |
| **Server write** (emitter) | the Rust `insforge_emit` module | `project_admin` (admin/service key) | INSERT/UPDATE/UPSERT on all three `acp_*` tables (the `project_admin` ALL policy) | Bearer header with the **admin API key** (NOT the anon key, NOT a model key) |

### Client read (dashboard — anon key)

```typescript
import { createClient } from '@insforge/sdk';

const insforge = createClient({
  baseUrl: 'https://insforge-sandbox.up.railway.app',
  anonKey: import.meta.env.VITE_INSFORGE_ANON_KEY,  // the anon JWT above
});

// history
const { data } = await insforge.database
  .from('acp_runs')
  .select('*')
  .order('started_at', { ascending: false });
```

The anon key can read every `acp_*` row (permissive public SELECT) but **cannot
write** — there is no public INSERT/UPDATE/DELETE policy on the `acp_*` tables, so any
write attempt with the anon key is rejected by RLS. That's the intended trust boundary:
the dashboard observes, the emitter is the sole writer.

### Server write (Rust emitter — admin/service key)

The emitter writes via PostgREST with the **admin API key** in the auth header. The key
is a SECRET — it is **deliberately NOT stored in this file**. Provide it via env:

```bash
export INSFORGE_ADMIN_TOKEN="<admin api key — get from InsForge dashboard / api_key table>"
export INSFORGE_URL="https://insforge-sandbox.up.railway.app"
```

> The emitter (`app/src-tauri/src/insforge_emit.rs`) reads exactly these two env var
> names: `INSFORGE_URL` and `INSFORGE_ADMIN_TOKEN`. Either unset/empty ⇒ silent no-op.

Emitter HTTP shape (mirrors the design's `curl` fire-and-forget plan; the live REST
mount is `/api/database/records/{table}` — **not** `/rest/v1/`, which 404s):

```
POST   {INSFORGE_URL}/api/database/records/acp_runs
PATCH  {INSFORGE_URL}/api/database/records/acp_runs?run_id=eq.<run_id>
Headers:
  Authorization: Bearer ${INSFORGE_ADMIN_TOKEN}
  Content-Type: application/json
  Prefer: return=minimal               # writes need no echo
  Prefer: resolution=merge-duplicates  # for UPSERT on acp_loops (PK = loop_id)
Body (insert): [ { "run_id": "...", "loop_id": "...", "phase": "validating", ... } ]
                                       # NOTE: PostgREST/InsForge inserts are ARRAYS
```

Where to get the admin key: it is already set (gitignored) in `~/Memory/.env` as
`INSFORGE_ADMIN_TOKEN` — export it into the app's launch environment (the emitter reads
process env, not the vault file). It also lives in the instance's `api_key` table /
InsForge admin console. Treat it like a credential — never commit it, never put it in
frontend code, never log it. It is entirely separate from any model auth (the loop
agents run on the Claude CLI subscription; see design §6).

---

## Realtime channel pattern

- **Channel pattern (registered):** `acp_run:%`  → per-run channels `acp_run:<run_id>`
  (e.g. `acp_run:run-ab12cd…`).
- **Event name:** `phase`
- **Payload:** `{ "phase": <acp_runs.phase>, "verdict": <acp_runs.verdict> }`
- **Source:** `AFTER UPDATE` trigger `acp_runs_realtime` → `acp_notify_run_change()` →
  `realtime.publish('acp_run:'||NEW.run_id, 'phase', jsonb_build_object('phase',NEW.phase,'verdict',NEW.verdict))`.
- RLS on `realtime.channels` is **OFF** (InsForge default) — any client with the anon
  key may subscribe. Acceptable for single-operator, non-sensitive history.

Frontend subscribe:

```typescript
await insforge.realtime.connect();
await insforge.realtime.subscribe(`acp_run:${runId}`);
insforge.realtime.on('phase', (p) => {
  // p.phase, p.verdict ; p.meta.senderType === 'system' (trigger)
  updateLiveRow(p.phase, p.verdict);
});
```

---

## Schema summary (what P10.0 created)

Three `acp_*` tables, all RLS-on:

- `acp_loops` — PK `loop_id` (stable text id, UPSERT on re-fire). One row per LoopConfig.
- `acp_runs` — PK `run_id`. One row per loop fire. FK `loop_id → acp_loops` (cascade).
  Holds verdict/calibrated/decompose_tasks/worker_panes/base+head_sha/pr_url/tokens/
  report_name/started+ended_at. AFTER UPDATE trigger publishes realtime `phase` events.
- `acp_run_events` — PK `id` (bigserial). Append-only timeline. FK `run_id → acp_runs`
  (cascade).

Indexes: `acp_runs(loop_id, started_at desc)`, `acp_runs(started_at desc)`,
`acp_runs(verdict)`, `acp_run_events(run_id, id)`, `acp_loops(updated_at desc)`.

Policies per table: `project_admin` ALL (using/check `true`) + a permissive public
`SELECT`. (InsForge also auto-attaches its own `project_admin_policy` ALL/true.)
