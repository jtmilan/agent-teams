# Agent Teams (MVP)

Local macOS app: a **team of interactive coding agents** (claude / cursor), each in its own git worktree + PTY, surfaced through **one ranked queue of which agent needs you right now**.

## Run (dev)

```bash
cd apps/agent-teams/app
export AGENT_TEAMS_HOOKS_DIR="$(cd ../core/hooks && pwd)"
export AGENT_TEAMS_STATE_DIR="$HOME/Library/Application Support/agent-teams"
bun install          # first time only
bun run tauri dev    # compiles the Rust core + launches the window
```

## Use

- **“+ New” (⌘N)** — pick a harness (claude / cursor / `bash` to smoke-test), a repo path, and an optional initial prompt → spawns the agent in a `git worktree` with hooks injected.
- **Left rail** — the ranked *who-needs-you* queue. `►` marks an agent **waiting on you** (approval/question), sorted above working/done. Click a row to focus its terminal.
- **⌘⇧J** — jump to the top of the queue (the agent that needs you most).
- **Main pane** — the focused agent's live PTY. Type to drive it; answer approval prompts in place (Model A).

## Architecture

| Crate | Role |
|---|---|
| `core/state-adapter` | normalize harness hook events → `{state, waiting_reason, needs_human}` + ranking (Phase 01) |
| `core/supervisor` | spawn a harness in a PTY inside a git worktree; stream I/O; lifecycle (Phase 02-01) |
| `app` | Tauri v2 shell + xterm.js terminal + ranked queue (Phase 02-02/03) |

Full design + decision log: `../PRD.md`, `../SUMMARY.md`, `../.paul/`.

## Known follow-ons (post-MVP / v1)

- OS-global hotkey (summon from any app) via `tauri-plugin-global-shortcut` — currently in-app only.
- cursor `rate_limit` detection (stderr tail, not a hook) → v1 scheduler.
- claude `.claude/settings.local.json` merge (not clobber) for repos that already have one.
