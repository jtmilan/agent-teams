// Agent Teams — frontend. One xterm Terminal PER workspace (no reset/replay on
// switch); PTY size synced to xterm only when it actually changes (no SIGWINCH
// feedback loop). No bundler: ESM-vendored xterm + withGlobalTauri.
import { Terminal } from "/vendor/xterm.mjs";
import { FitAddon } from "/vendor/addon-fit.mjs";

function tauriInvoke() {
  const t = window.__TAURI__;
  return t && t.core && t.core.invoke;
}
function hasTauri() { return !!tauriInvoke(); }
function invoke(cmd, args) {
  const f = tauriInvoke();
  return f ? f(cmd, args) : Promise.reject(new Error("Tauri API unavailable"));
}

const host = document.getElementById("terminal");
const sessions = {}; // id -> { term, fit, el, consumed, lastRows, lastCols }
let activeId = null;

function ensureSession(id) {
  if (sessions[id]) return sessions[id];
  const el = document.createElement("div");
  el.className = "term-pane";
  el.style.display = "none";
  const head = document.createElement("div");
  head.className = "pane-head";
  head.onclick = () => setActive(id); // click header → focus this tile
  const phId = document.createElement("span");
  phId.className = "ph-id";
  phId.textContent = id;
  const phMax = document.createElement("button");
  phMax.className = "ph-btn ph-max";
  phMax.textContent = "⤢";
  phMax.title = "Maximize / focus";
  phMax.onclick = (e) => { e.stopPropagation(); setActive(id); };
  const phClose = document.createElement("button");
  phClose.className = "ph-btn ph-close";
  phClose.textContent = "✕";
  phClose.title = "Close";
  phClose.onclick = (e) => { e.stopPropagation(); closeWorkspace(id); };
  head.append(phId, phMax, phClose);
  const mount = document.createElement("div");
  mount.className = "pane-term";
  el.append(head, mount);
  host.appendChild(el);
  const term = new Terminal({
    fontSize: 13,
    fontFamily: "Menlo, Monaco, monospace",
    cursorBlink: true,
    scrollback: 5000,
    theme: { background: "#0b0e14", foreground: "#cbd5e1" },
  });
  let fit = null;
  try { fit = new FitAddon(); term.loadAddon(fit); } catch (_) { fit = null; }
  term.open(mount);
  term.onData((d) => { if (hasTauri()) invoke("send_input", { id, data: d }); });
  const s = { term, fit, el, consumed: 0, lastRows: 0, lastCols: 0 };
  sessions[id] = s;
  return s;
}

// Fit the visible terminal; only tell the PTY to resize when rows/cols actually
// changed — prevents a resize→SIGWINCH→repaint→resize feedback loop.
function fitSession(s, id) {
  if (!s || !s.fit) return;
  try { s.fit.fit(); } catch (_) {}
  if (hasTauri() && (s.term.rows !== s.lastRows || s.term.cols !== s.lastCols)) {
    s.lastRows = s.term.rows;
    s.lastCols = s.term.cols;
    invoke("resize_pty", { id, rows: s.term.rows, cols: s.term.cols });
  }
}

let gridMode = false;
let gridCols = 0; // 0 = auto (ceil(sqrt(n)))

function setActive(id) {
  activeId = id;
  gridMode = false; // focusing a session leaves grid view
  updateGridBtn();
  document.getElementById("active-label").textContent = id ? `▸ ${id}` : "no session";
  if (id) ensureSession(id);
  relayout();
  if (id) {
    const s = sessions[id];
    requestAnimationFrame(() => { fitSession(s, id); s.term.focus(); });
  }
}

