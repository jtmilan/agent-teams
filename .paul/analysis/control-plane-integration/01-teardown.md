# agent-control-plane — Deep Teardown

> Read-only archaeology of `/Users/jeffrymilan/Personal/agent-control-plane`. Every claim cites `file:line` against the actual source. Repo HEAD: `7fd7b55 docs: document provider-independence`. License MIT © Cole Medin (`README.md:138`).

---

## 1. Purpose & value prop

Agent Control Plane is a thin orchestration + observability layer over **Pi** (a provider-independent headless coding agent). You hand it a *goal*; it runs an autonomous build loop — agents prompting agents — until an LLM orchestrator decides the goal is met, and **every individual agent run is recorded in Neon Postgres with its role, prompt, output, tokens, status, and lineage**, so you can audit what the agents did while you were away rather than only watching what they're doing right now (`README.md:3-16`). The headline framing is "long-running agent loops you can actually watch" (`README.md:3`). The differentiator vs. a naive shell loop: the continue/done decision is made by a *real orchestrator agent inspecting the workspace with read-only tools*, not a regex, and independent tasks **fan out and run in parallel** each round (`loop.ts:1-11`, `loop.ts:382-391`). All durable state lives on disk (`PROGRESS.md`) and in Neon — never in a model's context — so every round starts with a fresh context (`loop.ts:14-16`, `README.md:14`).

---

## 2. Tech stack

### Backend
- **Runtime:** Bun (uses `Bun.spawn`, `Bun.file`, `Bun.write`, `bun test`; `bun run --watch`) — `backend/package.json:7-12`, `pi.ts:69/92`, `loop.ts:184-186`.
- **Framework:** Hono `^4.6.14` HTTP server (`backend/package.json:16`, `server.ts:3/19`), exported as a Bun server object with `idleTimeout: 255`s to survive long Pi runs (`server.ts:88-93`).
- **DB driver:** `@neondatabase/serverless ^0.10.4` — the **HTTP query function** `neon()`, stateless one-shot queries, ideal for a dashboard API (`backend/package.json:15`, `db.ts:1-7`).
- **Dev deps:** `@types/bun ^1.1.14`, `typescript ^5.6.3` (`backend/package.json:18-21`). No ORM, no migration framework — migrations are hand-rolled SQL applied statement-by-statement (`db.ts:71-91`).

### Frontend
- **Framework:** React `^18.3.1` + `react-dom ^18.3.1` (`frontend/package.json:11-14`).
- **Build/dev:** Vite `^6.0.3` with `@vitejs/plugin-react ^4.3.4`; TS `^5.6.3`; types `@types/react ^18.3.12` / `@types/react-dom ^18.3.1` (`frontend/package.json:15-21`). Dev server pinned to port **5173** (`vite.config.ts:6`).
- **No state lib, no UI kit, no fetch lib** — plain `fetch`, hand-written `api` object, hand-written `styles.css`. Entry: `main.tsx` mounts `<App/>` in `StrictMode` (`main.tsx:6-10`).

### Frontend ↔ Backend communication
- **REST/JSON only — no SSE, no WebSocket.** The single transport is `fetch` against `VITE_API_URL ?? "http://localhost:8787"` (`api.ts:5-14`).
- **Live updates = client-side polling every 2000 ms.** `App.tsx:8` `const POLL_MS = 2000;`, driven by a `setInterval` in `useEffect` (`App.tsx:26-30`) that re-fetches `listLoops()` + `listRuns()` in parallel (`App.tsx:15-24`). There is *no* server push; the run_events table is captured but **never streamed to the dashboard** (see §6/§9).
- **CORS is wide open** (`app.use("*", cors())`, `server.ts:20`) so the dashboard / Retool can call from anywhere.

---

## 3. Data model

Two migrations, applied in filename order, each statement split on `;` after stripping whole-line `--` comments (`db.ts:71-91`). All DDL is `IF NOT EXISTS` / `ADD COLUMN IF NOT EXISTS`, so re-running is idempotent (`001_init.sql:5/19/37`, `002_orchestrator.sql:5/8/11/14`). The schema is intentionally shaped to mirror Archon's `remote_agent_workflow_runs` / `_events` model so the dashboard lines up with that harness (`001_init.sql:1-3`).

