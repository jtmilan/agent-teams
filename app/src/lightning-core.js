// Memory-graph lightning overlay — PURE math core (no DOM, no three.js, no globals).
//
// The Three.js animation layer (memory-lightning.js) draws each memory-graph edge
// as a procedurally jagged "lightning bolt". This module owns only the math:
//   1. jaggedPath      — classic fractal-lightning midpoint displacement, producing
//                        a polyline between two layoutGraph endpoints, and
//   2. packSegments    — packing many such polylines into one preallocated
//                        Float32Array of line-SEGMENT pairs for a GPU buffer.
// Keeping it pure means vitest can exercise it in Node with zero setup (mirrors
// graph-core.js / kanban-core.js).
//
// Coordinate space is the same pixel space graph-core's layoutGraph emits
// (x right, y down); z is a constant plane supplied by the caller.

// Number of points a jaggedPath polyline has after `generations` rounds of
// midpoint displacement: each generation doubles the segment count, so the
// polyline ends at 2^generations segments = 2^generations + 1 points.
export function pathPointCount(generations) {
  return 2 ** generations + 1;
}

// Floats needed to pack `edgeCount` paths (all built with the same `generations`)
// as line-segment PAIRS: each path has 2^generations segments, each segment is
// 2 points × 3 floats (x, y, z). The caller sizes its Float32Array with this and
// hands it to packSegments.
export function segmentFloats(edgeCount, generations) {
  return edgeCount * (2 ** generations) * 6;
}

// Procedural jagged lightning polyline between (x1,y1) and (x2,y2) — recursive
// perpendicular midpoint displacement, implemented iteratively (array doubling
// per generation) which is simpler to reason about than recursion.
//
// opts: {
//   generations = 3     — rounds of subdivision (result: 2^generations + 1 points)
//   offsetRatio = 0.18  — initial displacement amplitude as a fraction of the
//                         straight endpoint-to-endpoint length
//   maxOffset   = Infinity — absolute cap (same pixel units) on the initial
//                         displacement amplitude, so long edges don't wander
//   decay       = 0.55  — amplitude multiplier applied after every generation
//   rng         = Math.random — injectable [0,1) source for deterministic tests
// }
//
// Each generation displaces every current segment's midpoint along that
// segment's 2D perpendicular by rand(-offset, +offset). The FIRST and LAST
// points are always the exact untouched endpoints. A zero-length input edge
// (offset 0, no perpendicular) yields straight repeated points — never NaN.
//
// Returns [{ x, y }, ...] with exactly pathPointCount(generations) points.
export function jaggedPath(x1, y1, x2, y2, opts = {}) {
  const generations = opts.generations == null ? 3 : opts.generations;
  const offsetRatio = opts.offsetRatio == null ? 0.18 : opts.offsetRatio;
  const maxOffset = opts.maxOffset == null ? Infinity : opts.maxOffset;
  const decay = opts.decay == null ? 0.55 : opts.decay;
  const rng = opts.rng || Math.random;

  let pts = [{ x: x1, y: y1 }, { x: x2, y: y2 }];
  let offset = Math.min(offsetRatio * Math.hypot(x2 - x1, y2 - y1), maxOffset);

  for (let g = 0; g < generations; g++) {
    const next = new Array(pts.length * 2 - 1);
    next[0] = pts[0];
    for (let i = 0; i < pts.length - 1; i++) {
      const a = pts[i];
      const b = pts[i + 1];
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const len = Math.hypot(dx, dy);
      // rand(-offset, +offset) along the segment's unit perpendicular. A
      // degenerate (zero-length) segment has no perpendicular — leave the
      // midpoint in place rather than divide by zero (NaN guard). rng is
      // still consumed so the stream stays aligned across segments.
      const d = (rng() * 2 - 1) * offset;
      const px = len === 0 ? 0 : -dy / len;
      const py = len === 0 ? 0 : dx / len;
      next[2 * i + 1] = {
        x: (a.x + b.x) / 2 + px * d,
        y: (a.y + b.y) / 2 + py * d,
      };
      next[2 * i + 2] = b;
    }
    pts = next;
    offset *= decay;
  }
  return pts;
}

// Pack polylines into a preallocated Float32Array as consecutive line-segment
// pairs [ax, ay, z, bx, by, z] — one pair per adjacent point pair of every path,
// paths in order. Never allocates; returns the number of floats written. If
// `out` cannot hold every segment the call throws RangeError up front (fail
// loud, graph-core style) rather than truncating silently.
export function packSegments(paths, out, z = 0) {
  let needed = 0;
  for (let p = 0; p < paths.length; p++) {
    needed += Math.max(0, paths[p].length - 1) * 6;
  }
  if (out.length < needed) {
    throw new RangeError(
      `packSegments: out holds ${out.length} floats, need ${needed}`,
    );
  }
  let w = 0;
  for (let p = 0; p < paths.length; p++) {
    const pts = paths[p];
    for (let i = 0; i < pts.length - 1; i++) {
      const a = pts[i];
      const b = pts[i + 1];
      out[w++] = a.x;
      out[w++] = a.y;
      out[w++] = z;
      out[w++] = b.x;
      out[w++] = b.y;
      out[w++] = z;
    }
  }
  return w;
}
