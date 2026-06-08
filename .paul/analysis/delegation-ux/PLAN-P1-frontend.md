# PLAN — P1 Delegation UX, FRONTEND lane

*Scope: `app/src/index.html` + `app/src/main.js` + `app/src/styles.css` only. Implements the
SYNTHESIS "P1 — make it callable + safe-feeling" items that are pure webview UI:*

- **P1.5** Human **Delegate** toolbar button + modal (forked from Bridge) → `invoke("delegate", …)`.
- **P1.6** **Stop all workers** kill-switch in the Delegations panel → `invoke("delegate_stop")`.
- **P1.7** **Arm autonomous delegation** gate UI (read prerequisite state + a single honest *write*).

**P1.8 (when-to-delegate nudge) is BACKEND-owned and out of this lane** — its injection site is the
supervisor hook stager, not the webview (see §7). Captured here only as a cross-plan dependency so the
P1 artifact is complete.

Every file:line below was read against the working tree on `fix/bridge-orchestrate`. All model/worker-derived
strings render via `textContent` (never `innerHTML`). The plan adds **zero** new dependencies.

---

## 0. The load-bearing ground-truth corrections (read before coding)

1. **`parent_id` is a PANE id, not a workspace id.** The task brief says "parent_id = the active
   workspace's pane id." The backend `socket_delegate` checks
   `parent_known = st.sups.lock().contains_key(parent_id)` (`lib.rs:3306`) and `sups` is keyed by the
   **pane** id (`Supervisor::spawn` keys on `spec.id`; `close_workspace` removes by pane id). The frontend
   holds the focused pane id in **`activeId`** (`main.js:36`, set in `setActiveWs` `main.js:1520` to
   `ws.paneIds[0]`). `activeWs` (`main.js:40`) is the *workspace* grouping id and would fail
   `parent_known` → silent `UNKNOWN_WORKSPACE`. **Use `activeId`, guarded for liveness** (it can be a
   corpse in `deadPanes`). Resolution helper (used by `openDelegate`):

   ```js
   // The delegate parent must be a LIVE pane id the backend knows (sups is keyed by pane id).
   // Prefer the focused pane; fall back to the first live pane of the active workspace.
   function delegateParentId() {
     if (activeId && sessions[activeId] && !deadPanes.has(activeId)) return activeId;
     const live = bridgeLivePanes(); // already excludes corpses (main.js:2155)
     return live.length ? live[0].id : null;
   }
   ```

2. **A default build refuses delegation** with `DELEGATE_UNAVAILABLE` (`lib.rs:3350`, triple-gate). The
   modal must **read gate state on open and disable "Delegate →" when unarmed** (with the honest reason),
   not fire into a backend refusal. This drives the cross-plan requirement that **`delegate` is
   ALWAYS-COMPILED** (returns the clean refusal) — see §6.

3. **CSS layout is ID-selectored.** `#modal, #bridge, #speak` at `styles.css:296` is the fixed/inset/scrim/
   flex-center overlay rule. A new `#delegate` div is **invisible/unpositioned** unless added to that
   selector (or given inline layout like the Settings overlay did). We fork the Bridge *markup* into
   index.html, so adding `#delegate` to line 296 is the clean fix.

4. **`allow_mutations` is NOT delegation-specific.** It also gates every Phase-B mutation tool
   (`team_send_input`, `team_focus_workspace`, …) inside `handle_socket_request` (`lib.rs:3193`). So the
   arming WRITE must flip **only `autonomy_ceiling`** (the delegation-only gate); `allow_mutations` and
   `delegate-live` are shown READ-ONLY. See §5 + the security note.

---

## 1. Cross-plan dependency table (must match the BACKEND plan exactly)

The frontend calls these via `invoke()` (the webview never dials the UDS socket — only out-of-process
clients like `trigger-delegate.py` do). All commands/events/keys here are **TBD-confirmed by the backend
plan**; if a name differs there, this is the single place to reconcile.

| # | Kind | Name | Args (camelCase, Tauri auto-maps) | Returns / Payload | Frontend caller | Backend notes |
|---|---|---|---|---|---|---|
| C1 | command | `delegate` | `{ parentId: string, goal: string, maxWorkers?: number, depth?: number }` | `{ run_id, workers }` on accept; **throws** the `response_code` string on refusal (`DELEGATE_UNAVAILABLE` / `MUTATIONS_DISABLED` / `AUTONOMY_DISABLED` / `UNKNOWN_WORKSPACE` / `DELEGATION_IN_FLIGHT`) | `submitDelegate()` §3 | **MUST be always-compiled** (like `reveal_path`), wrapping `socket_delegate(app, parentId, goal, maxWorkers, depth)`. cfg-gating it OUT of `generate_handler!` makes `invoke` throw "command not found" — wrong UX. The `delegate-live` gate lives *inside* `socket_delegate` already. **CASING CONTRACT (D3 below):** the Rust params MUST be named exactly `parent_id`, `goal`, `max_workers`, `depth` so Tauri v2's auto snake_case↔camelCase mapping resolves the JS `parentId`/`maxWorkers`. |
| C2 | command | `delegate_stop` | `{}` (none) | `Ok(())` | `stopAllWorkers()` §4 | Sets `delegate_cancel = true` (the inert `AtomicBool`, `lib.rs:89`). **Open Q (see §4):** does it ALSO terminate live worker PIDs, or only set the flag the `cancelled()` closure reads each phase (`lib.rs:3612`)? Drives the toast copy. Always-compiled; safe no-op when no run in flight. |
| C3 | command | `delegate_gate_status` | `{}` (none) | `{ allow_mutations: bool, autonomy_ceiling: u8, delegate_live: bool, in_flight: bool }` | `refreshDelegateGate()` §5 + §3 | Mirror of `mcp_http_status` (`lib.rs:778`). **`delegate_live` MUST bake in `cfg!(feature="delegate-live")`** — the webview has no other way to know the compile-time feature. `in_flight` = `delegation_in_flight.lock().is_some()` (`lib.rs:3325`) so Stop/modal know a run is live even during the pre-worker orchestrate window. |
| C4 | command | `delegate_set_autonomy` | `{ ceiling: number }` (0 or 1 for the MVP) | `Ok(())` | `armSetAutonomy()` §5 | Mirror `mcp_http_set_enabled` (`lib.rs:796`): read-modify-write the WHOLE `McpConfig` so `allow_mutations`/`http_enabled` survive untouched (`core/mcp/src/lib.rs:510`). **Writes ONLY `autonomy_ceiling`** — never `allow_mutations`. Takes effect immediately (re-read per request). |
| E1 | event | `delegate-worker-log` | — | `{ run_id, worker, line }` | **exists** (`main.js:3511`) | unchanged |
| E2 | event | `delegate-worker-status` | — | `{ run_id?, worker, status, repo? }` | **exists** (`main.js:3522`) | unchanged |
| E3 | event | `delegate-run-result` | — | `{ run_id, verdict, path, digest }` | **exists** (`main.js:3540`, P0.2) | unchanged |