### Table `loops` (`001_init.sql:5-17` + `002_orchestrator.sql:5`)
| Column | Type | Notes |
|---|---|---|
| `id` | `uuid` PK | `default gen_random_uuid()` |
| `goal` | `text` NOT NULL | the user's goal |
| `status` | `text` NOT NULL default `'pending'` | enum-by-convention (see below) |
| `max_iterations` | `int` NOT NULL default 10 | the cap; raised on resume (`loop.ts:255-257`) |
| `iterations` | `int` NOT NULL default 0 | rounds completed so far |
| `model` | `text` (nullable) | snapshot of `PI_MODEL` at start (`loop.ts:215`) |
| `workspace` | `text` (nullable) | set to a `"pending"` placeholder at create time (`loop.ts:211-217`) — see §9 gotcha |
| `last_error` | `text` (nullable) | populated on failure |
| `created_at` | `timestamptz` NOT NULL default now() | |
| `updated_at` | `timestamptz` NOT NULL default now() | hand-bumped on every update (`db.ts:147-155`) |
| `mode` | `text` NOT NULL default `'orchestrated'` | added in migration 002 (`002_orchestrator.sql:5`) |

**`loops.status` values (7, string-typed — no Postgres ENUM/CHECK):** `pending | running | awaiting_approval | paused | completed | failed | stopped` (`001_init.sql:8-9`, TS mirror `db.ts:11-18`). Note: the DB has **no CHECK constraint** — the value set is enforced only in TS.

### Table `runs` (`001_init.sql:19-35` + `002_orchestrator.sql:8/11/14`)
| Column | Type | Notes |
|---|---|---|
| `id` | `uuid` PK | `gen_random_uuid()` |
| `loop_id` | `uuid` FK → `loops(id)` **ON DELETE CASCADE** | nullable (`001_init.sql:21`) |
| `iteration` | `int` NOT NULL default 0 | the round number this run belongs to |
| `task` | `text` NOT NULL | the prompt/task string for this run |
| `status` | `text` NOT NULL default `'running'` | `running \| completed \| failed` (`001_init.sql:24-25`, `db.ts:20`) |
| `output` | `text` (nullable) | the agent's final assistant text |
| `model` | `text` (nullable) | |
| `cost_usd` | `double precision` (nullable) | real $ on metered providers, `$0` on flat-rate Kimi (`README.md:56`) |
| `input_tokens` | `int` (nullable) | |
| `output_tokens` | `int` (nullable) | |
| `num_turns` | `int` (nullable) | |
| `session_id` | `text` (nullable) | Pi's session id from the `session` event (`pi.ts:252-254`) |
| `started_at` | `timestamptz` NOT NULL default now() | |
| `completed_at` | `timestamptz` (nullable) | set by `finishRun` (`db.ts:201`) |
| `role` | `text` NOT NULL default `'worker'` | `orchestrator \| worker` (`002_orchestrator.sql:8-9`, `db.ts:22`) |
| `parent_run_id` | `uuid` FK → `runs(id)` **ON DELETE SET NULL** | a worker → the orchestrator run that spawned it (`002_orchestrator.sql:11-12`) |
| `reasoning` | `text` (nullable) | orchestrator's one-line decision summary (`002_orchestrator.sql:14-15`) |

### Table `run_events` (`001_init.sql:37-45`)
| Column | Type | Notes |
|---|---|---|
| `id` | `bigserial` PK | monotonic ordering key |
| `run_id` | `uuid` FK → `runs(id)` **ON DELETE CASCADE** | nullable |
| `loop_id` | `uuid` FK → `loops(id)` **ON DELETE CASCADE** | nullable, denormalized for convenience |
| `event_type` | `text` NOT NULL | `tool_start \| tool_end \| text \| turn_end \| error \| status` (`001_init.sql:41-42`) — string, not enum |
| `detail` | `jsonb` NOT NULL default `'{}'` | serialized event payload (`db.ts:234`) |
| `created_at` | `timestamptz` NOT NULL default now() | |

### Indexes (`001_init.sql:47-50`, `002_orchestrator.sql:17-18`)
`runs(loop_id, iteration)`, `runs(started_at desc)`, `run_events(run_id, id)`, `loops(updated_at desc)`, `runs(parent_run_id)`, `runs(loop_id, role)`.

### ER diagram

