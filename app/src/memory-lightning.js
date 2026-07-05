// Memory-graph "lightning" WebGL view — glowing node discs linked by flickering
// electric arcs, rendered with the vendored three.js fat-line bundle. This module
// is the RENDERER only: it takes graph-core layoutGraph output (pixel coords,
// y-down) and owns a canvas + a DOM label layer inside #graph-body. The pure jag
// math lives in lightning-core.js; integration (when to create/dispose, CSS for
// the label classes) lives in main.js. Data-in only — no fetch, no invoke.
//
// createLightningGraph({ container, layout, width, height, onHover }) returns
// { dispose() }, or null when a WebGL context cannot be created or the build
// fails — the caller falls back to the static SVG view. There is no resize
// handle: a viewport change invalidates the layout, so the caller re-layouts
// and re-creates. WKWebView caps live WebGL contexts per page (see MAX_WEBGL
// in main.js), so dispose() really releases the context (renderer.dispose() +
// forceContextLoss()), never just detaches DOM.
//
// onHover (optional): fired ONLY when the hovered node CHANGES — onHover(node,
// { x, y }) with the laid node object passed through verbatim (whatever fields
// layoutGraph put on it: id, title, degree, tags, snippet, origin, …) and its
// layout-pixel anchor; onHover(null) when the pointer leaves every node's hit
// circle (or the canvas). Never fired per frame, never debounced.
import * as THREE from "/vendor/three-lightning.mjs";
import { jaggedPath, segmentFloats, packSegments } from "./lightning-core.js";

// ---- tuning consts: colors, widths, timings, jag depth (all in one place) ----
const GENERATIONS = 3; // jaggedPath depth → 2^3 = 8 segments per arc
const MAX_JAG_PX = 26; // cap bolt wander on long edges so arcs hug their link line
const PIXEL_RATIO_CAP = 2; // retina is plenty; >2 just burns fill rate
const CLEAR_COLOR = 0x070b14; // deep-space backdrop (intentionally dark in both themes)
const CAMERA_Z = 10;

const LINK_COLOR = 0x8be9ff; // hard "link" edges: bright electric cyan
const LINK_WIDTH_PX = 2.2;
const LINK_OPACITY = 0.9;
const SUGGESTED_COLOR = 0x8a7bd8; // "suggested" edges: dim violet
const SUGGESTED_WIDTH_PX = 1.4;
const SUGGESTED_OPACITY = 0.45;

// Halo: one extra wide/faint additive pass UNDER the link arcs for glow depth.
// It shares the links' position Float32Array (morphs for free) but owns its own
// LineSegmentsGeometry, so BOTH interleaved buffers get needsUpdate per frame.
const HALO_COLOR = 0x3db8e8; // slightly deeper cyan than LINK_COLOR
const HALO_WIDTH_PX = 6;
const HALO_OPACITY = 0.1;

// Morph: each edge continuously eases between two jag targets (from → to) over
// a fixed per-edge 340–520ms period (hash of its index, so arcs never sync).
// At phase 1 the target is promoted and a fresh jag is rolled — arcs flow
// instead of popping. The fast crackle read comes from the flicker instead.
const MORPH_MIN_MS = 340;
const MORPH_MAX_MS = 520;

const PULSE_COLOR = 0xd8faff; // white-hot single-edge flash
const PULSE_WIDTH_PX = 3.5;
const PULSE_OPACITY = 0.9; // fades 0.9 → 0 over PULSE_FADE_MS
const PULSE_FADE_MS = 250;
const PULSE_GAP_MIN_MS = 1200; // next flash 1.2–1.8s after the previous one fired
const PULSE_GAP_MAX_MS = 1800;

const NODE_CORE_COLOR = 0xbfe9ff; // disc core → cyan halo falloff
const NODE_HALO_COLOR = 0x8be9ff;
const NODE_SIZE_BASE_PX = 8; // gl_PointSize = clamp(8 + degree*3, 8, 26) * pixelRatio
const NODE_SIZE_PER_DEGREE = 3;
const NODE_SIZE_MAX_PX = 26;
const NODE_PULSE_SPEED = 0.0018; // subtle per-node breathing (shader, uTime-driven)
const NODE_PULSE_DEPTH = 0.08;

