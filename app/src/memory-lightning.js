// Memory-graph "Second Brain" WebGL view — grown from a port of the Base44
// "Synapse" reference app's canvas renderer (constants extracted verbatim from
// its bundle — see .claude/context/2026-07-05-force-directed-brain-graph.md and
// the scratchpad base44/SPEC.md): pulsing category-colored gradient orbs on a
// #08080f field with a faint 60px grid, connections drawn as smooth OSCILLATOR
// waves (per-edge traveling sinusoids, endpoints pinned — replaced the
// reference's 150ms jitter re-snap by operator request), synced alpha
// breathing, sparse spawn-and-travel particles along the straight chords, and a
// relaxation physics layout (repulsion r120 / springs rest200 / damping .92)
// that settles to a calm equilibrium — the scene's "life" is pulse + waves +
// particles, not positional drift. Only REAL links draw: the memory engine's
// heuristic "suggested" edges are dropped entirely (no line, no spring).
//
// Carrier is Three.js (vendored fat-line bundle), NOT canvas 2D — same visuals
// via the SPEC §H mapping (gradients/shadowBlur → sprite shaders + soft
// passes; lines additive ON PURPOSE — per-edge dim/clear works by scaling
// vertex colors toward black, invisible only under additive). Other named
// deviations, all deliberate: dt-capped physics (no 120Hz double-speed), plain
// labels with FULL titles, hover isolation + click-vs-drag slop + zoom-scaled
// hit pads (absent in the original), our category keys under the original's
// hex palette, tightened node halos (2.5× sprite, weaker glow) for dense stores.
//
// This module is the RENDERER + local interactions only: layoutGraph output
// (pixel coords, y-down) seeds the sim; it owns a canvas + a DOM label layer
// inside #graph-body. Pure color math lives in lightning-core.js, the sim in
// force-core.js; integration (create/dispose, edit panel, persistence) lives in
// main.js. Data-in only — no fetch, no invoke.
//
// createLightningGraph({ container, layout, width, height, onHover, onSelect,
// onCreateAt, seedPositions }) returns { dispose(), setSelected(id|null),
// getPositions() }, or null when a WebGL context cannot be created or the build
// fails — the caller falls back to the static SVG view. There is no resize
// handle: a viewport change invalidates the layout, so the caller re-layouts
// and re-creates (positions survive via getPositions → seedPositions). WKWebView
// caps live WebGL contexts per page (see MAX_WEBGL in main.js), so dispose()
// really releases the context (renderer.dispose() + forceContextLoss()), never
// just detaches DOM.
//
// onHover (optional): fired ONLY when the hovered node CHANGES — onHover(node,
// { x, y }) with the laid node object passed through verbatim and its SCREEN
// anchor (world × view); onHover(null) when the pointer leaves every node's hit
// circle (or the canvas). Never fired per frame, never debounced.
import * as THREE from "/vendor/three-lightning.mjs";
import { categoryColor, hexToRgb01, jagOffsets1D } from "./lightning-core.js";
import { createForceSim, stepForceSim, pinNode, releaseNode, settleForceSim } from "./force-core.js";

// ---- reference constants (SPEC.md §A–§F; verbatim unless marked) -------------
const PIXEL_RATIO_CAP = 2; // ours: retina is plenty; >2 just burns fill rate
const CLEAR_COLOR = 0x08080f; // the reference field color
const CAMERA_Z = 10;

// Connections: PLAIN straight lines (ambient jag/oscillator removed by operator
// request) — calm, minimal, tracking the live node positions. ALL the
// electricity now lives in the occasional THUNDER STRIKES, which flash a link
// from time to time to emphasize the flow.
const BOLT_SEGMENTS = 16; // still segmented: the sel/strike overlays share this
const BOLT_STATIONS = BOLT_SEGMENTS + 1; // slab layout (strike jag stations)
const LINK_WIDTH_PX = 1.2; // idle stroke
const SEL_WIDTH_PX = 2.5; // bolts touching the selected node
const SEL_OPACITY = 0.8;
const SEL_MAX = 24; // selected-bolt overlay slot capacity

// THUNDER STRIKES — the drama layer. Every 1.2–2.7s one random link FIRES: a
// jagged white-hot bolt snaps across it instantly, re-strikes twice (each
// re-strike rolls a fresh jag shape — the flicker), then fades out like
// afterglow. Lives on its own additive overlay above the calm oscillator waves.
const STRIKE_MAX = 5; // concurrent strikes — thunder hits OFTEN (operator request)
const STRIKE_DUR_MS = 950; // flash → flicker → afterglow, total
const STRIKE_GAP_MIN_MS = 450;
const STRIKE_GAP_VAR_MS = 850;
const STRIKE_WIDTH_PX = 3;
const STRIKE_JAG_RATIO = 0.12; // jag amplitude vs edge length …
const STRIKE_JAG_MAX_PX = 30; // … capped
const STRIKE_HOLD = 0.1; // fraction of the duration at full blaze before decay
const STRIKE_REROLLS = [0.1, 0.22]; // re-strike moments (fresh jag + brightness pop)
const STRIKE_DECAY = 4.2; // exponential afterglow rate
// Idle alpha breathes 0.15–0.35 in sync across ALL bolts: 0.25 + sin(time*3)*0.1
const BOLT_ALPHA_BASE = 0.25;
const BOLT_ALPHA_AMP = 0.1;
const BOLT_ALPHA_SPEED = 3; // rad/s
// Suggested edges are OURS (no reference sibling): same algorithm, half breath.
const SUGGESTED_OPACITY_BASE = 0.12;
const SUGGESTED_OPACITY_AMP = 0.05;
const SUGGESTED_WIDTH_PX = 1;

// Halo pass ≈ the reference's shadowBlur 10 line glow: a wider, faint copy
// UNDER the crisp bolts, sharing their position/color buffers.
const HALO_WIDTH_PX = 5;
const HALO_OPACITY = 0.05;

// Nodes — reference-exact soft circles (the shaped-silhouette experiment was
// rolled back by operator request): radius = (selected ? 28 : 20) + pulse*4,
// pulse = sin(time*2+phase)*.3+.7; 3× halo (alpha .06/.15 sel → 0); body
// radial gradient from an offset (-0.3r) center lightened(+80)@0.9 → base@0.6;
// white 0.8 ring at r+3 when selected.
const NODE_R_BASE = 20;
const NODE_R_SEL_BONUS = 8; // selected: 20 → 28
const NODE_PULSE_PX = 4;
// 2.5× sprite (was the reference's 3×): shorter halo reach + weaker glow —
// dense stores were washing into a fog of overlapping halos (operator: "more
// polish, clearer, not too glowing").
const NODE_SPRITE_SCALE = 2.5;

// Particles: OFF (operator request — no dots riding the lines; the thunder
// strikes alone carry the flow). Pool machinery kept, spawn disabled.
const PARTICLE_SPAWN_MS = 320;
const PARTICLE_MAX = 0;
const PARTICLE_SPEED_MIN = 0.005; // progress per 60Hz frame (reference law)
const PARTICLE_SPEED_VAR = 0.01;
const PARTICLE_R_MIN = 1.5;
const PARTICLE_R_VAR = 2;

// Background grid: 60 world-px cells, rgba(255,255,255,0.015).
const GRID_STEP = 60;
const GRID_OPACITY = 0.015;
const GRID_EXTENT = 6000; // static world coverage (pan/zoom stay inside at 0.2×)

// View: wheel-zoom clamp [0.2, 3] (reference).
const ZOOM_MIN = 0.2;
const ZOOM_MAX = 3;

