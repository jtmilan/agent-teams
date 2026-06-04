# PAUL Session Handoff — v2 10-pane Bridge (supersedes the 9-pane handoff)

**Session:** 2026-06-04
**Phase:** 07 Bridge-hardening ✅ (2/2) → next is **v2** (Phase 06 MCP + 05-04 mic), via a **10-pane Bridge run** (6 claude + 4 cursor)
**main HEAD:** `403cfb1` · **0 open PRs** · **Latest tag:** v0.2.0
**Supersedes:** `HANDOFF-2026-06-04-v2-bridge-distribution.md` (the 9-pane version) — this is the same plan scaled to 10 panes + the grid/cap setup.

---

## Session Accomplishments (delta since the 9-pane handoff)
- **PR #36 — workspace count-picker now offers 10 + 12** (`app/src/index.html`; was capped at 9). Grid auto-cols (`min(5, ceil(sqrt(n)))`) lays out 10/12 as a 4-col grid. **Built + installed** to `/Applications` (v0.2.0 from `403cfb1`).
- **Re-scoped the Bridge distribution from 9 → 10 panes** (added a 4th cursor: a dedicated **contract/integration verifier** for the riskiest seam).
- (Prior this session, in the superseded handoff + STATE D34–D40: v0.2.0 shipped; dev self-updater; Scheduler+Voice via Bridge → v1 done; **Bridge hardened** 07-01 ground-truth + 07-02 auto-synth, both adversarially reviewed; stale worktrees wiped.)

---