// Hover isolation: hit radius = the node's disc radius + pad; non-adjacent
// edges/nodes dim, adjacency precomputed at build by matching edge endpoints
// to node positions within EPS pixels (layout emits exact-equal coords; the
// tolerance is drift insurance, not a spatial query).
const HOVER_HIT_PAD_PX = 8;
const HOVER_EPS_PX = 0.5;
const HOVER_EDGE_DIM = 0.12; // non-adjacent edges → 12% brightness
const HOVER_NODE_ADJ = 0.85; // adjacent node discs
const HOVER_NODE_REST = 0.2; // everything else

// Flicker: material-opacity modulation per frame — two detuned sines plus a
// stepped hash "noise" term (re-rolled every FLICKER_NOISE_STEP_MS) so arcs read
// as electricity, not a metronome. Links flicker harder than suggested edges.
// Depths are ~30% softer than the pre-morph build: the slow morph carries the
// motion now, flicker is only a subtle fast shimmer on top.
const FLICKER_NOISE_STEP_MS = 60;
const LINK_FLICKER_DEPTH = 0.1;
const SUGGESTED_FLICKER_DEPTH = 0.05;

// Radial-falloff glowing disc. ShaderMaterial injects position/matrices; only the
// custom per-vertex attributes need declaring. vPulse carries the breathing term
// into the fragment stage so brightness and size pulse together; vDim carries the
// hover-isolation factor (1.0 idle — mutated in place on hover change only).
const NODE_VERT = `
  attribute float aSize;
  attribute float aPhase;
  attribute float aDim;
  uniform float uTime;
  uniform float uSize;
  varying float vPulse;
  varying float vDim;
  void main() {
    float pulse = 1.0 - ${NODE_PULSE_DEPTH} + ${NODE_PULSE_DEPTH} * sin(uTime * ${NODE_PULSE_SPEED} + aPhase * 6.2831853);
    vPulse = pulse;
    vDim = aDim;
    vec4 mv = modelViewMatrix * vec4(position, 1.0);
    gl_PointSize = aSize * uSize * pulse;
    gl_Position = projectionMatrix * mv;
  }
`;
// Falloff edges pushed past the sprite rim (1.12) and the halo mix widened
// (0.8): a slightly larger, softer glow tail at the same gl_PointSize — alpha
// at the rim is ~0.001 so the square sprite edge stays invisible.
const NODE_FRAG = `
  uniform vec3 uCore;
  uniform vec3 uHalo;
  varying float vPulse;
  varying float vDim;
  void main() {
    vec2 d = gl_PointCoord - vec2(0.5);
    float r = length(d) * 2.0; // 0 at the disc center → 1 at the sprite edge
    float alpha = 1.0 - smoothstep(0.0, 1.12, r);
    alpha *= alpha; // sharpen: hot core, soft halo tail
    vec3 col = mix(uCore, uHalo, smoothstep(0.0, 0.8, r));
    gl_FragColor = vec4(col * vPulse * vDim, alpha * vPulse * vDim);
  }
`;

// Cheap deterministic 0..1 hash (the classic fract(sin(x)*K) trick) — used for
// per-edge morph periods, stagger offsets, node phases, and flicker noise.
function hash01(x) {
  const s = Math.sin(x * 127.1 + 311.7) * 43758.5453123;
  return s - Math.floor(s);
}

// Standard quadratic ease-in-out for the jag morph — zero velocity at both jag
// targets so promotions never show a kink.
function easeInOutQuad(x) {
  return x < 0.5 ? 2 * x * x : 1 - ((-2 * x + 2) ** 2) / 2;
}

