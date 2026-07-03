# Deep Review Round 3 — Plan (10 Opus fresh-depth lenses on main 3a49104)

Rounds 1-2 swept per-file lenses → #271/#272/#275/#276. Round 3 targeted fresh angles (verify-latest · integration · concurrency · failure-modes · schema · resource · deps · WCAG · DX · fe-arch). #275/#276 VERIFIED SOLID (no daemon-gate fail-open). Ships the safe-now subset as 3 PRs; involved/live-verify items deferred with plan.

## PR-1 — Data + concurrency integrity (`feat/rev3-data-integrity`, `~/agent-teams-r3-data`)

The round's sharpest thread: **silent data-loss** (parse-fail→`unwrap_or_default`→write-whole→erase) + a bug in #275's own `write_atomic`.

**Agent D1 (core crates + agent-teams-mcp):**
- core/task: `Column` gains `#[serde(other)] Unknown`; `Lifecycle`/`Actor` untagged/other fallback; `write_tasks`/`upsert_task` refuse to SHRINK the store on a partial parse (line-count guard); version stamp.
- core/flywheel/gitwt.rs `remove_worktree`: check `status.success()`, return real Err, retry `--force`/`prune`; caller keeps manifest/registry line when removal genuinely failed [failure #4].
- core/mcp: add `read_mcp_config_checked() -> Result<McpConfig,_>` (absent→Ok(default); present-but-malformed→Err) for the RMW writers; keep the infallible read for the fail-closed read path.
- core/daemon: `cold_start_sweep` move `clear_live_registry` INSIDE the `!writer_alive` guard [failure #12]; worktrees-trail versioned wrapper + `#[serde(default)]` on non-key fields, don't delete file on parse error [schema #4].
- agent-teams-mcp: the 7 mutation-tool descriptions + DEVELOPER_GUIDE name the coordinator-role gate [integration #1].

**Me (app lib.rs):**
- loops.json: per-element parse (`Vec<Value>`→filter_map) + refuse to overwrite a non-empty on-disk file with an empty parse; `Runner`/`Concurrency`/`Schedule`/`StopCondition` `#[serde(other)]`/untagged fallback [schema #1, failure #3].
- **`write_atomic` per-call-unique tmp** (atomic counter) — fixes the #275 pid-only collision (two same-process Synthesize/Settings-toggle torn write) [concurrency #1].
- `delegate-runs.jsonl`: `delegate_runs_lock` around trim + backfill_pr_url RMW + unique tmp [concurrency #2].
- mcp-config RMW writers use `read_mcp_config_checked` → refuse on malformed (never wipe) [schema #3].
- runs.jsonl: mirror the delegate-runs 500-line/1.5MB trim-on-append cap [resource #1].
- `pane_write_locks.remove(&id)` in close_workspace [resource #3]; `start_dictation` stop-prev-capture [resource #4].
- `apply_update`: `&&`-gate ditto/codesign/open + `codesign --verify` before `open`, else re-open old [failure #2].

## PR-2 — Build + supply-chain integrity (`feat/rev3-build-integrity`, `~/agent-teams-r3-build`)

**Me:** rebuild the 3 `agent-teams-{mcp,mcp-coordinator,daemon}` sidecars from CURRENT source (build-*-sidecar.sh) + commit — the actual stale-sidecar fix (shipped binaries lagged source by #271/#275, incl. the daemon gate) [DX #1].

**Agent B1 (scripts/CI/docs, NOT app Cargo.toml/lib.rs):**
- CI: sidecar drift-guard job (rebuild + `git diff --exit-code binaries/`) [DX #1/#2]; `cargo audit` job (install + run) [deps top].
- pin `build-whisper-cli.sh` clone to the recorded commit; `fetch-whisper-model.sh` → immutable `/resolve/<sha>/` + sha256 verify [DX #5, deps #1].
- delete `app/bun.lock` [deps #5]; `scripts/test-all.sh` (mirror the 5 CI jobs) + README "Testing" section [DX #3]; `.paul/STATE.md` staleness banner + PRD.md historical header [DX #6/#8]; events.jsonl writer-side byte-cap rotation in `state-writer.sh` [resource #2].

## PR-3 — A11y + FE robustness (`feat/rev3-a11y-fe`, `~/agent-teams-r3-fe`) [Agent F1]

- WCAG: wizard `trapModalFocus` [a11y #1]; `#dl-hud`+`#queue` `aria-live` + delegate completion toast [a11y #2/#7]; split-divider keyboard resize + aria-valuenow [a11y #3]; `--muted` AA on atelier/phosphor/precision [a11y #4]; label the 4 placeholder-only inputs [a11y #5]; `#wiz-error` role=alert [a11y #6]; `#topbar-more-btn` aria-expanded [a11y #8]; 2px focus ring on LG [a11y #9]; nav landmark + rail headings [a11y #10].
- Bridge verify-wave manifest write: `.catch(()=>{})`→await+loud-abort (drops reviewer/security reports) [failure #5]; all-panes-die → terminate+toast, not wedged "running" [failure #8]; `pollBridgeReady` sendTaskSubmit `.catch` [arch #1].
- Dead-code deletes (grep-verified): `renderRecents` (main.js:3575), `cols-sel` wiring (9104), `isLeaf`/`isSplit` (layout-tree), `isKnownRole` (presets).

## DEFER (documented, not this round)
- **Multi-instance collision** (socket connect-probe before unlink + `state_root` wipe single-instance flock) [failure #1/#10] — involved, security-adjacent → own PR.
- **pidfile→real pgid** [failure #6] — needs RunContext to expose pgid (core change) → coordinate next round.
- Committed-binaries→build-in-CI (drift-guard catches it now); `tiny_http` feature-gate (lib.rs collision w/ PR-1); portable-pty/nix bump (transitive, verify); SERVED_BY_APP dead protocol (daemon-off).
- Refactors: delegation-log-core / layout-geometry extraction, presets dead API trim, fw-*/br-hl- twin dedup — nice-to-have.
- push✓/PR✗ app-loop verdict [failure #7] — small; fold if PR-1 lib.rs has room, else defer.

## Acceptance
PR-1: workspace + app-crate tests green (+ new serde-fallback + parse-fail-preserve + write_atomic-concurrent tests); clippy/fmt clean. PR-2: sidecars rebuilt + drift-guard green; scripts parse. PR-3: vitest green (+ new); visual 6/6; a11y verified in webkit render where possible.
