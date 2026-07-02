# PAUL Session Handoff — SESSION CLOSE (canonical)

**Session:** 2026-06-25 — §7 review → build 08-T5/T6/T7 → merge → rebuild apps → GUI-verify → memory
**Phase:** Milestone v3 (07–16). Phase 12 CLOSED; Phase 08 Sub-build 3 codeable surface COMPLETE (gated-OFF).
**Context:** Full arc — cleared the two security gates, built both gated phases with adversarial-panel review, recovered a stale-base merge mishap, rebuilt prod+dev apps, GUI-verified every surface incl. a live PTY spawn, and committed the merge-gotcha learnings. Supersedes `HANDOFF-2026-06-25-subbuild3-phase12-shipped.md`.

---

## Session Accomplishments

- **Unblock artifacts** (#234) — 08-T5/T6/T7 security review (CONDITIONAL GO), Phase-12 re-review (GO), Sub-build 3 hardened design; adversarially citation-verified.
- **Phase 12 verify-before-send HTTP dial** (#236) — built Tasks 2-4 (H1 single-`TcpStream` + H2 body-buffer-before-Bearer + squatter AC-2/9/10), 7-lens panel 0-HIGH → **§7 three-lens merge-gate sign-off GO** → UNIFY (`12-01-SUMMARY` + `12-03`). UDS byte-unchanged.
- **Phase 08 Sub-build 3** (#238 + #247) — daemon socket role-inversion + streaming, 3 reviewable slices, **all MF-A..G closed, gated-OFF**. Panels caught the `install.sh` socket-collision (slice 2) + the AC-6 cross-connection-key bug (slice 3); both fixed + regression-tested. `08-SUBBUILD3-SUMMARY`.
- **Merge recovery** — #240/#243 hit the **stale-base trap** (merged into slice-branch bases, not main); re-landed as **#247** (rebased onto main, supervisor↔`harness`-extraction conflict resolved keep-both). All session PRs on main; worktrees/branches pruned.
- **UNIFY** — STATE.md + ROADMAP.md reconciled (#251: Phase 12 row→BUILT, Phase 08 row→SB2+3 LANDED gated-OFF); SUMMARYs + handoff on main (#249).
- **Apps rebuilt v0.9.0** — prod "Agent Teams" + dev "Agent Teams Dev" (isolated state) from main, both launch clean, daemon gated-OFF (`daemon binary not bundled — skipping LaunchAgent` confirms the slice-2 fix).
- **GUI-verify PASS** (drove the native dev app via System Events) — launch sanity · board (8 state-machine columns) · graph (Phase 11, 3 nodes+edges) · full 3-step workspace wizard (folder/layout/agents incl. harness+role chips) · **live PTY spawn** (3 panes: Claude+Commandcode+Cursor, all streamed). End-to-end validates the `harness`-crate extraction (#237) + supervisor refactor + PTY path in a release build.
- **Memory** — committed the GitHub merge gotchas to the `~/Memory` vault (`e53c447`): new topic `agent-teams-github-merge-gotchas` + project auto-memory updated.

---

## Decisions Made

| Decision | Rationale |
|----------|-----------|
| Author unblock artifacts vs loop | Remaining phases end in human gates; agents produce review/design INPUTS. |
| Sub-build 3 in 3 stacked slices | Large+risky (PTY-reader thread); reviewable increments, riskiest (streaming) last. |
| Re-land #240/#243 via fresh #247 | Stale-base trap; cleanest recovery = rebase onto main + one PR. |
| Defer Q4 spawn/PTY-ownership | AC-1 production wiring = large process-spawn security surface → own sub-build. |
| Ship everything gated-OFF | Security standing condition; arming needs live-verify + 08-T9 GUI-verify. |
| Merge via gh CLI, not browser | Browser session = jtmilanest silently no-ops; CLI as jtmilan+admin works (#251: 5 browser fails → CLI instant). |
| GUI-verify: scratch folder for spawn | Spawning against the default folder created a worktree on the sibling's active checkout (caught + cleaned). |

---

## Gap Analysis — operator-owned (agents cannot clear)

### Arming gates (before the daemon/dial go live) — DEFER until verified
- **08-T9 packaged GUI-verify** — AC-1..6 in the PACKAGED app (detached-PTY survives Cmd+Q · no double-spawn · idle-shutdown). Needs the daemon bundled first (gated-OFF, not in externalBin). Ref: `@.paul/phases/08-daemon/08-VERIFY-AND-FIRST-SLICE.md`.
- **Throwaway-repo live-verify** of the daemon streaming write path before flipping `allow_mutations`.
- Phase 12 dial is opt-in (`http_enabled` default off); security verdict GO.

### Deferred sub-builds / demand-gated
- **Q4 spawn/PTY-ownership-transfer** (daemon owning live PTYs = AC-1 wiring) — own design + security review. Ref: `@.paul/phases/08-daemon/08-04-SUBBUILD3-HARDENED-DESIGN.md` §5 Q4.
- claude banner-prime (slice-1 transfer obligation) · 16-T4 recursion · 14-T5 MCP mutation tools.

### Operator decision / credential
- 16-T1 arm production app · Phase 15 Apple signing/notarize creds.

---

## Open Questions

- None blocking. STATE.md note: a concurrent sibling session is doing the `core/flywheel`/`harness` extraction on main (#237, #239–#248, #244–#248) — their flywheel-stage ledger is **not** reconciled by this session's docs (intentional; their ledger).

---

## Reference Files for Next Session

```
@.paul/STATE.md                                          (LATEST entry = this session)
@.paul/ROADMAP.md                                        (Phase 12 CLOSED, Phase 08 SB2+3 LANDED)
@.paul/phases/08-daemon/08-SUBBUILD3-SUMMARY.md          (slices 1-3, MF-A..G, gated-OFF)
@.paul/phases/08-daemon/08-04-SUBBUILD3-HARDENED-DESIGN.md (Q4 spawn-transfer = next big piece)
@.paul/phases/08-daemon/08-VERIFY-AND-FIRST-SLICE.md     (08-T9 packaged AC-1..6 procedure)
@.paul/phases/12-sidecar-dial/12-01-SUMMARY.md           (Phase 12 closed)
@.paul/phases/12-sidecar-dial/12-03-S7-SECURITY-SIGNOFF.md (§7 merge-gate GO)
~/Memory/personal/topics/agent-teams-github-merge-gotchas.md (merge/account gotchas)
```

---

## Prioritized Next Actions

| Priority | Action | Owner |
|----------|--------|-------|
| 1 | 08-T9 packaged AC-1..6 GUI-verify (needs daemon bundled) — the gate to ARM Sub-build 3 | Operator → then agents |
| 2 | Throwaway-repo live-verify of the daemon streaming write path | Operator |
| 3 | Q4 spawn/PTY-ownership-transfer sub-build (design + security review first) | Review → agents |
| 4 | 16-T1 arm · Phase 15 Apple creds | Operator |
| 5 | Demand-gated: 16-T4 recursion · 14-T5 MCP mutation | Defer |

---

## State Summary

**Current:** main @ `25a22e0` (+ sibling flywheel work) has Phase 12 dial + Sub-build 3 slices 1-3 (gated-OFF) + the harness/flywheel refactor. Apps rebuilt v0.9.0 (prod+dev), GUI-verified across every surface incl. live PTY spawn. STATE+ROADMAP reconciled; merge gotchas in the vault. Worktrees/branches pruned (build-main left build-ready).
**Next:** operator arming gates (08-T9 packaged verify + live-verify) → then Q4 spawn-transfer.
**Resume:** `/paul:resume` → reads this handoff (most-recent).

---

## Process gotchas carried (read before next merge)

- **Merge via gh CLI as jtmilan, not the browser** (browser=jtmilanest silently no-ops). Re-`gh auth switch --user jtmilan` before EVERY gh op; `-R jtmilan/agent-teams`; `env -u GITHUB_TOKEN`. **Verify content on `origin/main`, never trust gh `state=MERGED`.** Stacked PRs → merge bottom-up + delete branches, or retarget base→main via REST first. Full detail: `~/Memory/personal/topics/agent-teams-github-merge-gotchas.md`.
- **Worktree etiquette:** the main checkout is a sibling session's — never write to it; use a dedicated worktree (build-main / off-main). Spawning panes for GUI-verify → use a SCRATCH repo, never the sibling's checkout.

---

*Handoff created: 2026-06-25 (session close)*
