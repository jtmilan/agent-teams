# Bridge Docked Chat Pane — Integration Spec

Branch: `feat/bridge-chat-pane` (main incl. #180 unify + #181 model-at-spawn).
All line numbers cite CURRENT files at these revisions:
`app/src/main.js` (5027 lines), `app/src/index.html` (360), `app/src/styles.css` (1220), `app/src/bridge-panes.js` (47).

Core design rule: **the phase machine stays the SSOT and is byte-untouched in its logic**. The chat
pane is a *projector*: thin wrappers at existing choke points emit events into
`bridge-chat-core.js`'s `chatReduce(state, event) -> state` (parallel-built; events
`{type:"goal"|"phase"|"pane"|"plan"|"prd"|"info"|"error", ...}`, `state.turns` render-ready), and a
~150-line controller renders `state.turns` into the dock. The hidden `#bridge` modal DOM stays in the
document as the *state-holder* (`#br-goal`, `#br-note`, `#br-primary`, `#br-spawn` keep receiving
writes — visually no-ops), which is what keeps the diff small and the modal a working fallback.

---

## 1. Dock placement + CSS strategy

**Choice: RIGHT-SIDE PANEL, exactly the `#browser` pattern** — a flex sibling of `#main` inside
`#app` (`#app { display:flex; height:100vh }`, styles.css:72), toggled via `.hidden` +
`relayout()`.

Justification (3 lines):
1. `#browser` already proves the mechanics end-to-end: `toggleBrowser()` (main.js:2111-2119) toggles `.hidden`, calls `relayout()` so every xterm refits to the narrower `#main`, and focuses on open — zero new layout machinery, zero risk to the grid.
2. Chat is tall-and-narrow (turns stack vertically); a bottom drawer steals vertical space from grid rows that are floored at `minmax(120px, fr)` (main.js:271) — a 300px drawer over a 3-row grid collapses rows and fights the row-resize handles (grid-row-height memory).
3. The FLIP rail + queue motion live in the LEFT aside (`#rail`, styles.css:90; `.qrow.closing` pins against the rail, styles.css:169-172) — a right dock never enters that geometry.

Concrete CSS (new block, mirrors `#browser` styles.css:447-450):

```css
#bridge-dock {
  flex: 0 0 380px; min-width: 0; background: var(--panel);
  border-left: 1px solid var(--line); display: flex; flex-direction: column;
}
```

- **No z-index needed.** The tracked.patch needed `z-index:100` only because it was a full-screen overlay competing with sticky headers (z1), toast (z50, styles.css:508), grid handles (z5/6, styles.css:269-274). An in-flow flex sibling sits beside all of that. Only the opt-in roster HUD *inside* the dock is absolute (`z-index:2` scoped to the dock, per patch line 1157).
- **Resize**: slice 1 ships fixed 380px. `relayout()`'s rAF fit pass (main.js:289-303) already handles any width change on toggle; a later drag handle just needs `relayout()` on pointerup (same one-refit discipline as the grid handles, main.js:306-311).
- **Coexistence with `#browser`**: both can be open (`#app` is flex; rail 290 + main + browser 420 + dock 380). Below ~1250px window width `#main` gets crushed — add `@media (max-width: 1250px) { #bridge-dock:not(.hidden) ~ #browser { display:none } }` or simply toast "browser hidden while Bridge dock is open" and close one. Slice 1: document it; don't engineer it.
- Insert the aside **after `#main`, before `#browser`** in index.html (after line 81) so terminal | bridge | browser reads left→right in workflow order.

## 2. Markup

New aside (index.html, after `</main>` line 81):

