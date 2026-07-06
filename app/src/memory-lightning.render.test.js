// RED-first render-lifecycle specs for the Second Brain lightning graph
// (memory-lightning.js). These lock the three WebGL-hygiene invariants the
// WKWebView context cap (see MAX_WEBGL / the terminal-renderer policy in
// main.js — ~8 live contexts shared with xterm panes) makes load-bearing:
//
//   (1) the WebGL context is created ONCE, never re-created per animation frame;
//   (2) the fat-line GPU buffers are allocated + uploaded ONCE and thereafter
//       MUTATED IN PLACE (setPositions/setColors run once; per-frame step()
//       rewrites the same Float32Array slots and flips needsUpdate — it never
//       re-uploads a fresh buffer);
//   (3) NO context leak across open/close cycles — the live-context count
//       measured before a create/render/dispose cycle equals the count after,
//       and dispose() actually calls forceContextLoss().
//
// The real carrier is the minified Three.js bundle at /vendor/three-lightning.mjs,
// which needs a live WebGL context that neither Node nor happy-dom provides — and
// the packaged Tauri webview won't attach a probe (see the "webkit-probe verify"
// memory). So THREE is replaced with an INSTRUMENTED fake that counts context
// construction, context loss, and setPositions/setColors calls, and exposes the
// stored GPU buffers so a test can watch them mutate in place. The fake models
// the ONE property that makes the invariants observable: setPositions/setColors
// REALLOCATE the geometry's instance buffer (a new object on attributes
// .instanceStart.data / .instanceColorStart.data), exactly like the vendored
// LineSegmentsGeometry — so "buffer object identity is stable across frames"
// is a faithful proxy for "no per-frame re-upload".
//
// Env is Node (vitest.config.js), so window/document are shimmed here too.
import { describe, it, expect, beforeEach, vi } from "vitest";

// --- instrumented fake Three.js (hoisted above the SUT import by vi.mock) ------
vi.mock("/vendor/three-lightning.mjs", () => {
  const stats = {
    rendererConstructed: 0, // total WebGLRenderer constructions (context creations)
    contextGot: 0, // getContext() calls
    contextLost: 0, // forceContextLoss() calls
    liveContexts: 0, // constructed − lost (the leak gauge)
    renderCalls: 0, // render(scene,camera) calls
    animationLoopSets: 0, // setAnimationLoop(fn!=null) calls
  };
  const renderers = []; // every constructed renderer, in order
  const positioned = []; // every LineSegmentsGeometry that got a non-empty setPositions
  const reset = () => {
    stats.rendererConstructed = 0;
    stats.contextGot = 0;
    stats.contextLost = 0;
    stats.liveContexts = 0;
    stats.renderCalls = 0;
    stats.animationLoopSets = 0;
    renderers.length = 0;
    positioned.length = 0;
  };

  const makeCanvas = () => ({
    style: {},
    addEventListener() {},
    removeEventListener() {},
    setPointerCapture() {},
    releasePointerCapture() {},
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }),
    remove() {},
  });

  class WebGLRenderer {
    constructor() {
      stats.rendererConstructed++;
      stats.liveContexts++;
      this._lost = false;
      this._loopFn = null;
      this.domElement = makeCanvas();
      renderers.push(this);
    }
    getContext() {
      stats.contextGot++;
      return { CONTEXT: true }; // truthy → SUT proceeds to build
    }
    setPixelRatio() {}
    setSize() {}
    setClearColor() {}
    render() {
      stats.renderCalls++;
    }
    setAnimationLoop(fn) {
      this._loopFn = fn || null;
      if (fn) stats.animationLoopSets++;
    }
    dispose() {}
    forceContextLoss() {
      if (this._lost) return; // release the context at most once
      this._lost = true;
      stats.contextLost++;
      stats.liveContexts--;
    }
  }

  // LineSegmentsGeometry — the fat-line buffer whose re-upload we are policing.
  // setPositions/setColors REPLACE the backing instance-buffer object (new
  // identity), matching the vendored geometry; step() only flips needsUpdate.
  class LineSegmentsGeometry {
    constructor() {
      this.setPositionsCalls = 0;
      this.setColorsCalls = 0;
      this.instanceCount = undefined;
      this.attributes = {};
    }
    setPositions(arr) {
      this.setPositionsCalls++;
      this._positions = arr; // SUT mutates THIS array in place via subarray slots
      this.attributes.instanceStart = { data: { needsUpdate: false, __arr: arr } };
      if (arr && arr.length > 0 && this.setPositionsCalls === 1) positioned.push(this);
    }
    setColors(arr) {
      this.setColorsCalls++;
      this._colors = arr;
      this.attributes.instanceColorStart = { data: { needsUpdate: false, __arr: arr } };
    }
    dispose() {}
  }
  class LineMaterial {
    constructor(opts = {}) {
      Object.assign(this, opts);
      this.resolution = { set() {} };
    }
    dispose() {}
  }
  class LineSegments2 { constructor(g, m) { this.geometry = g; this.material = m; } }
  class BufferGeometry {
    constructor() { this.attributes = {}; }
    setAttribute(name, attr) { this.attributes[name] = attr; }
    dispose() {}
  }
  class BufferAttribute {
    constructor(array, itemSize) { this.array = array; this.itemSize = itemSize; this.needsUpdate = false; }
  }
  class LineBasicMaterial { constructor(o = {}) { Object.assign(this, o); } dispose() {} }
  class LineSegments { constructor(g, m) { this.geometry = g; this.material = m; } }
  class ShaderMaterial { constructor(o = {}) { Object.assign(this, o); this.uniforms = o.uniforms || {}; } dispose() {} }
  class Points { constructor(g, m) { this.geometry = g; this.material = m; } }
  class OrthographicCamera { constructor() { this.position = { z: 0 }; } updateProjectionMatrix() {} }
  class Scene { add() {} }

  return {
    __stats: stats,
    __reset: reset,
    __lastRenderer: () => renderers[renderers.length - 1],
    __linkGeometry: () => positioned[0], // link system is built first
    WebGLRenderer,
    LineSegmentsGeometry,
    LineMaterial,
    LineSegments2,
    BufferGeometry,
    BufferAttribute,
    LineBasicMaterial,
    LineSegments,
    ShaderMaterial,
    Points,
    OrthographicCamera,
    Scene,
    AdditiveBlending: "additive",
    NormalBlending: "normal",
    DoubleSide: "double",
  };
});

