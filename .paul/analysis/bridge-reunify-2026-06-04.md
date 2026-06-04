# Bridge Run 2026-06-04-001951 — REUNIFY (ground-truthed reconcile)

**Run:** `ws55308x1`, 10 panes (6 claude c0–c5 + 4 cursor cur0–cur3).
**main at reunify:** `b77d91e` · **baseline GREEN** (core 8/8 · `agent-teams-mcp --features phase-b-mutations` builds · `node --check` · app 19+6=25).
**Method:** 7-agent verification workflow (6 lane verifiers reading the UNCOMMITTED worktree diffs + 1 baseline-gates agent) + a compile oracle for c0. Pane self-reports NOT trusted.

---

## Bottom line

**This was a draft-generation run. NOTHING is committed or landed on `main`.** Every pane's branch (`agent-teams/ws55308x1-p*`) has **0 commits** since its fork — all work is **uncommitted working-tree changes** in the worktrees. The assemble/verify/merge step (the human's job after a Bridge run) has not happened yet.

Every lane verdict = **`needs-apply-on-main`**. None broken, none `do-not-land`. All work is real and (where checkable) correct.

### On the synthesizer vs the lane verifiers (NOT a synthesizer failure)

The hardened synthesizer (`final.md`) correctly flagged **non-integration**: its action #1 was *"re-land 06-01 on main b77d91e then re-run the suite"* — identical to this reunify's verdict. The synthesizer's ground-truth reads **committed** git state and runs the authoritative test against **main**, so it **structurally cannot see uncommitted worktree work** and correctly reports it as "not landed."

The one narrow correction: `final.md` C-2 phrased the live-registry **writer** as *absent in the app*. That is a false-negative **relative to main** — the read-only reviewers (cur1/cur3) also only saw main. The writer **does exist, uncommitted, in p0**. Surfacing that required reading the uncommitted worktree diff, which the lane verifiers did and the synthesizer/reviewers by design could not. Both views agree on the action: **re-apply-and-verify on main.**

> **Bridge learning:** a Bridge run leaves all output **uncommitted in worktrees**. Reconcile must (1) read each lane's diff vs **its own HEAD / `status --porcelain`**, NOT `diff main` (which shows phantom deletions from the behind-base), and (2) re-apply true files onto main — **never branch-merge** a stale lane.

---

## Per-lane verdicts (ground-truthed)

| Lane | Files | Verdict | Evidence |
|---|---|---|---|
| **c0** 06-01 SSOT + live-registry writer | `app/src-tauri/{lib.rs,Cargo.toml,Cargo.lock}` | **READY — compile-verified, pending GUI gate** | dedup done; `agent_teams_core` imported; `list_queue`+HUD call `compute_queue(.., Some(&live))`; **writer present** (`live_registry_write`/`live_registry_update`, lock-guarded RMW) wired at startup/spawn/retire; schema matches core; old `*-worktrees.jsonl` kept (separate worktree-sweep registry, correct). **Compile oracle: applied clean on main → build OK → 19+6 pass** incl. new `live_registry_startup_clears_stale_and_stamps_pid`; old `reason_and_state_projection` test removed. |
| **c2** 06-02 Phase-B skeleton | `agent-teams-mcp/{Cargo.toml,phase_b.rs,phase_b/{socket,auth,mutations}.rs}` | **LAND AS INERT** | split into socket/auth/mutations behind `phase-b-mutations`; every entry returns `Incomplete`; NO socket bind / TcpListener / getpeereid / Keychain / HTTP / new deps (grep: all such hits are comments/strings); NOT in `#[tool_router]`. Build + **9/9** tests pass. **GATE: do not wire live without cur2's HIGH items closed.** |
| **c3** stable cert | `scripts/gen-signing-cert.sh` (new) + `scripts/install-app.sh` | **LAND — but NOT "fixed"** | no key committed (scratch-only, trap-cleaned); identity literal `Agent Teams Dev` exact; idempotent; shellcheck clean; no `--options runtime`; applies clean (anchor verbatim on main). **UNVERIFIED: TCC survival (script never run — keychain mutation). GAP: `apply_update` in lib.rs still re-signs ad-hoc `-s -` → the in-app update path still churns the cdhash → TCC still lost on in-app update.** Cert fix is only half-complete until `apply_update` also uses the stable identity. |
| **c4** .paul docs | `RELEASE-v0.3-PLAN.md` + `07-0{3,4,5}-PLAN.md` | **LAND (4 new files)** | docs-only; all file:line anchors verified accurate vs main; D41/D42/D43 free; frontmatter/DAG sane; no artifact tags. |
| **c5** frontend debt | `app/src/main.js` | **LAND** | reload-reconcile (`at_pending`) + `set_max_concurrent`→toast + dead-pane coalesced toast (`DEAD_RE`/`noteDeadPanes`); `node --check` OK; `git apply --check` clean on main. **reason-null safe** (existing `r.reason && r.reason !== "-"` guard short-circuits null — NO frontend edit needed; the "renders null" worry is debunked, traced independently by 2 agents). |
| **cur0** QE tests | `app/src-tauri/tests/phase06_01_qe.rs` + Cargo dev-deps | **LAND AFTER c0** | 5 ACs lock the **core** projection (valid regardless of app rewire); additive. **Manifest triple-touch with c0** — fold dev-deps (`state-adapter`+`serde_json`; drop duplicate `agent-teams-core` if c0 made it a normal dep), regenerate `Cargo.lock` once. |
| **cur1** backend review | — | findings | corroborates c0 dedup-incomplete-on-main + c2 inert. |
| **cur2** security review | — | **GATE for Phase-B** | no CRITICAL (no live listener). HIGH: UDS same-user only; HTTP rebinding allowlist; Keychain ACL/rotation; Model-A approval-token blocklist; socket 0600 + owner check; `getpeereid` vs `SO_PEERCRED`. Close all **before** any Phase-B live wiring. |
| **cur3** contract verify | — | findings | "byte-identical" is wrong framing → **semantic parity** (same rank/needs_human/display), not identical serde bytes. Reader contract verified; writer was the missing piece (now confirmed present in p0). |

