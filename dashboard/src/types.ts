// Data-layer types for the agent-teams run-history dashboard.
// These mirror the InsForge schema in
// `.paul/analysis/control-plane-integration/02-integration.md` §4
// (acp_loops / acp_runs / acp_run_events). The view layer imports exactly these.

/** BridgeVerdict surfaced as the dashboard word. Wire form is pass|hold|reject. */
export type Verdict = "PASS" | "HELD" | "FAIL";

/** One row per agent-teams LoopConfig — table `acp_loops`. */
export interface Loop {
  loop_id: string;
  name: string;
  goal: string;
  repo: string;
  harness: string;
  model: string | null;
  workers: number;
  enabled: boolean;
  updated_at: string;
}

/** One row per loop FIRE (a delegate_controller invocation) — table `acp_runs`. */
export interface Run {
  run_id: string;
  loop_id: string;
  repo: string;
  goal: string;
  phase: string;
  verdict: Verdict | null;
  held_kind: string | null;
  calibrated: boolean | null;
  review_verdict: string | null;
  decompose_tasks: unknown[];
  worker_panes: unknown[];
  base_sha: string | null;
  head_sha: string | null;
  diff_bytes: number | null;
  pr_url: string | null;
  input_tokens: number | null;
  output_tokens: number | null;
  cost_usd: number | null;
  report_name: string | null;
  last_error: string | null;
  started_at: string;
  ended_at: string | null;
}

/** Append-only timeline entry per run — table `acp_run_events`. */
export interface RunEvent {
  id: number;
  run_id: string;
  loop_id: string | null;
  event_type: string;
  detail: Record<string, unknown>;
  created_at: string;
}