**Two backend decisions this plan is built around (flag if the backend plan disagrees):**
- **D1 — `delegate` always-compiled.** Resolves both default-build modal UX (clean refusal, not
  "command not found") AND the task's "Tauri #[command]s can't be cfg'd out trivially" constraint. The
  feature gate already lives *inside* `socket_delegate`.
- **D2 — arming writes only `autonomy_ceiling`.** `allow_mutations` and `delegate-live` are READ-ONLY in
  the UI. If the backend wants a writable `allow_mutations` toggle, it is a **separate** command with its
  own confirm + blast-radius label, never folded into the one-click "Arm."
- **D3 — Tauri arg casing is load-bearing.** Every existing `invoke` in this repo passes single-word args
  (`{ enabled }`, `{ repo, label }`, `{ panes, goal }`) — none exercises the multi-word camelCase→snake_case
  path. C1/C4 DO (`parentId`→`parent_id`, `maxWorkers`→`max_workers`, `ceiling`→`ceiling`). Tauri v2 maps
  these automatically **iff** the Rust params are snake_case as named in C1/C4. The two plans MUST NOT drift
  on casing. Do **not** "play safe" by snake_casing the JS keys — that breaks the camelCase JS convention
  and Tauri v2 won't match a snake_case JS key to a snake_case Rust param by default.

---

## 2. P1.5 — index.html: the Delegate toolbar button + the Delegate modal

### 2a. Toolbar button (mirror `#bridge-btn`)

**Current** (`app/src/index.html:69-70`):
```html
            <button id="bridge-btn" title="Bridge — one goal → a tailored task per pane (⌘⇧O)"><svg class="icon" aria-hidden="true"><use href="#i-crosshair"/></svg> Bridge</button>
            <button id="delegations-btn" title="Delegations — watch delegate workers live"><svg class="icon" aria-hidden="true"><use href="#i-radio"/></svg> Delegations<span id="dg-badge" class="dg-badge hidden"></span></button>
```

