// Read API for the agent-teams run-history dashboard, backed by InsForge.
//
// Queries the acp_loops / acp_runs / acp_run_events tables via the InsForge SDK
// (`insforge.database.from(table).select().order().limit()` — see insforge.ts).
// Rows are mapped defensively into the pinned types so a missing/extra column or a
// null in a NOT-NULL-defaulted field never throws at the view layer.

import { insforge } from "./insforge.ts";
import type { Loop, Run, RunEvent, Verdict } from "./types.ts";

// ── coercion helpers ─────────────────────────────────────────────────────────
// InsForge returns untyped rows (PostgREST JSON). We narrow each field explicitly.

type Row = Record<string, unknown>;

function str(v: unknown, fallback = ""): string {
  return typeof v === "string" ? v : fallback;
}

function strOrNull(v: unknown): string | null {
  return typeof v === "string" ? v : null;
}

function numOrNull(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) ? v : null;
}

function bool(v: unknown, fallback = false): boolean {
  return typeof v === "boolean" ? v : fallback;
}

function boolOrNull(v: unknown): boolean | null {
  return typeof v === "boolean" ? v : null;
}

function arr(v: unknown): unknown[] {
  return Array.isArray(v) ? v : [];
}

function record(v: unknown): Record<string, unknown> {
  return v !== null && typeof v === "object" && !Array.isArray(v)
    ? (v as Record<string, unknown>)
    : {};
}

/** Normalize the verdict word; wire may arrive as PASS|HELD|FAIL or pass|hold|reject. */
function toVerdict(v: unknown): Verdict | null {
  if (typeof v !== "string") return null;
  switch (v.toLowerCase()) {
    case "pass":
      return "PASS";
    case "hold":
    case "held":
      return "HELD";
    case "fail":
    case "reject":
      return "FAIL";
    default:
      return null;
  }
}

// ── row → type mappers ───────────────────────────────────────────────────────

function mapLoop(row: Row): Loop {
  return {
    loop_id: str(row.loop_id),
    name: str(row.name),
    goal: str(row.goal),
    repo: str(row.repo),
    harness: str(row.harness),
    model: strOrNull(row.model),
    workers: numOrNull(row.workers) ?? 1,
    enabled: bool(row.enabled),
    updated_at: str(row.updated_at),
  };
}

function mapRun(row: Row): Run {
  return {
    run_id: str(row.run_id),
    loop_id: str(row.loop_id),
    repo: str(row.repo),
    goal: str(row.goal),
    phase: str(row.phase, "queued"),
    verdict: toVerdict(row.verdict),
    held_kind: strOrNull(row.held_kind),
    calibrated: boolOrNull(row.calibrated),
    review_verdict: strOrNull(row.review_verdict),
    decompose_tasks: arr(row.decompose_tasks),
    worker_panes: arr(row.worker_panes),
    base_sha: strOrNull(row.base_sha),
    head_sha: strOrNull(row.head_sha),
    diff_bytes: numOrNull(row.diff_bytes),
    pr_url: strOrNull(row.pr_url),
    input_tokens: numOrNull(row.input_tokens),
    output_tokens: numOrNull(row.output_tokens),
    cost_usd: numOrNull(row.cost_usd),
    report_name: strOrNull(row.report_name),
    last_error: strOrNull(row.last_error),
    started_at: str(row.started_at),
    ended_at: strOrNull(row.ended_at),
  };
}

function mapEvent(row: Row): RunEvent {
  return {
    id: numOrNull(row.id) ?? 0,
    run_id: str(row.run_id),
    loop_id: strOrNull(row.loop_id),
    event_type: str(row.event_type),
    detail: record(row.detail),
    created_at: str(row.created_at),
  };
}

// ── public API ───────────────────────────────────────────────────────────────

/** All loops, newest-touched first. Table `acp_loops`, order updated_at desc. */
export async function listLoops(): Promise<Loop[]> {
  const { data, error } = await insforge.database
    .from("acp_loops")
    .select()
    .order("updated_at", { ascending: false });

  if (error) throw new Error(`listLoops failed: ${error.message}`);
  return (data ?? []).map((r) => mapLoop(r as Row));
}

/**
 * Run history, newest-fired first, capped at 200. Table `acp_runs`,
 * order started_at desc. Optionally filter to one loop's fires.
 */
export async function listRuns(loopId?: string): Promise<Run[]> {
  let query = insforge.database.from("acp_runs").select();
  if (loopId) query = query.eq("loop_id", loopId);

  const { data, error } = await query
    .order("started_at", { ascending: false })
    .limit(200);

  if (error) throw new Error(`listRuns failed: ${error.message}`);
  return (data ?? []).map((r) => mapRun(r as Row));
}

/**
 * One run plus its full event timeline (acp_run_events ordered by id asc).
 * Returns null if the run id is not found.
 */
export async function getRun(
  runId: string,
): Promise<(Run & { events: RunEvent[] }) | null> {
  const { data: runRows, error: runErr } = await insforge.database
    .from("acp_runs")
    .select()
    .eq("run_id", runId)
    .limit(1);

  if (runErr) throw new Error(`getRun failed: ${runErr.message}`);
  const runRow = (runRows ?? [])[0] as Row | undefined;
  if (!runRow) return null;

  const { data: eventRows, error: evErr } = await insforge.database
    .from("acp_run_events")
    .select()
    .eq("run_id", runId)
    .order("id", { ascending: true });

  if (evErr) throw new Error(`getRun events failed: ${evErr.message}`);

  return {
    ...mapRun(runRow),
    events: (eventRows ?? []).map((r) => mapEvent(r as Row)),
  };
}
