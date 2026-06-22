import type { Loop } from "../types.ts";

export function LoopList({
  loops,
  selectedId,
  onSelect,
}: {
  loops: Loop[];
  selectedId: string | null;
  onSelect: (loopId: string | null) => void;
}) {
  if (loops.length === 0) {
    return <p className="muted">No loops recorded yet.</p>;
  }

  return (
    <ul className="loop-list">
      <li>
        <button
          className={`loop-item all ${selectedId === null ? "selected" : ""}`}
          onClick={() => onSelect(null)}
        >
          <span className="loop-name">All loops</span>
          <span className="loop-goal muted">Show every fire across loops</span>
        </button>
      </li>
      {loops.map((loop) => (
        <li key={loop.loop_id}>
          <button
            className={`loop-item ${selectedId === loop.loop_id ? "selected" : ""}`}
            onClick={() => onSelect(loop.loop_id)}
          >
            <div className="loop-item-head">
              <span className="loop-name">{loop.name || loop.loop_id}</span>
              <EnabledPill enabled={loop.enabled} />
            </div>
            <span className="loop-goal" title={loop.goal}>
              {loop.goal}
            </span>
            <span className="loop-repo muted">
              {loop.repo || "(no repo)"} · {loop.harness}
              {loop.model ? ` · ${loop.model}` : ""}
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}

function EnabledPill({ enabled }: { enabled: boolean }) {
  return (
    <span className={`pill ${enabled ? "enabled" : "disabled"}`}>
      {enabled ? "enabled" : "disabled"}
    </span>
  );
}