// Hover isolation (OURS — the reference has no hover effects; kept because the
// operator approved it): non-adjacent edges/nodes dim while a node is hovered.
const HOVER_HIT_PAD_PX = 8;
const HOVER_EPS_PX = 0.5;
const HOVER_EDGE_DIM = 0.12;
const HOVER_NODE_ADJ = 0.85;
const HOVER_NODE_REST = 0.2;

// ---- node sprite shaders (SPEC §B layered look in one point sprite) ----------
// uTime is SECONDS (the reference's frame-locked "time" ≈ seconds at 60Hz).
// The sprite spans the 3r halo; rr = 0 at center → 1 at sprite edge; the body
// occupies rr ≤ 1/3. vRing carries the r+3 ring position in rr units (radius-
// dependent). aSel sizes 20→28 and brightens the halo; vDim = hover isolation.
const NODE_VERT = `
  attribute float aPhase;
  attribute float aDim;
  attribute vec3 aColor;
  attribute float aSel;
  uniform float uTime;
  uniform float uSize;
  uniform float uZoom;
  varying float vDim;
  varying vec3 vColor;
  varying float vSel;
  varying float vRing;
  void main() {
    float pulse = sin(uTime * 2.0 + aPhase) * 0.3 + 0.7;
    float radius = ${NODE_R_BASE.toFixed(1)} + aSel * ${NODE_R_SEL_BONUS.toFixed(1)} + pulse * ${NODE_PULSE_PX.toFixed(1)};
    vDim = aDim;
    vColor = aColor;
    vSel = aSel;
    vRing = (radius + 3.0) / (radius * ${NODE_SPRITE_SCALE.toFixed(1)}); // r+3 ring in rr units
    vec4 mv = modelViewMatrix * vec4(position, 1.0);
    gl_PointSize = radius * 2.0 * ${NODE_SPRITE_SCALE.toFixed(1)} * uSize * uZoom;
    gl_Position = projectionMatrix * mv;
  }
`;
const NODE_FRAG = `
  varying float vDim;
  varying vec3 vColor;
  varying float vSel;
  varying float vRing;
  void main() {
    vec2 pc = gl_PointCoord;
    float rr = length(pc - vec2(0.5)) * 2.0;    // 0 center → 1 sprite edge (= 3r)
    float bodyR = 1.0 / ${NODE_SPRITE_SCALE.toFixed(1)};
    float inside = 1.0 - smoothstep(bodyR - 0.02, bodyR, rr);
    // Body: radial gradient from an offset (-0.3r) inner center — lightened
    // (+80/255) 0.9-alpha core to base-color 0.6-alpha edge (reference law).
    float dOff = length(pc - vec2(0.5 - 0.05)) * 2.0;
    float tG = clamp(dOff / bodyR, 0.0, 1.0);
    vec3 lightened = min(vColor + vec3(80.0 / 255.0), vec3(1.0));
    vec3 bodyCol = mix(lightened, vColor, tG);
    // More solid than the reference's 0.9→0.6 (operator: "clearer") — the body
    // reads as a crisp disc, not a glow blob.
    float bodyA = mix(0.95, 0.85, tG);
    // Halo: tightened — weaker base (0.03/0.10 sel) and a short skirt, so
    // overlapping nodes in dense stores stay distinct instead of fogging.
    float haloA = mix(0.03, 0.10, vSel) * max(0.0, 1.0 - rr);
    haloA += 0.10 * (1.0 - smoothstep(bodyR, bodyR * 1.6, rr));
    haloA *= (1.0 - inside);
    // Selected/connecting ring: white 0.8, ~2px band at r+3.
    float ring = vSel * (1.0 - smoothstep(0.012, 0.03, abs(rr - vRing))) * 0.8;
    vec3 col = bodyCol * inside + vColor * (1.0 - inside);
    col = mix(col, vec3(1.0), ring);
    float alpha = max(inside * bodyA, haloA);
    alpha = max(alpha, ring);
    gl_FragColor = vec4(col * vDim, alpha * vDim);
  }
`;

// ---- particle sprite shaders (soft glowing dot, alpha-over) -------------------
const PARTICLE_VERT = `
  attribute float aPSize;
  attribute vec3 aPColor;
  attribute float aPAlpha;
  uniform float uSize;
  uniform float uZoom;
  varying vec3 vPColor;
  varying float vPAlpha;
  void main() {
    vPColor = aPColor;
    vPAlpha = aPAlpha;
    vec4 mv = modelViewMatrix * vec4(position, 1.0);
    gl_PointSize = aPSize * 2.0 * 1.8 * uSize * uZoom; // ×1.8: soft blur-8 skirt
    gl_Position = projectionMatrix * mv;
  }
`;
const PARTICLE_FRAG = `
  varying vec3 vPColor;
  varying float vPAlpha;
  void main() {
    float r = length(gl_PointCoord - vec2(0.5)) * 2.0;
    float a = (1.0 - smoothstep(0.35, 1.0, r)) * vPAlpha;
    gl_FragColor = vec4(vPColor, a);
  }
`;

// Cheap deterministic 0..1 hash — placement jitter staggers only (bolt jitter
// is Math.random per regen, like the reference).
function hash01(x) {
  const s = Math.sin(x * 127.1 + 311.7) * 43758.5453123;
  return s - Math.floor(s);
}

