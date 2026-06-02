// Agent Teams — frontend (Plan 02-02 terminal + 02-03 queue/modal/hotkey).
// No bundler: ESM-vendored xterm + withGlobalTauri's window.__TAURI__.
import { Terminal } from "/vendor/xterm.mjs";
import { FitAddon } from "/vendor/addon-fit.mjs";

// Read the Tauri bridge at call time (not once at load) so injection timing
// can't strand us with a null invoke for the whole session.
function tauriInvoke() {
  const t = window.__TAURI__;
  return t && t.core && t.core.invoke;
}
function hasTauri() { return !!tauriInvoke(); }
function invoke(cmd, args) {
  const f = tauriInvoke();
  return f ? f(cmd, args) : Promise.reject(new Error("Tauri API unavailable"));
}

const term = new Terminal({
  fontSize: 13,
  fontFamily: "Menlo, Monaco, monospace",
  cursorBlink: true,
  theme: { background: "#0b0e14", foreground: "#cbd5e1" },
});
let fit = null;
try { fit = new FitAddon(); term.loadAddon(fit); } catch (_) { fit = null; }
term.open(document.getElementById("terminal"));
const doFit = () => {
  try { fit && fit.fit(); } catch (_) {}
  // sync the PTY to the UI terminal so the harness TUI paints at the right size
  if (activeId && hasTauri()) {
    invoke("resize_pty", { id: activeId, rows: term.rows, cols: term.cols });
  }
};
window.addEventListener("resize", doFit);
// refit whenever the terminal container actually changes size (window, layout)
try {
  const ro = new ResizeObserver(() => doFit());
  ro.observe(document.getElementById("terminal"));
} catch (_) {}
setTimeout(doFit, 0); // first fit after layout settles (activeId is declared below)

let activeId = null;
const consumed = {}; // id -> output chars already written to the terminal

term.onData((d) => { if (activeId && hasTauri()) invoke("send_input", { id: activeId, data: d }); });

function setActive(id) {
  activeId = id;
  consumed[id] = 0;
  term.reset();
  document.getElementById("active-label").textContent = id ? `▸ ${id}` : "no session";
  doFit();
}

async function pollOutput() {
  if (activeId && hasTauri()) {
    try {
      const out = await invoke("read_output", { id: activeId });
      const prev = consumed[activeId] || 0;
      if (out.length > prev) {
        term.write(out.slice(prev));
        consumed[activeId] = out.length;
      }
    } catch (_) {}
  }
  setTimeout(pollOutput, 150);
}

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
    if (prompt) setTimeout(() => invoke("send_input", { id, data: prompt + "\n" }), 700);
  } catch (e) {
    err.textContent = String(e);
  }
};

// ---- hotkeys (in-app; OS-global summon is a v1 follow-on via global-shortcut plugin) ----
document.addEventListener("keydown", (e) => {
  if (e.metaKey && e.shiftKey && (e.key === "J" || e.key === "j")) {
    e.preventDefault();
    focusTop();
  } else if (e.metaKey && (e.key === "n" || e.key === "N")) {
    e.preventDefault();
    openModal();
  } else if (e.key === "Escape" && !modal.classList.contains("hidden")) {
    closeModal();
  }
});

if (!hasTauri()) {
  term.write("\x1b[31mTauri API unavailable — launch with `bun run tauri dev`.\x1b[0m\r\n");
} else {
  term.write('Agent Teams. Click "+ New" (or ⌘N) to start an agent.\r\n');
  term.write("⌘⇧J jumps to the agent that needs you.\r\n\r\n");
}
// OS-global ⌘⇧J: the Rust side raises the window and emits "jump-to-top".
// (The in-app ⌘⇧J keydown above still works when the window is focused.)
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
if (tauriEvent && tauriEvent.listen) {
  tauriEvent.listen("jump-to-top", () => focusTop());
}

pollOutput();
pollQueue();