```html
<aside id="bridge-dock" class="hidden">
  <div id="bc-head">
    <span class="bc-title"><span class="bc-dot"></span> Bridge</span>
    <span class="bc-head-actions">
      <button id="bc-roster-toggle" title="Show/hide roster">Roster</button>
      <button id="bc-close" title="Hide dock (run keeps going)">✕</button>
    </span>
  </div>
  <div id="bc-thread"></div>            <!-- render target for state.turns -->
  <aside id="bc-roster" class="hidden"></aside> <!-- opt-in HUD, absolute within dock -->
  <div id="bc-composer">
    <div id="bc-chips"></div>           <!-- suggestion chips (idle only) -->
    <form id="bc-form" autocomplete="off">
      <textarea id="bc-input" rows="1" placeholder="Tell the Bridge what to build…"></textarea>
      <button type="submit" id="bc-send" aria-label="Send"><svg class="icon"><use href="#i-send"/></svg></button>
    </form>
    <label class="modal-sub bc-toggles">
      <input type="checkbox" id="bc-auto"> Auto-synthesize ·
      <input type="checkbox" id="bc-unify"> Ship mode
    </label>
  </div>
</aside>
```

Turn classes rendered into `#bc-thread` (from `state.turns`): `.bc-turn.you`, `.bc-turn.bridge`,
`.bc-turn.bc-typing` (thinking), `.bc-card.plan`, `.bc-card.prd`, `.bc-card.spawn`,
`.bc-panes` (live chip rows, `data-state-for` per pane), `.bc-info`, `.bc-error`.

**What happens to `#bridge` modal (index.html:151-185): KEEP IT, hidden, as fallback + state-holder.**
Recommendation: do NOT delete it in this feature.
- ~20 call sites write into `#br-goal` / `#br-note` / `#br-error` / `#br-primary` / `#br-spawn` (e.g. restoreBridgeRun main.js:2358-2363, paintBridgeFlywheelGate:3510-3521, pollBridgeReady:3371-3407). Keeping the nodes means zero refactors and the writes become harmless no-ops while hidden.
- Flag OFF ⇒ shipped Bridge is byte-identical (same discipline as `at_bridge_unify`, main.js:2180).
- `#bc-auto`/`#bc-unify` are mirrors: their onchange just sets `#br-auto`/`#br-unify`.checked and dispatches `change` (single source: the existing handlers main.js:3552-3570).
- Removal becomes its own trivial PR after the dock has soaked.

`#bridge-btn` (index.html:70) behavior: flag ON → toggle the dock (`toggleBridgeDock()`, mirrors
toggleBrowser incl. `relayout()` + `.active` class); flag OFF → `openBridge()` unchanged
(main.js:3523-3524). Same for ⌘⇧O (main.js:4165-4167).

## 3. Controller spec — touchpoint → event → turn UI

Controller = `app/src/bridge-chat.js` is NOT possible for the hooks (they need main.js closures:
`sessions`, `deadPanes`, `workspaces`, `invoke`, the bridge globals). So: **pure reducer in
`bridge-chat-core.js` (parallel agent), controller code in main.js** (`bcEmit(event)` →
`bcState = chatReduce(bcState, event)` → `bcRender(bcState.turns)`; `bcEmit` is a no-op when the
flag is off or `chatReduce` is absent — load-order safe).

Three one-line wrapper insertions give ~80% of events for free:

- **W1 `setBridgePhase` (main.js:2208-2217)**: append `bcEmit({type:"phase", phase, label: label || BR_PHASE_LABEL[phase] || phase})` as the first line. Every phase transition in the whole file now reaches the chat (planning:3073, preview/idle:3109, running:3189/3247/3406, ready:2329/3392/3405/3466, collecting:3432/3478, prd:2444/3451/3488, spawn:2466, idle:2396/3457).
- **W2 `setPaneState` (main.js:2230-2235)**: append `bcEmit({type:"pane", id, text, cls})`. Covers dispatch chips (3236-3237) and every poll repaint (3362-3365). NOTE: setPaneState's DOM write no-ops when the modal row is absent — the *event* still fires, so the dock stays live with the modal closed (the operator's exact complaint).
- **W3 note helper**: add `function setBridgeNote(text, key)` that writes `#br-note` (existing behavior) AND `bcEmit({type:"info", key, text})`; mechanically replace the `note.textContent = …` writes listed below. `key` lets the reducer COALESCE (progress updates replace the prior turn with the same key instead of appending — required, else the 2.5s poll floods the thread).

