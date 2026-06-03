# Agent Teams

A local macOS desktop app for running a **team of interactive AI coding agents**
(Claude Code / Cursor), each isolated in its own git worktree + PTY, surfaced
through **one ranked "who needs you right now" queue**.

> Status: **v0.1.0** — first release. macOS (Apple Silicon), Tauri v2.

## What it does

- **Workspaces of agents** — spawn claude / cursor (or `bash` to smoke-test) in a
  scoped, sparse git worktree; group, name, and reopen them.
- **Ranked queue** — a left rail that ranks every agent by who is *waiting on you*
  (approval / question) above those still working. `⌘⇧J` jumps to the top.
- **Broadcast input** (`⌘⇧I`) — type once, drive every pane in a workspace.
- **Browser pane** — in-app localhost preview with an open-in-OS escape hatch.
- **Region capture** — `screencapture` → annotate in Preview before pasting.

## Install

Download `Agent Teams_0.1.0_aarch64.dmg` from the
[latest release](https://github.com/jtmilan/agent-teams/releases), open it, and
drag **Agent Teams** to Applications.

> The app is **unsigned** (no Apple Developer ID / notarization). On first launch
> macOS Gatekeeper will block it. Either **System Settings → Privacy & Security →
> Open Anyway**, or strip the quarantine flag:
>
> ```bash
> xattr -dr com.apple.quarantine "/Applications/Agent Teams.app"
> ```

Requires `claude` and/or `cursor-agent` on your `PATH` for those harnesses.

## Build from source

```bash
git clone https://github.com/jtmilan/agent-teams.git
cd agent-teams/app
bun install
bun run tauri build      # → app/src-tauri/target/release/bundle/
# or, for development:
bun run tauri dev
```

Requires Rust, [Bun](https://bun.sh), and the Tauri prerequisites.

## Architecture

| Crate | Role |
|---|---|
| `core/state-adapter` | normalize harness hook events → `{state, waiting_reason, needs_human}` + ranking |
| `core/supervisor` | spawn a harness in a PTY inside a scoped git worktree; stream I/O; lifecycle |
| `app` | Tauri v2 shell + xterm.js terminals + ranked queue + workspaces/browser/capture |

Hook templates + the state writer live in `core/hooks/` and are bundled as app
resources at build time. More detail in [`app/README.md`](app/README.md) and the
design log under [`.paul/`](.paul/).

## License

[MIT](LICENSE) © Jeffry M
