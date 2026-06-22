# Agent Control Plane → agent-teams Integration Design

**Goal (user's words):** *"a very good way to keep track on our agent loops after we submitted it."*

agent-teams already has the orchestrator→worker loop, fan-out, a human resume/arm gate, calibrated review, PR ship, and a **live** HUD — but it records runs only to **ephemeral disk run dirs** and has **no durable, cross-run history dashboard**. `agent-control-plane` (ACP) is essentially the *persistence + dashboard layer* agent-teams is missing. This doc designs the adoption, using **InsForge** (Postgres BaaS) as the prototype DB.

Repos:
- **A. ACP** (`/Users/jeffrymilan/Personal/agent-control-plane`) — Bun/TS backend + Neon Postgres + React/Vite dashboard; loop drives **Pi**.
- **B. agent-teams** (`/Users/jeffrymilan/Personal/agent-teams`) — Tauri (Rust `app/src-tauri/src/lib.rs`, JS `app/src/main.js`); the "delegate flywheel".

**VALIDATED:** the KEY INSIGHT is correct. agent-teams is the richer *engine*; ACP is the richer *observability/persistence*. The integration is "give agent-teams ACP's durable spine," not "run agent-teams inside ACP."

---

## 1. Concept mapping table

| ACP concept | agent-teams equivalent | Where (file:line) | RICHER side |
|---|---|---|---|
| `loops` row (goal, status, max_iterations, mode, model, workspace) | `LoopConfig` persisted in `loops.json` (goal, repo, workspace_id, harness, model, workers, schedule, merge_target, enabled, last_run) | ACP: `backend/migrations/001_init.sql:5`; AT: `lib.rs:7203` (`struct LoopConfig`), persisted `lib.rs:7259` (`loops.json` sibling of state_root, survives wipe) | **agent-teams** — has repo, schedule, ship-request, merge_target, stop-condition, enabled/pause. ACP `loops` has none of that. |
| Loop id = `gen_random_uuid()` | `stable_loop_id(repo, goal)` = `loop-{:016x}` hash of (repo, goal), domain-separated | ACP: `001_init.sql:6`; AT: `lib.rs:7348` (`stable_loop_id`), upsert in `loop_create` `lib.rs:7362` | **agent-teams** — stable (repo,goal) hash ⇒ PR idempotency (one loop = one PR). ACP mints a fresh uuid per loop. |
| `mode: orchestrated` (orchestrator agent decides tasks, fans out workers) | **decompose-mode** `orchestrate_sync(panes, goal, repo, decompose=true)` → minimal disjoint subtasks, 1 worker/subtask | ACP: `loop.ts:347` (`orchestratedIteration`); AT: `lib.rs:2026` (`orchestrate_sync`), prompt `lib.rs:1797` (`build_orchestration_prompt`) | **Tie / different philosophy.** ACP "orchestrated" picks *next tasks each round*; AT decompose splits *once into disjoint subtasks and integrates ALL* (best-of-N removed, see SUMMARY §"Decompose-mode"). AT enforces NO file overlap. |
| `mode: ralph` (single agent, regex `LOOP_STATUS: DONE`) | `runner: Runner` single-pass / no direct ralph analog; AT loop re-fires via `loop_iteration` each tick | ACP: `loop.ts:326` (`ralphIteration`); AT: `lib.rs:8121` (`loop_iteration`) | **ACP** has an explicit named single-agent mode; AT folds this into scheduled re-fire. |
| `runs` row (role orchestrator\|worker, parent_run_id, reasoning, task, status, output, tokens, cost, session_id) | run dir `<repo>/bridge/<run_id>/` + `final.md`/`final.HELD.md` + `artifact.json` + per-worker `<wid>.log` | ACP: `001_init.sql:19`, `002_orchestrator.sql`; AT: run dir `lib.rs:2462` (`bridge_new_run`), `final.md` `lib.rs:6855`, `artifact.json` `lib.rs:9458` (`emit_consolidated_artifact`), worker log `lib.rs:9197` | **ACP** — durable, queryable, cross-run, per-run tokens/role/parent edge. **AT is the GAP**: run dirs are ephemeral disk, no DB, no cross-run query. AT's artifact is *richer per-run* (base/head SHA, consolidated.patch, verdict provenance) but not indexed. |
| `run_events` (tool_start/tool_end/text/turn_end/error, jsonb detail, append-only) | per-worker `<wid>.log` (stream-json, one obj/line) + `say_back()` progress lines | ACP: `001_init.sql:37`; AT: log pump `lib.rs:9197`, heartbeat `lib.rs:8481` (`beat_in_flight`) | **ACP** — structured, in-DB, per-run-id queryable. AT events live in log files + a single in-memory heartbeat line. |
| `status: awaiting_approval` (human resume gate; resume = `+extraIterations`) | **armed gates** (`allow_mutations`, `autonomy_ceiling`, `flywheel_apply/ship/remediate`) + **trusted-repo ARM** (`is_trusted_repo` `lib.rs:313`) + force-clear | ACP: `loop.ts:277`; AT: gates read via `read_mcp_config` at fire time, ARM gate in `delegate_controller` `lib.rs:9884` | **agent-teams** — multi-axis fail-closed gating (kill-switch ceiling, per-phase opt-in, repo armament, credential strip). ACP has one gate (iteration cap → approve more rounds). |
| `PROGRESS.md` per loop (on-disk state, fresh context each round) | loop state in `loops.json` + DEFINE preamble carries *prior held reasons* (`loop_define_preamble`) | ACP: `loop.ts:180` (`ensureWorkspace`); AT: `lib.rs:8121` build via `build_loop_define` | **Tie.** Both keep state off the model context. AT additionally threads held-reasons forward. |
| **Pi** (provider-independent agent, `pi --mode json --print`) | the **`claude` CLI** (`run_claude_capture`) for orchestrate/synth/review + per-harness workers via `spawn_headless_worker` | ACP: `pi.ts:71`; AT: `lib.rs:3774` (`run_claude_capture`), `lib.rs:9106` (`spawn_headless_worker`) | **Different.** ACP abstracts the provider behind Pi (one binary, `PI_MODEL` switch). AT runs orchestrator/synth/review on the **`claude` CLI subscription** and lets *workers* be any harness (claude/cursor/codex/opencode/commandcode). |
| Live panel = poll `/api/loops` + `/api/runs` every 2s | **HUD** chip `dl-hud` polling `delegate_gate_status` (1.2s live) | ACP: `App.tsx:8` (`POLL_MS=2000`); AT: `main.js:4935` (`pollDelegateHud`), command `lib.rs:8536` (`delegate_gate_status`) | **ACP** for *history*; **agent-teams** for *live* (it has the running app + heartbeat). Neither alone gives "live + durable history." |
| Verdict: run `status: completed\|failed` (LLM `done` decision) | `BridgeVerdict {Pass, Hold, Reject}` minted from **real test execution** + pane-truth, never LLM-forged | ACP: `loop.ts:380`; AT: `lib.rs:2829` (`BridgeVerdict`), decided in `flywheel_tail` `lib.rs:10689` | **agent-teams** — unforgeable, test-backed verdict + calibrated reviewer (`run_calibration_probe` `lib.rs:4624`). ACP's "done" is the orchestrator agent's say-so. |
| `cost_usd` + tokens per run; "tokens are the real signal on flat-rate subs" | tokens via orchestration `usage` envelope; cost not surfaced (subscription = no per-call cost) | ACP: `App.tsx:43`; AT: usage parsed in `orchestrate_sync`/synth | **ACP** surfaces it in the dashboard; AT captures usage but has nowhere to show it. The dashboard is exactly the missing UI. |

---

## 2. The gap (precise)

agent-teams lacks **one thing**: a durable, queryable, cross-run record + a dashboard to read it. Concretely, today:

1. **Run records evaporate.** Each run writes `<repo>/bridge/<run_id>/{final.md, final.HELD.md, artifact.json, <wid>.log}` to disk (`lib.rs:2462`, `:6855`, `:9458`). There is **no index, no DB, no cross-run list**. To answer "what did loop X do across its last 10 fires?" you `ls` and `cat` directories.
2. **Live view is single-run, in-memory, transient.** `delegate_gate_status` (`lib.rs:8536`) exposes exactly ONE `active{run_id,phase,elapsed_ms,idle_ms,stale}` from a single `InFlight` struct (`lib.rs:49`). When the run ends, the heartbeat is gone; nothing persists the timeline.
3. **No history after you "submit it."** The user's exact pain: a loop fires headless, opens a PR (#30), and then… you have a PR and a disk dir. There's no surface that says "loop `loop-ab12…`: fired 3×, 2 PASS / 1 HELD, here are the verdicts, tokens, PR links, durations, over time."
4. **`last_run` is a single slot.** `LoopConfig.last_run: Option<LoopRunSummary>` (`lib.rs:7252`) keeps only the *latest* summary — no history table.

ACP's `loops`/`runs`/`run_events` triad + React dashboard *is* that missing layer. We do **not** want ACP's loop engine (agent-teams' is strictly richer + fail-closed). We want ACP's **persistence schema + dashboard view**, fed by agent-teams.

---

## 3. Integration options (ranked)

### Option B — Port the data model + dashboard view INTO agent-teams, backed by InsForge  ⭐ RECOMMENDED

agent-teams becomes the source of truth. Add a thin Rust **emitter** that writes loop/run/event rows to InsForge over HTTP at existing lifecycle points, plus a JS dashboard tab in the Tauri app (and/or the ACP React app pointed at InsForge for read-only history).

- **Effort:** Medium. New Rust module (~200–300 lines) `insforge_emit.rs` (HTTP POST via a minimal client), 4–6 call sites added behind a flag, one new JS dashboard view reusing `pollDelegateHud` patterns. Optionally reuse ACP's `frontend/` near-verbatim (its `types.ts`/`api.ts`/components map 1:1 to the schema) pointed at InsForge PostgREST.
- **Changes in agent-teams:** additive only — a new module + emit calls at loop start / phase heartbeat / verdict / PR open; a new `insforge_dashboard` flag; one dashboard panel in `main.js`. **No change to the loop, verdict, gates, or PR path.**
- **Risk to the running app:** **Low**, *if* every emit is (a) behind a default-OFF flag, (b) fire-and-forget on a background thread, (c) failure-swallowed (logged, never `?`-propagated). agent-teams has the **exact precedent**: `emit_consolidated_artifact` is "best-effort: any git/IO failure is logged-and-skipped, never fails the run" (`lib.rs:9458` doc-comment). The emitter mirrors that discipline.
- **Fail-closed invariants:** **Fully preserved.** The emitter is *read-only with respect to the engine* — it observes and reports. It never reads back to decide anything (the same trust boundary as `artifact.json`: "Nothing ever re-reads the artifact to re-derive a verdict" `lib.rs:9458`). Verdict stays `BridgeVerdict` from test execution; gates stay `read_mcp_config`; never-merge-main and ARM gate untouched. InsForge holds a *copy* of the verdict word; it can never *set* one.

### Option A — Run ACP as a sidecar service; agent-teams emits events to it

Keep ACP's Bun backend running (pointed at InsForge instead of Neon — a one-line `db.ts` swap to PostgREST or keep its `sql` tagged-template against InsForge's Postgres). agent-teams POSTs to ACP's HTTP API (`/api/loops`, `/api/runs`); the ACP React app is the dashboard.

- **Effort:** Medium-High. Must run a second process (Bun + ACP) alongside the Tauri app, manage its lifecycle, and **disable ACP's own loop engine** (ACP's `POST /api/loops` *starts a Pi loop* — `server.ts:41` → `startLoop` → `runLoop`). You'd need to bypass `startLoop` and expose ingest-only endpoints, i.e. fork ACP. agent-teams has only a *blocking* `tiny_http` server (`Cargo.toml`, draft, not shipped) and **no async HTTP client** — it would shell out (`gh`/`curl`) or add `ureq`.
- **Changes in agent-teams:** same emit call sites as B, but pointing at a localhost ACP URL instead of InsForge directly.
- **Risk to the running app:** **Medium** — a second long-running process to supervise (crash → emits fail, must stay best-effort); ACP's loop engine is dead weight that must be neutered or it'll try to drive Pi. Two sources of "loop" truth is a footgun.
- **Fail-closed invariants:** Preserved on the agent-teams side (same emitter discipline), but ACP-as-engine adds a *second*, weaker loop notion (LLM "done", uuid ids, no test-backed verdict) you must keep firmly disabled.

