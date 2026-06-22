import { useState } from "react";
import type { Loop, Run, Verdict } from "../types.ts";

export function RunHistoryTable({
  runs,
  loops,
}: {
  runs: Run[];
  loops: Loop[];
}) {
  if (runs.length === 0) return <p className="muted">No fires recorded yet.</p>;

  const loopName = new Map(loops.map((l) => [l.loop_id, l.name || l.loop_id]));
  const sorted = [...runs].sort((a, b) => ts(b.started_at) - ts(a.started_at));

  return (
    <table className="history">
      <thead>
        <tr>
          <th>Started</th>
          <th>Loop</th>
          <th>Phase</th>
          <th>Verdict</th>
          <th>Calibrated</th>
          <th>Tokens</th>
          <th>Duration</th>
          <th>PR</th>
        </tr>
      </thead>
      <tbody>
        {sorted.map((r) => (
          <RunRow
            key={r.run_id}
            run={r}
            loopName={loopName.get(r.loop_id) ?? r.loop_id}
          />
        ))}
      </tbody>
    </table>
  );
}

function RunRow({ run, loopName }: { run: Run; loopName: string }) {
  const [open, setOpen] = useState(false);
  const reasoning = reasoningOf(run);
  const expandable = Boolean(reasoning || run.last_error);

  return (
    <>
      <tr
        className={`${run.verdict ? run.verdict.toLowerCase() : ""} ${
          expandable ? "expandable" : ""
        }`}
        onClick={() => expandable && setOpen((o) => !o)}
      >
        <td className="nowrap">{fmt(run.started_at)}</td>
        <td className="nowrap">{loopName}</td>
        <td>
          <span className="phase-tag">{run.phase}</span>
        </td>
        <td>
          <VerdictBadge verdict={run.verdict} ended={run.ended_at} />
        </td>
        <td className="nowrap">{calibrated(run.calibrated)}</td>
        <td className="nowrap">{tokens(run)}</td>
        <td className="nowrap">{duration(run.started_at, run.ended_at)}</td>
        <td className="nowrap">
          {run.pr_url ? (
            <a
              href={run.pr_url}
              target="_blank"
              rel="noreferrer"
              onClick={(e) => e.stopPropagation()}
            >
              PR
            </a>
          ) : (
            "-"
          )}
        </td>
      </tr>
      {open && expandable && (
        <tr className="detail-row">
          <td colSpan={8}>
            {run.last_error && (
              <div className="banner error">{run.last_error}</div>
            )}
            {reasoning && <pre className="reasoning">{reasoning}</pre>}
          </td>
        </tr>
      )}
    </>
  );
}

function VerdictBadge({
  verdict,
  ended,
}: {
  verdict: Verdict | null;
  ended: string | null;
}) {
  if (!verdict) {
    return <span className="pill live">{ended ? "—" : "live"}</span>;
  }
  return <span className={`pill verdict ${verdict.toLowerCase()}`}>{verdict}</span>;
}

// Surface any held/review context that explains a non-PASS verdict.
function reasoningOf(r: Run): string {
  const parts: string[] = [];
  if (r.held_kind) parts.push(`held: ${r.held_kind}`);
  if (r.review_verdict) parts.push(`review: ${r.review_verdict}`);
  if (r.report_name) parts.push(`report: ${r.report_name}`);
  return parts.join("\n");
}

function calibrated(v: boolean | null | undefined): string {
  if (v == null) return "-";
  return v ? "yes" : "no";
}

function tokens(r: Run): string {
  const i = r.input_tokens ?? 0;
  const o = r.output_tokens ?? 0;
  if (r.input_tokens == null && r.output_tokens == null) return "-";
  return `${(i + o).toLocaleString()} (${i.toLocaleString()}+${o.toLocaleString()})`;
}

function duration(start: string, end: string | null): string {
  if (!end) return "running";
  const ms = ts(end) - ts(start);
  if (!Number.isFinite(ms) || ms < 0) return "-";
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  if (m < 60) return `${m}m ${rem}s`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m`;
}

function fmt(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
}

function ts(iso: string | null): number {
  if (!iso) return 0;
  const t = new Date(iso).getTime();
  return Number.isNaN(t) ? 0 : t;
}
