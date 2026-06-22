# PAUL Session Handoff — P10: InsForge Run-History Dashboard (integration + verification)

**Session:** 2026-06-21
**Phase:** control-plane-integration — P10 (observability/persistence; independent of and after P9)
**Context:** 4 parallel builders produced the DB schema, the Rust emitter, the FE data layer,
and the FE view. This session was the **integrator + verifier**: wired the env seam, ran the
FE acceptance build, and proved the chain end-to-end with real evidence (admin SQL + anon key,
**no credential-store scraping**), then wrote the PAUL closure docs. All work on
`feat/p10-insforge-dashboard`, **uncommitted** (standing rule).

---

## Session Accomplishments

- **Env wiring** — created `dashboard/.env.local` with the real `VITE_INSFORGE_URL` +
  publishable `VITE_INSFORGE_ANON_KEY` from INSFORGE-SETUP.md; confirmed it's gitignored
  (`git check-ignore` → ignored; absent from `git status`). No secret in any file.
- **FE acceptance gate** — `cd dashboard && bun run build` → `tsc && vite build` clean: 126
  modules, `dist/` emitted, 574ms, 0 errors. No integration-seam fixes were needed.
- **3-part end-to-end verification (honest scope):**
  - **(a) static** — emitter wire-format (`insforge_emit.rs`) cross-checked column-by-column
    against the live `get-table-schema` for all three tables: **no mismatch**; verbs correct.
  - **(b) dynamic DB+trigger** — admin `run-raw-sql` INSERT loop+run, UPDATE to PASS/done/pr_url
    → AFTER UPDATE realtime trigger fired **with no error**; jsonb round-tripped; event_count=1.
  - **(c) dynamic anon read** — anon-key GET returned the row under RLS (HTTP 200); anon POST
    rejected (`42501` RLS violation, 401). **Trust boundary holds.**
  - **Cleanup** — deleted all fake rows; all three `acp_*` tables empty (0/0/0).
- **Running-app-unaffected** — `cargo check --no-default-features --features delegate-live`
  green; non-delegate check green; `insforge_dashboard` flag ABSENT in the dev mcp-config ⇒
  `resolve()` → None ⇒ no thread, no network ⇒ live dev app byte-for-byte unchanged.
- **REST-mount doc defect found** — live mount is `/api/database/records/{table}` (emitter is
  correct); INSFORGE-SETUP.md's curl examples use `/rest/v1/` which 404s. Code right, doc wrong.
- **Closed the loop** — wrote PLAN + SUMMARY + this HANDOFF + prepended STATE.md `LATEST`.

---

## Decisions Made

