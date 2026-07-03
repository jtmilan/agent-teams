# Live-Verify Plan — Harness / MCP items D1 · D2 · D3

Branch: `feat/rev5-plan` (worktree `/Users/jeffrymilan/agent-teams-r5-plan`), off `main` @ 429aa2a.
Status: **PLAN ONLY — not implemented.** Every item below is gated on a live CLI smoke that
cannot run inside a read-only fan-out. Do the smokes first, then implement.

Grounding: every claim cites a real `file:line` read in this worktree. External config
schemas (codex `config.toml`, opencode `opencode.json`) are grounded in the upstream docs
via context7 (`/openai/codex`, `/anomalyco/opencode`) and are flagged verify-owed where the
installed CLI version might differ.

---

## IMPORTANT scope correction vs the round-2 briefing

The briefing said "there is NO `supports_end_of_options` helper on main" and that
`runctx.rs` "appends the worker prompt as a bare positional `cmd.arg(p)` with NO `--`".
**Both are already false at this base (429aa2a).** The `--` mechanism (D3) is fully built
and wired end-to-end here:

- `core/harness/src/lib.rs:259` — `supports_end_of_options(Harness) -> bool` SSOT exists,
  closed match, all-false today (`:260-268`), re-exported at `core/supervisor/src/lib.rs:26`.
- `core/flywheel/src/worker.rs:133` — `WorkerSpec.end_of_options_supported`, populated from
  the SSOT at `worker.rs:173` (claude) and `worker.rs:184` (`supports_end_of_options(h)` for
  every non-claude harness).
- `core/flywheel/src/runctx.rs:187-211` — already does reject-or-`--`: a positional-delivery
  harness whose prompt starts with `-` is passed behind `--` **only if**
  `end_of_options_supported`, else the spawn is REJECTED with worktree/manifest cleanup.

So **D3 is no longer "add the helper + insert `--`". It is only "run the smokes, then flip the
verified arms from `false` to `true` and update the one all-false unit test."** This is a much
smaller change than the briefing implied. Details in the D3 section.

---

## D1 — Codex read-only MCP injection

### Current state (evidence)

- `core/supervisor/src/lib.rs:159` `mcp_args(harness, claude_cfg, is_worker)` — the codex arm
  falls into the shared empty branch `core/supervisor/src/lib.rs:180-184`
  (`Harness::Bash | Codex | CommandCode | OpenCode | Cline => vec![]`). The comment at
  `:178-179` says: "codex + commandcode + opencode: no read-only sidecar wired today (each
  consumes MCP via its own config / `mcp` subcommand, not a CLI flag)".
- Test `mcp_args_codex_never` at `core/supervisor/src/lib.rs:2105-2111`, comment: "codex
  consumes MCP via its own `~/.codex` config, not a spawn-time CLI flag." (This comment is the
  stale assumption to correct — codex takes MCP via `-c mcp_servers…` too; see below.)
- **There IS a proven codex `-c key=value` TOML override channel already in the codebase**:
  `codex_notify_args` at `core/supervisor/src/lib.rs:881-902` builds `vec!["-c", "notify=[…]"]`
  and the doc at `:879-880` states: "The value is TOML (codex `-c` parses it; arrays supported,
  verified against codex-cli 0.139)." Call site: `core/supervisor/src/lib.rs:1218-1226` (appended
  in the spawn argv, non-worker codex panes only). This is the exact channel D1 should reuse.
- How the OTHER state-blind harnesses inject the sidecar today (the mirror references):
  - cursor persona/role: `inject_cursor_role` `core/state-adapter/src/inject.rs:258` (writes
    `.cursor/rules/agent-role.mdc`, git-excluded). MCP for cursor is `inject_mcp_config`'s
    cursor branch (`inject.rs:200-203` → `.cursor/mcp.json`).
  - commandcode: `inject_commandcode_mcp` `core/state-adapter/src/inject.rs:292-322` — renders
    `commandcode-mcp.tmpl.json`, writes `<worktree>/.mcp.json` (auto-discovered), git-excludes
    it. Call site `core/supervisor/src/lib.rs:1073-1086`.
  - cline: `inject_cline_mcp` `core/state-adapter/src/inject.rs:344-387` — writes a per-pane
    config ROOT `<state-sibling>/cline-homes/<id>/data/settings/cline_mcp_settings.json`, seeds
    auth, and the spawn prepends `cline --config <root>`. Call site `supervisor:1095-1112`.
