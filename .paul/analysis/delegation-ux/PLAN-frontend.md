# PLAN-frontend.md — P0.2 (completion card) + P0.3 (clickable result)

Surgical frontend implementation plan for the Delegations panel. Scope: **only**
`app/src/main.js` and `app/src/styles.css`. `app/src/index.html` is **NOT touched** — the
completion card is built with `createElement` inside the existing `#dg-list` container.

All line numbers cite the repo at plan-time (`app/src/main.js`, `app/src/styles.css`).

---

## Ground truth (verified, file:line)

- Panel state is keyed **by worker**: `const dgWorkers = new Map()` — `main.js:3295`.
- `renderDelegations()` does `list.replaceChildren()` (`main.js:3363`) and is re-invoked on
  EVERY trailing `delegate-worker-log` / `delegate-worker-status` event (`main.js:3472`,
  `main.js:3486`). The terminal stream-json `result` line and late stdout arrive AFTER the
  run is synthesized → the panel re-renders post-completion. **Therefore any completion card
  must live in persistent module state and be rebuilt every render** — exactly like worker
  cards. Rendering it inline in the listener would get wiped by the next `replaceChildren`.
- The per-worker `dg-final` block hard-codes `final.md` — `main.js:3398-3405`
  (`fin.textContent = \`final doc → bridge/${w.runId}/final.md\`;` at `:3403`). On a HOLD the
  real file is `final.HELD.md`, so this string points at a nonexistent file. It is per-worker
  and cannot know the run-level verdict/path. **Delete it** (see Apply step 5).
- `w.finalDoc` is dead state: declared `finalDoc: null` at `main.js:3308`, never assigned or
  read. Removing the `dg-final` block leaves no dangling reference.
- Listeners are registered at module load inside a single `if (tauriEvent && tauriEvent.listen)`
  guard — `main.js:3463-3488`. The new listener goes **inside** that same block (match style;
  do NOT open a second guard).
- `invoke` wrapper — `main.js:16-19`; rejects with `Tauri API unavailable` when no Tauri.
  Canonical command-call pattern (guard + try/catch + toast) is `openExternal()` —
  `main.js:2092-2097`: `if (!hasTauri()) { showToast(...); return; } try { await
  invoke("open_external", { url }); } catch (e) { showToast(String(e)); }`.
- Verdict string contract (backend SSOT): `BridgeVerdict::as_str()` yields **lowercase**
  `"pass"` / `"hold"` / `"reject"` — `app/src-tauri/src/lib.rs:1748-1750`. The event's
  `verdict` field is lowercase. Path is computed backend-side as `final.md` (Pass) or
  `final.HELD.md` (Hold/Reject) — `lib.rs:1973-1979` — and carried in the event's `path`.
- Color tokens available — `styles.css:21-32`: `--accent` `--on-accent` `--need` (amber)
  `--on-attention` (dark ink) `--success` (green) `--danger` (red). Existing `.dg-pill`
  status variants — `styles.css:514-521`.

## Cross-plan dependencies (MUST align with the backend plan)

These are a **hard contract** with the P0.2/P0.3 backend plan. If the backend picks different
names, the frontend below must be updated to match:

| Thing | Value this plan assumes |
|---|---|
| Tauri event name | `delegate-run-result` |
| Event payload keys | `{ run_id, verdict, path, digest }` |
| `verdict` casing | **lowercase** string: `pass` / `hold` / `reject` |
| Open command name | `reveal_path` |
| Open command arg | `path` (string) |

Default-build safety: the `delegate-run-result` event is emitted only from the controller
inside `#[cfg(feature="delegate-live")]`, so in a default build it **never fires** and the new
listener is inert. `reveal_path` is always-compiled (P0.3), so there is no frontend `cfg`
concern. This inertness is by design — state it for reviewers.

---

## P0.2 — completion event + per-run card

### (a) New run-level state — `main.js`, insert right after `dgWorkers` at `:3295`

```js
const dgRuns = new Map(); // run_id -> { verdict, path, digest } — run-level completion (P0.2)
```

Run-level (not worker-level): one card per `run_id`, populated by the run-result event,
rebuilt from this map on every `renderDelegations()` (survives `replaceChildren`).

### (b) New listener — `main.js`, INSIDE the existing guard, after the
`delegate-worker-status` listener (after `:3488`, before the closing `}` at `:3489`)

Mirror the two existing listeners (defensive payload checks, render-if-open, badge poke):

