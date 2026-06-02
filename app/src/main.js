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
  head.textContent = id;
  head.onclick = () => setActive(id); // click a tile header → focus it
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
  if (gridMode && ids.length > 0) {
    host.classList.add("grid");
    const cols = Math.min(5, Math.ceil(Math.sqrt(ids.length)));
    host.style.gridTemplateColumns = `repeat(${cols}, 1fr)`;
    for (const id of ids) {
      sessions[id].el.style.display = "flex";
      sessions[id].el.classList.toggle("active", id === activeId);
    }
  } else {
    host.classList.remove("grid");
    host.style.gridTemplateColumns = "";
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
function openModal() {
  document.getElementById("f-error").textContent = "";
  const idEl = document.getElementById("f-id");
  if (!idEl.value) idEl.value = "ws-" + (Date.now() % 100000);
  modal.classList.remove("hidden");
  idEl.focus();
}
function closeModal() { modal.classList.add("hidden"); }
document.getElementById("new-btn").onclick = openModal;
document.getElementById("f-cancel").onclick = closeModal;
document.getElementById("f-create").onclick = async () => {
  const id = document.getElementById("f-id").value.trim();
  const harness = document.getElementById("f-harness").value;
  const repo = document.getElementById("f-repo").value.trim();
  const prompt = document.getElementById("f-prompt").value;
  const err = document.getElementById("f-error");
  if (!id || !repo) { err.textContent = "id and repo are required"; return; }
  if (!hasTauri()) { err.textContent = "Tauri API unavailable"; return; }
  try {
    await invoke("spawn_workspace", { id, harness, repo });
    setActive(id);
    closeModal();
    document.getElementById("f-id").value = "";
    document.getElementById("f-repo").value = "";
    document.getElementById("f-prompt").value = "";
    if (prompt) setTimeout(() => invoke("send_input", { id, data: prompt + "\n" }), 800);
  } catch (e) {
    err.textContent = String(e);
  }
};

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

pollOutput();
pollQueue();