**Proposed** — insert a `#delegate-btn` BETWEEN them (Delegate sits next to Bridge; Delegations stays the
rightmost watch surface). Use the `#i-zap` icon (distinct from Bridge's `#i-crosshair`; `i-zap` exists in
the sprite and reads as "spawn/fire", reinforcing throwaway-workers ≠ your-panes):
```html
            <button id="bridge-btn" title="Bridge — one goal → a tailored task per pane (⌘⇧O)"><svg class="icon" aria-hidden="true"><use href="#i-crosshair"/></svg> Bridge</button>
            <button id="delegate-btn" title="Delegate — spawn throwaway workers for a goal; one merged result returns"><svg class="icon" aria-hidden="true"><use href="#i-zap"/></svg> Delegate</button>
            <button id="delegations-btn" title="Delegations — watch delegate workers live"><svg class="icon" aria-hidden="true"><use href="#i-radio"/></svg> Delegations<span id="dg-badge" class="dg-badge hidden"></span></button>
```
**Why:** Bridge and Delegate adjacency teaches the pair; the distinct icon + title ("spawn throwaway
workers" vs "a task per pane") is the first mental-model separator (E-model §1).

### 2b. The Delegate modal (FORK the Bridge modal, then SIMPLIFY)

**Reference** (the Bridge modal we fork, `index.html:144-165`): goal textarea + per-pane focus rows +
preview + auto-synth toggle + Synthesize/Dispatch buttons. **We strip everything except the goal**, add a
worker-count chip-row, a gate strip, and the trust line.

**Proposed** — insert a new `#delegate` overlay immediately AFTER the Bridge modal block (after
`index.html:165`, before `#delegations` at :167):
```html
    <div id="delegate" class="hidden" role="dialog" aria-modal="true" aria-labelledby="dl-title">
      <div class="modal-card">
        <h2 id="dl-title"><svg class="icon" aria-hidden="true"><use href="#i-zap"/></svg> Delegate — spawn throwaway workers</h2>
        <p class="modal-sub">Your agent's move, fired by you: one goal is split across <em>new ephemeral workers</em> in isolated git worktrees. They never appear in the rail; one merged result returns. <strong>Not Bridge</strong> — Bridge tasks the panes you already opened.</p>
        <label>Goal<textarea id="dl-goal" rows="3" placeholder="e.g. spike LRU vs TTL vs write-through caching, each in its own worktree; report which compiles + passes tests + tradeoffs"></textarea></label>
        <label>Workers</label>
        <div id="dl-count" class="chip-row">
          <button type="button" class="count-tile" data-n="2">2</button>
          <button type="button" class="count-tile active" data-n="3">3</button>
          <button type="button" class="count-tile" data-n="4">4</button>
        </div>
        <p class="modal-sub dl-trust">⚠ Workers run your repo's build/tests in throwaway worktrees, swept when done. Not a sandbox — only delegate in a repo you trust.</p>
        <div id="dl-gate" class="dl-gate"></div>
        <div class="modal-actions">
          <button id="dl-cancel">Cancel</button>
          <button id="dl-fire" class="primary">Delegate →</button>
        </div>
        <p id="dl-error"></p>
      </div>
    </div>
```
**Why each element:**
- `dl-goal` mirrors `br-goal` (one required textarea) — minimal call is `goal` only (A-invocation §5a).
- `dl-count` reuses the existing `.count-tile`/`.chip-row` vocabulary (already styled `styles.css:360-366`,
  used by `#f-count`) — no new control type; default **3** matches the backend `max_workers` default
  (`mutations.rs` default 3, server-clamped to `cap-1`). Worker count is the *only* knob; depth is fixed
  at 1 (MVP) and never surfaced (A-invocation rec 4: "never make the human reason about the fairness
  budget").
- `dl-trust` is the honest, always-visible trust line (E-model §5) — **never** the word "sandbox."
- `dl-gate` is the **read-only** prerequisite strip painted by `refreshDelegateGate()` (§5); when unarmed
  it shows why + disables fire.
- No focus rows, no preview, no auto-synth toggle — those are Bridge's fan-over-your-panes affordances and
  would re-collide the mental model.

---

## 3. P1.5 — main.js: openDelegate / submitDelegate / wiring

Insert a new section **after `closeBridge()` / the Bridge block but before the Delegations section**
(suggested anchor: after the bridge wiring at `main.js:2684`, or co-located just above the Delegations
section at `main.js:3281` — either keeps it near its kin). Add the element handle near the other modal
handles (`bridgeEl` is `main.js:2122`):

```js
// ---- Delegate (P1.5): human fires the AGENT's move — spawn throwaway workers for a goal ----
// FORKED from openBridge, but radically simpler: Bridge fans a goal over the panes YOU opened;
// Delegate spawns NEW ephemeral workers (isolated worktrees, swept after) and returns one merged
// result. parent_id is a LIVE PANE id (sups is keyed by pane id) — NOT activeWs. The webview reaches
// the backend via invoke("delegate", …) exactly like Bridge reaches invoke("orchestrate", …); it does
// NOT dial the UDS socket. Triple-gated default-OFF: a stock build's `delegate` returns a clean refusal
// string, so we READ gate state on open and disable the fire button (never fire into an error).
const delegateEl = document.getElementById("delegate");
let dlWorkers = 3; // selected worker count (default mirrors the backend max_workers default)

function delegateParentId() {
  if (activeId && sessions[activeId] && !deadPanes.has(activeId)) return activeId;
  const live = bridgeLivePanes(); // excludes corpses (main.js:2155)
  return live.length ? live[0].id : null;
}

async function openDelegate() {
  const err = document.getElementById("dl-error");
  if (err) err.textContent = "";
  if (!delegateEl) return;
  // Need a live parent pane (else the backend refuses UNKNOWN_WORKSPACE). Mirror openBridge's guard.
  if (!delegateParentId()) { showToast("Open a workspace with at least one live agent first"); return; }
  document.getElementById("dl-goal").value = "";
  // reset the worker-count chips to the default (3)
  dlWorkers = 3;
  for (const t of delegateEl.querySelectorAll("#dl-count .count-tile")) {
    t.classList.toggle("active", t.dataset.n === String(dlWorkers));
  }
  delegateEl.classList.remove("hidden");
  document.getElementById("delegate-btn")?.classList.add("active");
  await refreshDelegateGate(); // paints #dl-gate + enables/disables #dl-fire from real gate state (§5)
  requestAnimationFrame(() => document.getElementById("dl-goal").focus());
}

function closeDelegate() {
  if (!delegateEl) return;
  delegateEl.classList.add("hidden");
  document.getElementById("delegate-btn")?.classList.remove("active");
}

async function submitDelegate() {
  const err = document.getElementById("dl-error");
  err.textContent = "";
  const goal = document.getElementById("dl-goal").value.trim();
  if (!goal) { err.textContent = "Enter a goal first."; return; }
  const parentId = delegateParentId();
  if (!parentId) { err.textContent = "No live parent pane to delegate from."; return; }
  if (!hasTauri()) { err.textContent = "Tauri API unavailable."; return; }
  const fire = document.getElementById("dl-fire");
  fire.disabled = true;
  fire.textContent = "Delegating…";
  try {
    // C1: args are camelCase — Tauri maps them to the snake_case Rust params.
    const res = await invoke("delegate", { parentId, goal, maxWorkers: dlWorkers, depth: 1 });
    const runId = res && res.run_id ? res.run_id : null;
    const n = res && res.workers != null ? res.workers : dlWorkers;
    showToast(`Delegated to ${n} worker${n === 1 ? "" : "s"}${runId ? ` · ${runId}` : ""}. Watch them in Delegations.`);
    closeDelegate();
    openDelegations(); // the watch panel also auto-opens on first event, but open it NOW for instant feedback
  } catch (e) {
    // Backend refusals arrive as the response_code string. Translate the gate codes to human copy.
    err.textContent = delegateRefusalCopy(String(e));
  } finally {
    fire.disabled = false;
    fire.textContent = "Delegate →";
  }
}

// Map a backend response_code (or raw error) to a one-line human reason. The triple-gate codes are the
// expected refusals on an unarmed/over-capacity build.
function delegateRefusalCopy(raw) {
  if (raw.includes("DELEGATE_UNAVAILABLE")) return "Delegation isn't built into this app (needs the delegate-live build). See Settings → Autonomous delegation.";
  if (raw.includes("AUTONOMY_DISABLED")) return "Autonomous delegation is disarmed. Arm it in Settings → Autonomous delegation.";
  if (raw.includes("MUTATIONS_DISABLED")) return "Mutations are disabled in mcp-config.json — delegation can't run.";
  if (raw.includes("DELEGATION_IN_FLIGHT")) return "A delegation is already running — wait for it to finish (one at a time).";
  if (raw.includes("UNKNOWN_WORKSPACE")) return "The parent pane is no longer live — reopen a workspace and retry.";
  return "Delegation failed: " + raw;
}

// worker-count chip-row (mirrors the #f-count stepper pattern)
const dlCountEl = document.getElementById("dl-count");
if (dlCountEl) dlCountEl.addEventListener("click", (e) => {
  const tile = e.target.closest(".count-tile");
  if (!tile) return;
  dlWorkers = parseInt(tile.dataset.n, 10) || 3;
  for (const t of dlCountEl.querySelectorAll(".count-tile")) t.classList.toggle("active", t === tile);
});

const delegateBtnEl = document.getElementById("delegate-btn");
if (delegateBtnEl) delegateBtnEl.onclick = () => openDelegate();
const dlCancelEl = document.getElementById("dl-cancel");
if (dlCancelEl) dlCancelEl.onclick = () => closeDelegate();
const dlFireEl = document.getElementById("dl-fire");
if (dlFireEl) dlFireEl.onclick = () => submitDelegate();
if (delegateEl) delegateEl.addEventListener("mousedown", (e) => { if (e.target === delegateEl) closeDelegate(); });
```
**Why:** byte-for-byte mirrors the Bridge wiring idiom (`document.getElementById(...).onclick = …`, scrim
click-to-close, `hasTauri` guard, try/catch/finally with a busy button label). `refreshDelegateGate()` is
called on open so the fire button reflects real gate state (advisor #5) — no firing into a refusal.

---

## 4. P1.6 — Stop all workers (the loud, always-reachable kill-switch)

### 4a. index.html — add the button to the Delegations panel actions

**Current** (`index.html:173-175`):
```html
        <div class="modal-actions">
          <button id="dg-close">Close</button>
        </div>
```
**Proposed** — add a danger-styled Stop button LEFT of Close (left = the loud control, conventional
position for a destructive action separated from the dismiss):
```html
        <div class="modal-actions">
          <button id="dg-stop" class="dg-stop-btn" disabled>Stop all workers</button>
          <button id="dg-close">Close</button>
        </div>
```
It is **always present** (never `display:none`) and **disabled** when no run is in flight (advisor #4 — the
single most-wanted moment to abort is the ~120s orchestrate dead-window, BEFORE any worker emits status, so
hiding-when-no-running-worker would hide it exactly when needed). A `delegate_stop` that safely no-ops when
idle (C2) makes always-show correct.

### 4b. main.js — stopAllWorkers + enable/disable logic + wiring

**No `window.confirm()`.** The only `confirm(` in the tree is inside vendored `xterm.mjs`; the app ships
**zero** native dialogs and has **no `tauri-plugin-dialog`** — every dialog is a custom overlay
(`buildSettings`, `showToast`). In wry/WKWebView `window.confirm()` can be a silent no-op (returns falsy
with nothing shown), which would make Stop **fail closed silently**. So Stop uses an **in-app two-click
"arm → confirm"** on the button itself (a 4s window, no new overlay needed): first click morphs the label
to "Confirm stop?", a second click within the window fires; clicking elsewhere or letting it lapse reverts.

Add into the Delegations section (near `openDelegations`/`closeDelegations`, ~`main.js:3463`):
```js
// P1.6: the loud kill-switch. Sets the backend cancel flag (C2). HONEST copy: the controller checks
// `cancelled()` at each PHASE boundary (lib.rs:3612), so a worker mid-`claude -p` halts at its next
// phase, not instantly — unless the backend confirms it also terminates the worker PIDs (see cross-plan
// Open Q for C2). Until then the toast says "halting", not "stopped".
let dgStopArmed = false;
let dgStopArmTimer = null;
function dgResetStopButton() {
  dgStopArmed = false;
  clearTimeout(dgStopArmTimer);
  const btn = document.getElementById("dg-stop");
  if (btn) { btn.textContent = "Stop all workers"; btn.classList.remove("armed"); }
  dgUpdateStop(); // re-derive disabled state
}
// First click ARMS (button → "Confirm stop?" for 4s); second click within the window FIRES.
function onStopClick() {
  if (!dgStopArmed) {
    dgStopArmed = true;
    const btn = document.getElementById("dg-stop");
    if (btn) { btn.textContent = "Confirm stop?"; btn.classList.add("armed"); }
    clearTimeout(dgStopArmTimer);
    dgStopArmTimer = setTimeout(dgResetStopButton, 4000); // lapse → revert (no accidental kill)
    return;
  }
  stopAllWorkers();
}
async function stopAllWorkers() {
  clearTimeout(dgStopArmTimer);
  dgStopArmed = false;
  if (!hasTauri()) { showToast("Tauri API unavailable"); dgResetStopButton(); return; }
  const btn = document.getElementById("dg-stop");
  if (btn) { btn.disabled = true; btn.textContent = "Stopping…"; btn.classList.remove("armed"); }
  try {
    await invoke("delegate_stop");
    showToast("Stopping delegation — workers halt at their next phase and are swept.");
  } catch (e) {
    showToast("Stop failed: " + String(e));
  } finally {
    if (btn) btn.textContent = "Stop all workers";
    dgUpdateStop(); // re-evaluate enabled/disabled from current state
  }
}

// A delegation is "in flight" if any worker is still running, OR we've seen events but no completion card
// yet (the orchestrate dead-window before the first worker status). Enable Stop exactly then.
function dgRunInFlight() {
  for (const w of dgWorkers.values()) if (w.status === "running") return true;
  // events seen, no run-result card yet → orchestrate/fan-in window, still abortable
  if (dgSeenAnyEvent && dgRuns.size === 0) {
    for (const w of dgWorkers.values()) if (w.status !== "retired") return true;
    if (dgWorkers.size === 0) return true; // events arrived but no worker entry yet (very early)
  }
  return false;
}

function dgUpdateStop() {
  const btn = document.getElementById("dg-stop");
  if (btn) btn.disabled = !dgRunInFlight();
}
```
Call `dgUpdateStop()` everywhere the panel re-renders so the button tracks state. Add it to **`renderDelegations()`** (end of the function, after the worker loop, ~`main.js:3445`) and to the three event
listeners that already call `dgUpdateBadge()` (`main.js:3520`, `:3534`, `:3550`):
```js
  dgUpdateBadge();
  dgUpdateStop();   // ← add this line after each existing dgUpdateBadge() call
```
And wire the button + render it on open (after the existing `dgCloseEl` wiring, `main.js:3503`):
```js
const dgStopEl = document.getElementById("dg-stop");
if (dgStopEl) dgStopEl.onclick = () => onStopClick(); // two-click arm→confirm (no window.confirm)
```
Also call `dgUpdateStop()` at the end of `openDelegations()` (`main.js:3463-3470`) so a panel opened mid-run
shows Stop enabled, and call `dgResetStopButton()` in `closeDelegations()` (`main.js:3471`) so a half-armed
Stop never persists across a close/reopen.

**Why:** the kill-switch is the one control the E-model insists must be "always-reachable." Always-present +
state-driven enable (not show/hide) keeps it reachable during the dead-window. The `confirm()` + honest
toast respect the phase-boundary reality (advisor #3) — no "instantly killed" lie.

---

## 5. P1.7 — Arm autonomous delegation (the gate UI)

### Decision: the WRITE lives in the **Settings overlay**; the Delegate modal shows it READ-ONLY.

**Security analysis (the centerpiece — answers the task's required RECOMMEND):**

- **(a) Expose `autonomy_ceiling` ONLY for writing; show `allow_mutations` + `delegate-live` READ-ONLY.**
  `allow_mutations` is *not* delegation-specific — it gates **every Phase-B mutation tool**
  (`team_send_input`, `team_focus_workspace`, `team_orchestrate`, `team_broadcast`, `team_handoff`) inside
  `handle_socket_request` (`lib.rs:3193`). A single "Arm autonomous delegation" button that flipped
  `allow_mutations=true` would **silently enable the entire mutation surface** behind a delegation-flavored
  label — a real, hidden regression. So the arming write flips ONLY `autonomy_ceiling` (C4). If the user's
  `allow_mutations` is still false, arming autonomy alone won't let delegation run — the UI says so plainly
  and points at where `allow_mutations` is configured, but does **not** offer to flip it from this control.
- **(b) Gate the arming UI behind real prerequisite state, not behind the `delegate-live` build.** We can't
  `#[cfg]` the webview, and hiding the control on a default build would make the feature undiscoverable. So
  the arming subsection is **always shown** in Settings, but renders the live triple-gate readout — on a
  default (non-`delegate-live`) build it shows "Not built in" and the arm toggle is informational only
  (writing `autonomy_ceiling` is harmless but won't enable anything without the build).
- **(c) Explicit confirm + the honest trust copy.** Arming autonomy is a confirmed action with the
  "ephemeral workers / not a sandbox / trusted repo only" line (E-model §5) — **never** "sandbox."
- **`delegate-live` stays the HARD gate** and is **read-only forever** in the UI (it's a compile-time cargo
  feature — there is no config field to flip; the getter reports `cfg!(feature="delegate-live")`, advisor #2).

This keeps the dangerous, broad-blast-radius gate (`allow_mutations`) out of the one-click hot path and
puts the arming write where security config already lives (the MCP HTTP toggle is the established precedent
in the same overlay).

### 5a. main.js — new subsection inside `buildSettings()`

The Settings overlay is built lazily (`buildSettings()`, `main.js:2921`) entirely via `createElement` — no
HTML/CSS file touched for the *structure*. Add an "Autonomous delegation" subsection AFTER the MCP HTTP
warning block (insert before the `--- error + close ---` block at `main.js:3024`). Reuse the exact
token-styled vocabulary (`.br-section-label`, `.modal-sub`, inline `var(--…)` styles) already used in the
function:
```js
  // --- Autonomous delegation (arming) subsection (P1.7) ---
  const dlSubLabel = document.createElement("div");
  dlSubLabel.className = "br-section-label";
  dlSubLabel.textContent = "Autonomous delegation (arming)";
  card.appendChild(dlSubLabel);

  // read-only triple-gate readout (painted by refreshDelegateGate)
  const dlGateStatus = document.createElement("div");
  dlGateStatus.id = "dl-gate-status";
  dlGateStatus.style.cssText =
    "font-size:12px;line-height:1.6;color:var(--fg-secondary);" +
    "background:var(--bg);border:1px solid var(--line);border-radius:var(--r-2);" +
    "padding:var(--s-2) var(--s-3);margin:0 0 var(--s-3);font-family:var(--font-mono);";
  dlGateStatus.textContent = "Loading gates…";
  card.appendChild(dlGateStatus);

  // the ONE write: arm/disarm autonomy_ceiling (0↔1). Mirrors the mcp-http toggle row.
  const armRow = document.createElement("label");
  armRow.style.cssText = "display:flex;align-items:center;gap:var(--s-2);";
  const armToggle = document.createElement("input");
  armToggle.type = "checkbox";
  armToggle.id = "dl-arm-toggle";
  armToggle.style.cssText = "width:auto;margin:0;";
  const armText = document.createElement("span");
  armText.textContent = "Arm autonomous delegation (sets autonomy_ceiling ≥ 1)";
  armText.style.cssText = "color:var(--fg);font-size:13px;";
  armRow.append(armToggle, armText);
  card.appendChild(armRow);

  // inline confirm — appears only after the user CHECKS arm; replaces window.confirm (a
  // wry/WKWebView no-op risk). Disarm needs no confirm. (See §5b for the two-step flow.)
  const armConfirm = document.createElement("div");
  armConfirm.id = "dl-arm-confirm";
  armConfirm.className = "hidden";
  armConfirm.style.cssText = "display:flex;align-items:center;gap:var(--s-2);margin:var(--s-2) 0;";
  const armConfirmBtn = document.createElement("button");
  armConfirmBtn.id = "dl-arm-confirm-btn";
  armConfirmBtn.type = "button";
  armConfirmBtn.textContent = "Confirm — arm it";
  armConfirmBtn.style.cssText =
    "padding:var(--s-1) var(--s-3);border-radius:var(--r-2);border:1px solid var(--danger);" +
    "background:var(--danger);color:var(--on-accent);cursor:pointer;font-size:12px;font-weight:var(--fw-medium);";
  const armCancelBtn = document.createElement("button");
  armCancelBtn.id = "dl-arm-cancel-btn";
  armCancelBtn.type = "button";
  armCancelBtn.textContent = "Cancel";
  armCancelBtn.style.cssText =
    "padding:var(--s-1) var(--s-3);border-radius:var(--r-2);border:1px solid var(--line);" +
    "background:var(--bg);color:var(--fg);cursor:pointer;font-size:12px;";
  armConfirm.append(armConfirmBtn, armCancelBtn);
  card.appendChild(armConfirm);

  // honest trust copy — NEVER "sandbox"
  const armTrust = document.createElement("p");
  armTrust.className = "modal-sub";
  armTrust.style.cssText = "color:var(--warning);margin:var(--s-1) 0 var(--s-3);";
  armTrust.textContent =
    "Arming lets your agents spawn ephemeral workers unattended. Workers run your repo's build/tests in " +
    "throwaway git worktrees, swept when done — this is NOT a sandbox (cargo runs arbitrary code). Only arm " +
    "in a repo you trust. Arming sets ONLY autonomy_ceiling; it does NOT enable mutations or the delegate-live build.";
  card.appendChild(armTrust);

  // wire (added with the other addEventListener calls near main.js:3044). Checking arm REVEALS the
  // inline confirm (does NOT write yet); the confirm button performs the write; cancel/uncheck reverts.
  armToggle.addEventListener("change", () => onArmToggle(armToggle.checked));
  armConfirmBtn.addEventListener("click", () => armSetAutonomy(true));
  armCancelBtn.addEventListener("click", () => { armToggle.checked = false; hideArmConfirm(); });
```

### 5b. main.js — the getter + setter + repaint (add near the mcp-http helpers, ~`main.js:3070`)

```js
// P1.7: read the triple-gate (C3) and paint BOTH the Settings readout and the Delegate-modal strip.
// delegate_live is the compile-time cargo feature (cfg!), reported by the backend — the only source.
async function refreshDelegateGate() {
  if (!hasTauri()) return;
  let g;
  try { g = await invoke("delegate_gate_status"); }
  catch (_) { return; } // command missing (older backend) → leave UI as-is
  const mut = !!(g && g.allow_mutations);
  const live = !!(g && g.delegate_live);
  const armed = !!(g && Number(g.autonomy_ceiling) >= 1);
  const inFlight = !!(g && g.in_flight);
  const armable = mut && live; // arming autonomy only *enables* delegation when the other two hold
  const ok = (b) => (b ? "✓" : "✗");

  // Settings readout (read-only) + the arm toggle reflects backend truth
  const st = document.getElementById("dl-gate-status");
  if (st) st.textContent =
    `mutations ${ok(mut)}   ·   autonomy ${armed ? "armed" : "off"}   ·   delegate-live ${ok(live)}` +
    (inFlight ? "   ·   a delegation is running" : "");
  const armToggle = document.getElementById("dl-arm-toggle");
  if (armToggle) armToggle.checked = armed;

  // Delegate-modal strip (read-only) + enable/disable the fire button from the FULL gate
  const strip = document.getElementById("dl-gate");
  const fire = document.getElementById("dl-fire");
  if (strip) {
    strip.textContent =
      `gates — mutations ${ok(mut)} · autonomy ${armed ? "armed" : "off"} · delegate-live ${ok(live)}`;
    strip.classList.toggle("ready", mut && live && armed);
  }
  if (fire) {
    const ready = mut && live && armed && !inFlight;
    fire.disabled = !ready;
    fire.title = ready ? "" :
      inFlight ? "A delegation is already running (one at a time)." :
      !live ? "This build can't delegate (needs the delegate-live build)." :
      !mut ? "Mutations are disabled in mcp-config.json." :
      "Autonomous delegation is disarmed — arm it in Settings.";
  }
  void armable; // (reserved: a future 'arm anyway' affordance when !armable)
}

// Two-step ARM (no window.confirm — wry/WKWebView may no-op it). Checking the box REVEALS an inline
// confirm; UNchecking disarms immediately (disarm is the safe direction, no confirm needed).
function hideArmConfirm() { document.getElementById("dl-arm-confirm")?.classList.add("hidden"); }
function onArmToggle(checked) {
  if (checked) {
    // don't write yet — reveal the inline confirm. The trust copy is already on screen.
    document.getElementById("dl-arm-confirm")?.classList.remove("hidden");
  } else {
    hideArmConfirm();
    armSetAutonomy(false); // disarm immediately
  }
}
// The ONE write (C4): flip autonomy_ceiling only. `arm=true` reaches here ONLY via the inline confirm
// button; `arm=false` (disarm) is direct. Never touches allow_mutations.
async function armSetAutonomy(arm) {
  hideArmConfirm();
  if (!hasTauri()) { setMcpHttpError("Tauri API unavailable"); await refreshDelegateGate(); return; }
  try {
    await invoke("delegate_set_autonomy", { ceiling: arm ? 1 : 0 });
    showToast(arm ? "Autonomous delegation armed (autonomy_ceiling = 1)." : "Autonomous delegation disarmed.");
  } catch (e) {
    setMcpHttpError(String(e));
  }
  await refreshDelegateGate(); // re-paint from backend truth (also reverts the toggle if the write failed)
}
```
Call `refreshDelegateGate()` at the end of `openSettings()` (`main.js:3104`, after
`refreshMcpHttpStatus()`), so opening Settings paints the readout/arm toggle:
```js
  await refreshMcpHttpStatus();
  await refreshDelegateGate(); // ← add: paint the arming readout + toggle
```

**Why the Delegate modal calls the SAME getter:** `openDelegate()` (§3) awaits `refreshDelegateGate()` so the
modal's read-only `#dl-gate` strip and the fire-button enabled state always reflect backend truth — the user
never fires into a refusal, and the modal honestly shows which of the three gates is open.

---

## 6. styles.css — the load-bearing layout fix + Delegate visual distinction

### 6a. THE load-bearing one-liner (do not skip — modal is broken without it)

**Current** (`styles.css:296`):
```css
#modal, #bridge, #speak {
```
**Proposed:**
```css
#modal, #bridge, #speak, #delegate {
```
**Why:** this ID selector is the fixed/inset/scrim/flex-center overlay rule. Without `#delegate` here the
new modal has no positioning and renders unplaced. (`#delegations` has its own copy at `styles.css:506`;
`#settings` dodged this by inlining layout — we fork Bridge markup, so the cleaner path is joining this
selector.)

### 6b. Delegate visual distinction (separate it from Bridge — different accent)

Bridge uses `--accent` (#5b9bff blue). Give Delegate the `--info` cyan (#5cc8ff, already defined
`styles.css:33`) so the toolbar button + primary action read as a *different* operation. Add after the
Bridge/Speak toolbar-button block (`styles.css:373-381`):
```css
/* Delegate (P1.5): spawns THROWAWAY workers — visually distinct from Bridge (which edits your panes).
   Cyan accent (--info) vs Bridge's blue (--accent) is the at-a-glance separator. */
#delegate-btn {
  background: var(--panel); color: var(--fg); border: 1px solid var(--line);
  border-radius: var(--r-2); padding: var(--s-2) var(--s-3); font-size: 12px; font-weight: var(--fw-medium);
  cursor: pointer; display: inline-flex; align-items: center; gap: 6px;
  transition: background var(--dur-fast) var(--ease-standard), border-color var(--dur-fast) var(--ease-standard), color var(--dur-fast) var(--ease-standard);
}
#delegate-btn:hover { border-color: var(--info); }
#delegate-btn.active { background: var(--info); border-color: var(--info); color: var(--on-accent); }

/* Delegate modal: wider like Bridge; cyan-tinted primary so "Delegate →" ≠ Bridge's "Dispatch →". */
#delegate .modal-card { width: 560px; max-width: 92vw; }
#delegate .modal-card h2 { display: inline-flex; align-items: center; gap: var(--s-2); }
#delegate .modal-card h2 .icon { width: 15px; height: 15px; }
#delegate .modal-actions .primary { background: var(--info); border-color: var(--info); color: var(--on-accent); }
#delegate .modal-actions .primary:hover { filter: brightness(1.08); }
#delegate .modal-actions .primary:disabled { opacity: 0.5; cursor: not-allowed; filter: none; }
#dl-error { color: var(--danger); font-size: 12px; line-height: 1.45; min-height: 16px; margin: var(--s-2) 0 0; }
.dl-trust { color: var(--warning); }
.dl-gate { font-family: var(--font-mono); font-size: 11px; line-height: 1.5; color: var(--muted);
  background: var(--bg); border: 1px solid var(--line); border-radius: var(--r-2);
  padding: var(--s-2) var(--s-3); margin: var(--s-2) 0; }
.dl-gate.ready { color: var(--success); border-color: color-mix(in srgb, var(--success) 40%, var(--line)); }

/* Stop-all-workers kill-switch (P1.6): danger-styled, always present, disabled when idle.
   .armed = the "Confirm stop?" mid-state of the two-click in-app confirm (brighter, pulsing border). */
.dg-stop-btn { background: var(--danger); border-color: var(--danger); color: var(--on-accent); }
.dg-stop-btn:hover:not(:disabled) { filter: brightness(1.08); }
.dg-stop-btn:disabled { opacity: 0.45; cursor: not-allowed; background: var(--bg); color: var(--muted); border-color: var(--line); }
.dg-stop-btn.armed { filter: brightness(1.15); box-shadow: 0 0 0 2px color-mix(in srgb, var(--danger) 45%, transparent); }
```
**Why:** `--info` cyan vs `--accent` blue is the at-a-glance "this is not Bridge" signal (E-model §1, the
whole point of P1.5 keeping them distinct). The Stop button uses `--danger` (it's destructive) and clearly
greys when idle. `.dl-gate.ready` flips green only when all three gates are open.

---

## 7. P1.8 — when-to-delegate nudge (BACKEND-owned; cross-plan note only)

Not a frontend change — there is no webview injection point. The nudge must reach a **spawned pane's**
agent context, which is staged by the supervisor's hook stager, not main.js. Ground truth found:

- `Supervisor::spawn` injects `AGENT_TEAMS_PANE_ID` per pane (`core/supervisor/src/lib.rs:629`).
- The hook templates live in `core/hooks/` — `claude-hooks.tmpl.json` wires a `SessionStart` hook
  (`core/hooks/claude-hooks.tmpl.json:3`) and the per-harness `*-mcp.tmpl.json` files inject the
  agent-teams MCP server. The **smallest honest injection point** is the staged per-pane context the
  SessionStart writer emits (or the injected `CLAUDE.md`), so the nudge appears as a system-reminder the
  agent reads at session start — and ONLY when delegation is actually available (gate it on the same
  triple-gate, else you advertise a tool the build refuses).

**Suggested nudge text** (hand to the backend plan; tie to the use-case heuristic, A-invocation §5a /
SYNTHESIS §2):
> You have `team_delegate{goal}`. Reach for it when a task splits into **≥2 independent slices you'd
> otherwise do serially** (compare K approaches, audit N modules, survey M call-sites). Each slice runs
> as a throwaway worker in its own worktree; results come back as **one merged line** and you keep
> working. Don't delegate sequential/dependent steps or quick lookups — a `grep` beats a 900s worker.

This belongs in the BACKEND plan's apply-list. Listed here so the P1 artifact is whole.

---

## 8. Ordered apply-list

Frontend, in dependency order (each step compiles/parses independently):

1. **styles.css:296** — add `#delegate` to the `#modal, #bridge, #speak` layout selector. *(the
   load-bearing fix — do this first so the modal is positioned the moment it exists.)*
2. **styles.css** (after :381) — add the `#delegate-btn`, `#delegate` modal, `.dl-gate`, `.dl-trust`, and
   `.dg-stop-btn` rules (§6b).
3. **index.html:69-70** — insert `#delegate-btn` between `#bridge-btn` and `#delegations-btn` (§2a).
4. **index.html** (after :165) — insert the `#delegate` modal block (§2b).
5. **index.html:173** — add `#dg-stop` button to the Delegations panel actions (§4a).
6. **main.js** (after ~:2684, the Bridge wiring) — add the Delegate section: `delegateEl`,
   `delegateParentId`, `openDelegate`, `closeDelegate`, `submitDelegate`, `delegateRefusalCopy`,
   `dlCount`/button wiring (§3).
7. **main.js** `buildSettings()` (before :3024) — add the "Autonomous delegation (arming)" subsection (the
   read-only readout, the arm toggle, the inline `#dl-arm-confirm`, the trust copy) + its three
   `addEventListener` wires (`onArmToggle` / confirm / cancel) (§5a).
8. **main.js** (near :3070, the mcp-http helpers) — add `refreshDelegateGate()`, `hideArmConfirm()`,
   `onArmToggle()`, `armSetAutonomy()` (§5b). *(No `window.confirm` — two-step inline confirm.)*
9. **main.js** `openSettings()` (after :3104) — call `refreshDelegateGate()`; also `hideArmConfirm()` so a
   prior session's revealed confirm doesn't persist (§5b).
10. **main.js** Delegations section (~:3463) — add `dgStopArmed`/`dgStopArmTimer`, `dgResetStopButton`,
    `onStopClick`, `stopAllWorkers`, `dgRunInFlight`, `dgUpdateStop`; wire `#dg-stop` → `onStopClick`; call
    `dgUpdateStop()` in `renderDelegations`, `openDelegations`, and after each `dgUpdateBadge()` in the
    three event listeners; call `dgResetStopButton()` in `closeDelegations` (§4b). *(No `window.confirm` —
    two-click arm→confirm on the button.)*

**Blocked on the BACKEND plan** (do not land the human-facing fire path until these ship, or `delegate` /
`delegate_stop` / `delegate_gate_status` / `delegate_set_autonomy` throw "command not found"):
commands **C1–C4** registered in `generate_handler!` (§1). The UI degrades safely meanwhile —
`refreshDelegateGate()` catches a missing command and leaves the modal as-is; but `submitDelegate` would
surface "command not found" until C1 lands.

---

## 9. Verify commands

```bash
# 1. JS parses (no syntax errors in the edited file)
node --check app/src/main.js

# 2. Frontend unit tests (the repo's vitest suite)
cd app && npx vitest run    # or: npm test  (check app/package.json "test" script)

# 3. Backend default build still compiles (the always-compiled `delegate`/`delegate_stop`/gate cmds
#    land in the BACKEND lane, but verify the default build once they're in):
cargo check --workspace
cargo check --workspace --features delegate-live   # the live-controller path also compiles

# 4. (manual, post-build) packaged-app GUI smoke — the only true test of webview wiring:
#    - Delegate button appears next to Bridge (cyan), opens a goal+workers modal
#    - On a DEFAULT build: "Delegate →" is disabled, #dl-gate shows delegate-live ✗
#    - Settings → "Autonomous delegation": triple-gate readout paints; Arm toggle confirms
#    - Delegations panel: "Stop all workers" present, disabled when idle
```
*Note (project memory): the webview surfaces must be GUI-verified in the PACKAGED app, not a `-p` probe —
`invoke()` wiring + the `delegate-live` build state only resolve in the real app. The `node --check` +
vitest gates catch syntax/logic; they cannot exercise `invoke`.*

---

## 10. XSS / safety checklist (every new render path)

- `#dl-goal`, `#br-goal`-style textareas: user input, never reflected as HTML.
- `#dl-gate`, `#dl-gate-status`, the Stop toast, the refusal copy: all set via **`textContent`** (and
  template literals composed from booleans/numbers — no model output). The only event-derived strings
  (worker stdout) continue through the existing `dgIngestLine`/`textContent` path (`main.js:3433`) —
  untouched by this plan.
- `run_id` in the success toast is backend-generated (`sanitize_run_label`, `lib.rs:3318`) and rendered via
  `textContent` (showToast uses textContent, `main.js:2075`).
- No `innerHTML`, no `eval`, no `new Function`, no string-built DOM anywhere in the additions.