- Sidecar resolution: `resolve_sidecar_bin` `app/src-tauri/src/lib.rs:12065-12096`. **The
  last-resort return at `:12095` (`beside.unwrap_or(prebuilt)`) can hand back a path that does
  NOT exist** ("caller degrades to no MCP in the pane", `:12093-12094`). For fail-soft harnesses
  (claude/cursor/commandcode/cline) a missing sidecar just means "no MCP". For codex, injecting a
  non-existent server command is exactly the hard-fail brick risk — so the preflight below is
  load-bearing, not cosmetic.

### Codex config mechanism (grounded)

Codex has two MCP config surfaces (context7 `/openai/codex`):

1. **`config.toml` `[mcp_servers.<name>]`** stdio table:
   ```toml
   [mcp_servers.agent-teams]
   command = "/abs/path/to/agent-teams-mcp"
   args = []
   env = { AGENT_TEAMS_STATE_DIR = "…", AGENT_TEAMS_PANE_ID = "…", AGENT_TEAMS_MEMORY_REPO_KEY = "…", AGENT_TEAMS_TASK_SCOPE = "…" }
   ```
   Codex loads a **project-scoped** `.codex/config.toml` (cwd / parent tree / repo root), BUT
   the loader doc is explicit: it is **"loaded but disabled when the directory is untrusted"**
   (`codex-rs/config/src/loader/mod.rs`, via context7). A fresh disposable worktree is untrusted,
   so a project `.codex/config.toml` would be silently disabled → no MCP. This rules out mirroring
   commandcode's "write a project file" approach for codex.

2. **`-c` CLI override** — an explicit override that is NOT subject to the project-trust gate and
   is already proven in-tree by `codex_notify_args`. This is the mechanism to use.

### The concrete change

Add a new pure builder `codex_mcp_args`, a direct sibling of `codex_notify_args`, in
`core/supervisor/src/lib.rs`:

```rust
/// codex read-only MCP injection (D1). Mirrors `codex_notify_args`: emit a per-pane `-c`
/// TOML override registering the agent-teams stdio sidecar. Uses `-c` (NOT a project
/// `.codex/config.toml`) because project config is loaded-but-DISABLED in an untrusted
/// fresh worktree. HARD-FAIL GUARD: codex refuses/erroring on a bad MCP server would brick
/// the pane, so only emit when the sidecar binary actually EXISTS — a missing sidecar
/// degrades to "no MCP in the pane" (parity with mcp_args AC-6), never a bricked codex.
fn codex_mcp_args(
    harness: Harness,
    is_worker: bool,
    sidecar_bin: &Path,
    state_root: &Path,
    wsid: &str,
    repo_key: &str,
) -> Vec<String> {
    if is_worker || !matches!(harness, Harness::Codex) {
        return vec![];
    }
    // Preflight: never register a server whose command does not exist (codex hard-fail guard).
    if !sidecar_bin.exists() {
        return vec![];
    }
    // ONE inline-table `-c` (mirrors the notify array). {:?} debug-quotes each string → valid
    // TOML on macOS paths (no embedded quotes/backslashes), same assumption codex_notify_args
    // relies on. FALLBACK if inline sub-tables don't parse: emit multiple dotted `-c` flags
    // (see smoke S1c).
    let value = format!(
        "mcp_servers.agent-teams={{ command = {:?}, args = [], env = {{ AGENT_TEAMS_STATE_DIR = {:?}, AGENT_TEAMS_PANE_ID = {:?}, AGENT_TEAMS_MEMORY_REPO_KEY = {:?}, AGENT_TEAMS_TASK_SCOPE = {:?} }} }}",
        sidecar_bin.to_string_lossy(),
        state_root.to_string_lossy(),
        wsid,
        repo_key,
        wsid, // TASK_SCOPE = pane id (mirrors commandcode/cline, inject.rs:307/375)
    );
    vec!["-c".to_string(), value]
}
```

