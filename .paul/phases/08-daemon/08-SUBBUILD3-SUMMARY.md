# Phase 08 — Sub-build 3 (daemon socket role-inversion + streaming) — SUMMARY

*Loop closed 2026-06-25. Built across 3 reviewable slices, all gated-OFF, all on main. Security path: role-inversion review `08-SECURITY-REVIEW-subbuild3-role-inversion.md` (CONDITIONAL GO, 4 blockers) → hardened design `08-04-SUBBUILD3-HARDENED-DESIGN.md` → sliced build → merged.*

## What was built (the gated 08-T5/T6/T7 surface)

The daemon becomes the socket SERVER (role inversion); the app/sidecar become clients; a long-lived per-connection streaming channel feeds live PTY output for re-attach. Built in 3 slices so each is reviewable and the riskiest (streaming) is isolated last.

| Slice | PR | Surface |
|-------|----|---------|
| **1 — foundation** | #238 | **MF-E write-path lift**: `normalize_input` + `harness_needs_split_submit` + `split_settle_ms` → `agent_teams_core` (keyed on the harness WIRE STRING — no `Harness` enum move). Daemon `handle_send_input` (normalize→split) is the ONLY public write entry; the raw `handle_write_to_pane` was removed so the defense is enforced **by visibility, not a comment**. `\n`→`\r` submit-byte doc fix. §3 additive wire types (`ListLive`/`Attach`/`Detach`, `LivePanes`, `STREAMING`/`PANE_DIED`). MF-D `op_requires_mutations` classifier. |
| **2 — accept-loop server** | #240 → re-landed in #247 | New `core/daemon/src/server.rs`. **MF-A** per-connection threads + `catch_unwind`; **MF-C** per-request `allow_mutations` read (no startup cache); **MF-F** A1-launchd-only (fail-loud, no A2 runtime fallback); **MF-D** read ops euid-only / mutations gated; `ListLive`→`LivePanes`, `SendInput`→`handle_send_input`, synthesis ops→`SERVED_BY_APP` (synthesizer stays app-resident). Also gated the `install-app.sh` daemon-LaunchAgent block (a pre-existing socket-collision HIGH the panel caught). |
| **3 — streaming/reattach** | #243 → re-landed in #247 | `core/supervisor/src/subscribers.rs` + `core/daemon/src/frames.rs`. **§4** push-from-PTY-reader delta substrate (per-pane `Arc<Mutex<SubscriberSet>>`, reader `try_send` — never blocks, never map-lock-under-buffer-lock); **MF-B** bounded per-subscriber queue + drop-on-overflow + write timeout; real `Attach`/`Detach` multiplex + snapshot/delta/error frames; global subscription keys (the AC-6 cross-connection fix). |

## MF checklist (all closed)

MF-A ✅ per-connection threads · MF-B ✅ bounded queue + write timeout + drop-on-overflow · MF-C ✅ per-request config · MF-D ✅ read-op euid-only · MF-E ✅ write-path normalize+split lifted to core · MF-F ✅ A1-only no-fallback · MF-G ✅ default-off allow_mutations unchanged.

## Verification

- Per slice: 1 implementer → 6–7-lens adversarial security panel → fixer → gate loop. The panels caught the two highest-value bugs a solo implementer shipped: the `install-app.sh` socket collision (slice 2) and the per-connection-key cross-connection teardown breaking AC-6 (slice 3) — both fixed + regression-tested (`two_connections_same_pane_one_closes_other_keeps_streaming`, `concurrent_reader_fanout_never_deadlocks_under_attach_churn`).
- Final on main: `cargo test --workspace` green; daemon 79, supervisor 50. Release build + bundle succeeds; install confirms `daemon binary not bundled (gated OFF) — skipping daemon LaunchAgent registration`.

## Decisions / deviations

- **3 slices, stacked PRs.** #240/#243 hit the stale-base trap on merge (landed on their slice-branch bases, not main); re-landed cleanly via #247 (rebased onto main, supervisor↔`harness`-crate-extraction conflict resolved keep-both). Net content identical.
- Multiplex subscriptions (Q1), explicit Detach + non-exclusive conn loop (Q2), idle-shutdown gates on zero live panes (Q3) — per the hardened design.

## Deferred / still owed (NOT codeable / operator-owned)

- **Q4 — spawn / PTY-ownership-transfer.** How panes ENTER the daemon's `DaemonSups` (the daemon actually owning live PTYs = AC-1 production wiring) is **deferred by design** — its own sub-build with its own review. Slices 2/3 were built + tested against a test-populated `DaemonSups` / fake reader.
- **claude banner-prime** — slice-1 transfer obligation documented on `handle_send_input`, needs daemon-owned spawn state (Q4).
- **Arming gates (before mutations flip on):** throwaway-repo live-verify of the streaming write path + **08-T9 packaged GUI-verify** (AC-1..6: detached-PTY survives Cmd+Q, no double-spawn, idle-shutdown). Ships gated-OFF until then.