### Option C — Hybrid: InsForge is the store, ACP frontend is the dashboard, agent-teams is the only writer

Adopt ACP's **`frontend/` verbatim** (it's a standard Vite/React app, `App.tsx`/`api.ts`/`types.ts`/3 components) but repoint `api.ts` (`frontend/src/api.ts:5`, `VITE_API_URL`) at **InsForge's PostgREST** (read-only history) + InsForge **Realtime** (live). Drop ACP's Bun backend entirely. agent-teams' Rust emitter is the sole writer. No second engine, no Neon, no Bun process.

- **Effort:** Medium. Same Rust emitter as B. Frontend = ACP's React app with `api.ts` rewritten to call InsForge SDK (`insforge.database.from('acp_runs').select()`) instead of the Bun API. ACP's `types.ts` needs the schema adapted (§4) — small.
- **Changes in agent-teams:** emit call sites (identical to B). Dashboard is a *separate* static app (host on InsForge hosting or `here.now`), so **zero new UI code inside the Tauri app** — lower blast radius than B's in-app panel.
- **Risk to the running app:** **Lowest** — the dashboard lives entirely outside agent-teams; the only in-app change is the additive, flagged, fail-soft emitter. No second backend process.
- **Fail-closed invariants:** Fully preserved (same as B).