// Lay out the terminal host: grid (all sessions tiled) or focus (active only).
function relayout() {
  const ids = Object.keys(sessions);
  const colsSelEl = document.getElementById("cols-sel");
  if (gridMode && ids.length > 0) {
    host.classList.add("grid");
    const cols = gridCols > 0 ? gridCols : Math.min(5, Math.ceil(Math.sqrt(ids.length)));
    host.style.gridTemplateColumns = `repeat(${cols}, 1fr)`;
    if (colsSelEl) colsSelEl.style.display = "";
    for (const id of ids) {
      sessions[id].el.style.display = "flex";
      sessions[id].el.classList.toggle("active", id === activeId);
    }
  } else {
    host.classList.remove("grid");
    host.style.gridTemplateColumns = "";
    if (colsSelEl) colsSelEl.style.display = "none";
    for (const id of ids) {
      sessions[id].el.style.display = id === activeId ? "flex" : "none";
      sessions[id].el.classList.remove("active");
    }
  }
  requestAnimationFrame(() => {
    const visible = gridMode ? ids : activeId ? [activeId] : [];
    for (const id of visible) {
      const s = sessions[id];
      if (s) fitSession(s, id);
    }
  });
}

function updateGridBtn() {
  const b = document.getElementById("grid-btn");
  if (b) b.textContent = gridMode ? "▢ Focus" : "⊞ Grid";
}

function toggleGrid() {
  gridMode = !gridMode;
  updateGridBtn();
  relayout();
}

// Stream each session's output incrementally into its own terminal (in order,
// never reset). xterm handles partial escape sequences across writes.
async function pollOutput() {
  if (hasTauri()) {
    for (const id of Object.keys(sessions)) {
      try {
        const out = await invoke("read_output", { id });
        const s = sessions[id];
        if (s && out.length > s.consumed) {
          s.term.write(out.slice(s.consumed));
          s.consumed = out.length;
        }
      } catch (_) {}
    }
  }
  setTimeout(pollOutput, 120);
}

// ---- ranked "who needs you" rail ----
async function pollQueue() {
  if (hasTauri()) {
    try {
      const [queue, all] = await Promise.all([
        invoke("list_queue"),
        invoke("list_workspaces"),
      ]);
      renderRail(queue, all);
    } catch (_) {}
  }
  setTimeout(pollQueue, 1000);
}

function renderRail(queue, all) {
  const ul = document.getElementById("queue");
  const seen = new Set(queue.map((r) => r.id));
  const extra = (all || [])
    .filter((id) => !seen.has(id))
    .map((id) => ({ id, harness: "", state: "starting", reason: "-", needs_human: false }));
  const rows = [...queue, ...extra];
  ul.replaceChildren();
  for (const r of rows) {
    const li = document.createElement("li");
    li.className =
      "qrow" + (r.needs_human ? " needs" : "") + (r.id === activeId ? " active" : "");
    const meta = `${r.harness} ${r.state}` + (r.reason && r.reason !== "-" ? ` · ${r.reason}` : "");
    const mark = document.createElement("span");
    mark.className = "mark";
    mark.textContent = r.needs_human ? "►" : "";
    const qid = document.createElement("span");
    qid.className = "qid";
    qid.textContent = r.id;
    const qmeta = document.createElement("span");
    qmeta.className = "qmeta";
    qmeta.textContent = meta.trim();
    li.append(mark, qid, qmeta);
    li.onclick = () => setActive(r.id);
    ul.appendChild(li);
  }
}

async function focusTop() {
  if (!hasTauri()) return;
  try {
    const queue = await invoke("list_queue");
    const top = queue.find((r) => r.needs_human) || queue[0];
    if (top) setActive(top.id);
  } catch (_) {}
}

// ---- new-workspace modal ----
const modal = document.getElementById("modal");
let selectedCount = 1;

function getRecents() {
  try { return JSON.parse(localStorage.getItem("at_recent_folders") || "[]"); } catch (_) { return []; }
}
function rememberFolder(f) {
  localStorage.setItem("at_last_folder", f);
  const rec = getRecents().filter((x) => x !== f);
  rec.unshift(f);
  localStorage.setItem("at_recent_folders", JSON.stringify(rec.slice(0, 6)));
}
function renderRecents() {
  const box = document.getElementById("f-recents");
  box.replaceChildren();
  for (const f of getRecents()) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "recent-chip";
    chip.textContent = f;
    chip.title = f;
    chip.onclick = () => { document.getElementById("f-repo").value = f; };
    box.appendChild(chip);
  }
}

