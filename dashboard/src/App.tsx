import { useCallback, useEffect, useMemo, useState } from "react";
import { listLoops, listRuns } from "./api.ts";
import { LoopList } from "./components/LoopList.tsx";
import { LiveRunPanel } from "./components/LiveRunPanel.tsx";
import { RunHistoryTable } from "./components/RunHistoryTable.tsx";
import type { Loop, Run } from "./types.ts";

const POLL_MS = 2000;

export function App() {
  const [loops, setLoops] = useState<Loop[]>([]);
  const [runs, setRuns] = useState<Run[]>([]);
  const [selectedLoopId, setSelectedLoopId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [l, r] = await Promise.all([listLoops(), listRuns()]);
      setLoops(l);
      setRuns(r);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  // Initial load + 2s poll as a fallback refresh (realtime drives the live row).
  useEffect(() => {
    void refresh();
    const t = setInterval(() => void refresh(), POLL_MS);
    return () => clearInterval(t);
  }, [refresh]);

  // Runs filtered to the selected loop (or all loops when none selected).
  const visibleRuns = useMemo(
    () =>
      selectedLoopId
        ? runs.filter((r) => r.loop_id === selectedLoopId)
        : runs,
    [runs, selectedLoopId],
  );

  // Active run = first in-flight (ended_at == null) within the current view,
  // else the most recently started run in the current view.
  const activeRun = useMemo(() => {
    const inFlight = visibleRuns.find((r) => r.ended_at == null);
    if (inFlight) return inFlight;
    return (
      [...visibleRuns].sort((a, b) => ts(b.started_at) - ts(a.started_at))[0] ??
      null
    );
  }, [visibleRuns]);

  const activeLoop = useMemo(
    () => loops.find((l) => l.loop_id === activeRun?.loop_id) ?? null,
    [loops, activeRun],
  );

  const totalTokens = useMemo(
    () =>
      runs.reduce(
        (sum, r) => sum + (r.input_tokens ?? 0) + (r.output_tokens ?? 0),
        0,
      ),
    [runs],
  );

  return (
    <div className="app">
      <header>
        <div>
          <h1>Agent Teams — Run History</h1>
          <p className="sub">
            Every loop, every fire, read-only. Durable history backed by InsForge.
          </p>
        </div>
        <div className="stats">
          <Stat label="Loops" value={String(loops.length)} />
          <Stat label="Fires" value={String(runs.length)} />
          <Stat label="Total tokens" value={totalTokens.toLocaleString()} />
        </div>
      </header>

      {error && <div className="banner error">Data error: {error}</div>}

      <div className="layout">
        <aside className="sidebar">
          <h2>Loops</h2>
          <LoopList
            loops={loops}
            selectedId={selectedLoopId}
            onSelect={setSelectedLoopId}
          />
        </aside>

        <main className="main">
          <section>
            <h2>Live run</h2>
            <LiveRunPanel run={activeRun} loop={activeLoop} />
          </section>

          <section>
            <h2>
              Run history
              {selectedLoopId && (
                <span className="filter-note">
                  {" "}
                  · filtered to {loopLabel(loops, selectedLoopId)}
                </span>
              )}
            </h2>
            <RunHistoryTable runs={visibleRuns} loops={loops} />
          </section>
        </main>
      </div>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="stat">
      <span className="stat-value">{value}</span>
      <span className="stat-label">{label}</span>
    </div>
  );
}

function loopLabel(loops: Loop[], id: string): string {
  const l = loops.find((x) => x.loop_id === id);
  return l ? l.name || l.loop_id : id;
}

function ts(iso: string | null): number {
  if (!iso) return 0;
  const t = new Date(iso).getTime();
  return Number.isNaN(t) ? 0 : t;
}