**Ranking: C ≈ B > A.** C and B are the same on the agent-teams side (one fail-soft emitter); they differ only in *where the dashboard UI lives*. **C is the cleanest first cut** (reuse ACP's React app, zero in-Tauri UI risk, no Bun/Neon). **B** is the better *end state* if you want the history visible *inside* the Tauri app next to the HUD. **A is not recommended** — it drags ACP's redundant, weaker loop engine along and adds a process to babysit. **Recommended path = C now, graduate to B's in-app panel later** (see §7).

---

## 4. InsForge schema (DDL) — adapted to agent-teams' real run shape

Ported from ACP's `loops`/`runs`/`run_events` (`001_init.sql`, `002_orchestrator.sql`) but reshaped to agent-teams' actual `LoopConfig` (`lib.rs:7203`) + `artifact.json` (`lib.rs:9458`) + `BridgeVerdict` (`lib.rs:2829`). Prefixed `acp_` to avoid colliding with the 21 existing tables in the InsForge instance (e.g. `glika_*`, `sandbox`, `jobs`).

**InsForge specifics learned from the MCP** (ground the DDL):
- It is **PostgREST-over-Postgres**: every table is auto-exposed as a REST/SDK resource; the SDK is `insforge.database.from('acp_runs').select()/.insert([{...}])` (inserts MUST be arrays).
- **RLS** is real and per-row. Existing tables (e.g. `glika_enhancements`) enable RLS with a `project_admin_policy` (`ALL`, `qual: true`) **plus** per-user policies keyed on `current_setting('request.jwt.claims')::json->>'sub'`. For a *service-written, single-operator* dashboard, the simplest correct posture is: **RLS on, one `project_admin` ALL policy** (service/admin creds write+read), and either keep it admin-only or add a permissive read policy if the dashboard uses the anon key. Since the loop is single-user (you), you do **not** need per-`user_id` row scoping like the multi-tenant `glika_*` tables.
- **`run-raw-sql`** (admin) is how you'd apply this DDL — but the task is design-only; do not run it.
- **Realtime** is opt-in via `realtime.channels` + a trigger calling `realtime.publish(...)` (RLS off by default on channels). This is the live-feed path (§5).
- Convention from `glika_*`: `id uuid default gen_random_uuid()`, `created_at timestamptz default now()`, `jsonb` for structured blobs, a `(<owner>, created_at desc)` btree index.

```sql
-- ── acp_loops ──────────────────────────────────────────────────────────────
-- One row per agent-teams LoopConfig (lib.rs:7203). PK is the STABLE loop id
-- (stable_loop_id, lib.rs:7348) — NOT a uuid — so re-fires UPSERT, matching the
-- host's one-loop-one-identity invariant.
create table if not exists acp_loops (
  loop_id       text        primary key,             -- stable_loop_id "loop-{hex}"
  name          text        not null default '',
  goal          text        not null,                -- the DEFINE (may carry @repo: pin)
  repo          text        not null default '',      -- LoopConfig.repo
  workspace_id  text        not null default '',
  harness       text        not null default '',      -- claude|cursor|codex|opencode|commandcode
  model         text,
  workers       int         not null default 1,       -- capped 10 host-side
  merge_target  text        not null default 'loop-integration', -- NEVER main (§4.9)
  ship_request  boolean     not null default false,    -- LoopConfig.ship (request, not grant)
  schedule      jsonb       not null default '{}',      -- LoopConfig.schedule
  enabled       boolean     not null default false,
  created_at    timestamptz not null default now(),
  updated_at    timestamptz not null default now()
);

-- ── acp_runs ───────────────────────────────────────────────────────────────
-- One row per loop FIRE (a delegate_controller invocation, lib.rs:9831). This is
-- the cross-run history agent-teams lacks. Mirrors artifact.json (lib.rs:9458).
create table if not exists acp_runs (
  run_id          text        primary key,            -- host run_id (sanitize_run_label)
  loop_id         text        references acp_loops(loop_id) on delete cascade,
  repo            text        not null default '',
  goal            text        not null default '',
  phase           text        not null default 'queued',
  -- queued | validating | orchestrating | dispatched | settling | folding
  --   | testing | reviewing | shipping | done   (mirrors say_back phases)
  verdict         text,        -- PASS | HELD | FAIL  (BridgeVerdict wire: pass|hold|reject; NULL while live)
  held_kind       text,        -- e.g. STALE-BASE, WORKTREE-NOT-FOUND, SECURITY-SURFACE (when HELD)
  calibrated      boolean,     -- run_calibration_probe result (lib.rs:4624)
  review_verdict  text,        -- reviewer approve/reject (gate-2)
  decompose_tasks jsonb       not null default '[]',   -- the orchestrated subtasks (decompose-mode)
  worker_panes    jsonb       not null default '[]',   -- dispatched wids ["run-w0","run-w1",...]
  base_sha        text,        -- artifact.json base_sha (run's fork base)
  head_sha        text,        -- artifact.json head_sha (integration HEAD)
  diff_bytes      int,         -- artifact.json diff_bytes
  pr_url          text,        -- flywheel_push_and_pr return (lib.rs:9386)
  input_tokens    int,
  output_tokens   int,
  cost_usd        double precision,  -- ~0 on subscription; tokens are the real signal
  report_name     text,        -- 'final.md' | 'final.HELD.md'
  last_error      text,
  started_at      timestamptz not null default now(),
  ended_at        timestamptz,
  shipped_from    text        not null default 'in-process-verdict'  -- provenance, never re-read to decide
);

-- ── acp_run_events ─────────────────────────────────────────────────────────
-- Append-only timeline per run. The live feed reuses the existing heartbeat
-- (beat_in_flight, lib.rs:8481) — each say_back becomes one 'phase' event.
create table if not exists acp_run_events (
  id          bigserial   primary key,
  run_id      text        references acp_runs(run_id) on delete cascade,
  loop_id     text,
  event_type  text        not null,  -- phase | worker_start | worker_end | verdict | pr_open | error
  detail      jsonb       not null default '{}',
  created_at  timestamptz not null default now()
);

create index if not exists acp_runs_loop_idx     on acp_runs(loop_id, started_at desc);
create index if not exists acp_runs_started_idx   on acp_runs(started_at desc);
create index if not exists acp_runs_verdict_idx   on acp_runs(verdict);
create index if not exists acp_events_run_idx     on acp_run_events(run_id, id);
create index if not exists acp_loops_updated_idx  on acp_loops(updated_at desc);

-- ── RLS (single-operator posture) ────────────────────────────────────────────
-- Matches the instance convention (glika_* enable RLS + a project_admin ALL policy).
-- Service/admin creds (the Rust emitter) get full ALL; reads via the dashboard either
-- use admin creds (Retool-style managed connector) or add a SELECT policy for anon.
alter table acp_loops      enable row level security;
alter table acp_runs       enable row level security;
alter table acp_run_events enable row level security;

create policy acp_loops_admin  on acp_loops      for all to project_admin using (true) with check (true);
create policy acp_runs_admin   on acp_runs       for all to project_admin using (true) with check (true);
create policy acp_events_admin on acp_run_events for all to project_admin using (true) with check (true);
-- Optional read-only dashboard via anon key (single-operator, non-sensitive history):
--   create policy acp_runs_read on acp_runs for select to public using (true);
--   (repeat for acp_loops / acp_run_events) — only if the dashboard uses the anon key.
```

**Why this shape, vs ACP's:** ACP's `runs` is *per-iteration-per-agent* (orchestrator + each worker = a row, with `parent_run_id`). agent-teams' natural unit is *one fire of the loop* (`delegate_controller`), which already aggregates the orchestration decision + N workers + fold + test + review + PR into one verdict. So `acp_runs` = "one fire," and the per-worker detail lives in `worker_panes` (jsonb) + `acp_run_events` (worker_start/worker_end). If you later want ACP's exact per-agent granularity, add `parent_run_id text` + `role text` to `acp_run_events` and emit one event per worker — the schema is forward-compatible.

---

## 5. Event-emission design

A new Rust module `app/src-tauri/src/insforge_emit.rs` (inline `mod` is also fine, matching the `supervisor` inline-module pattern). agent-teams has **no async HTTP client** (only a blocking `tiny_http` *server*, draft, in `Cargo.toml`). Two viable transports:

- **(preferred) add `ureq`** (tiny, blocking, no tokio) — the app has no async runtime in `setup()`, so a blocking POST on a spawned `std::thread` fits the existing model.
- **(zero-new-dep) shell out** `curl` to InsForge PostgREST — mirrors how the app already shells out to `gh`/`git`. Slightly hacky but adds nothing to `Cargo.toml`.

**Emitter contract (mirror `emit_consolidated_artifact`'s discipline, `lib.rs:9458`):**
1. **Default-OFF flag.** New gate `insforge_dashboard` in `mcp-config.json` (read via the existing `read_mcp_config`), AND/OR a build feature. If off → emitter is a no-op. This is the same posture as `flywheel_apply/ship/remediate` (all default false).
2. **Fire-and-forget on a background thread.** Each emit spawns `std::thread::spawn` (or pushes to a channel drained by one worker thread) so a slow/unreachable InsForge never blocks the controller.
3. **Failure-swallowed.** `let _ = post(...)`; log on error, never `?`. *"any IO failure is logged-and-skipped, never fails the run."*
4. **Write-only w.r.t. the engine.** The emitter never reads InsForge back to influence a decision (same trust boundary as the artifact).

**Emit points** (all inside the `delegate-live`-gated path so a non-delegate build never references them):

| When | Where (file:line) | What it emits |
|---|---|---|
| **Loop saved/updated** | `loop_create` `lib.rs:7362`, `loop_update` `lib.rs:7387` | UPSERT `acp_loops` (loop_id, name, goal, repo, harness, model, workers, schedule, enabled). |
| **Loop fire start** | `delegate_controller` Phase 0/1 `lib.rs:9831`+ (after run_id minted, repo validated) | INSERT `acp_runs` (run_id, loop_id, repo, goal, phase='validating'); event `phase`. |
| **Orchestration done** | after `orchestrate_sync` `lib.rs:2026` returns in the controller | UPDATE `acp_runs.decompose_tasks`, `worker_panes`, `phase='dispatched'`; tokens. |
| **Phase / heartbeat (the live feed)** | reuse `beat_in_flight` / `say_back` `lib.rs:8481` | INSERT `acp_run_events(event_type='phase', detail={phase})`; UPDATE `acp_runs.phase`. Throttle (e.g. only on phase *change*, not every tick) to avoid event spam. |
| **Worker start/end** | `spawn_headless_worker` `lib.rs:9106` / settlement loop | event `worker_start`/`worker_end` (wid, status). |
| **Verdict decided** | `flywheel_tail` synthesis `lib.rs:10689` (after `bridge_verdict` minted) | UPDATE `acp_runs` (verdict, held_kind, calibrated, review_verdict, base_sha, head_sha, diff_bytes, tokens, report_name, ended_at). Read straight off the same values that feed `emit_consolidated_artifact`. |
| **PR opened** | after `flywheel_push_and_pr` `lib.rs:9386` returns | UPDATE `acp_runs.pr_url`; event `pr_open`. |

**Live feed reuse:** the HUD already polls `delegate_gate_status` (`lib.rs:8536`) every 1.2s and renders `active{phase,elapsed_ms,idle_ms,stale}` from the single `InFlight` heartbeat (`lib.rs:49`). The dashboard's "live loop" panel gets the *same* signal two ways: (a) poll `acp_runs` where `ended_at is null` (ACP's poll model, `App.tsx:8`), or (b) InsForge **Realtime** — add `realtime.channels` `('acp_run:%', ...)` + an `AFTER UPDATE` trigger on `acp_runs` calling `realtime.publish('acp_run:'||NEW.run_id, 'phase', jsonb_build_object('phase',NEW.phase,'verdict',NEW.verdict))`, and the React app subscribes (`insforge.realtime.subscribe('acp_run:'+id)`). Realtime gives push-based live updates without polling.

**Critical:** the emitter is the ONLY new surface. The verdict path, gates, ARM check, credential strip, never-merge, and `emit_consolidated_artifact` trust boundary are **untouched**.

---

## 6. Auth/cost confirmation

**Confirmed in code — the loop agents run on the Claude SUBSCRIPTION, no model API key.**

- The orchestrator, synthesizer, reviewer, and conflict-adjudicator all run via `run_claude_capture` (`lib.rs:3774`): `Command::new("claude").args(["-p","--output-format","json","--no-session-persistence"])` … `.env("PATH", supervisor::harness_path())`. It spawns the **`claude` CLI** and sets only `PATH` — it never injects `ANTHROPIC_API_KEY`. The `claude` CLI authenticates from its own logged-in session (the Pro/Max **subscription**).
- **Verification:** `grep -rln "API_KEY" app/src-tauri/src/` returns **zero files** — there is no `ANTHROPIC_API_KEY`/`OPENAI_API_KEY` anywhere in the Rust source. The loop cannot be running on a model API key because no such key is ever set.
- Workers spawn via `spawn_headless_worker` (`lib.rs:9106`) → `supervisor::worker_spawn(harness, …)`. For `harness=claude`, that's the `claude` CLI again (subscription). For **other harnesses** (cursor/codex/opencode/commandcode) the respective CLI authenticates from *its* own config — those are the "rest of the harness = API keys" the user described. agent-teams sets none of them; each CLI uses its own creds.
- This matches the user's intent verbatim: **loop agents (orchestrator + claude workers) = Claude subscription** (the `claude` CLI); **other harnesses = their own API keys**; **the dashboard/DB layer (InsForge) = service/admin creds** (the emitter's InsForge API key / anon key — entirely separate from any model auth, and never a model key).

