# Backlog Assessment Round 4 — 2026-07-02 (main 3a49104)

Fourth "finish the tasks" pass. 5 deep-dive lenses (A security/daemon · B app data/resource · C build/CI/deps · D harness/MCP · E frontend/refactor) + 1 completeness critic, all read-only vs main HEAD, each item dedup'd against the 3 open PRs (#277/#278/#279). 26 items assessed. Most of the deferred/owed backlog is either already **done/obsolete** or **blocked on the 3 open PRs merging** (they touch lib.rs/main.js/ci.yml). This PR (#280) ships only the **safe + non-colliding** subset.

## Shipped in #280

| ID | Item | Fix |
|---|---|---|
| **A5** | multi-instance socket + state_root collision (unguarded) | connect-probe (`socket_has_live_peer`) before unlinking the socket → a 2nd instance never strands a live peer on an orphaned inode; non-blocking `flock` (`acquire_instance_lock`) on an `instance.lock` sibling before the startup wipe → a 2nd instance sharing the same state_root no longer clobbers the 1st's state. Both keyed on state_root (isolated-dev never false-collides). +3 unit tests. |
| **B2** | `registry_rewrite` bare `fs::write` (non-atomic RMW of the worktree registry) | wrap in `write_atomic` (temp+rename); crash mid-write no longer truncates the load-bearing trailing-newline. +1 test. |
| **B3** | `claude_primed` set never removed on close | `close_workspace` now drops the priming flag on every path (unbounded HashSet leak, one id per closed claude pane). |
| **critic** | `collision-radar` orphan crate | **Deleted** — a whole advisory crate compiled every build with **zero** wiring anywhere (same never-shipped-module class as the kanban-core orphan). Removed from the workspace + Cargo.lock. (Operator chose delete over wiring `--strict` into the fold gate.) |

Gates: workspace **508/0** (was ~528; collision-radar's own tests removed with the crate), app-crate **281/0** (+3), delegate-live compiles, workspace fmt+clippy clean.

## Closed as done / obsolete — no work (7)

- **A1** ps→sysctl — *drop*: a native `kinfo_proc` walk hard-codes the ABI offsets = the exact fragility we cited, for a gate that's off the hot path.
- **A3** daemon LaunchAgent flip — *done*: confirmed default-inert (plist is pure string-gen, never bootstrapped). Arming is operator-owned.
- **A4** SERVED_BY_APP — *drop*: premise false — it's a **live** wire-protocol constant in the daemon router, not dead code.
- **A6** pidfile→pgid — *done*: no pidfile concept exists; the one place needing group teardown already `killpg`s; the daemon's `Child::kill` is a deliberate reuse-safe choice.
- **A7** coordinator-gate residual — *done*: no fail-open hole; exhaustive `op_requires_mutations` SSOT + fail-closed gate. Covered by #275/#262.
- **B4** residual data-loss — *done*: the dangerous parse-fail→`unwrap_or_default`→write-whole class is entirely in #278; remaining sites are read/append-only.
- **D4** OpenCode model-picker — *done*: the entity-doc claim was **stale** — model is wired end-to-end (FE picker → `modelByHarness` → supervisor `-m`).
- **critic (ade)** — *false positive*: verified the `core/flywheel/src/lib.rs` header has all boxes checked, no `TODO P0/P1`, and no reference to a missing design doc. Nothing to fix. (Dropped after ground-truthing.)

## Deferred — collides with open-PR files; clean once #277/#278/#279 merge (10)

`A2` live.json two-writer (latent behind uncompiled daemon-spawn) · `C1` build sidecars in CI (drift-guard in #277 suffices) · `C2` tiny_http feature-gate (lib.rs, ~1k default-OFF lines) · `C4` app-crate clippy never gated (~22 warnings; ci.yml + lib.rs) · `C5` eslint advisory→hard (follow #279's dead-code shrink) · `D5` state-blind FE badge (no backend field needed — FE knows the harness; main.js) · `E1` delegation-log-core extraction · `E2` layout-geometry extraction · `E3` presets dead-API trim · `E4` fw-/br-hl- twin dedup · `E5` a11y residuals (3 modals lack `role=dialog`, no skip-link, no focus-trap outside wizard).

## Live-verify owed — never ship blind (3)

`D1` codex MCP injection (agent-teams MCP is NOT injected for codex today; the feared `-c mcp_servers` hard-fail is currently moot) · `D2` opencode MCP injection (only the turn-end plugin is injected) · `D3` per-harness `--` end-of-options flip (main has neither a blind `--` nor a gate; latent only for a prompt starting with `-`). Each needs a real CLI smoke.

## Operator / multi-week (3)

`E6a` 07-T4 two-wave live GUI gate · `E6b` Phase 08 Q4 PTY-ownership + 08-T9 packaged GUI-verify · `E6c` Phase 15 notarization (Apple credentials).

## Next actions (operator)

1. Merge **#277 → #278 → #279 → #280** (gh CLI as jtmilan). All touch ci.yml/lib.rs in different regions → the later merges may need a trivial rebase.
2. After merge, the 10 "deferred" items above become a clean round-5.
3. GUI-verify A5's dual-instance behavior (dev+prod, fast relaunch) — the guard is designed to be non-bricking (soft-skip, never a hard exit), but confirm in the packaged app.