Wire it at the spawn call site immediately after the existing `codex_notify_args` loop
(`core/supervisor/src/lib.rs:1218-1226`):

```rust
for arg in codex_mcp_args(spec.harness, spec.is_worker, sidecar_bin, state_root, &spec.id, &ws_key) {
    cmd.arg(arg);
}
```

(`sidecar_bin` is already a `spawn` parameter, `core/supervisor/src/lib.rs:968`; `ws_key` is
computed once at `:972`.) Update the stale comment at `mcp_args` `:178-179` and the
`mcp_args_codex_never` test comment `:2107` to note codex MCP now rides `-c`, not a spawn-time
CLI flag on the `mcp_args` path (mcp_args stays `vec![]` for codex — the injection is a separate
`-c` builder, exactly like `codex_notify_args` is separate from `session_args`).

Unit tests to add (pure, mirror `codex_notify_args_overrides_only_codex_human_panes`
`:1594`): codex-non-worker with an existing sidecar → `["-c", "mcp_servers.agent-teams=…"]`
containing the resolved command + STATE_DIR + pane id; codex-worker → `[]`; non-codex → `[]`;
**missing sidecar → `[]`** (the brick guard); a spaced state-root path survives quoting.

### Risk + failure mode

- **Brick class (the whole point of this item):** codex is reported to hard-fail when a
  configured MCP server can't start. If we register a non-existent or crashing sidecar, EVERY
  codex pane could refuse to start / hang. The `sidecar_bin.exists()` preflight removes the
  most common cause (the `resolve_sidecar_bin:12095` non-existent last-resort path). A sidecar
  that exists but crashes at runtime is the residual risk — smoke S1b measures whether codex
  bricks or merely shows a "failed server" banner in that case, which decides whether the
  existence check is sufficient or we also need (e.g.) a codex `startup_timeout`/optional-server
  setting.
