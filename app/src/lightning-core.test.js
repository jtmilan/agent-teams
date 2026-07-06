// Memory-graph lightning overlay — unit tests for the pure math core (lightning-core.js).
//
// These cover the fractal midpoint-displacement math and the GPU segment packing
// only; the rendered Three.js overlay is GUI-verified by the operator. Pure →
// vitest runs them in Node with no DOM (mirrors graph-core.test.js).
import { describe, it, expect } from "vitest";
import {
  jaggedPath,
  pathPointCount,
  segmentFloats,
  packSegments,
  categoryColor,
  hexToRgb01,
  CATEGORY_META,
  categoryShape,
  SHAPE_NAMES,
} from "./lightning-core.js";

// Cycling deterministic rng stub: walks `values` forever. Values must be [0,1).
const cyclingRng = (values) => {
  let i = 0;
  return () => values[i++ % values.length];
};

// Perpendicular distance from point p to the infinite line through (x1,y1)→(x2,y2).
const perpDist = (p, x1, y1, x2, y2) => {
  const dx = x2 - x1;
  const dy = y2 - y1;
  const len = Math.hypot(dx, dy);
  return Math.abs((p.x - x1) * dy - (p.y - y1) * dx) / len;
};

describe("pathPointCount / segmentFloats", () => {
  it("pathPointCount is 2^generations + 1", () => {
    expect(pathPointCount(0)).toBe(2);
    expect(pathPointCount(1)).toBe(3);
    expect(pathPointCount(2)).toBe(5);
    expect(pathPointCount(3)).toBe(9);
    expect(pathPointCount(4)).toBe(17);
  });

  it("segmentFloats is edgeCount * 2^generations segments * 6 floats", () => {
    expect(segmentFloats(1, 0)).toBe(6);
    expect(segmentFloats(1, 3)).toBe(48);
    expect(segmentFloats(3, 2)).toBe(72);
    expect(segmentFloats(0, 4)).toBe(0);
  });
});

describe("jaggedPath — endpoints & point count", () => {
  it("keeps the exact untouched endpoints and hits pathPointCount for generations 0..4", () => {
    for (let g = 0; g <= 4; g++) {
      const pts = jaggedPath(10, 20, 110, -40, {
        generations: g,
        rng: cyclingRng([0.13, 0.87, 0.5, 0.02, 0.71]),
      });
      expect(pts).toHaveLength(pathPointCount(g));
      expect(pts[0].x).toBe(10);
      expect(pts[0].y).toBe(20);
      expect(pts[pts.length - 1].x).toBe(110);
      expect(pts[pts.length - 1].y).toBe(-40);
    }
  });
});

describe("jaggedPath — determinism via injectable rng", () => {
  it("identical seeded rng → identical polyline", () => {
    const seed = [0.9, 0.1, 0.4, 0.6, 0.25];
    const a = jaggedPath(0, 0, 300, 150, { generations: 3, rng: cyclingRng(seed) });
    const b = jaggedPath(0, 0, 300, 150, { generations: 3, rng: cyclingRng(seed) });
    expect(a).toEqual(b);
  });

  it("different rng → different midpoints (endpoints still exact)", () => {
    const a = jaggedPath(0, 0, 300, 150, { generations: 3, rng: cyclingRng([0.9, 0.1]) });
    const b = jaggedPath(0, 0, 300, 150, { generations: 3, rng: cyclingRng([0.2, 0.7]) });
    expect(a).not.toEqual(b);
    expect(a[0]).toEqual(b[0]);
    expect(a[a.length - 1]).toEqual(b[b.length - 1]);
  });
});