// Build one batched fat-line system: ONE preallocated Float32Array holding every
// edge's jagged polyline as consecutive segment pairs, ONE LineSegmentsGeometry,
// ONE LineMaterial. setPositions runs exactly ONCE, at build time: the vendored
// LineSegmentsGeometry wraps a Float32Array directly (no copy) in a single
// InstancedInterleavedBuffer shared by instanceStart/instanceEnd, so each edge's
// fixed subarray slot aliases GPU-source memory. Per frame the morph rewrites
// slots in place and flips that one buffer's needsUpdate — no attribute re-wrap,
// no bounds recompute (frustumCulled=false everywhere; bounds are never read).
//
// Morph state: TWO more preallocated arrays (from/to jag targets) with the same
// per-edge slot layout. Each frame writes lerp(from, to, easeInOutQuad(phase))
// into the live GPU slot; at phase 1 the from/to SUBARRAY REFS swap (zero copy)
// and a fresh jag rolls into `to`. Zero per-frame allocation.
//
// Colors: setColors also runs exactly ONCE — verified against the vendored
// bundle: for a Float32Array input it does `e = t` (wraps, does NOT copy) into
// `new InstancedInterleavedBuffer(e, 6, 1)` shared by instanceColorStart/
// instanceColorEnd — so `colors` IS the buffer's .array. It starts all-ones
// (vertexColors multiply the material color, so appearance is unchanged) and
// hover isolation mutates per-edge slots in place + flips ITS buffer's
// needsUpdate, on hover CHANGE only — never per frame.
// `track` collects the geometry/material for mid-build failure cleanup.
function buildArcSystem(edges, colorHex, widthPx, opacity, viewW, viewH, track) {
  const count = edges.length;
  const totalFloats = segmentFloats(count, GENERATIONS);
  const floatsPerEdge = segmentFloats(1, GENERATIONS);
  const positions = new Float32Array(totalFloats);
  const fromArr = new Float32Array(totalFloats);
  const toArr = new Float32Array(totalFloats);
  const colors = new Float32Array(totalFloats).fill(1);
  const slots = [];
  const fromSlots = [];
  const toSlots = [];
  const colorSlots = [];
  const period = new Float64Array(count);
  const startAt = new Float64Array(count);
  const onePath = [null]; // reusable holder so packSegments never forces an array per jag

  const jagInto = (i, dst) => {
    const e = edges[i];
    onePath[0] = jaggedPath(e.x1, e.y1, e.x2, e.y2, { generations: GENERATIONS, maxOffset: MAX_JAG_PX });
    packSegments(onePath, dst);
    onePath[0] = null;
  };

  for (let i = 0; i < count; i++) {
    slots.push(positions.subarray(i * floatsPerEdge, (i + 1) * floatsPerEdge));
    fromSlots.push(fromArr.subarray(i * floatsPerEdge, (i + 1) * floatsPerEdge));
    toSlots.push(toArr.subarray(i * floatsPerEdge, (i + 1) * floatsPerEdge));
    colorSlots.push(colors.subarray(i * floatsPerEdge, (i + 1) * floatsPerEdge));
    period[i] = MORPH_MIN_MS + hash01(i * 7.13 + widthPx) * (MORPH_MAX_MS - MORPH_MIN_MS);
    startAt[i] = -1; // stamped from the loop clock on the first tick (staggered by index)
    jagInto(i, fromSlots[i]);
    jagInto(i, toSlots[i]);
    slots[i].set(fromSlots[i]); // phase-0 frame (also THE frame in reduced motion)
  }

  const geometry = new THREE.LineSegmentsGeometry();
  track.geometries.push(geometry);
  // ONE-TIME uploads. Verified against the vendored bundle: for Float32Array
  // input BOTH setPositions and setColors wrap (`e = t`, no copy) into an
  // InstancedInterleavedBuffer — so `positions`/`colors` ARE the buffers'
  // .array and the per-edge slots stay live. Never call either again.
  if (count > 0) {
    geometry.setPositions(positions);
    geometry.setColors(colors);
  }
  // instanceStart/instanceEnd share ONE interleaved buffer (colors likewise);
  // flagging a buffer dirty re-uploads both of its attributes.
  const instanceBuffer = count > 0 ? geometry.attributes.instanceStart.data : null;
  const colorBuffer = count > 0 ? geometry.attributes.instanceColorStart.data : null;
  const material = new THREE.LineMaterial({
    color: colorHex,
    linewidth: widthPx,
    transparent: true,
    opacity,
    vertexColors: true, // per-segment hover dimming multiplies the base color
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

  // Per-frame morph: every edge's live slot gets an in-place eased lerp between
  // its two jag targets — a few hundred float writes, ONE buffer-dirty flag.
  // Promotions (phase ≥ 1) swap the from/to subarray refs and re-roll `to`.
  // `startAt = t` on promotion (not += period): after a hidden-tab clock jump
  // the edge starts ONE fresh morph instead of fast-forwarding through missed
  // ones; per-edge periods differ, so promotions never re-sync.
  const step = (t) => {
    if (count === 0) return;
    for (let i = 0; i < count; i++) {
      if (startAt[i] < 0) startAt[i] = t - hash01(i * 3.7) * period[i]; // stagger initial phases
      let phase = (t - startAt[i]) / period[i];
      if (phase >= 1) {
        const tmp = fromSlots[i];
        fromSlots[i] = toSlots[i];
        toSlots[i] = tmp;
        jagInto(i, toSlots[i]);
        startAt[i] = t;
        phase = 0;
      }
      const k = easeInOutQuad(phase);
      const from = fromSlots[i];
      const to = toSlots[i];
      const live = slots[i];
      for (let j = 0; j < floatsPerEdge; j++) live[j] = from[j] + (to[j] - from[j]) * k;
    }
    instanceBuffer.needsUpdate = true;
  };

  return { count, positions, slots, colors, colorSlots, colorBuffer, geometry, material, mesh, step, baseOpacity: opacity };
}

// Create the lightning view inside `container` (#graph-body — position:relative,
// overflow:hidden). `layout` is graph-core layoutGraph output; width/height are
// the container's CSS-pixel size (world coords == layout pixel coords, y-down).
// `onHover` is the optional hover callback documented at the top of the file.
// Returns { dispose } or null if WebGL is unavailable or the build throws.
export function createLightningGraph({ container, layout, width, height, onHover }) {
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

    // Arcs: two batched systems (bright links over dim suggested) plus a halo
    // underlay for the links, plus a tiny system holding ONE edge for the
    // white-hot pulse flash. Draw calls: suggested + halo + links + pulse +
    // node points = 5 (≤ 6 budget).
    const linkEdges = allEdges.filter((e) => !e.suggested);
    const suggEdges = allEdges.filter((e) => e.suggested);
    const linkSys = buildArcSystem(linkEdges, LINK_COLOR, LINK_WIDTH_PX, LINK_OPACITY, viewW, viewH, track);
    const suggSys = buildArcSystem(suggEdges, SUGGESTED_COLOR, SUGGESTED_WIDTH_PX, SUGGESTED_OPACITY, viewW, viewH, track);

    // Halo pass: SHARES linkSys.positions and linkSys.colors. Each setPositions/
    // setColors call wraps its own InstancedInterleavedBuffer around the array
    // you pass, so this geometry holds a SECOND buffer view over the SAME
    // storage — morph and hover-dim data are written once, but BOTH views'
    // needsUpdate flags must flip for the GPU copies to follow.
    const haloGeometry = new THREE.LineSegmentsGeometry();
    track.geometries.push(haloGeometry);
    if (linkSys.count > 0) {
      haloGeometry.setPositions(linkSys.positions);
      haloGeometry.setColors(linkSys.colors);
    }
    const haloBuffer = linkSys.count > 0 ? haloGeometry.attributes.instanceStart.data : null;
    const haloColorBuffer = linkSys.count > 0 ? haloGeometry.attributes.instanceColorStart.data : null;
    const haloMaterial = new THREE.LineMaterial({
      color: HALO_COLOR,
      linewidth: HALO_WIDTH_PX,
      transparent: true,
      opacity: HALO_OPACITY,
      vertexColors: true, // dims per segment with the links (shared color array)
      blending: THREE.AdditiveBlending,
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

    const pulsePositions = new Float32Array(segmentFloats(1, GENERATIONS));
    const pulseGeometry = new THREE.LineSegmentsGeometry();
    track.geometries.push(pulseGeometry);
    // Same one-time-wrap deal as buildArcSystem: pulsePositions IS the GPU-source
    // array from here on; per-pulse updates rewrite it and flip needsUpdate.
    pulseGeometry.setPositions(pulsePositions);
    const pulseBuffer = pulseGeometry.attributes.instanceStart.data;
    const pulseMaterial = new THREE.LineMaterial({
      color: PULSE_COLOR,
      linewidth: PULSE_WIDTH_PX,
      transparent: true,
      opacity: 0,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(pulseMaterial);
    pulseMaterial.worldUnits = false;
    pulseMaterial.side = THREE.DoubleSide;
    pulseMaterial.resolution.set(viewW, viewH);
    const pulseMesh = new THREE.LineSegments2(pulseGeometry, pulseMaterial);
    pulseMesh.frustumCulled = false;
    pulseMesh.visible = false;

    suggSys.mesh.renderOrder = 0; // dim arcs under
    haloMesh.renderOrder = 1; // wide faint glow under the bright links
    linkSys.mesh.renderOrder = 2; // bright arcs over
    pulseMesh.renderOrder = 3; // flash over both
    scene.add(suggSys.mesh);
    scene.add(haloMesh);
    scene.add(linkSys.mesh);
    scene.add(pulseMesh);

    // Nodes: ONE THREE.Points — radial-falloff glowing discs, per-vertex size from
    // degree, per-vertex random phase for the subtle shader breathing, per-vertex
    // dim factor for hover isolation (all 1.0 until a hover happens).
    const nodeCount = nodes.length;
    const nodePos = new Float32Array(nodeCount * 3);
    const nodeSize = new Float32Array(nodeCount);
    const nodePhase = new Float32Array(nodeCount);
    const nodeDim = new Float32Array(nodeCount).fill(1);
    for (let i = 0; i < nodeCount; i++) {
      const nd = nodes[i];
      nodePos[i * 3] = nd.x;
      nodePos[i * 3 + 1] = nd.y;
      nodePos[i * 3 + 2] = 0;
      const px = NODE_SIZE_BASE_PX + ((nd.degree || 0) * NODE_SIZE_PER_DEGREE);
      nodeSize[i] = Math.min(NODE_SIZE_MAX_PX, Math.max(NODE_SIZE_BASE_PX, px));
      nodePhase[i] = hash01(i * 12.9898 + 4.1414);
    }
    const nodeGeometry = new THREE.BufferGeometry();
    track.geometries.push(nodeGeometry);
    nodeGeometry.setAttribute("position", new THREE.BufferAttribute(nodePos, 3));
    nodeGeometry.setAttribute("aSize", new THREE.BufferAttribute(nodeSize, 1));
    nodeGeometry.setAttribute("aPhase", new THREE.BufferAttribute(nodePhase, 1));
    const nodeDimAttr = new THREE.BufferAttribute(nodeDim, 1);
    nodeGeometry.setAttribute("aDim", nodeDimAttr);
    const nodeMaterial = new THREE.ShaderMaterial({
      uniforms: {
        uTime: { value: 0 },
        uSize: { value: pixelRatio },
        uCore: { value: new THREE.Color(NODE_CORE_COLOR) },
        uHalo: { value: new THREE.Color(NODE_HALO_COLOR) },
      },
      vertexShader: NODE_VERT,
      fragmentShader: NODE_FRAG,
      transparent: true,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
      depthTest: false,
    });
    track.materials.push(nodeMaterial);
    const nodePoints = new THREE.Points(nodeGeometry, nodeMaterial);
    nodePoints.frustumCulled = false;
    nodePoints.renderOrder = 4;
    nodePoints.visible = nodeCount > 0;
    scene.add(nodePoints);

    // Labels: DOM, not WebGL. Structure only — the integration lane styles
    // .lightning-labels / .lightning-label (transform/offset live in CSS);
    // per-node left/top stay inline because they're data, not style. Hover
    // isolation only toggles the "dim"/"hot" classes on these elements.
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

    // Adjacency, precomputed at build: match each edge endpoint back to a node
    // index (layout emits edge coords copied from node coords, so this is an
    // exact match with HOVER_EPS_PX drift insurance). O(E·N) once — memory
    // graphs are tens-to-hundreds of nodes; not worth a spatial index.
    const nodeIndexAt = (x, y) => {
      for (let i = 0; i < nodeCount; i++) {
        if (Math.abs(nodes[i].x - x) <= HOVER_EPS_PX && Math.abs(nodes[i].y - y) <= HOVER_EPS_PX) return i;
      }
      return -1;
    };
    const linkAdj = []; // node index → link-system edge indices
    const suggAdj = []; // node index → suggested-system edge indices
    const adjNodes = []; // node index → Set of adjacent node indices
    for (let i = 0; i < nodeCount; i++) {
      linkAdj.push([]);
      suggAdj.push([]);
      adjNodes.push(new Set());
    }
    const indexEdges = (edges, adj) => {
      for (let i = 0; i < edges.length; i++) {
        const a = nodeIndexAt(edges[i].x1, edges[i].y1);
        const b = nodeIndexAt(edges[i].x2, edges[i].y2);
        if (a >= 0) adj[a].push(i);
        if (b >= 0 && b !== a) adj[b].push(i);
        if (a >= 0 && b >= 0 && a !== b) {
          adjNodes[a].add(b);
          adjNodes[b].add(a);
        }
      }
    };
    indexEdges(linkEdges, linkAdj);
    indexEdges(suggEdges, suggAdj);

    // Pulse state: every 1.2–1.8s flash one random link arc white-hot, fading over
    // PULSE_FADE_MS. While the pulse is live, the arc's CURRENT slot is re-copied
    // into the pulse buffer every frame — the source arc morphs continuously, and
    // the flash must track it instead of visibly detaching. While a node is
    // hovered, only its adjacent link edges are eligible (pulse pauses entirely
    // on a node with no link edges).
    let nextPulseAt = -1;
    let pulseStartedAt = -1;
    let pulseIdx = -1;
    const pulseGap = () => PULSE_GAP_MIN_MS + Math.random() * (PULSE_GAP_MAX_MS - PULSE_GAP_MIN_MS);

    // ---- hover isolation ----------------------------------------------------
    // Colors/attributes are rewritten ONLY here (on hover change), never per
    // frame — so the isolated look survives every morph tick untouched, and the
    // per-frame cost of hovering is zero.
    let hoveredIdx = -1;

    const fillEdgeColors = (sys, adjList) => {
      if (sys.count === 0) return;
      if (!adjList) {
        sys.colors.fill(1);
      } else {
        sys.colors.fill(HOVER_EDGE_DIM);
        for (const i of adjList) sys.colorSlots[i].fill(1);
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
      // A mid-fade flash on a now-dimmed edge breaks the isolation — kill it and
      // let the next tick re-arm (restricted to adjacent edges while hovering).
      if (pulseStartedAt >= 0 && hovering && !linkAdj[idx].includes(pulseIdx)) {
        pulseMesh.visible = false;
        pulseMaterial.opacity = 0;
        pulseStartedAt = -1;
        nextPulseAt = -1;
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
          else onHover(nodes[idx], { x: nodes[idx].x, y: nodes[idx].y });
        } catch (_) {} // a broken callback must never take down the render loop
      }
    };

    // Hit-test in 2D pixel space (canvas CSS px == layout px): nearest node
    // whose hit circle (disc radius + pad) contains the pointer.
    const onPointerMove = (ev) => {
      const rect = canvas.getBoundingClientRect();
      const px = ev.clientX - rect.left;
      const py = ev.clientY - rect.top;
      let best = -1;
      let bestD = Infinity;
      for (let i = 0; i < nodeCount; i++) {
        const d = Math.hypot(nodes[i].x - px, nodes[i].y - py);
        if (d <= nodeSize[i] / 2 + HOVER_HIT_PAD_PX && d < bestD) {
          bestD = d;
          best = i;
        }
      }
      setHovered(best);
    };
    const onPointerLeave = () => setHovered(-1);
    canvas.addEventListener("pointermove", onPointerMove);
    canvas.addEventListener("pointerleave", onPointerLeave);

    const flicker = (t, base, depth) => {
      const s = (Math.sin(t * 0.0045) + Math.sin(t * 0.0113 + 1.7)) * 0.5; // ~-1..1, detuned
      const n = hash01(Math.floor(t / FLICKER_NOISE_STEP_MS) * 0.6180339) - 0.5; // stepped noise
      const v = base * (1 - depth + depth * (0.5 + 0.5 * s) + depth * n);
      return Math.min(1, Math.max(0, v));
    };

    function tick(t) {
      linkSys.step(t);
      suggSys.step(t);
      // The halo's buffer is a second view over linkSys.positions — the floats
      // are already morphed; only this view's dirty flag still needs flipping.
      if (haloBuffer) haloBuffer.needsUpdate = true;

      linkSys.material.opacity = flicker(t, linkSys.baseOpacity, LINK_FLICKER_DEPTH);
      suggSys.material.opacity = flicker(t + 977, suggSys.baseOpacity, SUGGESTED_FLICKER_DEPTH);
      // Halo shimmers in lockstep with the links, scaled to its own base level.
      haloMaterial.opacity = HALO_OPACITY * (linkSys.material.opacity / LINK_OPACITY);
      nodeMaterial.uniforms.uTime.value = t;

      if (linkSys.count > 0) {
        if (nextPulseAt < 0) {
          nextPulseAt = t + pulseGap();
        } else if (pulseStartedAt < 0 && t >= nextPulseAt) {
          if (hoveredIdx >= 0) {
            const cand = linkAdj[hoveredIdx];
            if (cand.length === 0) {
              nextPulseAt = t + pulseGap(); // hovered node has no link edges: pulse pauses
            } else {
              pulseIdx = cand[Math.min(cand.length - 1, Math.floor(Math.random() * cand.length))];
              pulseStartedAt = t;
              pulseMesh.visible = true;
            }
          } else {
            pulseIdx = Math.min(linkSys.count - 1, Math.floor(Math.random() * linkSys.count));
            pulseStartedAt = t;
            pulseMesh.visible = true;
          }
        }
        if (pulseStartedAt >= 0) {
          const k = (t - pulseStartedAt) / PULSE_FADE_MS;
          if (k >= 1) {
            pulseMesh.visible = false;
            pulseStartedAt = -1;
            nextPulseAt = t + pulseGap();
          } else {
            // after step(t) above, slots[pulseIdx] holds this frame's morphed jag
            pulsePositions.set(linkSys.slots[pulseIdx]);
            pulseBuffer.needsUpdate = true;
            pulseMaterial.opacity = PULSE_OPACITY * (1 - k);
          }
        }
      }

      renderer.render(scene, camera);
    }

    // prefers-reduced-motion → ONE static frame: jagged arcs, no loop, no morph,
    // no flicker, no pulse. Hover isolation still works — applyHover re-renders
    // a single frame manually on each hover change. Otherwise setAnimationLoop,
    // paused while the page is hidden.
    const reducedMotion = (() => {
      try { return !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches); } catch (_) { return false; }
    })();

    let disposed = false;
    if (reducedMotion) {
      renderer.render(scene, camera);
    } else {
      renderer.setAnimationLoop(tick);
      onVisibility = () => {
        if (disposed) return;
        if (document.hidden) renderer.setAnimationLoop(null);
        else renderer.setAnimationLoop(tick);
      };
      document.addEventListener("visibilitychange", onVisibility);
    }

    // MUST actually release the GL context — WKWebView caps live contexts (~8,
    // shared with the terminal panes). forceContextLoss after dispose is the
    // belt+braces the terminal renderer policy in main.js relies on.
    function dispose() {
      if (disposed) return;
      disposed = true;
      renderer.setAnimationLoop(null);
      if (onVisibility) document.removeEventListener("visibilitychange", onVisibility);
      canvas.removeEventListener("pointermove", onPointerMove);
      canvas.removeEventListener("pointerleave", onPointerLeave);
      linkSys.geometry.dispose();
      linkSys.material.dispose();
      suggSys.geometry.dispose();
      suggSys.material.dispose();
      haloGeometry.dispose();
      haloMaterial.dispose();
      pulseGeometry.dispose();
      pulseMaterial.dispose();
      nodeGeometry.dispose();
      nodeMaterial.dispose();
      renderer.dispose();
      try { renderer.forceContextLoss(); } catch (_) {}
      canvas.remove();
      labelLayer.remove();
    }

    return { dispose };
  } catch (_) {
    failBuild();
    return null;
  }
}