- **TOML quoting:** same macOS-path assumption `codex_notify_args` already makes (`:892-894`).
  Safe for normal state dirs; a path with a `"` or `\` would break it (as it would for notify).
- **Inline sub-table parsing:** `codex_notify_args` proved `-c` parses TOML *arrays*; nested
  inline *tables* are unproven — smoke S1c. Fallback is multiple dotted `-c` flags.

### Live smokes required (S1)

- **S1a (good path):** In a real disposable worktree, spawn `codex` with the `-c
  mcp_servers.agent-teams=…` override pointing at the real built `agent-teams-mcp`. Confirm the
  pane starts (does NOT hang), the `agent-teams` server shows ready, and its read-only tools are
  callable (e.g. ask codex to list the team queue, or `/mcp`). Confirm the provenance env
  (`AGENT_TEAMS_PANE_ID` etc.) reached the sidecar.
- **S1b (bad-server / brick check):** Same, but point `command` at `/nonexistent`. Observe:
  does codex **brick** (refuse to start / hang) or **degrade** (start with a "server failed"
  notice)? This decides whether the `exists()` preflight is the complete mitigation.
- **S1c (`-c` shape):** Confirm one inline-table `-c 'mcp_servers.agent-teams={ command=…,
  args=[], env={…} }'` parses. If not, fall back to multiple dotted `-c
  mcp_servers.agent-teams.command=…` / `.env.AGENT_TEAMS_STATE_DIR=…` flags.
- **S1d (trust gate):** Confirm the `-c` override actually applies in a **fresh untrusted**
  worktree (i.e. it is NOT suppressed the way a project `.codex/config.toml` would be).

### Effort

**Medium.** One new pure fn + one call-site line + comment fixes + ~4 unit tests. The real cost
is the S1 smokes (especially S1b, which determines the mitigation shape). ~half a day of code +
smoke time.

---

## D2 — OpenCode read-only MCP injection

### Current state (evidence)

- Same empty `mcp_args` arm covers opencode: `core/supervisor/src/lib.rs:180-184`.
- The only opencode wiring today is turn-end, NOT MCP: `ensure_opencode_plugin`
  `core/supervisor/src/lib.rs:911-916` + `install_opencode_plugin` `:921-928` copy
  `opencode-state-plugin.js` into `~/.config/opencode/plugins/agent-teams-state.js`. Call site
  `core/supervisor/src/lib.rs:1136-1142`. This is the `session.idle` → Done/TurnEnd plugin
  (`:904-910`), unrelated to MCP.
- **There is no `inject_opencode_mcp` function** (grep across `core/`, `app/` returns nothing).
- No `opencode-mcp.tmpl.json` in `core/hooks/` (dir listing shows claude/cursor/commandcode/cline
  MCP templates + `opencode-state-plugin.js` only).

### OpenCode config mechanism (grounded)

Project config `opencode.json` (or `opencode.jsonc`) at the workspace root, MCP under the `mcp`
key (context7 `/anomalyco/opencode`, `packages/web/src/content/docs/mcp-servers.mdx` +
`packages/core/src/config/mcp.ts`):

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "agent-teams": {
      "type": "local",
      "command": ["/abs/path/to/agent-teams-mcp"],
      "enabled": true,
      "environment": {
        "AGENT_TEAMS_STATE_DIR": "…",
        "AGENT_TEAMS_PANE_ID": "…",
        "AGENT_TEAMS_MEMORY_REPO_KEY": "…",
        "AGENT_TEAMS_TASK_SCOPE": "…"
      }
    }
  }
}
```

This schema is **materially different** from the flat commandcode/cursor templates
(`{ "mcpServers": { "agent-teams": { "command": "/bin/sh", "args": […], "env": {…} } } }` —
`core/hooks/commandcode-mcp.tmpl.json`) on three axes, so it needs its OWN template, not reuse:
1. top-level key is `mcp`, not `mcpServers`;
2. `command` is a **JSON array** (`["/path"]`), not a string + `/bin/sh -c exec` wrapper —
   opencode splits the array itself, so no shell wrapper is needed (unlike cursor/commandcode
   which mangle spaced paths, `inject.rs:284`);
3. the env key is `environment`, not `env`; plus `"type": "local"` and `"enabled": true`.

opencode discovers `opencode.json` from the workspace dir. The interactive TUI pane runs in the
worktree cwd, so a `<worktree>/opencode.json` mirrors commandcode's in-worktree `.mcp.json`
approach — write + git-exclude, disposable worktree so the repo's own config is only shadowed in
the ephemeral pane.

### The concrete change

1. New template `core/hooks/opencode-mcp.tmpl.json` with the schema above and the
   `{{SIDECAR}}`/`{{STATE_DIR}}`/`{{PANE_ID}}`/`{{REPO_KEY}}`/`{{TASK_SCOPE}}` placeholders
   (same placeholder set the other templates use, `inject.rs:302-312`). Note: opencode's
   `command` array element is a bare path — do NOT add the `/bin/sh -c exec` wrapper.
   (`{{BRIDGEAGENT}}` fragment optional; the `bridgeagent_fragment` helper `inject.rs:~178`
   emits the flat `mcpServers` shape today — for opencode's `mcp`/array schema either add an
   opencode-shaped fragment variant or omit BridgeAgent for opencode in v1. Recommend omit in v1
   to keep the change minimal; note it.)