```
                         ┌──────────────────────────────────────────┐
                         │ loops                                     │
                         │ ── id (uuid, PK)                          │
                         │    goal, status*, mode**                  │
                         │    max_iterations, iterations             │
                         │    model, workspace, last_error           │
                         │    created_at, updated_at                 │
                         └──────────────────────────────────────────┘
                              ▲ 1                       ▲ 1
                              │  loop_id                │  loop_id
                  ON DELETE   │  (CASCADE)              │  (CASCADE, denormalized)
                  CASCADE     │ *                       │ *
              ┌───────────────┴───────────────┐        │
              │ runs                           │        │
              │ ── id (uuid, PK)               │        │
              │    loop_id  → loops.id         │        │
              │    iteration, task             │        │
              │    role*** (orchestrator|worker)        │
              │    status (running|completed|failed)    │
              │    output, reasoning, model             │
              │    cost_usd, input/output_tokens        │
              │    num_turns, session_id                │
              │    started_at, completed_at             │
              │                                │        │
              │  parent_run_id ───┐ (self-FK,  │        │
              │                   │  SET NULL) │        │
              └───────────────────┘            │        │
                    ▲ 1                         │ 1      │
                    │  (worker.parent_run_id    │        │
                    │   = orchestrator.id)      │ run_id │
                    │                           │ (CASCADE)
                    │                  ┌────────┴────────┴──────────┐
                    │                  │ run_events                 │
                    │                  │ ── id (bigserial, PK)      │
                    └─ lineage         │    run_id  → runs.id       │
                       (same           │    loop_id → loops.id      │
                        round's        │    event_type, detail(jsonb)│
                        orchestrator)  │    created_at              │
                                       └────────────────────────────┘

  *   loops.status  : pending|running|awaiting_approval|paused|completed|failed|stopped
  **  loops.mode    : orchestrated (default) | ralph
  *** runs.role     : orchestrator | worker   (self-referential lineage via parent_run_id)
```

The `loops → runs → run_events` triad is a strict containment hierarchy with self-referential lineage on `runs` (`parent_run_id`). Deleting a loop cascades to its runs and events; nulling out a parent run (rare — FK is SET NULL) orphans the worker but keeps it. All FK columns are nullable, so an event/run *can* exist detached, but the code always sets them.

---

## 4. Loop engine (`backend/src/loop.ts`)

### Lifecycle entry & control (`loop.ts:206-322`)
`startLoop()` creates the loop row (status `pending`) and fires `void runLoop(loop.id)` — **fire-and-forget, in-process, not awaited** (`loop.ts:206-221`). `runLoop` registers an in-memory `Control` flag set (`{pauseRequested, stopRequested, running}`) in a module-level `Map<string,Control>` keyed by loop id (`loop.ts:40-45`, `262-263`). The DB is the source of truth for status; the in-memory `controls` map only lets a *running* loop notice pause/stop between rounds (`loop.ts:38-39`).

The main `while(true)` loop each round (`loop.ts:267-312`):
1. Re-reads the loop from DB (`getLoop`); breaks if gone or `status === 'stopped'` or `ctl.stopRequested` (`loop.ts:268-270`).
2. If `pauseRequested` → set `paused`, break (`loop.ts:272-275`).
3. **The cap → human gate:** if `loop.iterations >= loop.max_iterations` → set status `awaiting_approval`, break (`loop.ts:276-279`). This is the resume gate.
4. Else `iteration = iterations + 1`, ensure the workspace, dispatch `ralphIteration` or `orchestratedIteration` based on `loop.mode` (`loop.ts:281-289`).
5. Persist `iterations = iteration` (`loop.ts:294`).
6. **Stop wins:** a stop issued mid-round is checked *before* applying the outcome, so a user stop is never clobbered into completed/failed (`loop.ts:298`, comment 296-297). Then apply `failed` / `completed` / pause / continue (`loop.ts:299-311`).

### Orchestrated mode (`loop.ts:347-394`)
Per round:
1. **Orchestrator run** (`role: "orchestrator"`). It is given a summary of the last ≤6 worker outputs (`recentWorkerSummary`, `loop.ts:193-202`) and runs Pi with **read-only tools only** — `ORCHESTRATOR_TOOLS = ["read","ls","find","grep"]` (`loop.ts:35`, passed at `loop.ts:364`). The prompt forbids it from writing code (`loop.ts:78`).
2. **Decision parsing.** The orchestrator must end its reply with a fenced ```json {"status","reasoning","tasks"} ``` block (`loop.ts:101-105`). `parseDecision` prefers a fenced json block, falls back to *any* balanced `{...}` via a hand-rolled brace-depth scanner, and tries **newest candidate first** (`loop.ts:122-176`). `coerceDecision` validates `status ∈ {continue,done}` and filters `tasks` to non-empty strings (`loop.ts:144-160`).
3. **Done vs. next-tasks.** If `decision.status === "done"` → outcome `done` → loop completes (`loop.ts:380`, `303-305`). The orchestrator — a real agent that inspected the filesystem — makes this call, *not a regex* (`loop.ts:6-8`). If `continue` with zero tasks → the loop is marked **failed** ("said continue but gave no tasks", `loop.ts:383-385`).
4. **Fan-out.** Tasks are capped to `MAX_FANOUT = 4` (`loop.ts:36`, `382`), then **all workers run in parallel via `Promise.all(tasks.map(runWorker…))`** (`loop.ts:391`). Each worker is a separate Pi process with full tools (`loop.ts:396-416`), tagged `role:"worker"` and `parent_run_id = orchRun.id` (`loop.ts:408-409`) — that is the lineage link.
5. **Worker failure is non-fatal.** A failed worker is recorded with `status:"failed"` but does not abort the round; the orchestrator sees it next round and adjusts (`loop.ts:388-391` comment, verified by itest O5 `itest.ts:289-296`). Only an **orchestrator** failure or an unparseable decision fails the loop (`loop.ts:374-379`).