```js
  // Run-level completion: ONE event per delegation after synthesis. Carries the verdict
  // (lowercase pass|hold|reject), the REAL written path (final.md | final.HELD.md), and the
  // parent-pane digest. Drives the completion card (P0.2). Inert in the default build — the
  // backend only emits this behind cfg(feature="delegate-live").
  tauriEvent.listen("delegate-run-result", (e) => {
    const p = e && e.payload;
    if (!p || !p.run_id) return;
    dgSeenAnyEvent = true;
    dgRuns.set(p.run_id, {
      verdict: typeof p.verdict === "string" ? p.verdict : "",
      path: typeof p.path === "string" ? p.path : "",
      digest: typeof p.digest === "string" ? p.digest : "",
    });
    if (delegationsEl && !delegationsEl.classList.contains("hidden")) renderDelegations();
    dgUpdateBadge();
  });
```

### (c) Render the card(s) — `main.js`, at the TOP of `renderDelegations`, between the
`list.replaceChildren();` at `:3363` and `const workers = [...dgWorkers.entries()];` at `:3364`

Cards render FIRST so the verdict (the missing "summary layer") is the first thing seen on
(re)open. ALL event-derived strings via `textContent` (`digest`/`path` originate from worker
stdout → untrusted). Verdict: lowercase for the CSS class + branching, `.toUpperCase()` for
the pill label, default branch for unknown/missing.

```js
  // P0.2: run-level completion cards (verdict pill + digest + Open-final). Rendered from
  // dgRuns (persistent) so a trailing worker-log re-render can't wipe them.
  for (const [runId, run] of dgRuns) {
    const v = (run.verdict || "").toLowerCase();
    const known = v === "pass" || v === "hold" || v === "reject";

    const card = document.createElement("div");
    card.className = "dg-result";

    const head = document.createElement("div");
    head.className = "dg-result-head";
    const pill = document.createElement("span");
    pill.className = "dg-verdict " + (known ? v : "unknown");
    pill.textContent = known ? v.toUpperCase() : "DONE"; // verdict word is the headline fix
    const rid = document.createElement("span");
    rid.className = "dg-result-run";
    rid.textContent = runId; // backend-generated, render safely anyway
    head.append(pill, rid);
    card.appendChild(head);

    if (run.digest) {
      const dg = document.createElement("div");
      dg.className = "dg-result-digest";
      dg.textContent = run.digest; // SAFE: never innerHTML of worker-derived text
      card.appendChild(dg);
    }

    if (run.path) {
      const foot = document.createElement("div");
      foot.className = "dg-result-foot";
      const pathEl = document.createElement("span");
      pathEl.className = "dg-result-path";
      pathEl.textContent = run.path; // REAL path from the event — NOT hard-coded final.md
      const openBtn = document.createElement("button");
      openBtn.className = "dg-open";
      openBtn.type = "button";
      openBtn.textContent = "Open final ↗";
      openBtn.addEventListener("click", () => dgOpenResult(run.path)); // P0.3
      foot.append(pathEl, openBtn);
      card.appendChild(foot);
    }
    list.appendChild(card);
  }
```

### (d) Empty-state toggle — `main.js`, update the line at `:3365`

The panel is non-empty if there are workers OR completed runs:

```js
  if (empty) empty.classList.toggle("hidden", workers.length > 0 || dgRuns.size > 0);
```

### (e) Bound memory on close — `main.js`, in `closeDelegations` next to the retired-worker
prune at `:3441`

Same "lose it on close" behavior the panel already has for retired workers (a fresh
delegation re-pops + re-renders):

```js
  for (const [k, v] of dgWorkers) if (v.status === "retired") dgWorkers.delete(k);
  dgRuns.clear(); // P0.2: drop completion cards on close (bound memory; next run re-renders)
```

(Insert the `dgRuns.clear()` immediately after the existing retired-worker loop at `:3441`.)

---

## P0.3 — clickable result

### (f) Open helper — `main.js`, add a small function near the panel helpers (e.g. right
after `dgMaybeAutoOpen` ends at `:3452`)

Mirrors `openExternal` (`:2092-2097`) exactly: `hasTauri()` guard + try/catch + toast. Path
passed as an arg (never interpolated into the command name). Backend command is `reveal_path`
(see cross-plan dependency table). It is always-compiled, so this works in any build; it is
simply never reached in the default build because no event ever populates `dgRuns`.

```js
// P0.3: open the synthesized result (final.md / final.HELD.md) in Finder/editor via the
// already-bundled tauri-plugin-opener. Command name + arg MUST match the backend plan.
async function dgOpenResult(path) {
  if (!path) return;
  if (!hasTauri()) { showToast("Tauri API unavailable"); return; }
  try { await invoke("reveal_path", { path }); }
  catch (e) { showToast(String(e)); }
}
```