describe("jaggedPath — displacement envelope & decay", () => {
  it("every point stays within the summed decayed-offset envelope of the straight line", () => {
    const generations = 4;
    const offsetRatio = 0.18;
    const decay = 0.55;
    // Worst-case bound: a point placed at generation g starts within the current
    // envelope (midpoint of two in-envelope points) and moves at most the current
    // offset, so max distance ≤ offset0 * (1 + decay + decay^2 + ...).
    const cases = [
      [0, 0, 200, 0],
      [10, 20, 110, -40],
      [-50, 80, 30, 300],
    ];
    for (const [x1, y1, x2, y2] of cases) {
      const offset0 = offsetRatio * Math.hypot(x2 - x1, y2 - y1);
      let envelope = 0;
      for (let g = 0; g < generations; g++) envelope += offset0 * decay ** g;
      const pts = jaggedPath(x1, y1, x2, y2, {
        generations,
        offsetRatio,
        decay,
        rng: cyclingRng([0.99, 0.01, 0.5, 0.83, 0.17, 0.66]),
      });
      for (const p of pts) {
        expect(perpDist(p, x1, y1, x2, y2)).toBeLessThanOrEqual(envelope + 1e-9);
      }
    }
  });

  it("generation-1 midpoint displacement is exactly offsetRatio*length when rng always returns 1", () => {
    const pts = jaggedPath(0, 0, 100, 0, {
      generations: 1,
      offsetRatio: 0.2,
      rng: () => 1, // rand(-offset, +offset) hits +offset exactly
    });
    expect(pts).toHaveLength(3);
    const mid = pts[1];
    expect(mid.x).toBe(50); // displaced only along the perpendicular
    expect(Math.abs(mid.y)).toBeCloseTo(0.2 * 100, 12);
  });

  it("maxOffset caps the initial displacement on long edges; default stays uncapped", () => {
    // Long edge (length 1000): offsetRatio*len = 180, but maxOffset 20 wins.
    const capped = jaggedPath(0, 0, 1000, 0, {
      generations: 1,
      offsetRatio: 0.18,
      maxOffset: 20,
      rng: () => 1, // rand(-offset, +offset) hits +offset exactly
    });
    expect(capped).toHaveLength(3);
    expect(capped[1].x).toBe(500); // displaced only along the perpendicular
    expect(Math.abs(capped[1].y)).toBeCloseTo(20, 12); // exactly maxOffset, not 180
    // Default (no maxOffset): same edge keeps the full offsetRatio*len wander.
    const uncapped = jaggedPath(0, 0, 1000, 0, {
      generations: 1,
      offsetRatio: 0.18,
      rng: () => 1,
    });
    expect(Math.abs(uncapped[1].y)).toBeCloseTo(0.18 * 1000, 12);
  });

  it("decay 0 kills displacement after generation 1 (later midpoints are exact midpoints)", () => {
    const pts = jaggedPath(0, 0, 100, 0, {
      generations: 2,
      offsetRatio: 0.2,
      decay: 0,
      rng: () => 1,
    });
    expect(pts).toHaveLength(5);
    // gen-2 midpoints sit exactly between their (gen-1) neighbours
    expect(pts[1].x).toBeCloseTo((pts[0].x + pts[2].x) / 2, 12);
    expect(pts[1].y).toBeCloseTo((pts[0].y + pts[2].y) / 2, 12);
    expect(pts[3].x).toBeCloseTo((pts[2].x + pts[4].x) / 2, 12);
    expect(pts[3].y).toBeCloseTo((pts[2].y + pts[4].y) / 2, 12);
  });
});

describe("jaggedPath — degenerate input", () => {
  it("zero-length edge yields straight repeated points, never NaN", () => {
    const pts = jaggedPath(5, 5, 5, 5, { generations: 3 });
    expect(pts).toHaveLength(pathPointCount(3));
    for (const p of pts) {
      expect(p.x).toBe(5);
      expect(p.y).toBe(5);
      expect(Number.isNaN(p.x)).toBe(false);
      expect(Number.isNaN(p.y)).toBe(false);
    }
  });
});