### Ralph mode (`loop.ts:326-343`)
A single worker run with a fixed prompt (`buildRalphPrompt`, `loop.ts:60-75`). Continue/done is decided by a **regex sentinel** on the worker's output: `/LOOP_STATUS:\s*DONE/i` → done, else continue (`loop.ts:341-342`). Pi-level error → failed (`loop.ts:340`). The prompt instructs the agent to emit exactly `LOOP_STATUS: DONE` or `LOOP_STATUS: CONTINUE` on its own line (`loop.ts:70-72`).

### Iteration cap → `awaiting_approval` → resume gate
When `iterations >= max_iterations` the loop parks in `awaiting_approval` and the `runLoop` coroutine exits (`loop.ts:276-279`). `resumeLoop(id, extra)` (`loop.ts:223-235`): no-op if already running (`controls.get(id)?.running`, `loop.ts:229`) — this is the duplicate-runner guard (itest H, `itest.ts:214-223`); else it raises the cap to `max_iterations + max(1, extra)` via a dedicated `sqlSetMaxIterations` helper (`loop.ts:230-233`, `255-257`), flips status to `running`, and fires a fresh `void runLoop(id)`. The dashboard wires resume with a confirm dialog and `extraIterations: 5` hardcoded (`LiveLoopPanel.tsx:55-64`).

### PROGRESS.md & fresh context
`ensureWorkspace` resolves `<WORKSPACES_DIR>/<loopId>` and creates it; on first call it seeds a `PROGRESS.md` with a `# Progress / Goal / ## Done / ## Next` skeleton (`loop.ts:180-191`). Both the ralph prompt and worker prompt instruct the agent to read/update `PROGRESS.md` as the cross-round memory (`loop.ts:66-72`, `loop.ts:117`); the orchestrator is told `PROGRESS.md tracks state` and inspects it read-only (`loop.ts:83`). **"Fresh context per round" is achieved structurally:** every Pi invocation passes `--no-session` (`pi.ts:71`), so no conversation history carries between rounds — the *only* memory is the on-disk workspace (`PROGRESS.md` + actual files) plus, for the orchestrator, a DB-derived `recentWorkerSummary` injected into its prompt (`loop.ts:354/362`). This directly substantiates the "state never in a model's context" claim (see §8).

---

## 5. Pi integration (`backend/src/pi.ts`)

### How Pi is invoked (`pi.ts:54-149`)
Real runs spawn the Pi binary via `Bun.spawn` with:
```
pi --mode json --print --model <model> --no-session [--tools t1,t2 | --no-tools --no-skills --no-context-files] @<promptFile>
```
(`pi.ts:71-79`). The prompt is written to a temp file and passed as `@file` to dodge argv length limits (`pi.ts:67-69/79`). Tools come from `opts.tools ?? config.piTools` (default `read,bash,edit,write`, `config.ts:19-22`); if any FS-touching tool (`bash/edit/write`) is present **and** `PI_SAFETY_EXT` is set, it appends `-e <ext>` to load a Pi safety extension (`pi.ts:73-76`). With an empty tool list it locks Pi down: `--no-tools --no-skills --no-context-files` (`pi.ts:76-78`, used by smoke `smoke.ts:23`). cwd is the loop workspace, env is inherited wholesale (`pi.ts:94-95`).

### Event-stream parsing (`pi.ts:114-149`, `245-322`)
Pi emits **LF-delimited JSON events on stdout**. The driver reads byte chunks off `proc.stdout`, buffers, splits on `\n`, strips a trailing `\r`, skips non-`{` lines, JSON-parses each, and dispatches to `handleEvent` (`pi.ts:114-133`). Verified against **pi 0.79.1**; the event contract is documented inline (`pi.ts:6-12`). `handleEvent` (`pi.ts:245-322`):
- `session` → captures `sessionId` (`pi.ts:252-254`).
- `tool_execution_start/end` → re-emitted as `tool_start`/`tool_end` events; an errored tool call is surfaced but **does not fail the run** (`pi.ts:256-268`) — only genuine Pi-level failures do.
- `message_update` with `assistantMessageEvent.type === "error"` → sets `isError` (`pi.ts:269-276`).
- `message_end` (assistant) → extracts final text, **accumulates** `cost.total`, `usage.input/input_tokens`, `usage.output/output_tokens`; `stopReason === "error"` → `isError` (`pi.ts:277-297`). Token accounting is additive across messages within one run.
- `turn_end` → increments `numTurns` (`pi.ts:298-302`).
- `agent_end` → fallback to recover final assistant text if none captured (`pi.ts:303-318`).

