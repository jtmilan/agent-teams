# Release v0.1.4 — Cursor resume parity

**Status:** 🚢 **RELEASING 2026-06-03** — tag `v0.1.4`, arm64 `.dmg` on the GitHub Release (Latest). Patch atop v0.1.3; cut from main. Ships the cursor-resume follow-up (04-04) already merged to main (PR #11/#12). Unplanned ship task (cf. v0.1.1–v0.1.3) — this summary is the closure doc, no phase transition (Phase 05 still 1/3).

## Changed
- **Cursor↔claude session resume parity.** Cursor panes now reopen as cursor and restore their conversation; previously a cursor pane in a claude-default workspace reopened as `claude --resume <uuid>` → red "No conversation found." (GUI-verified end-to-end by the user.)
  - **Revert** of the broken 04-04 create-chat→`--resume` approach (cursor rejects empty chats → broke every NEW cursor pane). (PR #11; `280fd7f`)
  - **Per-pane harness persistence** — the real bug: `at_workspaces` stored only the workspace default; reopen respawned every pane with it. Now `harnesses[]` persists per pane; `reopenWorkspace` spawns each pane with its own harness. (PR #12; `44e0603`)
  - **Reopen safety net** — resume only if a session exists on disk, else start fresh (claude `--session-id`, cursor no `--continue`); never errors on a missing session. Strictly additive. (PR #12; `a1879f5`)
- **Docs (not shipped in the binary):** PRD §14 Context Router (MCP) phased plan + `.paul/analysis/context-router-mcp.md` (PR #14). Informational; on main.

## Verified
supervisor `session_args` **4 pass**; app crate **8 pass** (incl. `claude_session_exists_globs_all_project_dirs`); `node --check main.js` OK; `/sbin/md5` confirmed in shipped binary. **GUI (user):** mixed claude+cursor workspace reopened — claude resumed, cursor `--continue` restored content, zero red errors.

## Carried / deferred
- All v0.1.2/v0.1.3 limitations (signing/notarization, universal/Intel, repo private).
- Pre-existing mixed workspaces saved before `harnesses[]` don't retro-heal (safety net keeps them error-free, just fresh).
- **D30** — dead-pane dispatch (`send_input` no `is_alive` gate). Still open.
- **`turnend`/`ratelimit` projection bug** (compute_queue lib.rs:373-377, off-spec vs `turn_end`/`rate_limit`) — surfaced in the Context-Router analysis; not fixed in v0.1.4.

## Cut steps
bump 3 app manifests (tauri.conf.json + Cargo.toml + package.json) + Cargo.lock (0.1.3→0.1.4) → `cargo check` → PR + merge → `bun tauri build` (arm64 dmg) → `git tag v0.1.4` + push → `gh release create v0.1.4` (Latest, dmg).