describe("packSegments", () => {
  it("round-trips one path into consecutive [ax,ay,z, bx,by,z] segment pairs", () => {
    const path = jaggedPath(0, 0, 64, 32, {
      generations: 2,
      rng: cyclingRng([0.25, 0.75, 0.5]),
    });
    const out = new Float32Array(segmentFloats(1, 2));
    const written = packSegments([path], out, 7);
    expect(written).toBe(segmentFloats(1, 2));
    for (let i = 0; i < path.length - 1; i++) {
      const base = i * 6;
      expect(out[base + 0]).toBe(Math.fround(path[i].x));
      expect(out[base + 1]).toBe(Math.fround(path[i].y));
      expect(out[base + 2]).toBe(7);
      expect(out[base + 3]).toBe(Math.fround(path[i + 1].x));
      expect(out[base + 4]).toBe(Math.fround(path[i + 1].y));
      expect(out[base + 5]).toBe(7);
    }
  });

  it("packs multiple paths in order, each at its own offset, and defaults z to 0", () => {
    const g = 1;
    const a = jaggedPath(0, 0, 10, 0, { generations: g, rng: cyclingRng([0.4]) });
    const b = jaggedPath(0, 20, 10, 20, { generations: g, rng: cyclingRng([0.6]) });
    const out = new Float32Array(segmentFloats(2, g));
    const written = packSegments([a, b], out);
    expect(written).toBe(segmentFloats(2, g));
    const perPath = segmentFloats(1, g);
    // first segment of path b lands right after path a's block
    expect(out[perPath + 0]).toBe(Math.fround(b[0].x));
    expect(out[perPath + 1]).toBe(Math.fround(b[0].y));
    expect(out[perPath + 2]).toBe(0); // default z
    expect(out[2]).toBe(0); // default z on path a too
  });

  it("throws RangeError (fail loud) when out is too small", () => {
    const path = jaggedPath(0, 0, 10, 10, { generations: 2, rng: cyclingRng([0.5]) });
    const tooSmall = new Float32Array(segmentFloats(1, 2) - 1);
    expect(() => packSegments([path], tooSmall)).toThrow(RangeError);
  });
});

describe("categoryColor / hexToRgb01 (orb + edge colors)", () => {
  it("resolves a known category to its palette color", () => {
    const idea = CATEGORY_META.find((c) => c.key === "idea");
    expect(categoryColor({ category: "Idea" })).toBe(idea.color); // case-insensitive
    expect(categoryColor({ category: "idea" })).toBe(idea.color);
  });

  it("is deterministic for uncategorized nodes and stable across the fallback seeds", () => {
    const a = categoryColor({ id: "n1", tags: ["ml"] });
    const b = categoryColor({ id: "n1", tags: ["ml"] });
    expect(a).toBe(b); // same input → same hue (no per-call flicker)
    expect(typeof a).toBe("number");
    // falls back through tags → origin → id without throwing on sparse nodes
    expect(typeof categoryColor({})).toBe("number");
    expect(typeof categoryColor({ origin: "personal" })).toBe("number");
  });

  it("unknown category strings still hash to a color (never undefined)", () => {
    expect(typeof categoryColor({ category: "totally-made-up" })).toBe("number");
  });

  it("hexToRgb01 splits a hex int into 0..1 rgb", () => {
    expect(hexToRgb01(0xff8000)).toEqual([1, 128 / 255, 0]);
    expect(hexToRgb01(0x000000)).toEqual([0, 0, 0]);
    expect(hexToRgb01(0xffffff)).toEqual([1, 1, 1]);
  });
});

describe("categoryShape (silhouette encodes context)", () => {
  it("maps known categories to fixed, distinct shape indices", () => {
    const idx = CATEGORY_META.map((c) => categoryShape({ category: c.key }));
    expect(new Set(idx).size).toBe(CATEGORY_META.length); // all distinct
    for (const i of idx) {
      expect(i).toBeGreaterThanOrEqual(0);
      expect(i).toBeLessThan(SHAPE_NAMES.length);
    }
    expect(categoryShape({ category: "Idea" })).toBe(categoryShape({ category: "idea" })); // case-insensitive
  });

  it("is deterministic for unknown/uncategorized nodes (never undefined)", () => {
    const a = categoryShape({ id: "n1", tags: ["ml"] });
    expect(a).toBe(categoryShape({ id: "n1", tags: ["ml"] }));
    expect(typeof categoryShape({})).toBe("number");
  });
});
