# PAUL Session Handoff

**Session:** 2026-06-25 — §7 review → build 08-T5/T6/T7 → merge → rebuild apps
**Phase:** Milestone v3 (phases 07–16). Phase 12 CLOSED; Phase 08 Sub-build 3 codeable surface COMPLETE (gated-OFF).
**Context:** Cleared the security gates, built the two gated phases to PR with adversarial-panel review, merged all to main, recovered a stale-base merge mishap, and rebuilt both prod + dev apps from main.

---

## Session Accomplishments

- **Unblock artifacts** (PR #234, merged) — 08-T5/T6/T7 security review (CONDITIONAL GO), Phase 12 security re-review (GO), Sub-build 3 hardened design. Authored + adversarially citation-verified.
- **Phase 12 verify-before-send HTTP dial** (PR #236, merged) — Tasks 2–4 (H1 single-`TcpStream` + H2 body-buffer-before-Bearer + squatter AC-2/AC-9/AC-10). 7-lens panel (0 HIGH) → **§7 three-lens merge-gate sign-off GO** (0 CRITICAL/HIGH, 20 blockers green) → UNIFY (`12-01-SUMMARY.md`). UDS path byte-for-byte unchanged.
- **Phase 08 Sub-build 3** (PRs #238 + #247, merged) — daemon socket role-inversion + streaming, 3 reviewable slices, all gated-OFF. See `.paul/phases/08-daemon/08-SUBBUILD3-SUMMARY.md`. Panels caught the install.sh socket-collision + the AC-6 key-collision HIGHs.
- **Merge recovery** — #240/#243 hit the stale-base trap (merged into slice-branch bases, not main); re-landed cleanly as #247. All 6 session PRs now on main; 4 worktrees + 6 local + 6 origin branches pruned.
- **App rebuild** — prod "Agent Teams" + dev "Agent Teams Dev" rebuilt from main (`4ee6853`) → v0.9.0, both launch clean, daemon correctly gated-OFF (no LaunchAgent). Isolated state dirs.

---

## Decisions Made

| Decision | Rationale |
|----------|-----------|
| Author unblock artifacts instead of looping | Every remaining phase ends in a human gate; agents produce the review/design INPUTS, not the gate. |
| Build Sub-build 3 in 3 slices (stacked PRs) | Large + risky (PTY-reader thread). Reviewable increments; riskiest (streaming) isolated last. |
| Re-land #240/#243 via a fresh PR (#247) | They merged to the wrong base (stale-base trap). Cleanest recovery = rebase onto main + one PR. |
| Defer spawn/PTY-ownership (Q4) | AC-1 production wiring is a large security surface (spawning processes) — own sub-build + review. |
| Ship everything gated-OFF | Security review's standing condition; arming needs live-verify + 08-T9 GUI-verify. |

---

## Gap Analysis — operator-owned (agents cannot clear)

### Arming gates (before the daemon/dial go live)
- **08-T9 packaged GUI-verify** — AC-1..6 in the packaged app (detached-PTY survives Cmd+Q, no double-spawn, idle-shutdown). Needs the daemon bundled first (currently gated-OFF, not in externalBin).
- **Throwaway-repo live-verify** of the daemon streaming write path before flipping `allow_mutations` on.
- **Phase 12 dial** is opt-in (`http_enabled` default off); security verdict GO.

### GUI-verify of merged UI surfaces (already on main, in the rebuilt app)
- Spawn a pane (validates the `harness`-crate extraction + supervisor refactor + MF-E write-path) · kanban drag · centered checkbox · graph overlay.

### Deferred / demand-gated
- **Q4 spawn/PTY-ownership-transfer** (the daemon owning live PTYs) · claude banner-prime · 16-T4 recursion · 14-T5 MCP mutation tools · Phase 15 Apple signing creds.

---

## Open Questions

- **STATE.md + ROADMAP.md reconciliation — DONE (PR #251, awaiting merge).** Both reconciled: STATE prepends a current LATEST entry (Phase 12 CLOSED + Sub-build 3 BUILT, gated-OFF + the stale-base mishap); ROADMAP flips the Phase 12 row to BUILT+CLOSED and the Phase 08 row to Sub-builds 2+3 LANDED. The concurrent sibling `core/flywheel`/`harness` work (#237, #239–#248) is explicitly noted as NOT reconciled here (their flywheel-stage ledger, not ours). **Action: merge #251.**

---

## Reference Files for Next Session

```
@.paul/phases/08-daemon/08-SUBBUILD3-SUMMARY.md          (what was built across slices 1-3)
@.paul/phases/08-daemon/08-04-SUBBUILD3-HARDENED-DESIGN.md (the design; Q4 spawn-transfer is the next big piece)
@.paul/phases/08-daemon/08-VERIFY-AND-FIRST-SLICE.md      (08-T9 packaged AC-1..6 verify procedure)
@.paul/phases/12-sidecar-dial/12-01-SUMMARY.md            (Phase 12 closed)
@.paul/phases/12-sidecar-dial/12-03-S7-SECURITY-SIGNOFF.md (the §7 merge-gate GO)
```

---

## Prioritized Next Actions

| Priority | Action | Owner |
|----------|--------|-------|
| 1 | GUI-verify the rebuilt app: spawn a pane · kanban drag · checkbox · graph | Operator |
| 2 | **Merge PR #251** (STATE.md + ROADMAP.md unify reconcile — done, awaiting merge; merge as jtmilan, two-click) | Operator |
| 3 | 08-T9 packaged AC-1..6 verify (needs daemon bundled) — the gate to arm Sub-build 3 | Operator → then agents |
| 4 | Q4 spawn/PTY-ownership-transfer sub-build (design + security review first) | Review → agents |
| 5 | Remaining wall: 16-T1 arm · Phase 15 Apple creds · 16-T4 · 14-T5 | Operator / defer |

---

## State Summary

**Current:** main has Phase 12 dial + Sub-build 3 (slices 1-3) + the sibling's flywheel/harness refactor. Apps rebuilt v0.9.0 (prod + dev), both launch clean, daemon gated-OFF. Session worktrees/branches all pruned.
**Next:** merge PR #251 (STATE+ROADMAP reconcile); operator GUI-verifies the rebuilt surfaces; then the arming gates (08-T9 verify, live-verify) and Q4 spawn-transfer.
**Resume:** `/paul:resume` → read this handoff. (UNIFY complete: SUMMARYs on main #249 · STATE+ROADMAP in #251.)

---

*Handoff created: 2026-06-25*