// Build one batched connection system: ONE preallocated Float32Array of segment
// pairs (BOLT_SEGMENTS per edge), ONE LineSegmentsGeometry, ONE LineMaterial.
// setPositions/setColors run exactly ONCE (the vendored geometry WRAPS a
// Float32Array — no copy — in an InstancedInterleavedBuffer shared by its
// start/end attributes), so per-edge subarray slots alias GPU-source memory:
// step(ts) rewrites them in place and flips ONE needsUpdate per frame.
//
// Wave model: each edge is a continuous OSCILLATOR — perpendicular offset
//   sin(t_j·2π·WAVE_CYCLES + ts·speed_i + phase_i) · amp · sin(π·t_j)
// from the live chord; the sin(π·t) envelope pins both endpoints to their
// nodes. phase_i/speed_i are per-edge hashes so the web shimmers, never marches.
function buildArcSystem(aIdx, bIdx, nodesRef, widthPx, opacity, viewW, viewH, track, edgeColors) {
  const count = aIdx.length;
  const floatsPerEdge = BOLT_SEGMENTS * 6;
  const positions = new Float32Array(count * floatsPerEdge);
  const colors = new Float32Array(count * floatsPerEdge).fill(1);
  const baseColors = new Float32Array(count * floatsPerEdge).fill(1);
  const slots = [];
  const colorSlots = [];
  const baseColorSlots = [];

  for (let i = 0; i < count; i++) {
    slots.push(positions.subarray(i * floatsPerEdge, (i + 1) * floatsPerEdge));
    const cs = colors.subarray(i * floatsPerEdge, (i + 1) * floatsPerEdge);
    colorSlots.push(cs);
    baseColorSlots.push(baseColors.subarray(i * floatsPerEdge, (i + 1) * floatsPerEdge));
    // Bake the FROM-node color into this edge's segments. Live + base both
    // start here; hover dimming scales base → live.
    if (edgeColors && edgeColors[i] != null) {
      const [r, g, b] = hexToRgb01(edgeColors[i]);
      for (let j = 0; j < floatsPerEdge; j += 3) {
        cs[j] = r; cs[j + 1] = g; cs[j + 2] = b;
      }
      baseColorSlots[i].set(cs);
    }
  }


  const geometry = new THREE.LineSegmentsGeometry();
  track.geometries.push(geometry);
  if (count > 0) {
    geometry.setPositions(positions);
    geometry.setColors(colors);
  }
  const instanceBuffer = count > 0 ? geometry.attributes.instanceStart.data : null;
  const colorBuffer = count > 0 ? geometry.attributes.instanceColorStart.data : null;
  const material = new THREE.LineMaterial({
    color: 0xffffff, // vertex colors carry the per-edge from-node hue
    linewidth: widthPx,
    transparent: true,
    opacity,
    vertexColors: true,
    // ADDITIVE, deliberately: per-edge dimming (hover isolation) and unused-slot
    // clearing both work by scaling vertex COLORS toward black — under additive
    // black = invisible; under alpha-over black = dark paint (the phantom-rope
    // bug). On the near-black field additive at these low alphas reads the same
    // as the reference's alpha-over.
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    depthTest: false,
  });
  track.materials.push(material);
  material.worldUnits = false; // linewidth is in PIXELS
  material.side = THREE.DoubleSide; // y-down ortho flips winding; never let culling eat the quads
  material.resolution.set(viewW, viewH); // fat lines render wrong without this

  const mesh = new THREE.LineSegments2(geometry, material);
  mesh.frustumCulled = false; // ortho camera always covers the layout box
  mesh.visible = count > 0;

  // Per-frame rebuild from LIVE endpoints: a straight run of collinear
  // segments along the chord (segmented only so the sel overlay can reuse the
  // same slot layout). Zero per-frame allocation.
  const step = () => {
    if (count === 0) return;
    for (let i = 0; i < count; i++) {
      const A = nodesRef[aIdx[i]];
      const B = nodesRef[bIdx[i]];
      const live = slots[i];
      if (!A || !B) { live.fill(0); continue; }
      const dx = B.x - A.x;
      const dy = B.y - A.y;
      let w = 0;
      let px = A.x;
      let py = A.y;
      for (let j = 1; j <= BOLT_SEGMENTS; j++) {
        const tj = j / BOLT_SEGMENTS;
        const sx = A.x + dx * tj;
        const sy = A.y + dy * tj;
        live[w++] = px; live[w++] = py; live[w++] = 0;
        live[w++] = sx; live[w++] = sy; live[w++] = 0;
        px = sx; py = sy;
      }
    }
    instanceBuffer.needsUpdate = true;
  };
  step();

  return { count, positions, slots, colors, colorSlots, baseColors, baseColorSlots, colorBuffer, geometry, material, mesh, step, baseOpacity: opacity };
}

