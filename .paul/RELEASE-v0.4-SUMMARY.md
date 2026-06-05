# Release v0.4.0 — Context Router

**Tag:** v0.4.0 (Latest) · **Cut from:** main (post Phase-06 close + v0.4 hygiene) · **Artifact:** unsigned ad-hoc arm64 `.dmg` (D17)
**Date:** 2026-06-04

---

## Headline

**v0.4.0 is the first installable carrying the v2 Context Router surface.** Everything that landed on `main` since v0.3.0 (live mic dictation) is now packaged into a release:

- **06-02 Phase-B socket seam** (PR #53, D38) — net-new Unix-domain socket (sibling of `state_root`, 0600), same-user `getpeereid` euid gate, capability-gated (`mcp-config.json allow_mutations`). `team_send_input` / `team_focus_workspace` route to the live PTY through the existing `is_alive` + `\n`-only (Model-A) gate. A.4 control-char rejection (only literal single-line text reaches the TUI).
- **06-03 Context Router** (PR #58, D44 — the v2 headline) — `team_orchestrate` / `team_broadcast` / `team_handoff` as gated MCP tools over the 06-02 socket, wrapping the in-app synthesizer/dispatch (no second synthesizer). Preview-then-dispatch preserved (D23); typed `SocketData` payload; per-op `op_timeout` SSOT (Orchestrate 180s, else 5s).
- **Router-bug fix** (`cb999a3`) — rmcp `#[tool_handler(router = self.tool_router)]` so the 5 Phase-B mutation tools are actually served by `tools/list` (were advertised in `get_info` but absent → uncallable). Verified by a stdio `initialize`+`tools/list` probe (8 tools).
- **07-04 two-wave Bridge** (PR #57, D42) — `Wave{Code,Verify}` integration via real 3-way `git merge-tree --write-tree` fold. **Inert by default** (`localStorage at_bridge_twowave`) — byte-for-byte the single-wave path until opted in.

**Mutations remain OFF by default.** The mutation socket is live but every mutating tool is gated by `mcp-config.json allow_mutations` (operator-only). A default install exposes the **read-only** MCP surface (`team_get_queue` / `list_workspaces` / `get_workspace`); the `team_*` mutation/router tools are present but refuse with `MUTATIONS_DISABLED` until the operator opts in.

## v0.4 hygiene (this cut)

- **Phase 07 closed 5/5** — backfilled `07-03-SUMMARY.md` (fresh-from-main worktrees, D41; landed INERT in PR #50, never summarized).
- **c3 cert gap fixed** — the in-app self-updater (`apply_update`) + `install-app.sh` now prefer a stable self-signed **"Agent Teams Dev"** code-signing identity, auto-provisioned by new `scripts/ensure-dev-cert.sh` (idempotent, headless via openssl + `security import`). A fixed identity pins the Designated Requirement to the cert leaf + bundle id (stable across rebuilds) instead of the churning cdhash → the microphone / Screen-Recording **TCC grant survives in-app updates** (ad-hoc re-signing reset it every build). One-time cdhash churn on the ad-hoc→stable migration is documented; **ad-hoc remains the safety-net fallback** so a fresh/headless machine still installs and runs (non-fatal sign with fallback — a failed stable-sign never aborts the install).
- **Wire-type SSOT confirmed** — the MCP sidecar re-exports the canonical `SocketRequest`/`SocketResponse`/`SocketData` from `agent_teams_core` (no duplicate wire types); app + sidecar serialize the one derive → byte-identical wire.

## Carried from v0.3

Bundle still ships `whisper-cli` (externalBin) + `ggml-tiny.en` model (~72 MB dmg) for PTT → local whisper → Voice Reply dictation (D36).

## Gates (green at cut)

- `cargo test -p agent-teams-core` 15 ✓
- `cargo test -p agent-teams-mcp --features phase-b-mutations` 14 ✓
- `cargo build -p agent-teams-mcp` (default) — mutation tools EXCLUDED ✓
- `cargo check` app ✓ · `node --check app/src/main.js` ✓
- `bash -n` on install-app.sh / ensure-dev-cert.sh / gen-signing-cert.sh ✓
- `tauri build` arm64 → `.dmg` produced ✓

## Install (D17)

Unsigned ad-hoc arm64 `.dmg`, private GitHub Release. Gatekeeper: `xattr -dr com.apple.quarantine "/Applications/Agent Teams.app"`. Apple signing/notarization (paid Apple Dev) + universal/Intel remain deferred.

## Deferred (not in v0.4)

- **06-02 Phase-B HTTP half** — opt-in loopback HTTP transport (127.0.0.1 + Origin/Host) + Keychain Bearer + Settings UI. Its own security-gated phase (PRD §14 Phase B remainder; ~2–3wk + human security review). **Not fanned-out into this release** — gated auth code requires its own reviewed branch.
- **07-04 two-wave ON** — landed inert; flipping it on requires a live native-GUI verify checkpoint.
- **PRD §12 surfaces** — kanban (CUT; blocked on a Task model), in-window editor (deferred), BridgeMCP-compat aliases (demand-gated).
- **Cross-cutting** — detached daemon (pain #3; multi-week), reactive 429 detection (D33 chose proactive cap instead), Apple signing/notarization (paid account).