import * as THREE from "/vendor/three-lightning.mjs";
import { createLightningGraph } from "./memory-lightning.js";

// --- DOM shims (Node env has no window/document) ------------------------------
const makeEl = () => ({
  className: "",
  textContent: "",
  style: {},
  classList: { add() {}, remove() {} },
  appendChild() {},
  removeChild() {},
  remove() {},
  addEventListener() {},
  removeEventListener() {},
});

beforeEach(() => {
  THREE.__reset();
  globalThis.window = {
    devicePixelRatio: 2,
    matchMedia: () => ({ matches: false }), // NOT reduced motion → animation loop path
  };
  globalThis.document = {
    hidden: false,
    createElement: () => makeEl(),
    addEventListener() {},
    removeEventListener() {},
  };
});

// A tiny real graph: 3 nodes, 2 REAL links (endpoints match node coords exactly
// so the SUT's coordinate→index resolver wires them).
const makeLayout = () => ({
  nodes: [
    { id: "a", title: "A", x: 100, y: 100, category: "idea" },
    { id: "b", title: "B", x: 300, y: 150, category: "idea" },
    { id: "c", title: "C", x: 200, y: 400, category: "note" },
  ],
  edges: [
    { x1: 100, y1: 100, x2: 300, y2: 150 },
    { x1: 300, y1: 150, x2: 200, y2: 400 },
  ],
});

const build = () =>
  createLightningGraph({ container: makeEl(), layout: makeLayout(), width: 800, height: 600 });

// Drive N animation frames through the renderer's stored loop callback.
const drive = (frames, startMs = 16) => {
  const r = THREE.__lastRenderer();
  for (let f = 0; f < frames; f++) r._loopFn(startMs + f * 16);
};