---

## Cross-lane conflict map (resolve at apply)

1. **`app/src-tauri/Cargo.toml` + `Cargo.lock` triple-touch** — c0 adds `agent-teams-core` (normal dep); cur0 adds `[dev-dependencies]`. Fold into one manifest; **regenerate `Cargo.lock` once** (don't text-merge two lock diffs).
2. **Phantom `.paul/HANDOFF-2026-06-04-v2-bridge-10pane.md` deletion** appears in EVERY lane's `diff main` (behind-base artifact). The file lives on main. **Apply true files only; never branch-merge.**
3. **`app/src/main.js` is a hot file** but **only c5 touches it** → no actual collision. `index.html`/`styles.css` untouched.
4. **`scripts/install-app.sh`** only c3 touches. But the **cert identity literal must also reach `apply_update` in lib.rs** (c0's domain, NOT changed this run) — see c3 gap above.
5. **Phase-B wire types** (`SocketRequest`/`SocketResponse`/`socket_path`) are hand-defined in the sidecar, not promoted to `core/mcp` — the app-side binder must hand-match until promoted (future wiring concern).

---

## What's LEFT (the answer to "see what's left")

**v2 milestone path:**
- **06-01 (headline)** — compile+test-verified on main. **Remaining: GUI-verify the writer actually writes `agent-teams-live.json` at spawn/retire** (a file side-effect compile can't prove), then merge. This is the one lane that needs the user's runtime gate.
- **06-02 Phase B** — skeleton landable inert now. **Real impl (live socket + auth + Keychain) is still the big lift (~2–3wk), security-gated by cur2's HIGH list.** Not this wave.
- **05-04 mic** — still **spike-only**; unblocked once 06-01 lands (frees lib.rs). c1's findings (treat as plan input, not landed code): Homebrew `whisper-cli` is NOT relocatable (`@rpath`/absolute dylibs) → **build static from source** (`-DBUILD_SHARED_LIBS=OFF -DGGML_METAL_EMBED_LIBRARY=ON`, ~3.1MB, adds **cmake** build dep); mic needs **no** capability entry (pure TCC via `NSMicrophoneUsageDescription`).

**Debt (landable now):** c5 frontend · c4 docs · c3 cert scripts (with the noted unverified/half-complete caveat).

**Deferred Bridge follow-ups** now have draft plans from c4: 07-03 (D41 spawn-time fresh worktrees) · 07-04 (D42 two-wave `git merge-tree` integration) · 07-05 (D43 claude-synthesis timeout).

**v0.3 release** — gated on 06-01 + 05-04 landing.

---

## Recommended landing order (when authorized)

1. **c0 06-01** — re-apply 3 files on main → `cargo build`/`cargo test` (already green in oracle) → **GUI-verify writer** → PR.
2. **cur0 tests** — fold manifest, regenerate lock, add test file → `cargo test -p app --test phase06_01_qe` → same PR or stacked.
3. **c5 frontend** + **c4 docs** + **c3 scripts** — disjoint, low-risk; separate PRs.
4. **c2 skeleton** — land inert (apply 3 mcp files, discard phantom deletion); keep the no-live-wiring gate.
5. Close c3's gap: stable identity in `apply_update` (lib.rs) — small follow-up, makes the cert TCC fix complete.
6. Phase-B real impl + cur2 HIGH items — own phase, security-gated.

**Status (at write):** reunify complete (assessment only). No PRs opened — awaiting the land-now-vs-hold decision.

---

## POST-LANDING (user chose "everything landable")

All lanes staged as PRs (06-01 + cur0 combined) in throwaway worktrees off main, each verified before push.

**MERGED → main `a71a6a7`** (integrated tree re-verified GREEN: app 19+6, mcp `--features phase-b-mutations` 9/9, node✓):
- **PR #38** — c4 .paul v0.3 + 07-03/04/05 deferred plans (docs)
- **PR #39** — c3 stable signing cert scripts
- **PR #41** — c2 06-02 Phase-B inert skeleton (gate: no live wiring w/o cur2 HIGH items)
- **PR #43** — reunify doc + STATE refresh

**OPEN — held for GUI-gate (CO-DEPENDENT, verify TOGETHER):**
- **PR #42** — 06-01 SSOT + live-registry writer + cur0 QE tests. Compile-verified (30 tests). Needs runtime GUI-verify that the app writes `agent-teams-live.json` at spawn/retire.
- **PR #40** — c5 frontend debt. Needs GUI-verify of reload-reconcile + toasts.
- ⚠️ #42 (backend emits `reason:null` + writes the registry) and #40 (frontend) were each verified ONLY in isolation. The end-to-end path (backend-null+writer → frontend render) has never run. **The GUI-gate must cover both merged together**, not #42 alone.

Deferred follow-up: stable identity in `apply_update` (lib.rs) completes c3's cert TCC fix via the in-app updater.