async function openModal() {
  document.getElementById("f-error").textContent = "";
  const repoEl = document.getElementById("f-repo");
  if (!repoEl.value) {
    repoEl.value = localStorage.getItem("at_last_folder") || "";
    if (!repoEl.value && hasTauri()) {
      try { repoEl.value = await invoke("default_folder"); } catch (_) {}
    }
  }
  renderRecents();
  modal.classList.remove("hidden");
  repoEl.focus();
}
function closeModal() { modal.classList.add("hidden"); }

document.getElementById("new-btn").onclick = openModal;
document.getElementById("f-cancel").onclick = closeModal;

document.querySelectorAll("#f-count .count-tile").forEach((btn) => {
  btn.onclick = () => {
    selectedCount = parseInt(btn.dataset.n, 10) || 1;
    document.querySelectorAll("#f-count .count-tile").forEach((b) => b.classList.toggle("active", b === btn));
  };
});

document.getElementById("f-create").onclick = async () => {
  const harness = document.getElementById("f-harness").value;
  const folder = document.getElementById("f-repo").value.trim();
  const prompt = document.getElementById("f-prompt").value;
  const err = document.getElementById("f-error");
  if (!folder) { err.textContent = "working folder is required"; return; }
  if (!hasTauri()) { err.textContent = "Tauri API unavailable"; return; }
  rememberFolder(folder);
  const base = "ws-" + (Date.now() % 100000);
  const ids = [];
  for (let i = 0; i < selectedCount; i++) {
    const id = selectedCount === 1 ? base : `${base}-${i + 1}`;
    try { await invoke("spawn_workspace", { id, harness, repo: folder }); ids.push(id); }
    catch (e) { err.textContent = String(e); }
  }
  closeModal();
  document.getElementById("f-prompt").value = "";
  if (ids.length) {
    ids.forEach(ensureSession);
    activeId = ids[0];
    gridMode = selectedCount > 1;
    updateGridBtn();
    relayout();
    if (prompt) ids.forEach((id) => setTimeout(() => invoke("send_input", { id, data: prompt + "\n" }), 900));
  }
};

// close a session: kill PTY + remove worktree (backend) + dispose terminal
async function closeWorkspace(id) {
  if (!id) return;
  if (hasTauri()) { try { await invoke("close_workspace", { id }); } catch (_) {} }
  const s = sessions[id];
  if (s) { try { s.term.dispose(); } catch (_) {} s.el.remove(); delete sessions[id]; }
  if (activeId === id) activeId = Object.keys(sessions)[0] || null;
  document.getElementById("active-label").textContent = activeId ? `▸ ${activeId}` : "no session";
  relayout();
}
const closeBtnEl = document.getElementById("close-btn");
if (closeBtnEl) closeBtnEl.onclick = () => { if (activeId) closeWorkspace(activeId); };

// ---- hotkeys ----
document.addEventListener("keydown", (e) => {
  if (e.metaKey && e.shiftKey && (e.key === "J" || e.key === "j")) {
    e.preventDefault();
    focusTop();
  } else if (e.metaKey && (e.key === "n" || e.key === "N")) {
    e.preventDefault();
    openModal();
  } else if (e.metaKey && (e.key === "g" || e.key === "G")) {
    e.preventDefault();
    toggleGrid();
  } else if (e.key === "Escape" && !modal.classList.contains("hidden")) {
    closeModal();
  }
});

// OS-global ⌘⇧J: Rust raises the window + emits "jump-to-top".
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
if (tauriEvent && tauriEvent.listen) {
  tauriEvent.listen("jump-to-top", () => focusTop());
}

// refit the active terminal on window resize (debounced; active only)
let resizeTimer;
window.addEventListener("resize", () => {
  clearTimeout(resizeTimer);
  resizeTimer = setTimeout(() => {
    const ids = gridMode ? Object.keys(sessions) : activeId ? [activeId] : [];
    for (const id of ids) {
      const s = sessions[id];
      if (s) fitSession(s, id);
    }
  }, 120);
});

const gridBtnEl = document.getElementById("grid-btn");
if (gridBtnEl) gridBtnEl.onclick = () => toggleGrid();
const colsSelEl = document.getElementById("cols-sel");
if (colsSelEl) colsSelEl.onchange = () => { gridCols = parseInt(colsSelEl.value, 10) || 0; relayout(); };

pollOutput();
pollQueue();