| Decision | Rationale | Impact |
|----------|-----------|--------|
| Verify seam-by-seam, NOT a live emitter run | Live run needs the user's service key + flag flip (human steps); scraping the key was explicitly prohibited | Chain proven honestly; one hop (running binary POSTs) stays human-gated |
| Anon key in `.env.local` is fine | InsForge anon key is a non-expiring publishable JWT, gated by RLS not secrecy | Dashboard reads work; the file is still gitignored |
| Did NOT fix the INSFORGE-SETUP.md `/rest/v1/` prose | Doc-only defect; editing non-load-bearing prose isn't warranted without a commit; code is correct | Flagged in SUMMARY for a follow-on doc fix |
| Did NOT flip the live flag or run the loop | Explicit constraint; flag flip is classifier-gated (agent can't) and trust-gated | Emitter stays a no-op until a human arms it |

---

## Gap Analysis with Decisions

### Hosting the dashboard
**Status:** DEFER (next action) — it's a static read-only Vite app; `dist/` builds clean.
Host on InsForge hosting / Railway / `here.now`. **Reference:** `dashboard/` (`bun run build` → `dist/`).

### `INSFORGE_SERVICE_KEY` not set
**Status:** DEFER (human) — the emitter's write credential; deliberately NOT in any file.
Set it in the app's env. **Reference:** `INSFORGE-SETUP.md` §"Server write"; `insforge_emit.rs` `ENV_KEY`.

### `insforge_dashboard` flag OFF
**Status:** DEFER (human, after trust) — flip to `true` in the live `mcp-config.json`. Agent
cannot (classifier-gated). Until then the emitter is a no-op. **Reference:** `~/Library/Application Support/agent-teams-dev/mcp-config.json`.

### INSFORGE-SETUP.md REST-mount example wrong
**Status:** DEFER (doc fix) — change the curl examples from `/rest/v1/` to
`/api/database/records/`. Code unaffected. **Reference:** `dashboard/db/INSFORGE-SETUP.md` §"Server write".

### P10.4 in-app history tab
**Status:** DEFER (the "B" graduation) — a JS panel inside `main.js` next to `dl-hud` reading
`acp_runs`. Pure-FE follow-on once the emitter is proven in the wild. **Reference:** 02-integration.md §7 P10.4.

### Branch uncommitted
**Status:** DEFER (commit-when-asked) — `feat/p10-insforge-dashboard` has the emitter + dashboard
+ .paul docs, none committed. **Reference:** `git -C ~/Personal/agent-teams status`.

---

## Open Questions

1. **Commit strategy** — commit P10 on its own branch/PR, or fold into the larger unmerged
   P1–P6/P9 land-to-main effort?
2. **Where to host** the static dashboard (InsForge hosting vs Railway vs here.now)?
3. **When to arm** `insforge_dashboard` — after a throwaway-row trust run, or straight to prod?

---

## Reference Files for Next Session

```
@.paul/analysis/control-plane-integration/PLAN-2026-06-21-p10-insforge-dashboard.md      (the plan)
@.paul/analysis/control-plane-integration/SUMMARY-2026-06-21-p10-insforge-dashboard.md   (this effort + AC table + evidence)
@.paul/analysis/control-plane-integration/02-integration.md                              (the design — Option C, §4 schema, §5 emit, §6 auth, §7 phases)
@.paul/analysis/control-plane-integration/01-teardown.md                                 (ACP archaeology)
@.paul/STATE.md                                                                          (newest-first; LATEST = P10)
app/src-tauri/src/insforge_emit.rs   (the emitter — 4-invariant best-effort discipline)
app/src-tauri/src/lib.rs             (mod gated L42 + 6 emit points: 7394/7444/8561/10061/10197/10206/11195/11221/11240)
dashboard/                           (the standalone read-only Vite/React app; db/ SQL + INSFORGE-SETUP.md)
dashboard/.env.local                 (real URL + anon key; gitignored)
~/Library/Application Support/agent-teams-dev/mcp-config.json   (flip insforge_dashboard:true to arm — human)
```
Branch: `feat/p10-insforge-dashboard` (uncommitted). InsForge: `https://insforge-sandbox.up.railway.app`.

---

## Prioritized Next Actions

| Priority | Action | Effort |
|----------|--------|--------|
| 1 | **Host the static dashboard** (`dist/`) on InsForge hosting / Railway / here.now | small |
| 2 | **Set `INSFORGE_SERVICE_KEY`** in the app env + **flip `insforge_dashboard:true`** after a trust run | minutes (human) |
| 3 | Fire one armed flywheel-verify run to prove the live emitter POSTs (the one un-proven hop) | small |
| 4 | **P10.4** — graduate history into an in-app tab next to `dl-hud` | medium (FE) |
| 5 | Fix the INSFORGE-SETUP.md `/rest/v1/` → `/api/database/records/` curl examples | trivial |
| 6 | Commit / PR `feat/p10-insforge-dashboard` (decide standalone vs fold into P1–P9 land) | small |

---

## State Summary

**Current:** P10 InsForge dashboard — integration + 3-part verification ✓. Emitter wire-format
matches the live schema; DB write + realtime trigger proven; anon read works + anon write
rejected; FE builds clean; running app unchanged (flag OFF ⇒ no-op). Branch
`feat/p10-insforge-dashboard`, uncommitted.
**Next:** host the dashboard → set service key + flip flag (human) → one live emitter run → P10.4.
**Resume:** `/paul:resume` then read this handoff.

---

*Handoff created: 2026-06-21. Nothing committed (commit-when-asked); flag left OFF; no secret written.*
