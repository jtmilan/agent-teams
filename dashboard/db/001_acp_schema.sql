-- 001_acp_schema.sql — agent-teams → InsForge dashboard, P10.0
-- Tables + indexes + RLS for the ACP persistence layer.
-- ADDITIVE ONLY: every object is `acp_*`-prefixed. Does NOT touch the ~21
-- existing tables (glika_*, sandbox, jobs, api_key, audit_log, …).
-- Idempotent: CREATE TABLE/INDEX IF NOT EXISTS + DROP POLICY IF EXISTS before CREATE.
-- Applied via the InsForge MCP `run-raw-sql` tool (admin) on
-- https://insforge-sandbox.up.railway.app on 2026-06-21.
--
-- Shape derived from agent-teams' real run model (NOT ACP's per-agent rows):
--   acp_loops   = one row per LoopConfig (lib.rs:7203); PK = stable_loop_id (lib.rs:7348)
--   acp_runs    = one row per loop FIRE (delegate_controller, lib.rs:9831); mirrors artifact.json (lib.rs:9458)
--   acp_run_events = append-only timeline per run (say_back phases / worker start-end)

-- ── acp_loops ──────────────────────────────────────────────────────────────
-- One row per agent-teams LoopConfig. PK is the STABLE loop id (stable_loop_id,
-- "loop-{hex}") — NOT a uuid — so re-fires UPSERT, matching the host's
-- one-loop-one-identity invariant.
create table if not exists acp_loops (
  loop_id       text        primary key,             -- stable_loop_id "loop-{hex}"
  name          text        not null default '',
  goal          text        not null,                -- the DEFINE (may carry @repo: pin)
  repo          text        not null default '',      -- LoopConfig.repo
  workspace_id  text        not null default '',
  harness       text        not null default '',      -- claude|cursor|codex|opencode|commandcode
  model         text,
  workers       int         not null default 1,       -- capped 10 host-side
  merge_target  text        not null default 'loop-integration', -- NEVER main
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
-- Posture chosen: RLS ON + project_admin ALL (the Rust emitter writes via
-- admin/service creds) + a permissive public SELECT (the read-only dashboard
-- reads via the anon key; single-operator, non-sensitive run history).
-- NOTE: InsForge ALSO auto-attaches its own `project_admin_policy` (ALL/true) to
-- every table; the explicit acp_*_admin policies below are redundant-but-harmless
-- and kept to match the documented glika_* convention verbatim.
alter table acp_loops      enable row level security;
alter table acp_runs       enable row level security;
alter table acp_run_events enable row level security;

-- project_admin ALL policy (server-side writer = admin/service creds)
drop policy if exists acp_loops_admin  on acp_loops;
drop policy if exists acp_runs_admin   on acp_runs;
drop policy if exists acp_events_admin on acp_run_events;
create policy acp_loops_admin  on acp_loops      for all to project_admin using (true) with check (true);
create policy acp_runs_admin   on acp_runs       for all to project_admin using (true) with check (true);
create policy acp_events_admin on acp_run_events for all to project_admin using (true) with check (true);

-- Permissive public SELECT so the read-only dashboard can use the anon key.
drop policy if exists acp_loops_read  on acp_loops;
drop policy if exists acp_runs_read   on acp_runs;
drop policy if exists acp_events_read on acp_run_events;
create policy acp_loops_read  on acp_loops      for select to public using (true);
create policy acp_runs_read   on acp_runs       for select to public using (true);
create policy acp_events_read on acp_run_events for select to public using (true);

-- acp_run_events uses a bigserial PK; the project_admin writer needs sequence USAGE
-- (table INSERT alone is not enough). acp_loops/acp_runs use supplied text PKs, so they
-- need no sequence grant. Without this the emitter's event INSERTs 403 with
-- "permission denied for sequence acp_run_events_id_seq". Granted ONLY to the write role
-- (project_admin) — NOT anon (anon is read-only by RLS).
grant usage, select on sequence acp_run_events_id_seq to project_admin;
