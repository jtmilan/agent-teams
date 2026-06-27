# Plan — inject agent-teams MCP into cline panes (fix "No servers configured")

**Date:** 2026-06-26
**Stacks on:** `feat/harness-cline` (PR #265, the Cline harness) — depends on the `Harness::Cline` variant.
**Status:** PLAN (not implemented). Two deep-agent investigations reconciled below.

---

## 1. Root cause (precise)

A spawned cline pane shows **"No servers configured"** in its MCP panel. The Cline-harness PR (#265) shipped cline as **state-blind with NO MCP wiring** — by design, deferred:
- `core/supervisor/src/lib.rs` `mcp_args(Harness::Cline)` → `vec![]` (no CLI flag).
- No `inject_cline_mcp` exists; the spawn path writes no cline MCP config.

So a cline pane gets zero agent-teams tools (no `team_get_queue` / `task_*` / memory). The fleet-coordination surface is simply absent for cline.

> Scope note: injecting MCP gives cline the **outbound tools**. It does NOT fix state reporting — cline is hookless, so it stays "Working forever" in the who-needs-you queue regardless. That inbound-state gap is a separate, larger item (cline has no hook surface) and is out of scope here.

---

## 2. The key finding that shapes the fix (Agent B, empirically verified vs cline v3.0.31)

The "model it on commandcode's `<cwd>/.mcp.json`" instinct **does not work for cline**:

| Fact | Consequence |
|---|---|
| cline has **no per-workspace / per-cwd MCP file**; resolver takes no cwd arg. The `.mcp.json` string in the binary is from the bundled claude-agent-sdk, NOT cline's loader. | Cannot drop a `.cline/mcp.json` in the worktree and have cline read it. The commandcode pattern is unavailable. |
| cline reads MCP **only** from `<config-root>/data/settings/cline_mcp_settings.json`. Default config-root = `~/.cline`. | Either write the GLOBAL file or override the config-root per pane. |
| Schema is **transport-nested**: `mcpServers.<name>.transport.{type:"stdio",command,args}` + optional top-level `env`/`disabled`/`autoApprove`/`timeout`. NOT the flat `{command,args}` of the commandcode/cursor templates. | New template shape required; cannot reuse `commandcode-mcp.tmpl.json` verbatim. |
| `--config <X>` resolves the file to **`<X>/data/settings/cline_mcp_settings.json`** (cline appends `data/settings/`). Must precede the subcommand/flags: `cline --config <X> -i …`. | Per-pane isolation is possible, but the arg is DYNAMIC (per-pane path) so it can't live in the static `descriptor.spawn_args`. |
| `--config <X>` relocates the **whole `data/` tree incl. `providers.json` (the OAuth token)**. An empty root → `Unauthorized`. Token is short-lived (~1h, refreshes only in the live file). | A per-pane config root MUST be seeded with `providers.json` at spawn, and re-seeded each spawn. |
| `--data-dir` does NOT relocate the MCP file (only sessions/db). | Do not use `--data-dir` for this. |
| File is auto-loaded at startup; writing the JSON directly == using `cline mcp install`. No `list`/`remove` subcommand in v3.0.31. | Write the file ourselves at spawn (no CLI mutation needed). |

---

## 3. The core decision — per-pane env correctness vs auth simplicity

The agent-teams MCP `env` block carries **per-pane** values:
`AGENT_TEAMS_STATE_DIR` (shared), `AGENT_TEAMS_MEMORY_REPO_KEY` (per-workspace), **`AGENT_TEAMS_PANE_ID`** (per-pane), **`AGENT_TEAMS_TASK_SCOPE`** (per-pane = `spec.id`).

`PANE_ID`/`TASK_SCOPE` differ per pane. The agent-teams server uses `TASK_SCOPE` to gate `task_transition` to the pane's own tasks. So:

- **A single GLOBAL `~/.cline/.../cline_mcp_settings.json`** bakes ONE pane's id → every concurrent cline pane's MCP reports the SAME scope → wrong/over-restrictive task scoping. Simple + auth-intact, but **provenance-incorrect for concurrent panes**.
- **Per-pane `--config <root>`** → correct per-pane `env`, but orphans auth → must seed `providers.json`.

Process-env inheritance (omit the file `env`, let the stdio subprocess inherit cline's per-pane env) is NOT a reliable channel — the existing inject code deliberately puts env in the FILE for exactly this reason (claude/cursor/commandcode all file-inject env). Treat process-inheritance as UNVERIFIED; do not depend on it.

### Recommendation: **per-pane `--config` root** (the correct architecture), phased.

Rationale: provenance/task-scope correctness is the whole point of the env block; a shared-id global file silently breaks `task_transition` scoping the moment two cline panes run. Pay the auth-seeding cost.

---

## 4. Implementation (recommended path)

### 4.1 New template `core/hooks/cline-mcp.tmpl.json` (transport-nested)
```json
{
  "mcpServers": {
    "agent-teams": {
      "transport": {
        "type": "stdio",
        "command": "{{SIDECAR}}",
        "args": []
      },
      "env": {
        "AGENT_TEAMS_STATE_DIR": "{{STATE_DIR}}",
        "AGENT_TEAMS_PANE_ID": "{{PANE_ID}}",
        "AGENT_TEAMS_MEMORY_REPO_KEY": "{{REPO_KEY}}",
        "AGENT_TEAMS_TASK_SCOPE": "{{TASK_SCOPE}}"
      }
    }
  }
}
```
- `command` = `{{SIDECAR}}` directly (cline parses `transport.command` as a literal path — no `/bin/sh -c exec` wrapper needed; that wrapper was a cursor whitespace-split workaround, not applicable here). **Impl-time check:** confirm cline tolerates a spaced absolute path (the bundled `agent-teams-mcp` lives under `…/Agent Teams Dev.app/…`); if not, wrap with `/bin/sh -c "exec '…'"` as cursor/commandcode do.

### 4.2 New `inject_cline_mcp` in `core/state-adapter/src/inject.rs`
Signature mirrors `inject_commandcode_mcp` but writes to a per-pane config root and seeds auth:
```rust
pub fn inject_cline_mcp(
    cline_home: &Path,      // per-pane config root (NOT the worktree)
    user_cline_home: &Path, // ~/.cline (source of providers.json)
    templates_dir: &Path,
    sidecar_bin: &Path,
    state_root: &Path,
    pane_id: &str,
    repo_key: &str,
) -> io::Result<PathBuf>
```
Steps:
1. `mkdir -p <cline_home>/data/settings`.
2. **Seed auth:** copy `<user_cline_home>/data/settings/providers.json` → `<cline_home>/data/settings/providers.json` (best-effort; if the user file is absent, log + continue — pane will be Unauthorized but the MCP entry still lists). Also copy `cli-notices.json` if present (suppresses first-run notice).
3. Render `cline-mcp.tmpl.json` with the 5 placeholders (TASK_SCOPE = pane_id, same as commandcode).
4. Write `<cline_home>/data/settings/cline_mcp_settings.json`.
5. NO `exclude_from_git` (the config root is outside the worktree — nothing to exclude).
6. Return the settings-file path.

### 4.3 Per-pane config-root location — respect the state-root-wipe rule
The app **wipes `state_root` every launch** (memory: persist-data must be a SIBLING). So the cline home must NOT live under `state_root`. Use a sibling, keyed by pane id:
```
<state_sibling>/cline-homes/<pane_id>/   →  .../data/settings/cline_mcp_settings.json
```
(`state_sibling()` already exists for flywheel run-history.) Re-seed `providers.json` on every spawn (token is short-lived).

### 4.4 Supervisor wiring (`core/supervisor/src/lib.rs`)
- Add a trigger block after the commandcode block (~954), gated `!spec.is_worker && matches!(spec.harness, Harness::Cline)`: compute `cline_home`, call `inject_cline_mcp(...)`, log-on-error (never fail the spawn — mirror the commandcode `eprintln!` pattern).
- **Add the dynamic `--config <cline_home>` to the cline argv.** It cannot go in static `descriptor.spawn_args`. Options:
  - (a) New `config_args(harness, cline_home) -> Vec<String>` seam, composed FIRST in the argv (global flag must precede `-i`): final interactive argv = `cline --config <home> -i [-m <model>]`.
  - **Impl-time check:** verify `--config` is accepted before `-i` (the no-subcommand interactive form) — Agent B verified ordering only for `mcp install`. Smoke `cline --config <tmp> -i -c <cwd>` once.
- `mcp_args(Harness::Cline)` stays `vec![]` (the MCP comes from the file, not a flag).

### 4.5 Worker path — leave OUT
Cline workers (flywheel/delegate, headless one-shots) don't need the coordination MCP; they run a task and exit. Keep `worker_spawn(Cline)` unchanged (no `--config`, no MCP). Document the asymmetry.

---

## 5. Alternative (quick) path — global file, documented-degraded
If auth-seeding proves fragile, ship the global `~/.cline/data/settings/cline_mcp_settings.json` once (env = a stable/empty scope), accept that concurrent panes share scope. Gets the tools listed + read tools working; `task_transition` scoping is degraded. Use ONLY as a stopgap; note it loudly.

---

## 6. Tests + gates
- **Unit (inject.rs):** `inject_cline_mcp` writes the transport-nested JSON with all 5 substitutions; creates `data/settings/`; seeds `providers.json` when source exists; tolerates missing source. Assert exact JSON shape (serde round-trip).
- **Unit (supervisor):** the cline argv carries `--config <home>` before `-i`; `mcp_args(Cline)` stays empty; worker path carries no `--config`.
- **No-regression:** workspace compiles; harness/supervisor/state-adapter test counts unchanged + new tests.
- **GUI-verify (operator, the real gate):** spawn a cline pane in a scratch repo → open MCP Servers panel → **agent-teams listed** (not "No servers configured") → run a read tool (e.g. ask cline to call `team_get_queue` / `list_workspaces`) → confirm it returns. Then a second concurrent cline pane → confirm each has its own config root (no collision) + both authed.

---

## 7. Risks / gotchas (carry into impl)
1. **transport-nested schema** — wrong shape = silently ignored. Use §4.1 exactly.
2. **`--config` takes auth with it** — must seed `providers.json`; token ~1h expiry → re-seed each spawn; long-idle panes may need re-auth (document; acceptable).
3. **`--config` arg ordering** for interactive `-i` — smoke-test.
4. **Spaced sidecar path** — confirm literal `transport.command` tolerates spaces; wrap in `/bin/sh -c` if not.
5. **state_root wipe** — cline-home MUST be a state SIBLING, never inside state_root.
6. **`AGENT_TEAMS_MCP_BIN` env** still overrides the sidecar (prior memory) — unchanged.
7. **Stacks on #265** — land #265 first (or fold this into it). The MCP fix needs the `Cline` variant.

---

## 8. Phasing
- **P1 (this plan):** per-pane `inject_cline_mcp` + `--config` wiring + template + unit tests → PR stacked on `feat/harness-cline`.
- **P2 (operator):** GUI-verify the MCP panel + a live tool call + 2-pane isolation.
- **P3 (deferred):** auth-refresh robustness (re-seed strategy / symlink vs copy), and the separate inbound state-reporting gap (cline hooklessness) if ever addressed.
