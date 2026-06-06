# FIX — close-a-non-last-pane → reopen mismaps (counter-keyed arrays) — D63

**Base:** main `daa9c8c`. Worktree `~/Personal/agent-teams-closereopen-wt`, branch `feat/close-reopen-reindex`.

## Bug

`ws.sessionIds[]`/`harnesses[]`/`roles[]` are keyed by the monotonic spawn counter (`spawnPane`: `idx = ws.counter++`; the id is `${wsId}-p${idx}`). `closeWorkspace` (main.js:1828) compacts `paneIds` + sets `count = paneIds.length` but leaves the counter-keyed arrays untouched. `persistWorkspaces` saves those arrays + `count`. On app-restart load (main.js:1570 → `dormant:true`, `paneIds:[]`), `reopenWorkspace` (1620) re-spawns `for i in 0..count-1` reading `harnesses[i]`/(internally)`sessionIds[i]`/`roles[i]` **positionally** — so after a NON-LAST pane was closed, a survivor reopens with a **closed neighbor's** session (wrong conversation), harness, and role; the real survivor's slot is dropped.

## Fix (B1 — preserve each pane's original counter-idx)

Persist a survivor `idxList` and re-spawn each pane at its ORIGINAL counter-idx (so it reads ITS OWN sparse-array slot + keeps its id/worktree/conversation). Arrays stay keyed by original idx — this preserves the `-p<idx>` id↔idx invariant the queue-motion / `bridgeLivePanes` code relies on. (Fix A — compacting arrays dense — REJECTED: it renumbers ids → orphans the survivor's worktree+branch, breaks cursor cwd-resume, and breaks the id-idx invariant.)

- **NEW `app/src/pane-reopen.js`** (pure): `paneIdx(id)` (parse `-p<idx>`), `survivorIdxList(paneIds, count)` (survivor idxs, fallback `0..count-1` for legacy). + `pane-reopen.test.js`.
- **`spawnPane`** — add `idxOverride`; `const idx = idxOverride != null ? idxOverride : ws.counter++;` + keep counter ahead (`if (idxOverride != null && idx >= ws.counter) ws.counter = idx+1`). (`!= null` so idx 0 works.)
- **`persistWorkspaces`** — add `idxList: ws.dormant ? (ws.idxList || null) : ws.paneIds.map(paneIdx)`. Never reads an undefined `ws.idxList` for a live ws. Arrays stay as-is (keyed by idx).
- **load (1570)** — `idxList: Array.isArray(d.idxList) ? d.idxList : null` → `ws.idxList`.
- **`reopenWorkspace`** — `const idxList = (ws.idxList && ws.idxList.length) ? ws.idxList : survivorIdxList(ws.paneIds, ws.count);` then `for (const idx of idxList) spawnPane(wsId, null, ws.harnesses[idx] || ws.harness, true, undefined, idx);` (counter ends at max+1).

## Acceptance

- **AC1** close a NON-LAST pane → quit+relaunch → reopen → the survivor returns as ITSELF (own id/harness/role/conversation), NOT a closed neighbor's. **(GUI-verify — the only repro path.)**
- **AC2** regression: close the LAST pane → restart → reopen = fine; no-close → restart → reopen = fine.
- **AC3** legacy persisted data (no `idxList`) → fallback `0..count-1` (today's behavior; self-heals on next persist).
- **AC4** post-reopen add-agent gets a fresh idx (counter past max survivor idx — no id collision).
- **AC5** preserves the `-p<idx>` id↔idx invariant (queue-motion/bridge unaffected). node --check + vitest green (pure `pane-reopen` selection tested; resume correctness GUI-only).

## Risks
- R1: persist reads undefined `ws.idxList` for a live ws → guard `dormant ? ws.idxList : paneIds.map(paneIdx)`.
- R2: idx 0 dropped by a `!idxOverride` truthy check → use `!= null`.
- R3: dead array slots accumulate (never shrink below max surviving idx) — harmless, left as-is.

## Ledger note
main has **D61 = queue motion** (#122). Sibling **#121** (open STATE reconcile) proposes D61=roles / D62=role-wire → this fix takes **D63**; the D-series clash is #121's to reconcile on merge.

## Loop
PLAN ✓ → APPLY ✓ → UNIFY ✓  (D63; `close-reopen-reindex-SUMMARY.md`; PR #123; resume correctness = operator GUI-verify)