2. New fn `inject_opencode_mcp` in `core/state-adapter/src/inject.rs`, a direct clone of
   `inject_commandcode_mcp` (`inject.rs:292-322`) with `REL = "opencode.json"` and
   `tmpl = "opencode-mcp.tmpl.json"`:

   ```rust
   pub fn inject_opencode_mcp(
       repo_dir: &Path, templates_dir: &Path, sidecar_bin: &Path,
       state_root: &Path, pane_id: &str, repo_key: &str,
   ) -> io::Result<PathBuf> {
       const REL: &str = "opencode.json";
       let tmpl = fs::read_to_string(templates_dir.join("opencode-mcp.tmpl.json"))?;
       let rendered = tmpl
           .replace("{{SIDECAR}}", &sidecar_bin.to_string_lossy())
           .replace("{{STATE_DIR}}", &state_root.to_string_lossy())
           .replace("{{PANE_ID}}", pane_id)
           .replace("{{REPO_KEY}}", repo_key)
           .replace("{{TASK_SCOPE}}", pane_id);
       let out = repo_dir.join(REL);
       if let Some(parent) = out.parent() { fs::create_dir_all(parent)?; }
       write_config_guarded(&repo_dir, &out, &rendered)?;  // same real-user backup guard
       exclude_from_git(repo_dir, REL)?;
       Ok(out)
   }
   ```

   Reuses the existing `write_config_guarded` (real-user-file backup, `inject.rs:237/318`) and
   `exclude_from_git` (worktree-aware, `inject.rs:439`).

3. Export it from the supervisor's `use state_adapter::inject::{…}` (`supervisor:12-15`) and call
   it in `Supervisor::spawn`, mirroring the commandcode block (`supervisor:1073-1086`) — a new
   sibling block, best-effort, gated `!spec.is_worker && matches!(spec.harness, Harness::OpenCode)`:

   ```rust
   if !spec.is_worker && matches!(spec.harness, Harness::OpenCode) {
       if let Err(e) = inject_opencode_mcp(&spec.worktree, hooks_dir, sidecar_bin, state_root, &spec.id, &ws_key) {
           eprintln!("[agent-teams] inject_opencode_mcp failed (opencode pane will have no MCP): {e}");
       }
   }
   ```

   Place it next to the existing opencode turn-end block (`supervisor:1136-1142`) so both
   opencode concerns sit together. (The turn-end plugin block stays as-is — MCP is additive.)

4. Tests: mirror `inject_commandcode_mcp`'s tests (`inject.rs:700-722`) — rendered
   `opencode.json` at worktree root, parseable JSON, `mcp.agent-teams.command[0]` == sidecar,
   `environment.AGENT_TEAMS_STATE_DIR` == state root, and `opencode.json` added to
   `.git/info/exclude`.

### Risk + failure mode

- **Schema drift:** the exact keys (`enabled` vs `disabled`, `environment` vs `env`, `type`)
  must match the *installed* opencode version — the TS schema (`mcp.ts`, context7) lists
  `type`/`command`/`cwd`/`environment`/`disabled`/`timeout`, while the docs example uses
  `enabled: true`. Both appear upstream; smoke S2c pins the accepted form. A wrong key = silently
  ignored server (fail-soft), not a crash.
- **Fail-soft (good):** opencode logs and continues on a bad MCP server, so unlike codex there is
  no brick risk and no preflight-exists guard is strictly required — but keeping the best-effort
  `eprintln` (never fail the spawn) matches the commandcode/cline blocks.
- **cwd vs `--dir`:** the interactive pane runs in the worktree cwd so `opencode.json` is
  discovered; the headless WORKER path already passes `--dir <cwd>` (`harness/src/lib.rs:535-541`)
  but workers are gated out of injection (`!is_worker`), so no interaction.

### Live smokes required (S2)

- **S2a (good path):** Write `<worktree>/opencode.json` with the `mcp.agent-teams` local server
  → sidecar, spawn `opencode` (TUI) in the worktree, confirm the agent-teams tools load
  (opencode `/mcp` or tool list) and a read-only call (list team queue) works with the env passed.
- **S2b (fail-soft confirm):** point `command` at a nonexistent path → confirm opencode still
  starts and is usable (validates "best-effort, never brick").