A wall-clock `killTimer` (`PI_RUN_TIMEOUT_S`, default 900s) kills the proc and flags timeout (`pi.ts:101-109`, `config.ts:24`). If no output and (nonzero exit or error), it synthesizes an error from the last 500 chars of stderr (`pi.ts:141-145`). The temp prompt dir is always cleaned (`pi.ts:147`).

### Provider-independence & auth selection
**The control plane never talks to a model API directly** — it only drives `pi`, and **Pi resolves the model + provider from its own auth** (`README.md:5/26-28`, `pi.ts:1-3`). `PI_MODEL` is a `provider/model` reference (default `kimi-coding/kimi-for-coding`, `config.ts:18`). **There is no code path that chooses subscription-login vs API-key auth** — that selection is entirely Pi's, done out-of-band: the user either runs `pi` + `/login` (Claude Pro/Max, ChatGPT Plus/Pro, GitHub Copilot) or sets a provider env var (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, `KIMI_API_KEY`, etc.), and Pi picks it up (`README.md:30-48`, `.env.example:9-16`). The backend passes the whole environment through to the Pi subprocess (`pi.ts:95`), so whatever auth Pi found is inherited. Switching providers is "two steps and zero code changes" (`README.md:28`): auth Pi + set `PI_MODEL`.

### Token accounting
Per-run cost/tokens come straight from Pi's `message_end.usage` (`pi.ts:282-289`) and are persisted via `runFields` → `finishRun` into `runs.cost_usd / input_tokens / output_tokens / num_turns / session_id` (`loop.ts:420-430`, `db.ts:178-204`). The README is explicit that flat-rate subscriptions (Kimi) report `$0` cost, so **the dashboard surfaces tokens, not cost**, as the universally meaningful signal (`README.md:56`, echoed `App.tsx:41-46`, `LiveLoopPanel.tsx:27`).

### Fake Pi (test harness, `pi.ts:151-243`)
Gated on `ACP_FAKE_PI=1` (`pi.ts:60`). It detects role from the prompt text (`pi.ts:158-162`), bumps an on-disk counter (`_fake_count.txt` / `_orch_count.txt` / `_work_count.txt`) to prove cross-round state, and reads control tokens from the goal: `[steps=N]`, `[fanout=K]`, `[fail]`, `[orchfail]`, `[workerfail]`, `[toolerr]` (`pi.ts:151-243`). This is what the integration suite drives.

---

## 6. API surface (`backend/src/server.ts`) ↔ `frontend/src/api.ts`

| Method | Path | Request body | Response | Called by frontend? |
|---|---|---|---|---|
| GET | `/api/health` | — | `{ ok:true, model:<PI_MODEL> }` (`server.ts:22`) | **No** — `api.ts` has no health call |
| GET | `/api/loops` | — | `Loop[]` (50, `updated_at desc`) (`server.ts:26`, `db.ts:131-135`) | `api.listLoops()` (`api.ts:17`) — polled (`App.tsx:17`) |
| GET | `/api/loops/:id` | — | `Loop & { runs: Run[] }` or 404 (`server.ts:28-33`) | `api.getLoop()` defined (`api.ts:18`) but **never invoked** anywhere in `frontend/src` |
| POST | `/api/loops` | `{goal:string, maxIterations?:number, mode?:"orchestrated"\|"ralph"}` | `Loop` 201, or `{error}` 400 if blank goal (`server.ts:35-43`) | `api.startLoop(goal, maxIterations, mode)` (`api.ts:20-24`, `StartLoopForm.tsx:17`) |
| POST | `/api/loops/:id/resume` | `{extraIterations?:number}` | `Loop` or 404 (`server.ts:47-53`) | `api.resumeLoop(id, 5)` (`api.ts:25`, `LiveLoopPanel.tsx:57`) |
| POST | `/api/loops/:id/pause` | — | `Loop` or 404 (`server.ts:55-59`) | `api.pauseLoop(id)` (`api.ts:30`, `LiveLoopPanel.tsx:48`) |
| POST | `/api/loops/:id/stop` | — | `Loop` or 404 (`server.ts:61-65`) | `api.stopLoop(id)` (`api.ts:32`, `LiveLoopPanel.tsx:69`) |
| GET | `/api/runs` | — | `Run[]` (100, `started_at desc`) (`server.ts:69`, `db.ts:206-210`) | `api.listRuns()` (`api.ts:19`) — polled (`App.tsx:17`) |
| GET | `/api/runs/:id` | — | `Run & { events: RunEvent[] }` or 404 (`server.ts:71-76`) | **No** — `api.ts` exposes no `getRun`; the events endpoint exists but the dashboard never reads it |