(The Open button's `click` handler in step (c) calls this.)

---

## Stop hard-coding `final.md`

### (g) DELETE the per-worker `dg-final` block — `main.js:3398-3405`

Remove the whole block (comment + `if`):

```js
    // When a run completes, note the run id + the final.md path the parent pane digest names.
    // We only surface the path string (no opener — there is no file-open command here).
    if ((w.status === "done" || w.status === "retired") && w.runId) {
      const fin = document.createElement("div");
      fin.className = "dg-final";
      fin.textContent = `final doc → bridge/${w.runId}/final.md`;
      card.appendChild(fin);
    }
```

It is per-worker (can't know the run verdict/path) and hard-codes `final.md` (wrong on HOLD).
The run-level card from step (c) replaces it with the REAL path from the event. This deletion
is intentional — call it out for reviewers. (The `.dg-final` CSS at `styles.css:531` becomes
dead; optional to remove — leave it to keep the diff minimal, or drop it in step (i).)

---

## CSS — `styles.css`, insert after the `.dg-pill` variants (after `:521`)

Verdict pill reuses the existing status-pill token shape (`.dg-pill` at `:514-518`). PASS →
`--success`, HOLD → `--need` (amber), REJECT → `--danger`, unknown → neutral; dark ink
(`--on-attention` / `--on-accent`) reads on all. The Open button mirrors `#delegations-btn`
(`:537-543`).

```css
/* P0.2 completion card: ONE per run — verdict pill + digest + open-final. Verdict-aware:
   HOLD/REJECT route to final.HELD.md (amber/red), PASS to final.md (green). */
.dg-result { background: var(--bg); border: 1px solid var(--line); border-radius: var(--r-3); padding: var(--s-3); }
.dg-result-head { display: flex; align-items: center; gap: var(--s-2); margin-bottom: var(--s-2); }
.dg-verdict {
  font-family: var(--font-mono); font-size: 10px; line-height: 1.3; font-weight: var(--fw-semibold);
  border-radius: var(--r-pill); padding: 2px var(--s-2); white-space: nowrap;
  background: var(--accent); color: var(--on-accent);
}
.dg-verdict.pass { background: var(--success); color: var(--on-attention); }
.dg-verdict.hold { background: var(--need); color: var(--on-attention); }
.dg-verdict.reject { background: var(--danger); color: var(--on-attention); }
.dg-verdict.unknown { background: var(--bg-hover); color: var(--muted); border: 1px solid var(--line); }
.dg-result-run { font-family: var(--font-mono); font-size: 10px; line-height: 1.3; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.dg-result-digest { font-family: var(--font-mono); font-size: 11px; line-height: 1.5; color: var(--fg); white-space: pre-wrap; word-break: break-word; margin-bottom: var(--s-2); }
.dg-result-foot { display: flex; align-items: center; gap: var(--s-2); justify-content: space-between; }
.dg-result-path { font-family: var(--font-mono); font-size: 10px; line-height: 1.4; color: var(--muted); white-space: pre-wrap; word-break: break-all; }
.dg-open {
  background: var(--panel); color: var(--fg); border: 1px solid var(--line);
  border-radius: var(--r-2); padding: var(--s-2) var(--s-3); font-size: 11px; font-weight: var(--fw-medium);
  cursor: pointer; white-space: nowrap;
}
.dg-open:hover { border-color: var(--accent); }
```

---

## Apply list (ordered)

1. `main.js:3295` — add `const dgRuns = new Map();` after `dgWorkers`.
2. `main.js:3363/3364` — in `renderDelegations`, add the run-card loop (step c) between
   `list.replaceChildren();` and `const workers = …`.
3. `main.js:3365` — widen the empty-state toggle (step d).
4. `main.js:3398-3405` — DELETE the per-worker `dg-final` block (step g).
5. `main.js:~3452` — add the `dgOpenResult` helper after `dgMaybeAutoOpen` (step f).
6. `main.js:3441` — add `dgRuns.clear();` in `closeDelegations` (step e).
7. `main.js:3488` — add the `delegate-run-result` listener inside the existing guard (step b).
8. `styles.css:521` — add the `.dg-result` / `.dg-verdict` / `.dg-open` rules.
9. (optional) `styles.css:531` — remove now-dead `.dg-final` rule.
10. Verify: `node --check app/src/main.js`.

## Verification

```
node --check app/src/main.js
```

Manual (gated build only, `--features delegate-live` + armed): fire a delegation, let it
synthesize → a completion card appears at the top of the panel with the verdict pill
(PASS green / HOLD amber / REJECT red), the digest, the real path (`final.md` vs
`final.HELD.md`), and an "Open final ↗" button that opens the file via `reveal_path`. In a
default build the listener never fires and nothing changes — confirmed by the `cfg`-gated emit.

## XSS / safety notes

- `run.digest`, `run.path`, `runId` are rendered via `textContent` only — worker stdout is the
  most-untrusted model output; never `innerHTML`.
- The Open button label is a static string; the untrusted `path` is passed as an `invoke` arg,
  never interpolated into the command name or any markup.
- `index.html` is untouched.
