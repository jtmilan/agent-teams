-- 002_acp_realtime.sql — agent-teams → InsForge dashboard, P10.0 (§5 live feed)
-- Push-based live updates for the dashboard's "live loop" panel, so it does NOT
-- have to poll acp_runs every 2s. Uses InsForge's documented Realtime mechanism
-- (fetch-docs "real-time"): a realtime.channels pattern + an AFTER UPDATE trigger
-- that calls realtime.publish(channel, event, payload).
-- Applied via the InsForge MCP `run-raw-sql` tool (admin) on 2026-06-21.
--
-- InsForge note: this is NOT raw Postgres LISTEN/NOTIFY. InsForge realtime is a
-- WebSocket pub/sub layer; the DB side is exactly a channel-pattern row +
-- realtime.publish() inside a trigger (SECURITY DEFINER). RLS on realtime.channels
-- is OFF by default (any anon/authenticated client may subscribe), which is the
-- correct single-operator posture here.
--
-- Frontend subscribes with:
--   await insforge.realtime.connect()
--   await insforge.realtime.subscribe('acp_run:' + runId)
--   insforge.realtime.on('phase', (p) => updateUI(p.phase, p.verdict))

-- ── Realtime channel pattern ────────────────────────────────────────────────
-- Per-run channel: acp_run:<run_id>  (e.g. acp_run:run-ab12…).
-- Idempotent insert (realtime.channels has no unique constraint we can rely on,
-- so guard with NOT EXISTS).
insert into realtime.channels (pattern, description, enabled)
select 'acp_run:%', 'agent-teams loop fire live phase/verdict feed', true
where not exists (
  select 1 from realtime.channels where pattern = 'acp_run:%'
);

-- ── Trigger function: publish phase/verdict on every acp_runs UPDATE ─────────
-- Mirrors §5: realtime.publish('acp_run:'||NEW.run_id, 'phase',
--                jsonb_build_object('phase',NEW.phase,'verdict',NEW.verdict)).
-- SECURITY DEFINER so the publish runs with the function owner's rights.
create or replace function acp_notify_run_change()
returns trigger as $$
begin
  perform realtime.publish(
    'acp_run:' || new.run_id,
    'phase',
    jsonb_build_object('phase', new.phase, 'verdict', new.verdict)
  );
  return new;
end;
$$ language plpgsql security definer;

-- ── AFTER UPDATE trigger on acp_runs ─────────────────────────────────────────
-- Fires on every UPDATE (phase advances + verdict-decided both publish).
-- Idempotent: drop-if-exists then create.
drop trigger if exists acp_runs_realtime on acp_runs;
create trigger acp_runs_realtime
  after update on acp_runs
  for each row
  execute function acp_notify_run_change();