// Create the graph view inside `container` (#graph-body — position:relative,
// overflow:hidden). `layout` seeds the force sim; width/height are the
// container's CSS-pixel size (world coords == layout pixel coords, y-down).
// Returns { dispose, setSelected, getPositions } or null (WebGL unavailable /
// build threw) — the caller falls back to SVG.
export function createLightningGraph({ container, layout, width, height, onHover, onSelect, onCreateAt, seedPositions }) {
  if (!container || !layout) return null;
  const nodes = Array.isArray(layout.nodes) ? layout.nodes : [];
  const allEdges = Array.isArray(layout.edges) ? layout.edges : [];
  const viewW = Math.max(1, width || 1);
  const viewH = Math.max(1, height || 1);

  // Renderer FIRST — if the context can't be created we return null having
  // touched nothing in the DOM, and the caller keeps its SVG fallback.
  let renderer = null;
  try {
    renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, powerPreference: "low-power" });
  } catch (_) {
    return null;
  }
  let gl = null;
  try { gl = renderer.getContext(); } catch (_) {}
  if (!gl) {
    try { renderer.dispose(); } catch (_) {}
    return null;
  }

  // Anything below can still throw with a LIVE context held (shader compile at
  // the reduced-motion first render, a malformed layout node, …). WKWebView
  // caps live WebGL contexts (~8, shared with the terminal panes), so a
  // mid-build throw must release everything created so far — geometries,
  // materials, the renderer+context, and any DOM we appended — then return
  // null so the caller falls back to SVG.
  const track = { geometries: [], materials: [] };
  let canvas = null;
  let labelLayer = null;
  let onVisibility = null;
  const failBuild = () => {
    try { renderer.setAnimationLoop(null); } catch (_) {}
    if (onVisibility) { try { document.removeEventListener("visibilitychange", onVisibility); } catch (_) {} }
    for (const g of track.geometries) { try { g.dispose(); } catch (_) {} }
    for (const m of track.materials) { try { m.dispose(); } catch (_) {} }
    try { renderer.dispose(); } catch (_) {}
    try { renderer.forceContextLoss(); } catch (_) {}
    if (canvas) { try { canvas.remove(); } catch (_) {} }
    if (labelLayer) { try { labelLayer.remove(); } catch (_) {} }
  };

  try {
    const pixelRatio = Math.min(window.devicePixelRatio || 1, PIXEL_RATIO_CAP);
    renderer.setPixelRatio(pixelRatio);
    renderer.setSize(viewW, viewH);
    renderer.setClearColor(CLEAR_COLOR, 1);

    // Box styling comes from styles.css (.graph-body canvas / .lightning-labels);
    // only data-driven per-node label offsets are inline.
    canvas = renderer.domElement;

    // Ortho camera mapped so world coords == layout pixel coords, y-down: top=0,
    // bottom=height keeps y growing downward exactly like the SVG view.
    const camera = new THREE.OrthographicCamera(0, viewW, 0, viewH, 0.1, 1000);
    camera.position.z = CAMERA_Z;

    const scene = new THREE.Scene();

    // Background grid — 60px world cells, whisper-faint, static geometry over a
    // generous extent so pan/zoom never runs off its edge.
    const gridPts = [];
    for (let x = -GRID_EXTENT; x <= GRID_EXTENT; x += GRID_STEP) {
      gridPts.push(x, -GRID_EXTENT, 0, x, GRID_EXTENT, 0);
    }
    for (let y = -GRID_EXTENT; y <= GRID_EXTENT; y += GRID_STEP) {
      gridPts.push(-GRID_EXTENT, y, 0, GRID_EXTENT, y, 0);
    }
    const gridGeometry = new THREE.BufferGeometry();
    track.geometries.push(gridGeometry);
    gridGeometry.setAttribute("position", new THREE.BufferAttribute(new Float32Array(gridPts), 3));
    const gridMaterial = new THREE.LineBasicMaterial({
      color: 0xffffff,
      transparent: true,
      opacity: GRID_OPACITY,
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(gridMaterial);
    const gridMesh = new THREE.LineSegments(gridGeometry, gridMaterial);
    gridMesh.frustumCulled = false;
    gridMesh.renderOrder = -1;
    scene.add(gridMesh);

    // Per-node category color (hex) — orbs AND each bolt's tint (FROM node).
    const nodeColors = nodes.map((n) => categoryColor(n));

    // Resolve every edge endpoint to a node INDEX now, while node coords are
    // still pristine layoutGraph output (the force sim jitters and then moves
    // them — coordinate matching would break the moment it starts). O(E·N) once.
    const nodeIndexAtCoord = (x, y) => {
      for (let i = 0; i < nodes.length; i++) {
        if (Math.abs(nodes[i].x - x) <= HOVER_EPS_PX && Math.abs(nodes[i].y - y) <= HOVER_EPS_PX) return i;
      }
      return -1;
    };
    // ONLY real links draw (operator request): the memory engine also emits
    // heuristic "suggested" edges (shared-tag similarity, kind:"suggested") —
    // those looked like connections between notes that are NOT linked. They are
    // dropped entirely: no line, no spring, no adjacency.
    const linkEdges = allEdges.filter((e) => !e.suggested);
    const suggEdges = [];
    const resolveIdx = (edges) => {
      const a = new Int32Array(edges.length);
      const b = new Int32Array(edges.length);
      for (let i = 0; i < edges.length; i++) {
        a[i] = nodeIndexAtCoord(edges[i].x1, edges[i].y1);
        b[i] = nodeIndexAtCoord(edges[i].x2, edges[i].y2);
      }
      return [a, b];
    };
    const [linkA, linkB] = resolveIdx(linkEdges);
    const [suggA, suggB] = resolveIdx(suggEdges);
    const edgeSourceColors = (aIdx) => Array.from(aIdx, (i) => (i >= 0 ? nodeColors[i] : null));

    // The relaxation sim: springs over ALL edges (link + suggested), seeded from
    // the previous session's positions when provided. It mutates node.x/y in
    // place; bolts, particles, labels, hit-tests, and the node buffer read live.
    const simA = new Int32Array(linkA.length + suggA.length);
    const simB = new Int32Array(linkA.length + suggA.length);
    simA.set(linkA); simA.set(suggA, linkA.length);
    simB.set(linkB); simB.set(suggB, linkB.length);
    // Category clustering: nodes sharing a category share a group anchor in the
    // sim (alphabetical key order — stable across re-renders so clusters don't
    // shuffle on save/reload). Uncategorized notes cluster together too.
    const catKeys = [...new Set(nodes.map((n) => ((n.category || "").trim().toLowerCase()) || "~none"))].sort();
    const catIndex = new Map(catKeys.map((k, i) => [k, i]));
    const groups = nodes.map((n) => catIndex.get(((n.category || "").trim().toLowerCase()) || "~none"));
    const sim = createForceSim(nodes, simA, simB, { width: viewW, height: viewH, seedPositions, groups });

    const linkSys = buildArcSystem(linkA, linkB, nodes, LINK_WIDTH_PX, BOLT_ALPHA_BASE, viewW, viewH, track, edgeSourceColors(linkA));
    const suggSys = buildArcSystem(suggA, suggB, nodes, SUGGESTED_WIDTH_PX, SUGGESTED_OPACITY_BASE, viewW, viewH, track, edgeSourceColors(suggA));

    // Halo pass ≈ bolt shadowBlur: SHARES linkSys.positions and linkSys.colors —
    // a SECOND InstancedInterleavedBuffer view over the SAME storage, so the
    // floats are written once but BOTH views' needsUpdate flags must flip.
    const haloGeometry = new THREE.LineSegmentsGeometry();
    track.geometries.push(haloGeometry);
    if (linkSys.count > 0) {
      haloGeometry.setPositions(linkSys.positions);
      haloGeometry.setColors(linkSys.colors);
    }
    const haloBuffer = linkSys.count > 0 ? haloGeometry.attributes.instanceStart.data : null;
    const haloColorBuffer = linkSys.count > 0 ? haloGeometry.attributes.instanceColorStart.data : null;
    const haloMaterial = new THREE.LineMaterial({
      color: 0xffffff,
      linewidth: HALO_WIDTH_PX,
      transparent: true,
      opacity: HALO_OPACITY,
      vertexColors: true,
      blending: THREE.AdditiveBlending, // dim-by-color safe (see buildArcSystem note)
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(haloMaterial);
    haloMaterial.worldUnits = false;
    haloMaterial.side = THREE.DoubleSide;
    haloMaterial.resolution.set(viewW, viewH);
    const haloMesh = new THREE.LineSegments2(haloGeometry, haloMaterial);
    haloMesh.frustumCulled = false;
    haloMesh.visible = linkSys.count > 0;

    // Selected-bolt overlay (SPEC: bolts touching the selected node draw at
    // alpha 0.8 / 2.5px / blur 20): SEL_MAX slots; each frame the selected
    // node's link bolts are copied in at full from-color; unused slots stay
    // black (invisible — vertex colors multiply on a transparent line).
    const floatsPerEdge = BOLT_SEGMENTS * 6;
    const selPositions = new Float32Array(SEL_MAX * floatsPerEdge);
    const selColors = new Float32Array(SEL_MAX * floatsPerEdge);
    const selGeometry = new THREE.LineSegmentsGeometry();
    track.geometries.push(selGeometry);
    selGeometry.setPositions(selPositions);
    selGeometry.setColors(selColors);
    selGeometry.instanceCount = 0; // nothing selected yet — draw no instances
    const selBuffer = selGeometry.attributes.instanceStart.data;
    const selColorBuffer = selGeometry.attributes.instanceColorStart.data;
    const selMaterial = new THREE.LineMaterial({
      color: 0xffffff,
      linewidth: SEL_WIDTH_PX,
      transparent: true,
      opacity: SEL_OPACITY,
      vertexColors: true,
      blending: THREE.AdditiveBlending, // black unused slots stay invisible
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(selMaterial);
    selMaterial.worldUnits = false;
    selMaterial.side = THREE.DoubleSide;
    selMaterial.resolution.set(viewW, viewH);
    const selMesh = new THREE.LineSegments2(selGeometry, selMaterial);
    selMesh.frustumCulled = false;
    selMesh.visible = false;

    // Thunder-strike overlay: STRIKE_MAX slots of jagged segment pairs. Slot
    // geometry is a midpoint-displacement bolt (jagOffsets1D — 2^4+1 stations
    // matches BOLT_SEGMENTS=16) re-rolled at each re-strike; per-slot vertex
    // colors carry the blaze/afterglow intensity. Additive → zeroed colors are
    // truly invisible, so retired slots can keep stale positions safely.
    const strikePositions = new Float32Array(STRIKE_MAX * floatsPerEdge);
    const strikeColors = new Float32Array(STRIKE_MAX * floatsPerEdge);
    const strikeOff = new Float32Array(STRIKE_MAX * BOLT_STATIONS); // jag offsets per slot
    // Preallocated per-slot views into strikeOff — built ONCE (never per frame /
    // per roll) so the strike path allocates nothing in the render loop, same
    // discipline as buildArcSystem's `slots`.
    const strikeOffSlots = [];
    for (let s = 0; s < STRIKE_MAX; s++) {
      strikeOffSlots.push(strikeOff.subarray(s * BOLT_STATIONS, (s + 1) * BOLT_STATIONS));
    }
    const strikeGeometry = new THREE.LineSegmentsGeometry();
    track.geometries.push(strikeGeometry);
    strikeGeometry.setPositions(strikePositions);
    strikeGeometry.setColors(strikeColors);
    const strikeBuffer = strikeGeometry.attributes.instanceStart.data;
    const strikeColorBuffer = strikeGeometry.attributes.instanceColorStart.data;
    const strikeMaterial = new THREE.LineMaterial({
      color: 0xffffff,
      linewidth: STRIKE_WIDTH_PX,
      transparent: true,
      opacity: 1, // intensity lives in the vertex colors
      vertexColors: true,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(strikeMaterial);
    strikeMaterial.worldUnits = false;
    strikeMaterial.side = THREE.DoubleSide;
    strikeMaterial.resolution.set(viewW, viewH);
    const strikeMesh = new THREE.LineSegments2(strikeGeometry, strikeMaterial);
    strikeMesh.frustumCulled = false;
    strikeMesh.visible = linkSys.count > 0;

    // Active strikes: { edge, start, slot, rolled } (rolled = re-strike stage).
    const strikes = [];
    let nextStrikeAt = -1;
    const strikeGap = () => STRIKE_GAP_MIN_MS + Math.random() * STRIKE_GAP_VAR_MS;
    const rollStrikeJag = (slot) => {
      jagOffsets1D(4, strikeOffSlots[slot]); // preallocated view — zero per-roll alloc
    };
    // In-place scans over the tiny (≤STRIKE_MAX) active list instead of building a
    // `new Set(strikes.map(...))` per spawn — the spawn path allocates nothing.
    const edgeBusy = (cand) => {
      for (let i = 0; i < strikes.length; i++) if (strikes[i].edge === cand) return true;
      return false;
    };
    const slotBusy = (s) => {
      for (let i = 0; i < strikes.length; i++) if (strikes[i].slot === s) return true;
      return false;
    };
    const spawnStrike = (t) => {
      if (linkSys.count === 0 || strikes.length >= STRIKE_MAX) return;
      // While hovering, strike only the hovered node's edges (isolation holds).
      const pool = hoveredIdx >= 0 ? linkAdj[hoveredIdx] : null;
      let edge = -1;
      for (let tries = 0; tries < 6; tries++) {
        const cand = pool
          ? (pool.length ? pool[Math.floor(Math.random() * pool.length)] : -1)
          : Math.floor(Math.random() * linkSys.count);
        if (cand >= 0 && !edgeBusy(cand)) { edge = cand; break; }
      }
      if (edge < 0) return;
      let slot = -1;
      for (let s = 0; s < STRIKE_MAX; s++) { if (!slotBusy(s)) { slot = s; break; } }
      if (slot < 0) return;
      rollStrikeJag(slot);
      strikes.push({ edge, start: t, slot, rolled: 0 });
    };
    const updateStrikes = (t) => {
      if (linkSys.count === 0) return;
      if (nextStrikeAt < 0) nextStrikeAt = t + strikeGap();
      if (t >= nextStrikeAt) { spawnStrike(t); nextStrikeAt = t + strikeGap(); }
      for (let s = strikes.length - 1; s >= 0; s--) {
        const st = strikes[s];
        const k = (t - st.start) / STRIKE_DUR_MS;
        const base = st.slot * floatsPerEdge;
        if (k >= 1) {
          strikeColors.fill(0, base, base + floatsPerEdge);
          strikes.splice(s, 1);
          continue;
        }
        // Re-strikes: fresh jag shape + brightness pop at each roll moment.
        while (st.rolled < STRIKE_REROLLS.length && k >= STRIKE_REROLLS[st.rolled]) {
          rollStrikeJag(st.slot);
          st.rolled++;
        }
        // Blaze envelope: full for the hold, then exponential afterglow with a
        // stepped shimmer (thunder never dies smoothly).
        let I = k < STRIKE_HOLD ? 1 : Math.exp(-(k - STRIKE_HOLD) * STRIKE_DECAY);
        I *= 0.78 + 0.22 * hash01(Math.floor(t / 45) * 0.618 + st.edge);
        // Geometry: jagged bolt over the LIVE chord.
        const A = nodes[linkA[st.edge]];
        const B = nodes[linkB[st.edge]];
        if (!A || !B) { strikeColors.fill(0, base, base + floatsPerEdge); strikes.splice(s, 1); continue; }
        const dx = B.x - A.x;
        const dy = B.y - A.y;
        const len = Math.hypot(dx, dy);
        const nx = len === 0 ? 0 : -dy / len;
        const ny = len === 0 ? 0 : dx / len;
        const S = Math.min(len * STRIKE_JAG_RATIO, STRIKE_JAG_MAX_PX);
        const off = strikeOffSlots[st.slot]; // preallocated view — zero per-frame alloc
        let w = base;
        let px = A.x;
        let py = A.y;
        for (let j = 1; j <= BOLT_SEGMENTS; j++) {
          const tj = j / BOLT_SEGMENTS;
          const o = off[j] * S;
          const sx = A.x + dx * tj + nx * o;
          const sy = A.y + dy * tj + ny * o;
          strikePositions[w] = px; strikePositions[w + 1] = py; strikePositions[w + 2] = 0;
          strikePositions[w + 3] = sx; strikePositions[w + 4] = sy; strikePositions[w + 5] = 0;
          w += 6;
          px = sx; py = sy;
        }
        // White-hot core tinted by the from-node color, scaled by the envelope.
        const cs = linkSys.baseColorSlots[st.edge];
        for (let j = 0; j < floatsPerEdge; j += 3) {
          for (let c = 0; c < 3; c++) {
            const src = cs[j + c];
            strikeColors[base + j + c] = (src + (1 - src) * 0.85) * I;
          }
        }
      }
      strikeBuffer.needsUpdate = true;
      strikeColorBuffer.needsUpdate = true;
    };

    // Particles: pooled spawn-and-travel dots (SPEC §C) — one spawns every 80ms
    // on a random link connection, travels the straight chord from→to between
    // LIVE node positions, fading 1.0 → 0.5, then dies.
    const partPos = new Float32Array(PARTICLE_MAX * 3);
    const partSize = new Float32Array(PARTICLE_MAX);
    const partColor = new Float32Array(PARTICLE_MAX * 3);
    const partAlpha = new Float32Array(PARTICLE_MAX);
    const partEdge = new Int32Array(PARTICLE_MAX).fill(-1);
    const partProgress = new Float32Array(PARTICLE_MAX);
    const partSpeed = new Float32Array(PARTICLE_MAX);
    const partGeometry = new THREE.BufferGeometry();
    track.geometries.push(partGeometry);
    const partPosAttr = new THREE.BufferAttribute(partPos, 3);
    const partAlphaAttr = new THREE.BufferAttribute(partAlpha, 1);
    partGeometry.setAttribute("position", partPosAttr);
    partGeometry.setAttribute("aPSize", new THREE.BufferAttribute(partSize, 1));
    partGeometry.setAttribute("aPColor", new THREE.BufferAttribute(partColor, 3));
    partGeometry.setAttribute("aPAlpha", partAlphaAttr);
    const partMaterial = new THREE.ShaderMaterial({
      uniforms: { uSize: { value: pixelRatio }, uZoom: { value: 1 } },
      vertexShader: PARTICLE_VERT,
      fragmentShader: PARTICLE_FRAG,
      transparent: true,
      blending: THREE.AdditiveBlending, // glowing dots; dead slots (alpha 0) invisible
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(partMaterial);
    const partMesh = new THREE.Points(partGeometry, partMaterial);
    partMesh.frustumCulled = false;
    partMesh.visible = linkSys.count > 0 && PARTICLE_MAX > 0;

    let partSpawnAcc = 0;
    const spawnParticle = () => {
      if (linkSys.count === 0) return;
      let slot = -1;
      for (let p = 0; p < PARTICLE_MAX; p++) { if (partEdge[p] < 0) { slot = p; break; } }
      if (slot < 0) return; // pool saturated — skip (reference is unbounded, ~28 live)
      // While hovering, spawn only on the hovered node's edges (our isolation).
      const pool = hoveredIdx >= 0 ? linkAdj[hoveredIdx] : null;
      const e = pool
        ? (pool.length ? pool[Math.floor(Math.random() * pool.length)] : -1)
        : Math.floor(Math.random() * linkSys.count);
      if (e < 0) return;
      partEdge[slot] = e;
      partProgress[slot] = 0;
      partSpeed[slot] = PARTICLE_SPEED_MIN + Math.random() * PARTICLE_SPEED_VAR;
      partSize[slot] = PARTICLE_R_MIN + Math.random() * PARTICLE_R_VAR;
      const si = linkA[e];
      const [r, g, b] = hexToRgb01(si >= 0 ? nodeColors[si] : 0xffffff);
      partColor[slot * 3] = r; partColor[slot * 3 + 1] = g; partColor[slot * 3 + 2] = b;
      partGeometry.attributes.aPSize.needsUpdate = true;
      partGeometry.attributes.aPColor.needsUpdate = true;
    };
    const updateParticles = (dtMs) => {
      if (linkSys.count === 0) return;
      partSpawnAcc += dtMs;
      while (partSpawnAcc >= PARTICLE_SPAWN_MS) {
        partSpawnAcc -= PARTICLE_SPAWN_MS;
        spawnParticle();
      }
      const f = Math.min(dtMs, 50) / (50 / 3); // frames' worth (speed is per-frame)
      for (let p = 0; p < PARTICLE_MAX; p++) {
        const e = partEdge[p];
        if (e < 0) { partAlpha[p] = 0; continue; }
        partProgress[p] += partSpeed[p] * f;
        const ai = linkA[e];
        const bi = linkB[e];
        if (partProgress[p] >= 1 || ai < 0 || bi < 0) {
          partEdge[p] = -1;
          partAlpha[p] = 0;
          continue;
        }
        const A = nodes[ai];
        const B = nodes[bi];
        const t = partProgress[p];
        partPos[p * 3] = A.x + (B.x - A.x) * t;
        partPos[p * 3 + 1] = A.y + (B.y - A.y) * t;
        partAlpha[p] = 1 - t * 0.5;
      }
      partPosAttr.needsUpdate = true;
      partAlphaAttr.needsUpdate = true;
    };

    suggSys.mesh.renderOrder = 0;
    haloMesh.renderOrder = 1;
    linkSys.mesh.renderOrder = 2;
    selMesh.renderOrder = 3;
    partMesh.renderOrder = 4;
    scene.add(suggSys.mesh);
    scene.add(haloMesh);
    scene.add(linkSys.mesh);
    scene.add(selMesh);
    strikeMesh.renderOrder = 3.5; // above the selected bolts, under particles
    scene.add(strikeMesh);
    scene.add(partMesh);

    // Nodes: ONE THREE.Points — layered gradient orbs per the reference (halo,
    // offset-center body, selection ring), per-vertex color/phase/dim/selection.
    const nodeCount = nodes.length;
    const nodePos = new Float32Array(nodeCount * 3);
    const nodePhase = new Float32Array(nodeCount);
    const nodeDim = new Float32Array(nodeCount).fill(1);
    const nodeColorAttrArr = new Float32Array(nodeCount * 3);
    const nodeSel = new Float32Array(nodeCount); // 0/1 selection flag
    for (let i = 0; i < nodeCount; i++) {
      const nd = nodes[i];
      nodePos[i * 3] = nd.x;
      nodePos[i * 3 + 1] = nd.y;
      nodePos[i * 3 + 2] = 0;
      nodePhase[i] = hash01(i * 12.9898 + 4.1414) * Math.PI * 2;
      const [r, g, b] = hexToRgb01(nodeColors[i]);
      nodeColorAttrArr[i * 3] = r;
      nodeColorAttrArr[i * 3 + 1] = g;
      nodeColorAttrArr[i * 3 + 2] = b;
    }
    const nodeGeometry = new THREE.BufferGeometry();
    track.geometries.push(nodeGeometry);
    const nodePosAttr = new THREE.BufferAttribute(nodePos, 3);
    nodeGeometry.setAttribute("position", nodePosAttr);
    nodeGeometry.setAttribute("aPhase", new THREE.BufferAttribute(nodePhase, 1));
    const nodeDimAttr = new THREE.BufferAttribute(nodeDim, 1);
    nodeGeometry.setAttribute("aDim", nodeDimAttr);
    nodeGeometry.setAttribute("aColor", new THREE.BufferAttribute(nodeColorAttrArr, 3));
    const nodeSelAttr = new THREE.BufferAttribute(nodeSel, 1);
    nodeGeometry.setAttribute("aSel", nodeSelAttr);
    const nodeMaterial = new THREE.ShaderMaterial({
      uniforms: {
        uTime: { value: 0 }, // SECONDS
        uSize: { value: pixelRatio },
        uZoom: { value: 1 },
      },
      vertexShader: NODE_VERT,
      fragmentShader: NODE_FRAG,
      transparent: true,
      blending: THREE.NormalBlending, // reference is alpha-over
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(nodeMaterial);
    const nodePoints = new THREE.Points(nodeGeometry, nodeMaterial);
    nodePoints.frustumCulled = false;
    nodePoints.renderOrder = 5;
    nodePoints.visible = nodeCount > 0;
    scene.add(nodePoints);

    // Labels: DOM, not WebGL — chips styled in styles.css (.lightning-label);
    // per-node left/top stay inline because they're data, not style.
    labelLayer = document.createElement("div");
    labelLayer.className = "lightning-labels";
    const labelEls = [];
    for (const nd of nodes) {
      const el = document.createElement("div");
      el.className = "lightning-label";
      el.textContent = nd.title; // textContent only — never innerHTML
      el.style.left = nd.x + "px";
      el.style.top = nd.y + "px";
      labelLayer.appendChild(el);
      labelEls.push(el);
    }

    container.appendChild(canvas); // canvas first …
    container.appendChild(labelLayer); // … labels above it

    // Per-frame position sync: the sim mutated node.x/y — mirror into the GPU
    // point buffer and the DOM label layer. Tens of nodes → cheap on both paths.
    const syncNodesAndLabels = () => {
      for (let i = 0; i < nodeCount; i++) {
        nodePos[i * 3] = nodes[i].x;
        nodePos[i * 3 + 1] = nodes[i].y;
        labelEls[i].style.left = nodes[i].x + "px";
        labelEls[i].style.top = nodes[i].y + "px";
      }
      nodePosAttr.needsUpdate = true;
    };

    // ---- view (zoom + pan) ---------------------------------------------------
    // World coords stay = layout/sim px; the VIEW maps them to screen:
    // screen = world * zoom + pan. The ortho frustum, the orb/particle point
    // sizes (uZoom), and the DOM label layer (CSS transform) all follow the same
    // three numbers, so every surface stays pixel-aligned at any zoom.
    let zoom = 1;
    let panX = 0;
    let panY = 0;
    const applyView = () => {
      camera.left = -panX / zoom;
      camera.right = (viewW - panX) / zoom;
      camera.top = -panY / zoom;
      camera.bottom = (viewH - panY) / zoom;
      camera.updateProjectionMatrix();
      nodeMaterial.uniforms.uZoom.value = zoom;
      partMaterial.uniforms.uZoom.value = zoom;
      labelLayer.style.transformOrigin = "0 0";
      labelLayer.style.transform = "translate(" + panX + "px, " + panY + "px) scale(" + zoom + ")";
      if (reducedMotion) renderer.render(scene, camera); // no loop → repaint now
    };

    // Adjacency, straight from the index arrays resolved at build.
    const linkAdj = []; // node index → link-system edge indices
    const suggAdj = []; // node index → suggested-system edge indices
    const adjNodes = []; // node index → Set of adjacent node indices
    for (let i = 0; i < nodeCount; i++) {
      linkAdj.push([]);
      suggAdj.push([]);
      adjNodes.push(new Set());
    }
    const indexEdges = (aIdx, bIdx, adj) => {
      for (let i = 0; i < aIdx.length; i++) {
        const a = aIdx[i];
        const b = bIdx[i];
        if (a >= 0) adj[a].push(i);
        if (b >= 0 && b !== a) adj[b].push(i);
        if (a >= 0 && b >= 0 && a !== b) {
          adjNodes[a].add(b);
          adjNodes[b].add(a);
        }
      }
    };
    indexEdges(linkA, linkB, linkAdj);
    indexEdges(suggA, suggB, suggAdj);

    // ---- hover isolation (ours) ----------------------------------------------
    // Colors/attributes are rewritten ONLY on hover change, never per frame.
    let hoveredIdx = -1;

    // Restore true source colors when idle; when hovering, dim EVERY edge to
    // base*HOVER_EDGE_DIM then restore the adjacent edges to full base color.
    const fillEdgeColors = (sys, adjList) => {
      if (sys.count === 0) return;
      if (!adjList) {
        sys.colors.set(sys.baseColors);
      } else {
        for (let j = 0; j < sys.colors.length; j++) sys.colors[j] = sys.baseColors[j] * HOVER_EDGE_DIM;
        for (const i of adjList) sys.colorSlots[i].set(sys.baseColorSlots[i]);
      }
      sys.colorBuffer.needsUpdate = true;
    };

    const applyHover = (idx) => {
      const hovering = idx >= 0;
      fillEdgeColors(linkSys, hovering ? linkAdj[idx] : null);
      if (haloColorBuffer) haloColorBuffer.needsUpdate = true; // second view over the same colors
      fillEdgeColors(suggSys, hovering ? suggAdj[idx] : null);
      for (let i = 0; i < nodeCount; i++) {
        nodeDim[i] = !hovering ? 1 : i === idx ? 1 : adjNodes[idx].has(i) ? HOVER_NODE_ADJ : HOVER_NODE_REST;
      }
      nodeDimAttr.needsUpdate = true;
      for (let i = 0; i < labelEls.length; i++) {
        const cl = labelEls[i].classList;
        if (!hovering || i === idx || adjNodes[idx].has(i)) cl.remove("dim");
        else cl.add("dim");
        if (hovering && i === idx) cl.add("hot");
        else cl.remove("hot");
      }
      // Reduced motion has no animation loop: paint the new state right away.
      if (reducedMotion) renderer.render(scene, camera);
    };

    const setHovered = (idx) => {
      if (idx === hoveredIdx) return; // fire on CHANGE only
      hoveredIdx = idx;
      applyHover(idx);
      if (typeof onHover === "function") {
        try {
          if (idx < 0) onHover(null);
          // Anchor in SCREEN px (world × view) — the hover card positions itself
          // in #graph-body pixels and must land beside the orb at any zoom/pan.
          else onHover(nodes[idx], { x: nodes[idx].x * zoom + panX, y: nodes[idx].y * zoom + panY });
        } catch (_) {} // a broken callback must never take down the render loop
      }
    };

    // Screen→world helpers (canvas CSS px → sim/layout coords through the view).
    const clientXY = (ev) => {
      const rect = canvas.getBoundingClientRect();
      return [ev.clientX - rect.left, ev.clientY - rect.top];
    };
    const toWorld = (ev) => {
      const [sx, sy] = clientXY(ev);
      return [(sx - panX) / zoom, (sy - panY) / zoom];
    };

    // Hit-test in WORLD space: reference uses a fixed 30px circle; we add a
    // zoom-corrected pad so the finger target stays sane zoomed out. Nearest wins.
    const nodeAtClient = (ev) => {
      const [wx, wy] = toWorld(ev);
      const hitR = Math.max(30, NODE_R_BASE + NODE_R_SEL_BONUS + NODE_PULSE_PX) + HOVER_HIT_PAD_PX / zoom;
      let best = -1;
      let bestD = Infinity;
      for (let i = 0; i < nodeCount; i++) {
        const d = Math.hypot(nodes[i].x - wx, nodes[i].y - wy);
        if (d <= hitR && d < bestD) {
          bestD = d;
          best = i;
        }
      }
      return best;
    };

    // ---- drag / pan / zoom ---------------------------------------------------
    // pointerdown on an orb starts a NODE DRAG (pins to the pointer — the sim
    // keeps reacting around it; release un-pins, matching the reference). On
    // empty canvas the same gesture PANS. Motion past the slop threshold
    // suppresses the click that follows. Node drag is disabled under reduced
    // motion (no loop to repaint the sim); pan/zoom repaint themselves.
    const DRAG_SLOP_PX = 4;
    let dragIdx = -1;
    let dragMoved = false;
    let panning = false;
    let downX = 0;
    let downY = 0;
    let lastSX = 0;
    let lastSY = 0;
    let clickSuppressed = false;

    const onPointerDown = (ev) => {
      const idx = reducedMotion ? -1 : nodeAtClient(ev);
      [downX, downY] = clientXY(ev);
      lastSX = downX;
      lastSY = downY;
      dragMoved = false;
      if (idx >= 0) {
        dragIdx = idx;
      } else {
        panning = true;
      }
      try { canvas.setPointerCapture(ev.pointerId); } catch (_) {}
    };
    const onPointerMove = (ev) => {
      if (dragIdx >= 0) {
        const [sx, sy] = clientXY(ev);
        if (!dragMoved && Math.hypot(sx - downX, sy - downY) > DRAG_SLOP_PX) {
          dragMoved = true;
          canvas.style.cursor = "grabbing";
        }
        if (dragMoved) {
          const [wx, wy] = toWorld(ev);
          pinNode(sim, dragIdx, wx, wy);
        }
        return; // hover state stays parked on the dragged node
      }
      if (panning) {
        const [sx, sy] = clientXY(ev);
        if (!dragMoved && Math.hypot(sx - downX, sy - downY) > DRAG_SLOP_PX) {
          dragMoved = true;
          canvas.style.cursor = "grabbing";
        }
        if (dragMoved) {
          panX += sx - lastSX;
          panY += sy - lastSY;
          applyView();
        }
        lastSX = sx;
        lastSY = sy;
        return;
      }
      const idx = nodeAtClient(ev);
      canvas.style.cursor = idx >= 0 ? "grab" : "";
      setHovered(idx);
    };
    const onPointerUp = (ev) => {
      if (dragIdx < 0 && !panning) return;
      try { canvas.releasePointerCapture(ev.pointerId); } catch (_) {}
      if (dragIdx >= 0) releaseNode(sim, dragIdx);
      if (dragMoved) clickSuppressed = true; // the click after a drag/pan is not a select
      dragIdx = -1;
      panning = false;
      dragMoved = false;
      canvas.style.cursor = "";
    };
    const onPointerLeave = () => { if (dragIdx < 0 && !panning) setHovered(-1); };

    // Wheel-zoom about the cursor (reference: ×1.08/×0.92, clamp [0.2, 3]).
    const onWheel = (ev) => {
      ev.preventDefault();
      const [sx, sy] = clientXY(ev);
      const wx = (sx - panX) / zoom;
      const wy = (sy - panY) / zoom;
      zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom * (ev.deltaY > 0 ? 0.92 : 1.08)));
      panX = sx - wx * zoom;
      panY = sy - wy * zoom;
      applyView();
    };

    // ---- selection ----------------------------------------------------------
    // Click a node → select (ring + bigger radius + bright bolts) and fire
    // onSelect(node). Click empty space → clear. setSelected(id) drives it from
    // the edit panel. selEdges caches the selected node's link-edge list for the
    // per-frame overlay copy.
    let selectedIdx = -1;
    let selEdges = [];
    const setSelectedIdx = (idx) => {
      if (idx === selectedIdx) return;
      if (selectedIdx >= 0) nodeSel[selectedIdx] = 0;
      selectedIdx = idx;
      if (selectedIdx >= 0) nodeSel[selectedIdx] = 1;
      nodeSelAttr.needsUpdate = true;
      selEdges = selectedIdx >= 0 ? linkAdj[selectedIdx].slice(0, SEL_MAX) : [];
      selMesh.visible = selEdges.length > 0;
      // Stale slots must go FULLY dark AND degenerate — a black line under
      // alpha-over (or a future blending change) must never resurrect the
      // phantom-connection bug. instanceCount clips the draw to live slots.
      selColors.fill(0);
      selPositions.fill(0);
      selGeometry.instanceCount = selEdges.length * BOLT_SEGMENTS;
      selColorBuffer.needsUpdate = true;
      selBuffer.needsUpdate = true;
      if (reducedMotion) {
        updateSelOverlay();
        renderer.render(scene, camera);
      }
    };
    // Copy the selected node's live bolts into the overlay at full brightness.
    // Unused slots were zeroed + clipped out (instanceCount) on selection change.
    const updateSelOverlay = () => {
      if (selEdges.length === 0) return;
      for (let s = 0; s < selEdges.length; s++) {
        const e = selEdges[s];
        selPositions.set(linkSys.slots[e], s * floatsPerEdge);
        selColors.set(linkSys.baseColorSlots[e], s * floatsPerEdge);
      }
      selBuffer.needsUpdate = true;
      selColorBuffer.needsUpdate = true;
    };
    const onClick = (ev) => {
      if (clickSuppressed) { clickSuppressed = false; return; }
      const idx = nodeAtClient(ev);
      setSelectedIdx(idx);
      if (typeof onSelect === "function") {
        try { onSelect(idx >= 0 ? nodes[idx] : null); } catch (_) {}
      }
    };
    // Double-click on EMPTY canvas → "plant a thought here" (create flow).
    // WORLD coords — that's the sim/persistence space the integration works in.
    const onDblClick = (ev) => {
      if (nodeAtClient(ev) >= 0) return;
      if (typeof onCreateAt !== "function") return;
      const [wx, wy] = toWorld(ev);
      try { onCreateAt({ x: wx, y: wy }); } catch (_) {}
    };
    canvas.addEventListener("pointerdown", onPointerDown);
    canvas.addEventListener("pointermove", onPointerMove);
    canvas.addEventListener("pointerup", onPointerUp);
    canvas.addEventListener("pointerleave", onPointerLeave);
    canvas.addEventListener("click", onClick);
    canvas.addEventListener("dblclick", onDblClick);
    canvas.addEventListener("wheel", onWheel, { passive: false }); // preventDefault must work

    // ---- frame loop -----------------------------------------------------------
    // Physics once per frame (dt-capped inside), 150ms all-bolt regeneration,
    // synced alpha breathing, particle spawn/advance, per-frame endpoint pin.
    let lastT = -1;
    function tick(t) {
      const dt = lastT < 0 ? 50 / 3 : t - lastT;
      lastT = t;
      const ts = t / 1000; // seconds — the reference's time unit
      stepForceSim(sim, t, dt);
      syncNodesAndLabels();

      linkSys.step();
      suggSys.step();
      if (haloBuffer) haloBuffer.needsUpdate = true; // second view over linkSys.positions
      updateSelOverlay();
      updateStrikes(t); // thunder: snap → flicker → afterglow
      updateParticles(dt);

      // Synchronized breathing (reference: 0.25 + sin(time*3)*0.1, global).
      const breathe = Math.sin(ts * BOLT_ALPHA_SPEED);
      linkSys.material.opacity = BOLT_ALPHA_BASE + breathe * BOLT_ALPHA_AMP;
      suggSys.material.opacity = SUGGESTED_OPACITY_BASE + breathe * SUGGESTED_OPACITY_AMP;
      haloMaterial.opacity = HALO_OPACITY * (linkSys.material.opacity / BOLT_ALPHA_BASE);
      nodeMaterial.uniforms.uTime.value = ts;

      renderer.render(scene, camera);
    }

    // prefers-reduced-motion → ONE static frame: settled layout, one bolt roll,
    // no loop, no breathing, no particles. Hover/selection still repaint
    // manually. Otherwise setAnimationLoop, paused while the page is hidden.
    const reducedMotion = (() => {
      try { return !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches); } catch (_) { return false; }
    })();

    let disposed = false;
    if (reducedMotion) {
      settleForceSim(sim, 240);
      syncNodesAndLabels();
      linkSys.step();
      suggSys.step();
      if (haloBuffer) haloBuffer.needsUpdate = true;
      renderer.render(scene, camera);
    } else {
      renderer.setAnimationLoop(tick);
      onVisibility = () => {
        if (disposed) return;
        if (document.hidden) {
          renderer.setAnimationLoop(null);
        } else {
          lastT = -1; // resume with a fresh dt — no catch-up integration
          renderer.setAnimationLoop(tick);
        }
      };
      document.addEventListener("visibilitychange", onVisibility);
    }

    // MUST actually release the GL context — WKWebView caps live contexts (~8,
    // shared with the terminal panes). forceContextLoss after dispose is the
    // belt+braces the terminal renderer policy in main.js relies on.
    function dispose() {
      if (disposed) return;
      disposed = true;
      try { renderer.setAnimationLoop(null); } catch (_) {}
      if (onVisibility) { try { document.removeEventListener("visibilitychange", onVisibility); } catch (_) {} }
      canvas.removeEventListener("pointerdown", onPointerDown);
      canvas.removeEventListener("pointermove", onPointerMove);
      canvas.removeEventListener("pointerup", onPointerUp);
      canvas.removeEventListener("pointerleave", onPointerLeave);
      canvas.removeEventListener("click", onClick);
      canvas.removeEventListener("dblclick", onDblClick);
      canvas.removeEventListener("wheel", onWheel);
      // Release every tracked GPU resource from the SINGLE source of truth `track`
      // (the old hand-list could miss a geometry/material added later and silently
      // leak it — failBuild already used `track`; dispose now matches). Each dispose
      // is GUARDED so a throwing one (vendored fat-line internals) can never skip
      // the context release below — releasing the context is the whole point of
      // dispose(): WKWebView caps live contexts (~8, shared with the terminal
      // panes), so a skipped forceContextLoss leaks one per open/close cycle.
      for (const g of track.geometries) { try { g.dispose(); } catch (_) {} }
      for (const m of track.materials) { try { m.dispose(); } catch (_) {} }
      try { renderer.dispose(); } catch (_) {}
      try { renderer.forceContextLoss(); } catch (_) {}
      try { canvas.remove(); } catch (_) {}
      try { labelLayer.remove(); } catch (_) {}
    }

    // Drive selection from outside (edit panel ↔ graph sync). Maps note id → index.
    function setSelected(id) {
      let idx = -1;
      if (id != null) {
        for (let i = 0; i < nodeCount; i++) { if (nodes[i].id === id) { idx = i; break; } }
      }
      setSelectedIdx(idx);
    }

    // Snapshot the live sim positions by note id — the integration caches this
    // across re-renders (save/reload) and passes it back as `seedPositions`, so
    // the map keeps its shape instead of re-scrambling.
    function getPositions() {
      const out = {};
      for (let i = 0; i < nodeCount; i++) {
        if (nodes[i].id != null) out[nodes[i].id] = { x: nodes[i].x, y: nodes[i].y };
      }
      return out;
    }

    return { dispose, setSelected, getPositions };
  } catch (_) {
    failBuild();
    return null;
  }
}