**Input handling.** `maxIterations` is clamped to `[1,100]` with fallback 10 (`server.ts:39`, `util.ts:1-13`); `extraIterations` clamped `[1,100]` fallback 5 (`server.ts:49`). `mode` defaults to `orchestrated` unless exactly `"ralph"` (`server.ts:40`). Blank/whitespace goal → 400 (`server.ts:37-38`). `clampInt` deliberately treats `null/undefined` as "use fallback" rather than 0 (`util.ts:9`, tested `util.test.ts`).

**Startup.** Before serving, `server.ts` awaits `initSchema()` (idempotent migrations, `server.ts:79`) then `reconcileInterruptedLoops()` (`server.ts:81`) — see §9.

**Cross-reference gap:** the backend exposes per-run event detail (`GET /api/runs/:id` → events) and per-loop detail (`GET /api/loops/:id` → runs), but the *current* frontend uses neither — it polls only the two list endpoints and reconstructs everything client-side. So `run_events` is fully captured server-side yet **never surfaced in this dashboard** (a Retool panel could read it directly from Neon).

---

## 7. Dashboard (`frontend/src/App.tsx` + components)

`App.tsx` is a single page composed of three views, all fed by the 2s poll (`App.tsx:8/26-30`). It computes the "active" loop and three header stats (`Loops`, `Runs`, `Total tokens`, `App.tsx:43-61`).

**View 1 — Start Loop form (`StartLoopForm.tsx`).** Goal text input, a **mode `<select>`** (`orchestrated (agents prompting agents)` | `ralph (single-agent loop)`, `StartLoopForm.tsx:33-37`), a `max rounds` number input bounded `1..100` defaulting to 5 (`StartLoopForm.tsx:7/40-47`), and a submit that POSTs the loop then calls `onStarted()` → `refresh()` (`StartLoopForm.tsx:17-19`).

**View 2 — Live loop panel (`LiveLoopPanel.tsx`).** Picks the "live" loop = first loop in `running|awaiting_approval|paused|pending`, else the most-recently-updated (`App.tsx:33-36`). Shows a status pill, **mode tag**, `round X/Y`, model, and aggregated **tokens** (cost suppressed because Kimi is flat-rate, `LiveLoopPanel.tsx:27-44`). Action buttons are status-gated: **Pause** only when `running`; **Approve & resume** only when `awaiting_approval|paused` (with a `window.confirm` "It will run more paid agent rounds." — the in-app human gate, `LiveLoopPanel.tsx:32/52-65`); **Stop** disabled in terminal states (`LiveLoopPanel.tsx:66-72`). Two body renderers:
- `OrchestratedView` (`LiveLoopPanel.tsx:90-130`) groups by orchestrator, then nests the workers it spawned via the `parent_run_id` → `orchestrator.id` map (`LiveLoopPanel.tsx:92-99`). Each round shows the orchestrator's `reasoning` (or `(deciding...)` / `(no decision parsed)`), then its worker tasks + tokens. **This is the visual realization of the lineage in the data model.**
- `FlatView` (ralph, `LiveLoopPanel.tsx:133-148`) is a flat ordered list of iterations, stripping the `LOOP_STATUS:` sentinel from displayed output.

**View 3 — Run history table (`RunHistoryTable.tsx`).** All runs (newest-first by `started_at`, server side) in a table: Started, Round, Role badge, Status pill, Result (orchestrator → `reasoning`, worker → output with sentinel stripped), Tokens (`in/out`), Turns (`RunHistoryTable.tsx:7-42`).

**Live-update mechanism = polling, not SSE.** Confirmed: the only update path is `setInterval(refresh, 2000)` (`App.tsx:8/26-30`); no EventSource/WebSocket anywhere in `frontend/src`. There is *no* live token-by-token streaming despite Pi emitting a fine-grained event stream — the dashboard sees only the persisted run rows on the next poll.

