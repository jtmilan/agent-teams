import { useEffect, useState } from "react";
import { subscribeRun } from "../useRealtime.ts";
import type { Loop, Run, Verdict } from "../types.ts";

export function LiveRunPanel({
  run,
  loop,
}: {
  run: Run | null;
  loop: Loop | null;
}) {
  // Local mirror so realtime pushes advance the panel without a full refetch.
  const [live, setLive] = useState<Run | null>(run);

  useEffect(() => {
    setLive(run);
  }, [run]);

  // Subscribe to realtime phase/verdict pushes for the active run.
  useEffect(() => {
    if (!run || run.ended_at) return;
    const unsub = subscribeRun(run.run_id, (next) => {
      // The realtime payload carries raw strings; normalize before merging.
      const patch: Partial<Run> = {};
      if (next.phase !== undefined) patch.phase = next.phase;
      if (next.verdict !== undefined) patch.verdict = toVerdict(next.verdict);
      setLive((prev) => ({ ...(prev ?? run), ...patch }));
    });
    return unsub;
  }, [run]);

  if (!live || live.ended_at) {
    return (
      <div className="panel empty">
        <p className="muted">No run in flight. Watching for the next fire…</p>
      </div>
    );
  }

  const tasks = asList(live.decompose_tasks);
  const panes = asList(live.worker_panes);

  return (
    <div className="panel live">
      <div className="panel-head">
        <div>
          <div className="goal">
            <span className="live-dot" /> {loop?.name || live.loop_id}
          </div>
          <div className="meta">
            <span className="phase-tag big">{live.phase}</span> ·{" "}
            <Elapsed startedAt={live.started_at} /> · {panes.length} worker
            {panes.length === 1 ? "" : "s"} · {tasks.length} task
            {tasks.length === 1 ? "" : "s"}
          </div>
        </div>
      </div>

      <div className="goal-line muted">{live.goal}</div>

      {panes.length > 0 && (
        <div className="live-section">
          <div className="live-section-head">Worker panes</div>
          <div className="pane-chips">
            {panes.map((p, i) => (
              <span key={`${p}-${i}`} className="chip">
                {String(p)}
              </span>
            ))}
          </div>
        </div>
      )}

      {tasks.length > 0 && (
        <div className="live-section">
          <div className="live-section-head">Decompose tasks</div>
          <ol className="task-list">
            {tasks.map((t, i) => (
              <li key={i}>{taskLabel(t)}</li>
            ))}
          </ol>
        </div>
      )}

      {live.last_error && <div className="banner error">{live.last_error}</div>}
    </div>
  );
}

function Elapsed({ startedAt }: { startedAt: string }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  const start = new Date(startedAt).getTime();
  const ms = Number.isNaN(start) ? 0 : now - start;
  const s = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(s / 60);
  const label = m < 60 ? `${m}m ${s % 60}s` : `${Math.floor(m / 60)}h ${m % 60}m`;
  return <span className="elapsed">{label} elapsed</span>;
}

// decompose_tasks / worker_panes arrive as jsonb — normalize to an array.
function asList(v: unknown): unknown[] {
  if (Array.isArray(v)) return v;
  if (v == null) return [];
  return [v];
}

function taskLabel(t: unknown): string {
  if (typeof t === "string") return t;
  if (t && typeof t === "object") {
    const o = t as Record<string, unknown>;
    const text = o.task ?? o.title ?? o.goal ?? o.description;
    if (typeof text === "string") return text;
  }
  return JSON.stringify(t);
}

// Realtime pushes a raw verdict word (PASS|HELD|FAIL or pass|hold|reject).
function toVerdict(v: string): Verdict | null {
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