## Decisions Made
| Decision | Rationale | Impact |
|----------|-----------|--------|
| 10-pane split = **6 claude + 4 cursor** | more verify lenses on risky code (06-01 byte-identical, Phase-B security) | 4 code + 2 plan/spike + 4 verify |
| 4th cursor = **contract/integration verifier** | 06-01 must stay byte-identical; c0-writes ↔ c2-reads the live-registry format is the riskiest seam | dedicated diff-the-projection + verify-the-contract lane |
| Count picker gains 10 + 12 (PR #36) | a 10-pane workspace wasn't selectable (capped at 9) | grid count 10 now real |

---

## Gap Analysis with Decisions

### ⚠️ Scheduler cap blocks a 10-pane spawn (operational, MUST handle)
**Status:** SETUP-REQUIRED. The Scheduler (D33, default `max_concurrent`=3) **queues** spawns over the cap, and the Bridge only dispatches to **live** panes. Creating 10 with cap=3 → 3 live + **7 queued** → 7 lanes never get a task.
**Fix:** **Bump the Scheduler cap to ≥10 (the `[− +]` stepper) BEFORE creating the workspace.** Then all 10 spawn live.

### v2 APPLY (06-01 SSOT, 06-02 Phase B, 05-04 mic)
**Status:** OPEN — the 10-pane Bridge is the vehicle. 06-01 (`lib.rs`) is the critical/risky lane (byte-identical output). 05-04 code is **blocked behind 06-01** (both want lib.rs) → 05-04 = spike-only this wave. 06-02 = **design + inert skeleton only** (security-sensitive; never merge live socket/auth/Keychain unreviewed).
**Reference:** `06-01-PLAN.md`, `06-02-PLAN.md`, `05-04-PLAN.md`.

### Same as prior handoff: cert (TCC churn), 05-02 frontend debt, deferred Bridge (P0-B/P1/timeout).

---

## Open Questions
1. Dispatch the 10-pane Bridge **as-prepped**, or **dry-run** first (synthesize the 10 one-line tasks)?
2. Confirm the **3rd + 4th cursor** roles — assumed **security review** (cur2) + **contract/integration verify** (cur3).
3. STATE.md top section still stale ("Next = v0.2 release"); Continuity is current.

---

## THE PREPARED 10-PANE BRIDGE (main artifact)

**Setup (do in order):** (1) **Scheduler cap → 10** (stepper). (2) Create a **fresh** workspace, pick the **10** tile. (3) Dispatch. Auto-synth ON → fans-in when all 10 reports complete.

**Goal (paste into Bridge):**
```
Advance milestone v2 + clear debt. STRICT: each pane writes ONLY its file domain — lib.rs one writer
(c0), frontend one (c5), agent-teams-mcp one (c2), scripts one (c3), .paul one (c4); c1 writes ONLY
/tmp; cursor panes write tests (cur0) or NOTHING (cur1/cur2/cur3). Shared contract (live registry,
c0 writes ↔ c2/cur3 read): JSON file agent-teams-live.json, SIBLING of state_root, schema v1
{schema:1, app_pid, updated_at, workspaces:[{id,pid,harness,repo,spawned_at}]}; core/mcp already has
LIVE_REGISTRY_FILE + registry_path + resolve_live — c0 makes lib.rs WRITE it at spawn/retire; do NOT
change the format. 06-01 is PURE dedup: list_queue + the HUD timer must produce BYTE-IDENTICAL ranked
output after importing agent_teams_core. Each pane MUST end its report with "## BOUNDARIES" (auto-synth
fires when all complete). Report per BASE/CHANGED/VERIFIED/CONTRACT/UNVERIFIED/BOUNDARIES into
<run-dir>/<pane>.md.
```

**Lanes (full per-pane focus strings are in the session transcript just before this handoff; regenerate from the lane + its plan doc if lost):**

| Pane | Harness | Lane | Owns |
|---|---|---|---|
| c0 | claude | 06-01 SSOT rewrite + live-registry writer | `lib.rs` |
| c1 | claude | 05-04 STT spike (whisper-cli + cpal) | `/tmp` |
| c2 | claude | 06-02 Phase-B design + inert socket/auth skeleton | `agent-teams-mcp/*` |
| c3 | claude | stable self-signed cert signing | `scripts/*` |
| c4 | claude | v0.3 release + deferred plans (P0-B, P1, timeout) | `.paul/**` |
| c5 | claude | 05-02 frontend debt (reload-reconcile, set_max toast, dead-pane) | `main.js`/html/css |
| cur0 | cursor Composer 2.5 | QE — tests + run all suites | `app/src-tauri/tests/*` |
| cur1 | cursor GPT 5.5 | backend pair review (read-only) — c0/c2 | none |
| cur2 | cursor 3rd | security review (read-only) — Phase-B auth, cert, euid/Keychain | none |
| cur3 | cursor 4th | contract/integration verify (read-only) — c0↔c2 live-registry seam + 06-01 byte-identical-output | none |

**Critical flags:** c0's `lib.rs` rewrite is pure dedup (byte-identical) — cur0/cur1/cur3 all verify it. **Do NOT merge c2 (Phase-B) or c3 (cert) blind** — design/skeleton only, cur2 security-gated; review before any live wiring.

---

## Reference Files for Next Session
```
@.paul/HANDOFF-2026-06-04-v2-bridge-distribution.md   # the 9-pane predecessor (full focus strings)
@.paul/phases/06-mcp-context-router/06-01-PLAN.md      # c0
@.paul/phases/06-mcp-context-router/06-02-PLAN.md      # c2
@.paul/phases/05-hud-scheduler-voice/05-04-PLAN.md     # c1 spike
@.paul/phases/07-bridge-hardening/07-01-SUMMARY.md     # ground-truthed synthesizer
@.paul/phases/07-bridge-hardening/07-02-SUMMARY.md     # auto-synth
@.paul/analysis/bridge-synthesis-improvements.md       # deferred P0-B/P1 detail
@app/src-tauri/src/lib.rs · @core/mcp/src/lib.rs        # SSOT-rewrite target + LIVE_REGISTRY_FILE/resolve_live
```

---

## Prioritized Next Actions
| Priority | Action | Effort |
|----------|--------|--------|
| 1 | **Set Scheduler cap = 10**, spawn a **fresh 10-pane** workspace, dispatch the Bridge (or dry-run first) | M |
| 2 | Assemble/verify/merge each landed lane (diff-vs-main per 07-01; auto-synth monitors) | M |
| 3 | After 06-01 lands: APPLY 05-04 mic (lib.rs free) | M |
| 4 | v0.3 release once 06-01 + 05-04 are in | S |
| 5 | Phase B real impl (06-02) only after security review of the skeleton | L |

---

## State Summary
**Current:** Phase 07 ✅ (Bridge hardened) · v2 ~20% · v0.2.0 shipped. main `403cfb1`, 0 open PRs. Count picker → 10/12 (installed).
**Next:** cap=10 → fresh 10-pane workspace → dispatch the prepared Bridge (or dry-run).
**Resume:** `/paul:resume` → read this handoff.

**Gotchas:** `gh` needs `env -u GITHUB_TOKEN`; PR-only to main; verify `git merge-base --is-ancestor` after merge; **bump the Scheduler cap before a big workspace or panes queue**; **always spawn fresh worktrees per Bridge run**; the Bridge is now ground-truthed + auto-synthesizing.

---

*Handoff created: 2026-06-04*