**Retool reference (`README.md:126-134`).** The dashboard is positioned as the artifact you deploy *with* Retool: zip `frontend/` source → Retool **Create > App > Chat tab > Import React code** (Retool's importer takes source, not a build, and stays under the 50 MB cap). The recommended production wiring: add a **Retool Postgres resource on the same `DATABASE_URL`** so the live panel + history read **straight from Neon through a managed connector** (no DB creds in client code), and gate the **resume** action behind a confirm dialog + manager-only permission + Retool audit log. The Bun/TS backend is *not* imported into Retool — Retool reads Neon directly and only calls the backend's gated *action* endpoints (resume/pause/stop), so the backend needs a public URL/tunnel for those. The README ER ASCII even annotates "React dashboard -> Retool" (`README.md:18-24`).

---

## 8. Persistence / state split — verifying "state never in model context"

Three storage tiers, cleanly separated:

| Tier | Holds | Evidence |
|---|---|---|
| **Disk** (`<WORKSPACES_DIR>/<loopId>/`) | `PROGRESS.md` (the agents' working memory) **and the actual built artifacts** (code/files the workers write with `bash/edit/write`) | `loop.ts:180-191`, prompts `loop.ts:66-72/117`; workspace is the Pi `cwd` (`pi.ts:94`, `loop.ts:282`) |
| **Neon** | Durable run record: loop status/cap/iterations; every run's role/task/output/reasoning/tokens/cost/session/lineage; event stream | `db.ts` throughout; schema §3 |
| **Model context** | *Only the current round's prompt* — nothing carried from a prior round | `--no-session` on every invocation (`pi.ts:71`) |

**Verdict: the "state never in a model's context" claim holds, with one nuance.** Every Pi call uses `--no-session` (`pi.ts:71`), so there is genuinely no conversational memory bridging rounds — a fresh process, fresh context, every time. Durable state is exclusively disk + Neon. The *nuance*: the orchestrator's prompt is enriched each round with a `recentWorkerSummary` (last ≤6 worker outputs, truncated to 240 chars each) pulled **from Neon**, not from model memory (`loop.ts:193-202/354/362`). That is still "state injected into the prompt from the durable store," not "state living in the model's context across calls" — so the claim is accurate: the model never *retains* state; it is *re-fed* a digest from the source of truth each round. Worker agents get **no** cross-round summary at all — they rely purely on the workspace files + `PROGRESS.md` (`loop.ts:108-118`).

**Crash semantics reinforce the split.** Because the in-process `controls` map and the `runLoop` coroutine do not survive a restart, `reconcileInterruptedLoops` flips any `running`/`pending` loop to `failed` on boot (`db.ts:115-129`, `server.ts:81`) while preserving intentional `paused`/`awaiting_approval` so resume still works. The durable record is authoritative; the live executor is ephemeral.

---

## 9. Notable patterns + gotchas

### Clever / well-built
- **Orchestrator-as-judge, not regex.** The continue/done decision is a real read-only agent inspecting the workspace and emitting structured JSON (`loop.ts:347-380`), a meaningful step up from the ralph `LOOP_STATUS` regex (`loop.ts:341`). Both modes coexist for contrast (`loop.ts:11-12`).
- **Robust decision parsing.** Fenced-block-first, brace-depth fallback scanner, newest-candidate-first (`loop.ts:122-176`) — tolerant of a chatty model that wraps JSON in prose.
- **True parallel fan-out** via `Promise.all` with a `MAX_FANOUT=4` ceiling (`loop.ts:382-391`), and the orchestrator prompt explicitly coaches dependency-ordered, file-disjoint task decomposition (`loop.ts:92-97`).
- **Lineage via `parent_run_id`** (`002_orchestrator.sql:11`, `loop.ts:408-409`) cleanly reconstructs the round → orchestrator → workers tree both server-side and in the dashboard (`LiveLoopPanel.tsx:92-99`).
- **Worker failures are non-fatal**, orchestrator failures are fatal — a sensible blast-radius split, explicitly tested (`itest.ts:279-296`).
- **Stop-wins ordering** prevents a late round outcome from clobbering a user stop (`loop.ts:296-298`).
- **Crash reconciliation** eliminates zombie "running" loops (`db.ts:115-129`).
- **Atomic status+error write** so a reader never sees `failed` without its `last_error` (`db.ts:145-147`).
- **Deterministic fake-Pi harness** gives a fast, real-DB integration suite covering caps, gates, pause/stop, concurrency, fan-out, and reconciliation (`itest.ts`, `pi.ts:151-243`).
- **SQL injection-safe by construction** — all queries use the tagged-template `sql` (parameterized); `updateLoop` even uses explicit per-field branches rather than dynamic column assembly (`db.ts:137-156`).

### Fragile / risky / hardcoded
- **No authentication or authorization anywhere.** CORS is wide-open (`server.ts:20`) and every endpoint — including the loop-spawning `POST /api/loops` and the cost-incurring `resume` — is unauthenticated. Anyone who can reach the backend can spawn unbounded paid agent runs. The README pushes auth to Retool's gating layer (`README.md:132`), but the **backend itself has zero guardrails**; exposing it via a tunnel (as the Retool flow requires, `README.md:134`) is wide open. **This is the single biggest integration concern.**
- **State lives only in process memory + DB; horizontal scaling is impossible.** The `controls` map is in-process (`loop.ts:45`); a second backend instance can't pause/stop a loop driven by another, and `reconcileInterruptedLoops` would *fail-out* a peer's live loops on any restart (`db.ts:115-129`). Single-instance only.
- **Fire-and-forget loop driver with no concurrency cap.** `void runLoop(...)` (`loop.ts:219`) is never awaited or bounded; every loop, with up to 4 parallel Pi subprocesses, runs unthrottled. No global limit on concurrent Pi processes — a handful of loops can fork-bomb the host. The only backstop is the per-run 900s timeout (`pi.ts:101-109`).
- **`loops.workspace` is recorded wrong/stale.** At create time it's set to a literal `<dir>/"pending"` placeholder (`loop.ts:211-217`) and the *real* per-loop workspace (`<dir>/<loopId>`, `loop.ts:181`) is **never written back** to the column. So `loops.workspace` does not point at the actual workspace — a latent bug for anyone reading that field to find the artifacts.
- **`updateLoop` issues two separate non-transactional writes** when `iterations` is updated alongside status (`db.ts:145-155`), and Neon's HTTP driver runs each query as an independent stateless call — no multi-statement transaction. A crash between the status write and the iterations write leaves them inconsistent. (Low impact given the reconcile pass, but real.)
- **Migration splitter is naive.** `initSchema` splits on `;` after dropping whole-line `--` comments (`db.ts:79-89`); a `;` inside a string literal, a `$$`-quoted function body, or a trailing inline comment would break it. Fine for the current simple DDL, fragile for anything richer.
- **Polling, not streaming.** 2s poll (`App.tsx:8`) means up to 2s latency and N clients × 2 full-table fetches every 2s against Neon; the captured `run_events` stream is never surfaced live despite Pi emitting it. No pagination on `/api/runs` (capped at 100, `db.ts:206`) — history silently truncates as it grows.
- **No DB-level enum/CHECK constraints.** All status/role/mode value sets are enforced only in TypeScript (`db.ts:11-22`); a stray writer (e.g. a Retool action, or the orphan-insert in `itest.ts:313-317`) can put arbitrary strings in those columns.
- **Whole environment is passed to every Pi subprocess** (`pi.ts:95`), including `DATABASE_URL` and any provider keys — fine for a trusted single-user host, but the spawned agent (which can run `bash`) inherits all of it. Combined with no auth and `bash/edit/write` tools enabled by default (`config.ts:19`), an attacker who can POST a goal effectively gets arbitrary code execution on the host with full env. `PI_SAFETY_EXT` is the only mitigation and is **unset by default** (`config.ts:23`, `.env.example:21-22`).
- **Hardcoded assumptions:** dashboard "active loop" heuristic shows only one loop at a time (`App.tsx:33-36`); resume always adds exactly 5 in the UI (`LiveLoopPanel.tsx:57`); `recentWorkerSummary` is hardcoded to the last 6 workers × 240 chars (`loop.ts:194/198`) — large rounds lose context; `MAX_FANOUT=4` and `ORCHESTRATOR_TOOLS` are compile-time constants (`loop.ts:35-36`). Pi event contract is pinned to **pi 0.79.1** (`pi.ts:6`) — a Pi event-schema change would silently break parsing (events that don't match are skipped, `pi.ts:124-130`).

---

## Integration-relevant summary (for the decision this feeds)

- **What it is:** a single-process Bun/Hono driver that spawns `pi` subprocesses in a loop, records everything to Neon, and exposes a tiny REST API + a polling React dashboard. ~9 source files, no heavy deps.
- **The reusable core ideas:** orchestrator-decides-via-structured-JSON (not regex), `parent_run_id` lineage, parallel fan-out with a cap, the cap→`awaiting_approval`→resume human gate, disk+DB state with `--no-session` fresh context, and crash reconciliation.
- **What you'd have to add for production/multi-tenant:** authn/authz, a concurrency limiter + out-of-process job state (so it can scale and survive restarts mid-loop), fixing the `loops.workspace` write-back, transactional status updates, DB CHECK constraints, and either streaming or a smarter poll. The Pi-process env inheritance + default `bash` tools + no-auth combination is an RCE surface that must be closed before any networked exposure.
