# Agent Teams — Run History Dashboard

A read-only React/Vite dashboard for agent-teams loop history, backed by InsForge
(Postgres BaaS). It shows **every loop**, **every fire** (run) with verdict, tokens,
PR link, and duration, plus a **live panel** for an in-flight run.

This is the **Option C** dashboard from
`.paul/analysis/control-plane-integration/02-integration.md` (§7): adopted from
agent-control-plane's frontend, repointed at InsForge, with all mutation (start /
pause / resume / stop) removed. agent-teams drives the loops; this surface only
**observes** them — InsForge holds a copy of the verdict, it can never set one.

## What it shows

- **Header totals** — loop count, total fires, total tokens.
- **Loop list** (left) — name, goal, repo, harness, enabled pill. Click to filter.
- **Live run panel** — the in-flight run (`ended_at == null`): phase (advancing via
  InsForge Realtime), elapsed time, worker-pane count, decompose tasks. Empty state
  when nothing is in flight.
- **Run history table** — newest-first: Started, Loop, Phase, Verdict badge
  (PASS green / HELD amber / FAIL red), Calibrated, Tokens (in+out), Duration,
  clickable PR link. Held kind / review verdict / error expand on row click.

## Architecture

- **View layer** (this scaffold): `App.tsx`, `components/{LoopList,RunHistoryTable,LiveRunPanel}.tsx`.
- **Data layer** (separately owned): `src/{types,api,useRealtime}.ts` — wraps
  `@insforge/sdk` over the `acp_loops` / `acp_runs` / `acp_run_events` tables.
  The view imports `listLoops`, `listRuns`, `getRun`, and `subscribeRun` from those.

## Setup

1. Copy env and fill in InsForge credentials:
   ```sh
   cp .env.example .env.local
   ```
   Set `VITE_INSFORGE_URL` and `VITE_INSFORGE_ANON_KEY`. See
   `db/INSFORGE-SETUP.md` for the schema (the `acp_*` tables) and how to obtain
   the project URL + anon key.

2. Install deps (uses Bun):
   ```sh
   bun install
   ```

3. Run:
   ```sh
   bun run dev      # http://localhost:5173
   bun run build    # tsc && vite build → dist/
   bun run preview  # serve the production build
   ```

## Notes

- **Read-only.** No start/pause/resume/stop — this dashboard never mutates a loop.
- Live updates come from InsForge Realtime (`subscribeRun`); a 2s poll is the
  fallback refresh for the loop/run lists.
- Host the built `dist/` as a static site (InsForge hosting / Railway / here.now).