**Net:** adopting ACP does **not** introduce a model API key. ACP's README pushes `PI_MODEL`/`ANTHROPIC_API_KEY` because ACP drives **Pi**; we are **not** adopting ACP's loop engine — we keep agent-teams' `claude`-CLI-subscription loop and adopt only ACP's *persistence + dashboard*. InsForge creds are the only new secret, and they are service creds, not model creds.

---

## 7. Recommended path + phased plan

**Recommendation: Option C now → graduate to B's in-app panel later.**

Rationale: C and B share the *identical* agent-teams change (one fail-soft, flagged, write-only emitter), and C keeps the dashboard UI entirely *outside* the Tauri app — lowest blast radius to a running, fail-closed production loop. We reuse ACP's `frontend/` (it already matches the schema 1:1) repointed at InsForge, dropping ACP's Bun backend + Neon (no second engine, no redundant loop, no process to babysit — which is exactly Option A's downside). Once the emitter is proven in the wild, lifting the history into an in-app tab (B) is a pure-frontend follow-on.

This slots **after the current P7/P8** in agent-teams' PAUL loop. Per the SUMMARY (`SUMMARY-2026-06-21-p9-loop-hardening.md:95`), P7 = durable launchd, P8 = auto-merge — both deferred. The dashboard is **P10 (observability)**, independent of and safely after them.

### Phase P10.0 — InsForge schema (design→apply)  ·  *minimal-viable wiring first*
- Apply §4 DDL to the InsForge instance via `run-raw-sql` (admin). **Do not** touch existing tables. Verify with `get-table-schema acp_runs`.
- Acceptance: three `acp_*` tables exist with RLS + a `project_admin` ALL policy; a manual `insert` of one fake run row reads back via the SDK.

### Phase P10.1 — the emitter (the only agent-teams code change)
- New `insforge_emit` module: blocking POST (via `ureq` or `curl`), behind the **default-OFF `insforge_dashboard`** gate (`read_mcp_config`), fire-and-forget thread, failure-swallowed. Mirror `emit_consolidated_artifact`'s doc-commented best-effort discipline.
- Wire **two** emit points first (MVP): loop-fire start (INSERT `acp_runs`) and verdict-decided (UPDATE with verdict + pr_url). That alone delivers "track loops after we submit them."
- **Risk control:** flag OFF by default ⇒ the running app is byte-for-byte unchanged until you flip it. Test with the flag ON against a throwaway InsForge row, flag OFF in prod config until trusted.
- Acceptance: with flag ON, one armed flywheel-verify fire produces one `acp_loops` row + one `acp_runs` row that transitions to `verdict=PASS` + `pr_url`. With flag OFF, no network call (grep the logs).

### Phase P10.2 — the dashboard (ACP frontend repointed at InsForge)
- Copy ACP `frontend/` → a standalone app. Rewrite `frontend/src/api.ts` (`:5`) to use `@insforge/sdk` (`insforge.database.from('acp_runs').select().order('started_at',{ascending:false})`) instead of the Bun API. Adapt `types.ts` to §4 columns. Reuse `RunHistoryTable`/`LiveLoopPanel` near-verbatim.
- Host it (InsForge hosting / Railway / `here.now`) — it's a static read-only app on service-or-anon creds.
- Acceptance: the dashboard lists every loop + every fire, with verdict, tokens, PR link, duration, and a live row for an in-flight run.

### Phase P10.3 — remaining emit points + live feed
- Add orchestration-done, per-worker, and phase-heartbeat events (reuse `beat_in_flight`/`say_back`, throttled on phase change).
- Add InsForge **Realtime** (`realtime.channels` + `AFTER UPDATE` trigger on `acp_runs`) so the dashboard's live panel is push-based, not polled.
- Acceptance: watching the dashboard during a live fire shows phases advancing in near-real-time without manual refresh.

### Phase P10.4 (optional, the "B" graduation) — in-app history tab
- Add a JS dashboard panel inside `main.js` next to `dl-hud`, reading `acp_runs` directly (or via a read-only Tauri command). Now live HUD *and* durable history live in one window.
- Acceptance: the Tauri app shows cross-run history without leaving the app.

### Risks to the running app — flagged explicitly
1. **Blocking emit stalling the controller.** *Mitigation:* every emit on a background thread; never on the controller's hot path. (P10.1 hard requirement.)
2. **InsForge unreachable / slow.** *Mitigation:* failure-swallowed, logged, never `?`-propagated — exactly `emit_consolidated_artifact`'s contract. A dead InsForge must not HOLD or fail a run.
3. **Flag accidentally on in prod before trusted.** *Mitigation:* default-OFF in `mcp-config.json`, same as every other flywheel gate; flip only after P10.1 acceptance.
4. **Schema collision in the shared InsForge instance.** *Mitigation:* `acp_` prefix; the 21 existing tables (`glika_*`, `sandbox`, `jobs`, …) are untouched; design-only — no tables created in this pass.
5. **Event spam from per-tick heartbeats.** *Mitigation:* emit `phase` events only on phase *change*, not every 1.2s tick.
6. **New `ureq` dependency.** *Mitigation:* it's blocking/no-tokio (fits the app's no-async-runtime model); or use the zero-dep `curl`-shell-out path the app already uses for `gh`/`git`.
7. **Verdict integrity.** *Non-risk by construction:* the emitter is write-only w.r.t. the engine and never read back to decide anything — InsForge holds a *copy* of the verdict, can never *set* one. Calibration coercion, unforgeable test-backed verdict, security re-scan, never-merge-main, and no-LLM-set-gates all remain intact (`SUMMARY:39`).

---

*Design only. No source file in either repo was modified. Cited from agent-control-plane `backend/{migrations,src}`, `frontend/src`, README; agent-teams `app/src-tauri/src/lib.rs`, `app/src/main.js`, `.paul/analysis/unified-engine/SUMMARY-2026-06-21-p9-loop-hardening.md`; and the live InsForge instance via MCP (`get-backend-metadata`, `get-table-schema glika_enhancements`, `fetch-docs {instructions, db-sdk, real-time}`).*