Full table (integrator checklist — every row is a concrete edit or a free ride on W1-W3):

| # | Touchpoint (file:line) | Event emitted to chatReduce | Turn UI rendered |
|---|---|---|---|
| 1 | Composer submit `#bc-form` (new) | `{type:"goal", text}` | Right-aligned user turn. Controller then: `document.getElementById("br-goal").value = text;` and route — `bridgePhase==="idle"` → `synthesizeBridge()`; `"preview"` → goal changed ⇒ existing input listener semantics (main.js:3537-3540): `resetBridgePreview(); setBridgePhase("idle"); synthesizeBridge()` (auto re-plan); `"prd"|"ready"` → new goal supersedes ⇒ confirm-info turn then same as idle; `"running"|"planning"|"collecting"` → `{type:"info"}` "run in flight". Use `classifyInput()` (bridge-core.js:32) first: `"status"` → status turn (no dispatch), `"spawn"` → info pointing at the spawn card / showBridgeSpawn. |
| 2 | `setBridgePhase` → planning (via W1; set at main.js:3073) | `{type:"phase", phase:"planning"}` | Thinking indicator turn (3-dot, patch CSS lines 1124-1127); composer disabled. |
| 3 | `synthesizeBridge` preview built (main.js:3086, after `bridgePreview` filter; before DOM render 3088-3102) | `bcEmit({type:"plan", tasks: bridgePreview.map(d=>({id:d.id, task:d.task, wave:d.wave||"code"})), twoWave: bridgeTwoWaveAuto, goal})` | **Plan card**: per-pane rows (id · harness · role pill · task text · wave badge if twoWave), `summarizeRoles()` headline, and a primary **"Send to team →"** button → `dispatchBridge()`. Goal remains editable in composer (row 1 handles re-plan). |
| 4 | `synthesizeBridge` dropped-pane warn (main.js:3068-3071) | `{type:"info", text: same as toast}` | Amber info turn ("2 of 4 panes not live (…) — orchestrating the live 2"). Keep the toast. |
| 5 | `synthesizeBridge` failures (main.js:3054 no goal, 3067 no panes, 3072 no tauri, 3087 no tasks, 3106 catch) | `{type:"error", text}` (each `err.textContent =` site) | Red error turn; phase event (W1, finally:3109) returns composer to idle/preview. |
| 6 | `dispatchBridge` phase running "Sending tasks…" (main.js:3189, via W1) | `{type:"phase", phase:"running", label:"Sending tasks…"}` | Status turn + composer locked. |
| 7 | `dispatchBridge` zero-sent (main.js:3208-3213) | `{type:"error", text: toast text at 3209}` | Error turn; W1 picks up `setBridgePhase("preview")` (3212) → plan card's Send button re-enabled. |
| 8 | `dispatchBridge` dispatch summary toast (main.js:3234) | `{type:"info", key:"dispatch", text}` | "Dispatched to N (code) pane(s) · M verify held · K dead, skipped" turn. |
| 9 | `dispatchBridge` per-pane chips (main.js:3236-3237, via W2) | `{type:"pane", id, text:"task sent — working…"}` / `{…,"✗ dead","bad"}` | **Live panes block** pinned under the dispatch turn: one chip row per `bridgePaneIds` member, mono id + state text, cls `ok`/`bad` colors. Reducer keys pane events by id (update-in-place). |
| 10 | `dispatchBridge` note (main.js:3241-3245 → W3 `key:"progress"`) | `{type:"info", key:"progress", text}` | Coalesced progress line ("Wave 1: dispatched …" / "PRD builds automatically when they finish."). |
| 11 | `assembleAndDispatchVerify` notes (main.js:3275, 3280, 3331-3335 → W3 `key:"progress"`) + conflicts toast (3285-3288) | progress `info`s; conflicts → `{type:"error", text:"Integration conflicts — resolve manually: …"}` | Progress line updates ("assembling the integration tree…", "Wave 2: dispatched N verify pane(s)…"); conflicts as a persistent error turn (NOT coalesced — must stay visible). |
| 12 | `pollBridgeReady` chips (main.js:3362-3365, via W2) | pane events (`✓ report` ok / `writing report…` / `working…` / `✗ died (partial report)` bad) | Live panes block updates in place, 2.5s cadence. **Renderer must never call `.focus()` here** (risk §5). |
| 13 | `pollBridgeReady` notes (main.js:3387, 3391, 3396-3402 → W3 `key:"progress"`) | `{type:"info", key:"progress", text:"Working — k/n reports…"}` etc. | Coalesced progress; stuck branch (3396-3399) emits its actionable hint text. |
| 14 | `pollBridgeReady` ready phase (main.js:3392, 3405 via W1) | `{type:"phase", phase:"ready", label}` | **"Build PRD →"** action button turn (label "Build PRD from what's ready →" on the stuck path) → `synthesizeResults()`. |
| 15 | `synthesizeResults` collecting (main.js:3432, via W1) | `{type:"phase", phase:"collecting"}` | Thinking indicator ("Building PRD…"); composer locked. |
| 16 | `synthesizeResults` success (main.js:3436-3454; emit right after `bridgePrdPath = path` 3446, ship-mode branch, and after 3456 closeBridge in non-unify branch) | `{type:"prd", path, ship: bridgeUnify}` | **PRD card**: path (mono, click → `invoke("open_external",{url:path})`), success header, and when `ship` a primary **"Run Flywheel →"** button → `runFlywheelFromPrd()`. Gate-labeled by row 18. Non-ship: card without the button ("PRD ready — opened"). |
| 17 | `synthesizeResults` failure (main.js:3460-3466) | `{type:"error", text:"PRD build failed: …"}`; W1 emits ready/“Retry — build PRD →” (3466) | Error turn + Retry action button. |
| 18 | `paintBridgeFlywheelGate` (main.js:3510-3521) | add at end (after 3520): `bcEmit({type:"info", key:"fw-gate", ready, text: btn.title})` AND mirror label onto the PRD card button: reducer stores `state.gate = {ready,label:"Run Flywheel →"|"Run Flywheel (arm needed) →"}` consumed by the prd card render | PRD card button text + tooltip show arm-state BEFORE the click (don't click through blind). |
| 19 | `runFlywheelFromPrd` (main.js:3475-3505): read-fail toast 3483, success toast 3504 | `{type:"error"}` / `{type:"info", text:"PRD loaded into the Flywheel — review the goal, then Start cycle →"}` | Info turn. NOTE 3500 `closeBridge()` only hides the (already hidden) modal; the DOCK stays open — desired. The Flywheel modal opens over it (3501), which is fine: Flywheel's Start-cycle is the human gate. |
| 20 | `restoreBridgeRun` (main.js:2305-2371): ghost discard 2334, partial rescue 2330, resume 2360-2364 (all via W3) + W1 phase events (2329 ready / 2364 running) | `{type:"info"}` turns: "Previous run discarded — its agents are no longer running." / "…reports survived — you can still build the PRD." / "A dispatch is in progress — the PRD builds automatically…" | Restore turns at dock-init. ALSO: startup call site main.js:5025 (`restoreBridgeRun()` before `pollBridgeReady()` 5026) means a webview reload re-seeds the dock automatically **if the controller initializes before line 5025** — place controller init in the bridge section (~3522), before the startup block. |
| 21 | `openBridge` PRD re-offer (main.js:2439-2452) — replicate in dock-init: same `at_bridge_prd` ≤24h read | `{type:"prd", path, ship:true}` + the 2448 note as `{type:"info"}` | Last-run PRD card re-offered on dock open ("HELD/REJECT on a recon goal is still the right Flywheel input"). |
| 22 | `showBridgeSpawn` (main.js:2462-2477) — phase "spawn" via W1 | `{type:"phase", phase:"spawn"}` | **Spawn card turn**: ADOPT the live `#br-spawn` node (`spawnCardEl.appendChild(document.getElementById("br-spawn")); brSpawn.classList.remove("hidden")`). Node-move keeps ids unique and ALL existing wiring intact: repo input + default_folder prefill (2469), count tiles (3544-3549), `renderBridgeHarness()`/`renderBridgeModels()` (2480-2526, id-bound to `#br-harness`/`#br-models`), `bridgeSpawnModels()` (2528), `#br-spawn-go` → `spawnBridgeTeam()` (3542). Move it back into `#bridge` when leaving spawn phase. |
| 23 | `spawnBridgeTeam` (main.js:2539-2573): err sites 2544/2547/2562/2569 → also `bcEmit({type:"error"})`; success path calls `openBridge()` (2566) | error turns; on success controller re-seeds pane roster + `{type:"info", text:"Team is live — N panes"}` | Spawn errors inline in the card; success swaps to the normal idle composer with the stashed goal (2567 restores `#br-goal` — composer mirrors it). |
| 24 | Dock-open init (new `openBridgeDock()`) | seeds: `{type:"info", key:"roster", text}` from `bridgeUnify ? bridgeAllLivePanes() : bridgeLivePanes()` (main.js:2262-2293, bridge-panes.js:23) | Roster line "N live panes — id · harness · role · model" + opt-in roster HUD; zero-panes + unify → emit spawn phase (row 22), zero-panes + !unify → info "Open a workspace with at least one agent" (mirrors 2388-2392). |

**Per-pane focus pins (preserves the 17-01 pin feature)**: `synthesizeBridge` reads panes from the
MODAL DOM (`#br-panes .br-focus`, main.js:3064). Two options; pick **(a) for slice 1**:
(a) dock-init also renders the hidden modal's `#br-panes` rows by calling the row-builder part of
`openBridge()` extracted as `renderBridgePaneRows(panes)` (pure refactor of main.js:2397-2430,
called by both openBridge and dock-init) — synthesizeBridge keeps reading the same selectors,
pins typed in the dock's plan card write into those inputs;
(b) later: `synthesizeBridge(panesArg?)` optional param, DOM fallback. (a) is a no-behavior-change
refactor; (b) touches the SSOT signature.

## 4. Salvage map (tracked.patch + prototype/bridge/bridge.html)

The patch is pre-phase-machine (built against old main.js with `br-synth`/`br-dispatch`/`br-collect`
buttons and the removed two-wave toggle). **Do not apply it.** Cherry-pick by hand:

CARRIES OVER (lift nearly verbatim):
- **CSS block** patch lines 1040-1200: transcript/turn styles (`.br-turn`, `.br-who`, `.br-msg`, turn-in animation 1117-1123), typing dots (1124-1127), route tags (1128-1130), **result card** (1131-1135 → restyle as the PRD card), chips (1137-1140), **input bar** (1141-1155), **roster HUD** (1157-1190), `prefers-reduced-motion` block (1193-1199). Rename `br-` → `bc-` to avoid colliding with live modal styles (styles.css:525-560 still owns `br-*`).
- **Orb**: patch markup lines 119-140 + CSS 1070-1097 — but dock-sized: shrink to a 28-40px header beacon (`.bc-dot` pulsing, `receiving` class while planning/collecting/running). The 210px center orb is a full-screen luxury; in a 380px dock it eats a third of the thread. Keep the state-class system (`idle-state`/`receiving`/`listening`).
- **Chat helpers**: `addTurn`/`brEscape` (patch 260-269 — escape EVERYTHING interpolated, the patch already html-escapes), thinking indicator `brThinking` (270-274), roster card renderer (275-292), roster-in-`at_bridge_run` idea (patch 811: `roster: brRoster` persisted) — adopt for dock restore.
- **z-index lesson** (patch 1040-1046): the overlay needed `z-index:100` above sticky z1 / toast z50 / handles z5-6. The dock avoids the entire problem by being in-flow — keep only the dock-scoped roster `z-index:2`.
- **bridge-core.js helpers** (untracked/): `classifyInput` + `parseSpawn` → composer input routing (table row 1; spawn verb now routes to the REAL spawn card instead of apologizing). `summarizeRoles` → plan-card headline. Its tests come along.

DEAD (do not carry):
- The whole patch main.js rewrite (`brBusy` single-flight lock, `runGoal`, `doStatus` flow) — superseded by the phase machine; chat must RENDER phases, not re-own the flow.
- `doSpawn` honest-stub (patch 482-489) — `spawnBridgeTeam` (main.js:2539) is REAL now; route spawn intents to the spawn card.
- `deriveRoles`/`autoRole` position-defaulting (bridge-core.js:46-62) — roles are now real per-pane state (`ws.roles[]`, counter-indexed, main.js:2256-2282) and orchestrate auto-assigns server-side (bridge-intelligent-orchestration). Use stored `p.role` ; deriveRoles only as a display fallback for roleless panes, never fed into orchestrate.
- bridge-core.js `HARNESSES` list (line 11) — stale (missing `commandcode`); the live list is `FW_HARNESSES` (main.js:2706).
- Patch's `send_input` + `"\n"` dispatch (patch 661) — superseded by `sendTaskSubmit` paste+deferred-Enter (main.js:2222-2226). Never regress this.
- Patch's lib.rs hunk (lines 1-81) — already shipped (haiku orchestrate model pin). Ignore.
- Patch's `restoreBridgeRun` (no ghost-run guard) — current 2305-2371 has the ghost discard + partial rescue; keep current.
- Mic button — wire later to the existing push-to-talk plumbing (main.js:3694+); slice none.
- prototype/bridge/bridge.html: same family as the patch (it IS the chosen Beacon-orb design); its `position:fixed` roster (line 408) and full-bleed stage are overlay-only — take palette/feel, not layout.

## 5. Risks

1. **Focus stealing vs xterm** — the #1 way to fail the operator's "let me multitask" ask. Rules: `bcRender` NEVER calls `.focus()`; only the explicit dock-open click focuses `#bc-input` (mirror toggleBrowser:2118); poll-driven renders (2.5s) must not scroll-jack either — auto-scroll `#bc-thread` only when already at bottom. The modal's `openBridge` rAF-focus (2454) is untouched (fallback path only).
2. **Esc handling** — Esc chain (main.js:4171-4185) closes the bridge MODAL keyed on `bridgeEl` visibility (4179). The dock is a different element and must NOT join the Esc chain (it's persistent by design; `#bc-close` hides it, run keeps going — same as today's modal-close semantics, restoreBridgeRun covers reopen). No code change needed; just don't add one.
3. **Rail/queue/FLIP** — untouched (left aside). The dock toggle MUST call `relayout()` (toggleBrowser precedent:2117) or xterm sizes desync with the narrower `#main`; grid handles rebuild in relayout's rAF (289-303) so they re-measure correctly.
4. **Persistence across reload** — turns are ephemeral by design; reload re-seeds from `restoreBridgeRun()` at startup (main.js:5025) + `at_bridge_prd` re-offer (table rows 20-21). Requires controller init BEFORE line 5025 and the dock's visibility persisted (`at_bridge_dock_open`) so a reload during a run reopens the dock showing the resumed run. Do NOT persist the full timeline in localStorage (stale-turn confusion; the run state IS the truth).
5. **Byte-identical / gating** — YES, flag-gate exactly like `at_bridge_unify` (2180): `at_bridge_chat_dock` localStorage flag, default OFF in slice 1. OFF ⇒ `bcEmit` no-ops, dock markup hidden, `#bridge-btn`/⌘⇧O open the modal — shipped Bridge byte-identical. Flip default ON in slice 3 after GUI-smoke; modal remains reachable (e.g. alt-click or settings) for one release.
6. **Double-driving the phase machine** — dock buttons call the SAME handlers as `#br-primary` (3529-3535): plan card Send → `dispatchBridge()`, ready turn → `synthesizeResults()`, PRD card → `runFlywheelFromPrd()`. Guard every dock action with a `bridgePhase` check identical to the br-primary dispatcher so a stale card (e.g. plan card after a re-plan) can't fire the wrong phase. Reducer should mark superseded action cards disabled on phase change.
7. **Poll flood** — W3 `key` coalescing is mandatory; without it the 2.5s `pollBridgeReady` note writes (3387-3402) append ~24 turns/minute.
8. **Spawn-node adoption** — moving `#br-spawn` into a turn (row 22) must move it BACK on phase exit, and `openBridge()` (modal fallback) hides it via `#br-spawn`?.classList.add("hidden") (2395) — adoption keeps that working since it's id-addressed. Verify both surfaces after a spawn round-trip.
9. **Width crunch** — rail(290)+dock(380)+browser(420) on small windows; see §1 media-query note.
10. **Dispatch write-protocol** — untouched by design (buildTask 3152-3171, verify variant 3293-3316, `sendTaskSubmit` 2222). The controller never composes task text. Any future Rust-side dispatch still needs the same replication (bridge-dispatch-write-protocol memory).

## 6. Slice plan

**Slice 1 — dock chassis + read-only projector (flag OFF).**
`index.html` aside (§2) + `bc-*` CSS (salvage §4) + `toggleBridgeDock` on `#bridge-btn`/⌘⇧O (flag-routed) + wrappers W1/W2/W3 + `bcEmit/bcRender` + composer→`#br-goal`→`synthesizeBridge` + plan card (read-only, Send button) + live pane chips + ready/PRD/error turns (table rows 1-18) + dock-open roster seed (row 24). Modal untouched and default.
*Verify*: `npm test` (bridge-chat-core + bridge-core suites green); flag ON in dev build: dispatch a 2-pane run from the dock, click into a terminal and type WHILE it runs (no focus theft), close/reopen dock mid-run (state resumes), reload mid-run (run resumes via 5025), flag OFF: diff-of-behavior none (modal flow identical end-to-end).

**Slice 2 — full parity: restore turns, PRD re-offer, Flywheel seam, focus pins, status intent.**
Rows 19-21 + 23; `renderBridgePaneRows` extraction (§3 option a) so per-pane pins work from the dock; `classifyInput` routing incl. status turn; `bc-auto`/`bc-unify` mirrors; gate-labeled PRD button (row 18).
*Verify*: ship-mode run → PRD card → Run Flywheel hand-off lands the stripped PRD in `#fw-goal` (3496-3503); kill all panes mid-run → reload → ghost-discard turn (and rescue turn when reports exist); pin a role in the dock → orchestrate honors it (preview shows pinned focus).

**Slice 3 — spawn card + default flip.**
Row 22 node-adoption spawn turn; flip `at_bridge_chat_dock` default ON; modal demoted to fallback; width media-query.
*Verify*: ideate-from-nothing — empty workspace, ship mode ON, dock open → spawn card → mixed claude+codex team with per-harness models → goal auto-restored (2567) → full run to PRD card; then modal-fallback smoke (flag OFF) still passes the slice-1 checklist. GUI-smoke in the PACKAGED app (pane-mcp memory: never trust `-p` probes for webview behavior).