- **S2c (schema pin):** confirm the installed opencode accepts `enabled: true` + `environment`
  (vs needing `disabled` / `env`); adjust the template to whatever the live CLI honors.

### Effort

**Medium.** New template + new inject fn (near-verbatim clone of commandcode) + call-site block +
export + ~3 tests. ~half a day of code + the S2 smokes.

---

## D3 — Per-harness `--` end-of-options flip

### Current state (evidence — the mechanism is ALREADY built)

- SSOT helper exists: `core/harness/src/lib.rs:259` `supports_end_of_options(h: Harness) -> bool`,
  CLOSED match, **all-false today** (`:260-268`). Doc `:253-258`: conservatively false for every
  harness until each is live-verified. Re-exported at `core/supervisor/src/lib.rs:26`.
- The flag flows into the worker spec: `core/flywheel/src/worker.rs:133`
  `WorkerSpec.end_of_options_supported`, set from the SSOT at `worker.rs:173` (claude) and
  `worker.rs:184` (`harness::supports_end_of_options(h)` for cursor/codex/opencode/commandcode/cline).
- It is CONSUMED (reject-or-`--`) at `core/flywheel/src/runctx.rs:187-211`:
  - `:189` if the prompt starts with `-` and
  - `:194` `end_of_options_supported` → `cmd.arg("--"); cmd.arg(p);` (`:195-196`)
  - `:197-206` else → remove worktree + branch, unrecord manifest, and `Err(…)` — the task is
    REJECTED rather than mis-parsed (today's path for every harness, since all-false).
  - `:207-208` a normal (non-`-`) prompt is always passed as the bare positional `cmd.arg(p)`.
- Guard test: `core/harness/src/lib.rs:675-685` `end_of_options_unsupported_for_every_harness`
  asserts all-false. (Also the `runctx.rs` test builders hardcode `end_of_options_supported:
  false` at `:589,655,691,736,776,826`, and the flywheel `apply.rs` mock builders at
  `:1414,1646,…` — those are test fixtures, not production paths.)

So the ONLY production seam is `worker.rs:161-186 worker_command → supports_end_of_options(h)`.
Nothing else needs to change to make `--` take effect for a harness — flipping the SSOT bit is
enough, and the reject/`--` behavior at `runctx.rs:187-211` already does the right thing per bit.

### The concrete change (post-smoke)

For each harness the smoke proves honors POSIX `--`, flip its arm in
`core/harness/src/lib.rs:259-268` from the shared `false` group to an explicit `true`, keeping
the match closed. e.g. if cursor + codex + opencode verify:

```rust
pub fn supports_end_of_options(h: Harness) -> bool {
    match h {
        Harness::Cursor | Harness::Codex | Harness::OpenCode => true,   // live-verified S3*
        Harness::Claude       // prompt on stdin — `--` never applies (leave false, honest default)
        | Harness::Bash
        | Harness::CommandCode // see S3d caveat — likely stays false
        | Harness::Cline => false,
    }
}
```

Then update the guard test `core/harness/src/lib.rs:675-685`: it currently asserts
`!supports_end_of_options(h)` for ALL — change it to assert the exact verified set (drive off
`Harness::all()` with a `matches!(h, …verified…)` expectation), so the test documents which
harnesses are proven and a future unverified addition still defaults false. No change needed in
`worker.rs` or `runctx.rs` — they read the SSOT.

Claude MUST stay `false`: its prompt goes on stdin (`worker.rs:171-173`,
`harness/src/lib.rs:417 prompt_via_stdin: true`), so `--` is never in play; false is the honest
value the code already sets.

### Risk + failure mode

- **The whole risk of a wrong flip:** flipping a harness to `true` that does NOT actually honor
  `--` means a `-`-leading prompt would be passed as `<flags> -- "-x…"` and the CLI would either
  error or, worse, silently mis-parse `-x` as a flag and drop/garble the task. Because the flip
  gates the *positive* path (`runctx.rs:194`), a false-positive flip converts a safe REJECT into
  a silent mis-parse — strictly worse than today. Hence: **never flip without the harness's own
  live smoke.** Do NOT assume all-clap or all-commander CLIs behave alike.
- **Low blast radius today:** flywheel/delegate prompts are English goals that do not start with
  `-`, so `runctx.rs:189` is rarely taken and nothing is broken by leaving arms false. This item
  is a correctness/robustness hardening, not a live bug fix — reflect that in prioritization.
- **commandcode caveat (S3d):** commandcode's prompt is the query for a trailing `-p` that MUST
  be the LAST arg (`harness/src/lib.rs:483-486,514`; test `:965-979`). The positional prompt is
  appended AFTER `-p`, so the argv would become `… -p -- "-x…"`. Whether commandcode treats
  everything after `--` as the `-p` query (vs `--` landing between `-p` and its value) is
  genuinely uncertain — commandcode most likely **stays false**. Verify explicitly; do not flip
  on optimism.

### Live smokes required (S3) — one real run PER harness, do NOT assume

Each smoke: invoke the harness the way `worker_spawn`/`worker_command` builds it, with a
prompt that begins with `-`, behind `--`, and confirm the prompt reaches the model intact (not
parsed as a flag). Use a throwaway repo/worktree.

- **S3a cursor:** `cursor-agent -p --output-format stream-json -- "-please summarize this file"`
  → prompt honored.
- **S3b codex:** `codex exec -- "-please summarize"` (mirror `worker_spawn` Codex args,
  `harness/src/lib.rs:454-475`) → honored.
- **S3c opencode:** `opencode run --format json --dir <wt> -- "-please summarize"`
  (mirror `harness/src/lib.rs:535-541`) → honored.
- **S3d commandcode:** `commandcode --skip-onboarding -t --max-turns 30 -p -- "-please summarize"`
  — the tricky `-p`-last + `--` interaction. Confirm the post-`--` text becomes the `-p` query;
  if not, commandcode stays `false`.
- **S3e cline:** `cline -c <cwd> -- "-please summarize"` (mirror `harness/src/lib.rs:562-576`)
  → confirm cline takes post-`--` as the positional prompt.
- **claude:** no smoke — stdin delivery, stays `false`.

### Effort

**Small.** No new code paths — the mechanism is wired. Per verified harness: one-line arm flip +
update one unit test. ~1-2 hours of code once the S3 smokes are in hand. The smokes are the work.

---

## Consolidated live-smoke checklist (run ALL before implementing)

Codex (D1):
- [ ] S1a codex `-c mcp_servers.agent-teams=…` good sidecar → tools load, pane does not hang, env reaches sidecar.
- [ ] S1b codex bad sidecar path → does it BRICK or degrade? (decides whether `exists()` preflight suffices)
- [ ] S1c codex `-c` inline sub-table parses? else fall back to dotted `-c` flags.
- [ ] S1d codex `-c` override applies in a FRESH untrusted worktree (unlike project `.codex/config.toml`).

OpenCode (D2):
- [ ] S2a `<worktree>/opencode.json` `mcp.agent-teams` local server → tools load + read-only call works.
- [ ] S2b opencode with a bad command path still starts (fail-soft confirm).
- [ ] S2c installed opencode accepts `enabled:true` + `environment` (vs `disabled`/`env`) — pin the template keys.

`--` end-of-options (D3), one run each — DO NOT ASSUME:
- [ ] S3a cursor-agent honors `--`.
- [ ] S3b codex exec honors `--`.
- [ ] S3c opencode run honors `--`.
- [ ] S3d commandcode honors `--` with `-p` last (likely NO → stays false).
- [ ] S3e cline honors `--`.
- [ ] claude: N/A (stdin).

## Suggested landing order

D3 first (smallest, mechanism already built — just flip verified arms). Then D2 (fail-soft, no
brick risk, near-verbatim clone of commandcode). Then D1 (needs the S1b brick decision before the
mitigation shape is final). Each is independent — no cross-file collisions between the three.
