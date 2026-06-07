# CommandCode harness + MCP — SUMMARY (D69 + D70)

**Loop:** PLAN ✓ APPLY ✓ UNIFY ✓ · base main `ca1f1a2` · branch `feat/harness-commandcode` · operator-GUI-verified.

## D69 — commandcode = 5th spawnable harness (state-blind, mirrors codex)

`Harness::CommandCode` (binary `commandcode` — the Command Code CLI, account-based "learns your taste" coding agent) joins claude/cursor/bash/codex. **State-blind like codex** (`inject:None` → no hooks → no who-needs-you queue report). Shows up in BOTH the new-workspace wizard (per-pane picker) AND the add-agent-to-grid chip row (the operator's explicit ask).

The ONE difference from codex: a new `HarnessDescriptor.spawn_args` field (`&'static [&'static str]`, a pure constant of the variant — keeps `Copy`) carries `--skip-onboarding -t` so an automated spawn never blocks on taste-onboarding / the trust prompt (startup-only; mid-session prompts stay live in the TUI — Model-A). Verified the flags launch cleanly against the real CLI.

Touch points (data-driven surface auto-propagated, as codex): `Harness::CommandCode` + closed-`descriptor` row + `spawn_args` field applied in `spawn()`; `all()`→`[Harness;5]`; session/mcp/do_spawn closed-match arms; `harness_capability` legend; `parse_harness`/`harness_wire_str` auto. Frontend `KNOWN_HARNESSES` + index.html add-agent chip + 2 presets (after codex). Tests: 3 supervisor + updated catalog + vitest 81.

**KNOWN LIMITATION:** commandcode is account-based + the account currently has ZERO CREDITS → a pane LAUNCHES (auth OK, flags validated) but real model requests return `400 insufficient credits` until credits are purchased. Wiring is correct + selectable; functional use is a billing matter.

## D70 — agent-teams MCP sidecar injected into commandcode panes

commandcode panes now get the read-only + gated agent-teams MCP sidecar like claude/cursor/codex → a first-class MCP CLIENT (reads the queue + the gated memory/task tools). **operator-GUI-verified: `Project MCPs (.mcp.json): agent-teams ✔ connected · 16 tools`.**

Command Code loads project-scope MCP from `<cwd>/.mcp.json` (ground-truthed by probing `commandcode mcp add-json … -s project` + `mcp list`; hand-written file auto-discovers). New `inject_commandcode_mcp` (core/state-adapter, std-only sibling of `inject_cursor_role`) writes that `.mcp.json` from a new bundled template (`core/hooks/commandcode-mcp.tmpl.json`), mirroring cursor's `.cursor/mcp.json`: SAME schema + `/bin/sh -c "exec '<path>'"` wrapper (spaced bundle path) + the SAME D56/D60 provenance env block (STATE_DIR/PANE_ID/MEMORY_REPO_KEY/TASK_SCOPE). Wired in `Supervisor::spawn` under `if matches!(harness, CommandCode)` (commandcode has no `InjectHarness`, so a sibling block like codex's). Same agent-write sidecar binary. Template registered in BOTH the bundle (tauri.conf resources) AND runtime staging (`stage_hooks` enumerated list). Test: `inject_commandcode_mcp` in worktree root + git-excluded (state-adapter 20).

## Deferred / known issues

- **`exclude_from_git` no-op in real worktrees — RESOLVED (PR #141 → main `e612284`, rides v0.6.5).** A linked worktree's `.git` is a FILE → `repo_dir/.git/info` didn't exist → early return → `.mcp.json` (and cursor's `.cursor/mcp.json`, latent since D56) was NOT actually excluded → a bridge Wave-1 `git add -A` (D42) could commit a machine-specific config. Operator chose "land now, exclude later" → fixed as its own PR: std-only `git_exclude_path` resolves the file git actually reads (normal repo → `<repo>/.git/info/exclude` unchanged; linked worktree → `gitdir:` + `commondir` → the shared common-dir `info/exclude`, matching `git rev-parse --git-path info/exclude`); exact-line idempotency; **real `git worktree add` test** (the faked `.git/info` fixtures had masked the bug). Fixes BOTH harnesses. state-adapter 21.
- Cleanup: a stale **user-scope** `agent-teams-user` MCP (`/bin/sh -c "echo user"`, `✘ exited`) — a leak from the scope-probing scout agent (`-s user` writes the GLOBAL `~/.commandcode/mcp.json`, not a throwaway dir) — was removed (`commandcode mcp remove`). User config now `{mcpServers:{}}`.
- Still deferred (as codex): commandcode conversation-resume (`-r`/`-c` exist but need an on-disk safety net), role persona, hook-driven STATE reporting (the queue-participation one).
- **Version bump → 🚢 SHIPPED as v0.6.4** (PR #140, tag `v0.6.4` Latest, GitHub Release + `Agent.Teams_0.6.4_aarch64.dmg`, cut from main `205512a`). The unmerged v0.6.4 codex-sidecar branch `5a95c85` is the sibling's to re-version.

## Gates
cargo: state-adapter 20 (+1) · supervisor 18+7 · app `cargo check` exit 0 · node --check · vitest 81. Built+installed from `commandcode-wt` (pointer verified). Template confirmed bundled in /Applications.
