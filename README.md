# Agent Teams

A local macOS desktop app for supervising a **team of interactive AI coding
agents** — Claude Code, Cursor, OpenCode, Codex, CommandCode, Cline (or `bash`
to smoke-test) — each isolated in its own git worktree + PTY, surfaced through
**one ranked "who needs you right now" queue**.

> Status: **v0.9.0**. macOS (Apple Silicon), Tauri v2.

## What it does

- **Multi-pane PTY supervision** — spawn any supported harness in a scoped git
  worktree with state hooks injected; drive each agent in its own live terminal.
- **Workspaces + ranked queue** — group agents into workspaces; a left rail
  ranks every agent by who is *waiting on you* (approval / question) above
  those still working. OS-global `⌘⇧J` raises the window and jumps to the top,
  even from another app.
- **Broadcast input** (`⌘⇧I`) — type once, drive every pane in a workspace.
- **Bridge orchestrate** — describe a goal; the app splits it into per-pane
  tasks (auto harness routing + role assignment), dispatches them, then
  fans results back in to a synthesized final doc.
- **Delegate (autonomous workers)** — headless worker fan-out with a report-only
  default; compiled out of default builds and triple-gated at runtime.
- **Flywheel** — goal → workers → fold into an integration branch → run the
  authoritative test gate → deterministic verdict → (gated) push + PR.
  Human-merge-only; every write/ship/remediate step is behind its own
  file-only opt-in (see `agent-teams-mcp/mcp-config.sample.json`).
- **Loops** — save a Flywheel/Bridge configuration as a re-runnable loop
  (manual run-now today; scheduler autonomy is gated off).
- **Voice** — push-to-talk dictation (bundled whisper.cpp model) and spoken
  replies.
- **Skins** — themeable `html[data-skin]` token sets (Nothing-OS-style default,
  Aurora, Atelier, Phosphor, Precision, Liquid Glass) with live terminal
  re-theming.
- **agent-teams MCP sidecar** — read-only team state (queue / workspaces) for
  any MCP client, plus ungated local memory + task tools; mutations exist but
  are fail-closed behind an operator-edited config file.
- **Kanban board** — persisted task store with an in-app board; agents move
  tasks along a legal lifecycle graph, operators own columns.
- **Memory graph** — local note store with backlinks and an in-app graph view.

## Install

Download `AgentTeams-0.9.0-aarch64.zip` from the
[latest release](https://github.com/jtmilan/agent-teams/releases), unzip it, and
drag **Agent Teams** to Applications.

> The app is **unsigned** (no Apple Developer ID / notarization). On first launch
> macOS Gatekeeper will block it. Either **System Settings → Privacy & Security →
> Open Anyway**, or strip the quarantine flag:
>
> ```bash
> xattr -dr com.apple.quarantine "/Applications/Agent Teams.app"
> ```

Each harness you want to use must be on your `PATH`: `claude`, `cursor-agent`,
`opencode`, `codex`, `commandcode`, and/or `cline`.

## Build from source

```bash
git clone https://github.com/jtmilan/agent-teams.git
cd agent-teams
bash scripts/fetch-whisper-model.sh   # ~74 MB dictation model (gitignored; also
                                      # runs automatically via beforeBuildCommand)
cd app
bun install
bun run tauri build      # → app/src-tauri/target/release/bundle/
```

For development, use the isolated dev launcher (own identifier + state dir +
socket, so it can never clobber an installed production app):

```bash
./scripts/dev-isolated.sh
```

Requires Rust, [Bun](https://bun.sh), and the Tauri prerequisites. Prebuilt
sidecar binaries (whisper-cli, MCP sidecars, daemon) are committed under
`app/src-tauri/binaries/`; rebuild them with `scripts/build-*.sh` if you change
their sources.

## Testing

CI (`.github/workflows/ci.yml`) runs on every PR. Reproduce the same suites
locally in one shot before opening a PR:

```bash
bash scripts/test-all.sh      # runs all 5 suites, prints a pass/fail summary
```

The five suites (mirroring the CI jobs):

1. **Rust workspace** — `cargo test --workspace --locked` (all model-free crates:
   `core/*` + `agent-teams-mcp`).
2. **App crate** — `bash scripts/test-app-crate.sh` (the whisper-model-gated
   `app/src-tauri` crate + a `delegate-live` type-check).
3. **Frontend unit tests** — `cd app && npm ci && npm test` (vitest + happy-dom).
4. **Frontend lint** — `npm run lint` (eslint; advisory in CI).
5. **Visual regression** — `npm run test:visual` (Playwright/WebKit; advisory in
   CI — pixel baselines are machine-specific, authoritative only locally).

`test-all.sh` runs every suite even if an earlier one fails (so you see the full
picture) and exits non-zero if any hard suite failed. CI additionally runs a
`cargo fmt`/`clippy` lint gate, a **sidecar drift-guard** (rebuilds the MCP +
daemon sidecars from source; compile break = hard fail, byte-drift = advisory),
and an advisory `cargo audit`.

## Architecture

| Crate | Role |
|---|---|
| `core/state-adapter` | normalize harness hook events → `{state, waiting_reason, needs_human}` + ranking |
| `core/supervisor` | spawn a harness in a PTY inside a scoped git worktree; stream I/O; lifecycle |
| `core/harness` | harness catalog (claude / cursor / opencode / codex / commandcode / cline / bash): spawn args, hook injection, headless worker paths |
| `core/flywheel` | orchestrate / synthesize / fold / test-gate / verdict core shared by Bridge, Delegate, and Flywheel |
| `core/mcp` | queue projection + socket request handling + the fail-closed `McpConfig` gate file |
| `agent-teams-mcp` | MCP sidecar (rmcp, stdio): read-only team state + memory + task tools |
| `core/daemon` | detached daemon (launchd socket activation; gated daemon-spawn) |
| `core/task` / `core/memory` / `core/roles` / `core/agent` | persisted task store (kanban), note store (graph), role personas, agent records |
| `app` | Tauri v2 shell: xterm.js terminals, ranked queue, workspaces, Bridge/Flywheel UI, board, graph, skins, voice |

Hook templates + the state writer live in `core/hooks/` and are bundled as app
resources at build time. More detail in [`app/README.md`](app/README.md) and the
design log under [`.paul/`](.paul/).

## License

[MIT](LICENSE) © Jeffry M
