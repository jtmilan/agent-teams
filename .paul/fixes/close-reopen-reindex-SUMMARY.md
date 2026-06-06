# FIX — close-reopen-reindex — SUMMARY (D63)

**Loop:** PLAN ✓ APPLY ✓ UNIFY ✓ · base main `daa9c8c` · branch `feat/close-reopen-reindex`.

## Bug (pre-existing, flagged across the role-wire / queue-motion arc)

`sessionIds`/`harnesses`/`roles` are keyed by the monotonic spawn counter (`spawnPane`: `idx = ws.counter++`; id = `${wsId}-p${idx}`). `closeWorkspace` (main.js:1828) compacts `paneIds` + sets `count = survivors` but leaves those arrays idx-keyed (sparse). `persistWorkspaces` saved them + `count`; on app-restart load (`dormant`, `paneIds:[]`) `reopenWorkspace` re-spawned **positional `0..count-1`** → after a NON-LAST pane was closed, a survivor reopened with a **closed neighbor's conversation / harness / role**, and the real survivor's slot was dropped.

## Fix — B1 (preserve each pane's original counter-idx)

Persist a survivor `idxList`; reopen re-spawns each pane at its ORIGINAL idx (reads its own idx-keyed slot, keeps its id + worktree + conversation). Arrays stay idx-keyed → the `-p<idx>` id↔idx invariant the queue-motion / `bridgeLivePanes` code relies on is preserved.

- **NEW `app/src/pane-reopen.js`** — pure `paneIdx(id)` + `survivorIdxList(paneIds, count)` (fallback `0..count-1` for legacy). **+ `pane-reopen.test.js` (7 tests).**
- **`spawnPane`** — `idxOverride` param (`!= null` so idx 0 works; keeps `counter` past it so a later add-agent can't collide).
- **`persistWorkspaces`** — persists `idxList` (live = `paneIds.map(paneIdx)`; dormant = the carried one — never reads an undefined `ws.idxList` for a live ws).
- **`loadWorkspaces`** — restores `idxList`.
- **`reopenWorkspace`** — re-spawns each survivor at its idx via `idxOverride` (legacy → `0..count-1`).

**Rejected Fix A (compact arrays dense):** renumbers ids → orphans the survivor's worktree+branch (claude resumes into an empty tree), breaks cursor cwd-resume, and breaks the id↔idx invariant. (Advisor-confirmed disqualified.)

## Acceptance

AC1 survivor reopens as ITSELF after a non-last close ✓ **(operator GUI-verify — only repro path)** · AC2 last-pane-close + no-close regressions ✓ · AC3 legacy fallback ✓ · AC4 post-reopen add-agent no id collision ✓ · AC5 id↔idx invariant preserved (queue-motion/bridge unaffected) ✓.

## Verification

`node --check` clean; **vitest 73** (+7 pane-reopen). **NOTE:** the pure test covers idx-**selection only**; the persist→load→reopen RESUME correctness is **GUI-verified only** (close a NON-LAST pane → ⌘Q + relaunch → reopen → survivor returns with its own harness/role/conversation). Built + installed to /Applications from the worktree (dev-source pointer verified = `closereopen-wt`; the worktree-cwd-trap re-checked).

## Ledger note

main has **D61 = queue motion** (#122); sibling **#121** (open STATE reconcile) proposes D61=roles / D62=role-wire. This fix takes **D63** to step clear; the D61/D62 clash is #121's to reconcile on merge.

## Deferred

Dead array slots accumulate (arrays never shrink below max surviving idx) — harmless; optionally null non-survivor entries at persist. Same counter-keyed model also underlies `#workspaces`/board reopen paths — unaffected here (they render off live `paneIds`).