describe("lightning graph — WebGL context is created once, never per frame", () => {
  it("constructs exactly one renderer/context for the whole session", () => {
    const g = build();
    expect(g).not.toBeNull();
    expect(THREE.__stats.rendererConstructed).toBe(1);
    expect(THREE.__stats.contextGot).toBe(1);
    expect(THREE.__stats.liveContexts).toBe(1);
    g.dispose();
  });

  it("does NOT re-create the context on each rendered frame", () => {
    const g = build();
    const constructedAfterBuild = THREE.__stats.rendererConstructed;
    const rendersAfterBuild = THREE.__stats.renderCalls;

    drive(10);

    // Ten frames rendered …
    expect(THREE.__stats.renderCalls).toBe(rendersAfterBuild + 10);
    // … but still exactly one context, obtained once, driven by ONE loop.
    expect(THREE.__stats.rendererConstructed).toBe(constructedAfterBuild);
    expect(THREE.__stats.rendererConstructed).toBe(1);
    expect(THREE.__stats.contextGot).toBe(1);
    expect(THREE.__stats.animationLoopSets).toBe(1);
    g.dispose();
  });
});

describe("lightning graph — GPU buffers are reused and mutated in place", () => {
  it("uploads each fat-line buffer once at build, never re-uploads per frame", () => {
    const g = build();
    const geo = THREE.__linkGeometry(); // the link system's fat-line geometry (2 edges)
    expect(geo.setPositionsCalls).toBe(1);
    expect(geo.setColorsCalls).toBe(1);
    const bufBefore = geo.attributes.instanceStart.data;
    const colBufBefore = geo.attributes.instanceColorStart.data;

    drive(12);

    // Same call count → no re-upload; same buffer object → no reallocation.
    expect(geo.setPositionsCalls).toBe(1);
    expect(geo.setColorsCalls).toBe(1);
    expect(geo.attributes.instanceStart.data).toBe(bufBefore);
    expect(geo.attributes.instanceColorStart.data).toBe(colBufBefore);
    // The per-frame step flags the SAME buffer dirty instead of re-uploading.
    expect(bufBefore.needsUpdate).toBe(true);
    g.dispose();
  });

  it("rewrites the SAME backing Float32Array each frame (identity stable, contents change)", () => {
    const g = build();
    const geo = THREE.__linkGeometry();
    const posArray = geo._positions; // the array handed to setPositions exactly ONCE

    drive(1);
    const snapA = Float32Array.from(posArray); // copy after one frame
    drive(4); // sim keeps moving the nodes → the chord segments get rewritten

    expect(geo._positions).toBe(posArray); // never swapped for a fresh buffer
    expect(geo.setPositionsCalls).toBe(1); // and never re-uploaded
    // In-place mutation: the same array now holds different endpoint coords.
    let changed = false;
    for (let i = 0; i < posArray.length; i++) if (posArray[i] !== snapA[i]) { changed = true; break; }
    expect(changed).toBe(true);
    // And it is non-degenerate — real coordinates were written, not left zeroed.
    expect(posArray.some((v) => v !== 0)).toBe(true);
    g.dispose();
  });
});

describe("lightning graph — no WebGL context leak across open/close cycles", () => {
  it("returns the live-context count to its baseline after each create/render/dispose", () => {
    const CYCLES = 5;
    const baseline = THREE.__stats.liveContexts; // 0 after reset
    for (let c = 0; c < CYCLES; c++) {
      const before = THREE.__stats.liveContexts;
      const g = build();
      expect(THREE.__stats.liveContexts).toBe(before + 1); // one context taken

      drive(4);
      expect(THREE.__stats.liveContexts).toBe(before + 1); // frames add none

      g.dispose();
      expect(THREE.__stats.liveContexts).toBe(before); // and released on dispose
    }
    // Net zero leak, and one context construction+loss per cycle (never per frame).
    expect(THREE.__stats.liveContexts).toBe(baseline);
    expect(THREE.__stats.rendererConstructed).toBe(CYCLES);
    expect(THREE.__stats.contextLost).toBe(CYCLES);
  });

  it("dispose() calls forceContextLoss and is idempotent (never double-frees)", () => {
    const g = build();
    expect(THREE.__stats.liveContexts).toBe(1);
    g.dispose();
    expect(THREE.__stats.contextLost).toBe(1);
    expect(THREE.__stats.liveContexts).toBe(0);
    g.dispose(); // second call must be a no-op
    expect(THREE.__stats.contextLost).toBe(1);
    expect(THREE.__stats.liveContexts).toBe(0);
  });
});
