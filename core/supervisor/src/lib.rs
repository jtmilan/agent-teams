//! Agent Teams — PTY session supervisor + git-worktree isolation (Plan 02-01).
//!
//! Spawns a harness CLI in a PTY inside a per-workspace git worktree, with the
//! Phase-01 hooks injected and `AGENT_TEAMS_STATE_DIR` set so the agent's events
//! flow to the state adapter. Streams output (background reader thread), accepts
//! input, exposes lifecycle. The Tauri backend (02-02) drives this.
//!
//! Reattach = within-session: the [`Supervisor`] owns the PTY handle for the
//! lifetime of the app process (D7). Cross-restart durability is a v1 daemon.

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use state_adapter::inject::{
    inject, inject_commandcode_mcp, inject_cursor_role, inject_mcp_config, InjectConfig,
    InjectHarness,
};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

/// A usable PATH for spawning the harness CLIs (the canonical dev PATH — reused by
/// the app backend for any headless harness spawn, e.g. the Bridge orchestrator).
///
/// GUI apps launched from Finder/Dock inherit only a minimal PATH
/// (`/usr/bin:/bin:/usr/sbin:/sbin`), so a bare `claude` / `cursor-agent` fails
/// with ENOENT — the binaries live in Homebrew / `~/.local/bin`. Build a real
/// PATH once: ask the user's login shell for its PATH (sources their profile →
/// Homebrew, etc.) and always prepend the common dev bin dirs as a guarantee.
pub fn harness_path() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let home = std::env::var("HOME").unwrap_or_default();
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        // login shell → sources .zprofile/.bash_profile (Homebrew's shellenv etc.);
        // a sentinel brackets the value so any profile chatter on stdout is ignored.
        let from_shell = Command::new(&shell)
            .args(["-lc", "printf '___ATPATH___%s___ATPATH___' \"$PATH\""])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .split("___ATPATH___")
                    .nth(1)
                    .map(str::to_string)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| std::env::var("PATH").unwrap_or_default());
        format!("/opt/homebrew/bin:/usr/local/bin:{home}/.local/bin:{home}/.cargo/bin:{from_shell}")
    })
}

/// §9.2 — STRUCTURAL, harness-agnostic worker push-denial. The env to layer onto EVERY headless
/// worker `Command` so the worker (and any `git` it shells out) can `git commit` locally but CANNOT
/// `git push` — regardless of how coarse the harness's own auto-approve flag is (cursor `--force`,
/// opencode `--dangerously-skip-permissions`, commandcode `--yolo` can all RUN `git push`; with this
/// env it just can't AUTHENTICATE). The CLI-flag allowlists could never give "commit-yes / push-no";
/// this does, at the process boundary. Returned as `(sets, removes)` to apply to the Command.
///
/// PUSH denied — both transports:
///   - `GIT_TERMINAL_PROMPT=0`               no interactive credential prompt (would hang headless)
///   - `GIT_ASKPASS=/usr/bin/false`          askpass returns failure, never a credential
///   - `GIT_CONFIG_NOSYSTEM=1`               ignore /etc/gitconfig
///   - `GIT_CONFIG_GLOBAL=/dev/null`         ignore ~/.gitconfig → NO `credential.helper` (kills the
///                                           macOS osxkeychain token path for HTTPS remotes)
///   - remove `SSH_AUTH_SOCK`                no ssh-agent identities
///   - `GIT_SSH_COMMAND=/usr/bin/false`      git's ssh transport ALWAYS fails — airtight regardless of
///                                           the user's `~/.ssh/config` (a host-alias `IdentityFile`
///                                           survives `-i /dev/null -o IdentitiesOnly=yes`, so the
///                                           naive ssh-flag approach LET A PUSH THROUGH in live-verify;
///                                           replacing the transport with `false` cannot be bypassed)
/// COMMIT preserved — `GIT_CONFIG_GLOBAL=/dev/null` also drops the user's `user.name/email`, which
/// makes `git commit` fail "author unknown"; re-inject a synthetic identity so write-mode still works:
///   - `GIT_AUTHOR_NAME/EMAIL` + `GIT_COMMITTER_NAME/EMAIL` = `flywheel-worker <flywheel@localhost>`
///
/// HOME is deliberately NOT relocated: the harness binaries read their OWN auth from `$HOME`
/// (`~/.claude`, `~/.cursor`, …) — moving HOME would break the harness login. Only git's
/// config/identity/transport are neutralized. The controller's `flywheel_push_and_pr` runs in the
/// APP's env (full creds) and stays the ONE legitimate push path (explicit refspec, never main/force).
/// The throwaway-repo live-verify is the proof obligation: push FAILS, commit SUCCEEDS, every harness.
pub fn worker_git_deny_env() -> (Vec<(&'static str, String)>, Vec<&'static str>) {
    (
        vec![
            ("GIT_TERMINAL_PROMPT", "0".to_string()),
            ("GIT_ASKPASS", "/usr/bin/false".to_string()),
            ("GIT_CONFIG_NOSYSTEM", "1".to_string()),
            ("GIT_CONFIG_GLOBAL", "/dev/null".to_string()),
            // Replace git's ssh transport with a command that always fails — airtight (a host-alias
            // IdentityFile in ~/.ssh/config survives the ssh-flag denials; live-verify proved a push
            // got through with `-i /dev/null`). The worker is local-only (commits its own branch);
            // it never needs ssh. The controller's push runs in the APP env (no GIT_SSH_COMMAND).
            ("GIT_SSH_COMMAND", "/usr/bin/false".to_string()),
            ("GIT_AUTHOR_NAME", "flywheel-worker".to_string()),
            ("GIT_AUTHOR_EMAIL", "flywheel@localhost".to_string()),
            ("GIT_COMMITTER_NAME", "flywheel-worker".to_string()),
            ("GIT_COMMITTER_EMAIL", "flywheel@localhost".to_string()),
        ],
        vec!["SSH_AUTH_SOCK"],
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harness {
    Claude,
    Cursor,
    /// test harness — a plain shell; no hook injection
    Bash,
    /// OpenAI Codex CLI. Spawnable (bare `codex` launches its interactive TUI), but
    /// like bash it has NO hook mechanism today → `inject: None` → it does not report
    /// state into the who-needs-you queue (state-blind). Deeper integration (Codex
    /// `notify`/MCP-driven state, role persona) is a deferred follow-up.
    Codex,
    /// Command Code CLI (`commandcode` binary — an account-based "learns your taste"
    /// coding agent). Spawnable interactive TUI, but like codex/bash it has NO hook
    /// mechanism today → `inject: None` → STATE-BLIND (no who-needs-you queue report).
    /// Unlike codex it needs static startup-suppression flags (`--skip-onboarding -t`,
    /// see `spawn_args`) so an automated spawn doesn't block on taste-onboarding / the
    /// trust prompt. Conversation resume (`-r`/`-c`), MCP, role persona = deferred.
    CommandCode,
    /// OpenCode CLI (`opencode` binary — sst/opencode, provider-agnostic). Spawnable
    /// interactive TUI; like codex/commandcode it has NO hook mechanism today →
    /// `inject: None` → STATE-BLIND (no who-needs-you queue report). Headless worker mode
    /// is `opencode run [message]` with `-m provider/model` + `--dangerously-skip-permissions`
    /// (see `worker_spawn`). Resume/MCP/role persona = deferred.
    OpenCode,
}

/// The data-driven, per-variant facts about a harness (Phase 2 / preset-wizard
/// facet 1). Everything here is a PURE CONSTANT of the variant — no runtime state.
/// Behavior that depends on runtime state (conversation resume/id, MCP config path,
/// role persona) is NOT here: it stays in `session_args` / `mcp_args` and the role
/// block in `Supervisor::spawn`, which are parameterized by `&WorkspaceSpec`.
///
/// Adding a harness = one new `Harness` variant + one new row in
/// `Harness::descriptor`. The `match` in `descriptor` is CLOSED (no `_ =>`), so Rust
/// exhaustiveness FORCES a complete row for every new variant — the migration safety
/// net. `all()` then surfaces the variant to the catalog/UI for free.
#[derive(Debug, Clone, Copy)]
pub struct HarnessDescriptor {
    /// the binary to spawn (`CommandBuilder::new(this)`).
    pub command: &'static str,
    /// hook-injection harness, or `None` for a non-injecting shell (bash).
    pub inject: Option<InjectHarness>,
    /// stable wire id — `parse_harness`, the admission queue, the synthesis prompt,
    /// and preset `harnesses[]` all key on this (`"claude"`).
    pub wire: &'static str,
    /// human display label for the wizard dropdown / harness grid (`"Claude"`).
    pub display: &'static str,
    /// static CLI args appended to EVERY spawn of this variant — a pure constant
    /// (NOT runtime state, so it lives here, not in `session_args`). Empty for most;
    /// state-blind harnesses may need startup-suppression flags (commandcode:
    /// `--skip-onboarding -t`). `&'static [&'static str]` keeps the `Copy` derive.
    pub spawn_args: &'static [&'static str],
}

impl Harness {
    /// The per-variant table row (Phase 2). CLOSED match — adding a variant without a
    /// row is a COMPILE error, which is the whole point (forces a complete row).
    pub fn descriptor(self) -> HarnessDescriptor {
        match self {
            Harness::Claude => HarnessDescriptor {
                command: "claude",
                inject: Some(InjectHarness::Claude),
                wire: "claude",
                display: "Claude",
                spawn_args: &[],
            },
            Harness::Cursor => HarnessDescriptor {
                command: "cursor-agent",
                inject: Some(InjectHarness::Cursor),
                wire: "cursor",
                display: "Cursor",
                spawn_args: &[],
            },
            Harness::Bash => HarnessDescriptor {
                command: "bash",
                inject: None,
                wire: "bash",
                display: "Bash",
                spawn_args: &[],
            },
            Harness::Codex => HarnessDescriptor {
                command: "codex",
                // No hook injection today (like bash) → state-blind. See the variant doc.
                inject: None,
                wire: "codex",
                display: "Codex",
                spawn_args: &[],
            },
            Harness::CommandCode => HarnessDescriptor {
                command: "commandcode",
                // State-blind like codex (no hooks). `--skip-onboarding` skips the taste
                // onboarding and `-t`/--trust auto-trusts the project, so an automated
                // spawn never blocks on a startup prompt (these suppress STARTUP only —
                // mid-session tool prompts are still answered live in the TUI, Model-A).
                inject: None,
                wire: "commandcode",
                display: "CommandCode",
                spawn_args: &["--skip-onboarding", "-t"],
            },
            Harness::OpenCode => HarnessDescriptor {
                command: "opencode",
                // State-blind like codex/commandcode (no hooks). Bare `opencode` launches
                // the interactive TUI; no startup-suppression flags are needed for the TUI
                // spawn (the headless WORKER path uses `opencode run …`, built in
                // `worker_spawn`, not here).
                inject: None,
                wire: "opencode",
                display: "OpenCode",
                spawn_args: &[],
            },
        }
    }

    /// All variants — for enumerating in the harness catalog / wizard UI and for a
    /// table-driven `parse_harness` (no per-variant arm to forget).
    pub fn all() -> [Harness; 6] {
        [
            Harness::Claude,
            Harness::Cursor,
            Harness::Bash,
            Harness::Codex,
            Harness::CommandCode,
            Harness::OpenCode,
        ]
    }

    fn command(self) -> CommandBuilder {
        CommandBuilder::new(self.descriptor().command)
    }

    fn inject_harness(self) -> Option<InjectHarness> {
        self.descriptor().inject
    }
}

#[derive(Debug, Clone)]
pub struct WorkspaceSpec {
    pub id: String,
    pub harness: Harness,
    /// directory to run in (a git worktree, created via [`add_worktree`])
    pub worktree: PathBuf,
    /// stable conversation id for the harness (claude `--session-id` on create,
    /// `--resume <id>` on reopen). `None` → let the harness pick (cursor has no
    /// settable id; bash ignores it).
    pub session_id: Option<String>,
    /// reopen an existing conversation rather than start fresh (Plan 04-02).
    pub resume: bool,
    /// Typed agent role (Plan 17-01). `None` → a homogeneous pane (today's behavior,
    /// no system-prompt injection — back-compat). `Some(role)` injects the persona:
    /// claude via `--append-system-prompt`, cursor via a `.cursor/rules/agent-role.mdc`
    /// rule file (written in the inject block), bash no-op.
    pub role: Option<roles::AgentRole>,
    /// Phase-16 autonomous workers: true iff this pane is a delegate WORKER. A worker
    /// claude is spawned UNATTENDED (no human to answer an approval prompt), so it gets
    /// restrictive permission flags ([`worker_args`]) — `--permission-mode dontAsk` (auto-
    /// DENY, never prompt, on any non-allowlisted tool) + a tight `--allowedTools` set +
    /// `--disallowedTools Bash(git push:*)`. Default false → a human pane stays interactive
    /// (today's behavior, no permission flags). Cursor/bash/codex workers get nothing
    /// (the flags are claude-specific; the MVP only spawns claude workers).
    pub is_worker: bool,
    /// Phase-16 workers: directories OUTSIDE the worktree cwd the worker is allowed to
    /// write (`--add-dir`). The fan-in report lands at `<repo>/bridge/<run>/<id>.md`, a
    /// SIBLING of the worktree — out of cwd scope, so without this the report write is
    /// auto-denied under `dontAsk` and the run times out. Empty for humans (and ignored
    /// unless `is_worker`).
    pub extra_dirs: Vec<PathBuf>,
    /// Optional model override for the pane's TUI session (model-at-spawn). `None` →
    /// the harness's account default (today's behavior — back-compat). Passed verbatim
    /// to the harness CLI's model flag ([`model_args`]); the harness validates the id
    /// itself (the app never second-guesses it).
    pub model: Option<String>,
}

/// Build the harness CLI args that select/resume a conversation (Plan 04-02).
///
/// - **create** (`resume == false`): claude dictates its own session id
///   (`--session-id <id>`) so reopen can target it; cursor/bash take none.
/// - **reopen** (`resume == true`): claude `--resume <id>` (or `--continue` if no
///   id was tracked); cursor `--continue` (no settable id — resumes the
///   most-recent conversation in the cwd, which is 1:1 with the pane); bash none.
///
/// Pure + total so it can be unit-tested without spawning a process.
fn session_args(harness: Harness, session_id: Option<&str>, resume: bool) -> Vec<String> {
    match harness {
        Harness::Claude if resume => match session_id {
            Some(id) => vec!["--resume".into(), id.into()],
            None => vec!["--continue".into()],
        },
        Harness::Claude => match session_id {
            Some(id) => vec!["--session-id".into(), id.into()],
            None => vec![],
        },
        Harness::Cursor if resume => vec!["--continue".into()],
        // codex + commandcode: no settable session id + no resume flag wired → fresh
        // spawn each time (like bash). Conversation-level resume is a deferred follow-up.
        // (commandcode HAS -r/-c, but wiring it needs an on-disk safety net like cursor's.)
        Harness::Cursor | Harness::Bash | Harness::Codex | Harness::CommandCode | Harness::OpenCode => {
            vec![]
        }
    }
}

/// Build the per-harness MCP-config CLI flags for the read-only `agent-teams-mcp`
/// sidecar (Plan 16-01, item 1 — D56). Pure + total so it is unit-tested without
/// spawning, exactly like [`session_args`].
///
/// - **Claude** with a resolved config path → `--mcp-config <abs file> --strict-mcp-config`.
///   STRICT (06-06, reversing D56's additive choice): claude loads ONLY the agent-teams
///   sidecar and ignores the operator's user-scoped servers. Those fail setup in the
///   fresh-worktree pane → claude's "N setup issues: MCP" startup banner that EATS the
///   first dispatched input (the claude-pane hang). An agent pane needs the agent-teams
///   surface, not the operator's ancillary servers. With no config (resolution/inject
///   failed) → `[]`, so a missing sidecar degrades to "no MCP in the pane", NEVER a
///   broken flag (AC-6).
/// - **Cursor** → `--approve-mcps` (auto-approve all MCP servers; cursor discovers
///   the in-worktree `.cursor/mcp.json` by path).
/// - **Bash** → `[]` (the test harness gets nothing — it never injects).
fn mcp_args(harness: Harness, claude_cfg: Option<&Path>) -> Vec<String> {
    match harness {
        Harness::Claude => match claude_cfg {
            Some(p) => vec![
                "--mcp-config".into(),
                p.to_string_lossy().into_owned(),
                // 06-06: STRICT so claude loads ONLY the agent-teams sidecar and IGNORES the
                // operator's user-scoped servers (bridgemind/google-docs/railway). Those fail
                // setup in the fresh-worktree pane env → claude's "N setup issues: MCP" startup
                // banner, which INTERCEPTS Enter and eats the first dispatched task (the claude
                // pane hang, observed claude Code v2.1.181). A spawned agent pane needs the
                // agent-teams coordination surface, not the operator's ancillary servers — so we
                // trade them for a hands-free dispatch submit.
                "--strict-mcp-config".into(),
            ],
            None => vec![],
        },
        Harness::Cursor => vec!["--approve-mcps".into()],
        // codex + commandcode + opencode: no read-only sidecar wired today (each consumes MCP
        // via its own config / `mcp` subcommand, not a CLI flag) → none, like bash.
        Harness::Bash | Harness::Codex | Harness::CommandCode | Harness::OpenCode => vec![],
    }
}

/// Build the per-harness MODEL CLI flags for a TUI pane spawn (model-at-spawn). Pure +
/// total so it is unit-tested without spawning, exactly like [`session_args`]/[`mcp_args`].
///
/// Flags MIRROR the headless [`worker_spawn`] arms (live-verified there): claude/cursor
/// `--model <id>`, codex/commandcode `-m <id>`, opencode `-m <provider/model>`. Bash has
/// no model. `None` → `[]` (account default — today's behavior, back-compat). The model
/// string passes through verbatim: an unknown id fails loudly in the pane's own TUI,
/// which is the right surface for it.
fn model_args(harness: Harness, model: Option<&str>) -> Vec<String> {
    let Some(m) = model else { return vec![] };
    if m.is_empty() {
        return vec![];
    }
    match harness {
        Harness::Claude | Harness::Cursor => vec!["--model".into(), m.into()],
        Harness::Codex | Harness::CommandCode | Harness::OpenCode => vec!["-m".into(), m.into()],
        Harness::Bash => vec![],
    }
}

/// Build the per-worker PERMISSION CLI flags for an UNATTENDED delegate worker (Phase-16).
/// Pure + total so it is unit-tested without spawning, exactly like [`session_args`]/[`mcp_args`].
///
/// A human pane stays interactive (returns `[]` for `is_worker == false`, and for any
/// non-claude harness — the flags are claude-specific). A claude WORKER has no human to
/// answer an approval prompt, so it MUST never hit one:
/// - `--permission-mode dontAsk` — any tool NOT in the allow set is auto-DENIED (no prompt,
///   so the worker fails fast and records UNVERIFIED instead of hanging to the 900s deadline).
///   `default`/`acceptEdits`/`plan` would PROMPT and stall (verified, claude 2.1.168).
/// - `--allowedTools <set>` — the EXACT tools the fan-in report needs: file Read/Grep/Glob +
///   Write/Edit + read-only git + cargo. `Write` is LOAD-BEARING (no Write ⇒ no report ⇒
///   guaranteed timeout). The set is intentionally TIGHT — anything a goal needs beyond it
///   fails fast (recorded UNVERIFIED), never stalls; broaden later if the live-verify shows gaps.
/// - `--disallowedTools Bash(git push:*)` — deny wins over allow (fail-fast); no network push.
/// - `--add-dir <extra>` — extend the writable scope to the report dir (a SIBLING of the
///   worktree cwd, else the out-of-cwd report write is denied under dontAsk).
///
/// MUST be composed LAST in the spawn argv (the variadic `--allowedTools` runs to the end).
pub fn worker_args(harness: Harness, is_worker: bool, write_mode: bool, extra_dirs: &[PathBuf]) -> Vec<String> {
    if !is_worker || !matches!(harness, Harness::Claude) {
        return vec![];
    }
    let mut a: Vec<String> = vec!["--permission-mode".into(), "dontAsk".into()];
    for d in extra_dirs {
        a.push("--add-dir".into());
        a.push(d.to_string_lossy().into_owned());
    }
    a.push("--disallowedTools".into());
    a.push("Bash(git push:*)".into());
    // --allowedTools LAST: it is variadic and consumes the rest of the argv. Nothing is
    // appended after worker_args in Supervisor::spawn, so this is safe (a terminating flag
    // would be needed only if a positional/flag followed).
    a.push("--allowedTools".into());
    let mut tools: Vec<&str> = vec![
        "Read",
        "Grep",
        "Glob",
        "Write",
        "Edit",
        "Bash(git rev-parse:*)",
        "Bash(git merge-base:*)",
        "Bash(git diff:*)",
        "Bash(git status:*)",
        "Bash(git log:*)",
        "Bash(git show:*)",
        "Bash(cargo test:*)",
        "Bash(cargo build:*)",
        "Bash(cargo check:*)",
    ];
    if write_mode {
        // Flywheel write-mode (Phase 2, gated by flywheel_apply): the worker FIXES code and
        // COMMITS it on its isolated branch so the controller can fold the branches. `git add`/
        // `git commit` are LOCAL ONLY — `git push` stays DENIED above, so a worker can never
        // publish; the integration fold (and, in Phase 3, the PR) is the controller's single,
        // auditable action, never the worker's. Report-only workers (write_mode=false) keep the
        // read-only-git allowlist.
        tools.push("Bash(git add:*)");
        tools.push("Bash(git commit:*)");
    }
    for t in tools {
        a.push(t.into());
    }
    a
}

/// The headless invocation for ONE flywheel/delegate worker on a given harness + optional model.
/// PURE (no spawn, no I/O) so the per-harness argv is unit-testable. The PROMPT is NOT included:
/// claude needs it on STDIN (its variadic `--allowedTools` would swallow a trailing positional —
/// see `worker_args`); for every other harness we ASSUME it takes the prompt as the trailing
/// positional arg (`prompt_via_stdin = false`).
///
/// ⚠️ UNVERIFIED per harness: the probe established each CLI's headless + model + commit FLAGS, not
/// HOW it ingests the task. A CLI that instead reads the prompt from stdin (or mangles a multi-line
/// positional) would get an empty/garbled task → no fix → no commit. That is the expected failure
/// mode of the experimental non-claude paths, and it is caught (not hidden) by the controller's
/// non-committer guard: a worker that produced no commit on `agent-teams/<id>` is surfaced
/// per-worker, never folded as a hollow pass. Only the claude path is live-verifiable today.
///
/// `write_mode` adds the per-harness AUTONOMOUS-COMMIT posture (the flywheel needs the worker to
/// `git commit` on its `agent-teams/<id>` branch so the controller can fold it).
///
/// ⚠️ SECURITY (delegate-live review owed): only **claude** gets a TIGHT allowlist (commit yes,
/// `git push` DENIED — see `worker_args`). The non-claude autonomous modes are COARSER and CLI-
/// flag-only: cursor `--force`+`--trust`, codex `-a never -s workspace-write`, commandcode
/// `--permission-mode auto-accept`, opencode `--dangerously-skip-permissions`. These grant a
/// broader command surface than claude's allowlist (potentially including push), so a non-claude
/// worker is a BIGGER trust grant than the claude path the owed `delegate-live` security review
/// assumed. All of this stays behind the triple gate + `delegate-live` (compiled out by default).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerSpawn {
    /// binary to exec.
    pub program: String,
    /// argv (flags only — NOT the prompt).
    pub args: Vec<String>,
    /// claude=true (prompt fed on stdin); every other harness=false (prompt appended as the
    /// trailing positional arg by the caller).
    pub prompt_via_stdin: bool,
}

/// Whether a worker of `harness` may run in WRITE mode (autonomous commit). The seam where a
/// harness whose isolation/commit posture is unproven gets DOWNGRADED to report-only regardless of
/// the operator's `flywheel_apply` (the controller says-back when it downgrades).
///
/// History: opencode was gated here 2026-06-09 after it ESCAPED the worktree sandbox (it ignored
/// the spawn cwd, followed the worktree's `.git` file to the parent repo, and committed onto the
/// parent `main`). The `--dir <worktree>` fix was then LIVE-VERIFIED the same day: a gated
/// report-only run showed the worker's edit confined to its isolated worktree (`M src/lib.rs` in
/// the worktree per the run's ground-truth diff) with the parent `main` untouched at the seed —
/// so the gate was lifted. All harnesses currently honor the requested mode; keep this seam for
/// the next unproven harness.
pub fn effective_write_mode(_harness: Harness, requested: bool) -> bool {
    requested
}

pub fn worker_spawn(
    harness: Harness,
    model: Option<&str>,
    write_mode: bool,
    extra_dirs: &[PathBuf],
    cwd: &std::path::Path,
) -> WorkerSpawn {
    let m = model.map(str::to_string);
    match harness {
        Harness::Claude => {
            // headless one-shot, structured streaming (stream-json requires --verbose).
            let mut args: Vec<String> = vec![
                "-p".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
                "--no-session-persistence".into(),
            ];
            if let Some(m) = &m {
                args.push("--model".into());
                args.push(m.clone());
            }
            // worker_args ends with the variadic --allowedTools, so it MUST be last.
            args.extend(worker_args(Harness::Claude, true, write_mode, extra_dirs));
            WorkerSpawn { program: "claude".into(), args, prompt_via_stdin: true }
        }
        Harness::Cursor => {
            let mut args: Vec<String> =
                vec!["-p".into(), "--output-format".into(), "stream-json".into()];
            if write_mode {
                // --force (run everything) + --trust (headless, no workspace-trust prompt). This is
                // the FLOOR for headless auto-approve of `git commit` — but deep-verify proved it
                // OVER-GRANTS and there is NO cursor flag/config that gives commit-yes / push-no:
                // `--force` overrides a `.cursor/cli.json` `deny:[Shell(git:push)]`, and even an
                // allow-list lets cursor compound-wrap (`cd .. && git push`) past the matcher → a
                // bare `git push` to the network runs. ⚠️ Unlike the claude path (which DENIES push),
                // a cursor worker CAN push. Push must be prevented ENVIRONMENTALLY (no push-capable
                // remote / no creds in the worker env / OS network sandbox) — owed before any
                // non-throwaway cursor use; the owed delegate-live security review must cover it.
                args.push("--force".into());
                args.push("--trust".into());
            }
            if let Some(m) = &m {
                args.push("--model".into());
                args.push(m.clone());
            }
            WorkerSpawn { program: "cursor-agent".into(), args, prompt_via_stdin: false }
        }
        Harness::Codex => {
            // `codex exec` = non-interactive run-to-completion. `-s workspace-write` scopes edits +
            // commit to the cwd worktree (NOT external push) — VERIFIED by deep-verify (a real
            // `codex exec -s workspace-write` committed on the worktree's `agent-teams/<id>` branch;
            // workspace-write resolves the linked gitdir even when `.git` is a file). NOTE: `codex
            // exec` has NO `-a/--ask-for-approval` flag (that lives on the interactive top-level
            // `codex` only) — passing `-a never` makes EVERY spawn fail `unexpected argument '-a'`
            // (exit 2) before doing anything. So write-mode is just `exec [-m M] -s workspace-write`.
            let mut args: Vec<String> = vec!["exec".into()];
            if let Some(m) = &m {
                args.push("-m".into());
                args.push(m.clone());
            }
            // The fan-in report (and, in write-mode, the committed code) lives in the run dir —
            // OUTSIDE codex's workspace-write root (the cwd worktree). UNLIKE claude (which gets the
            // run dir via `--add-dir`) and the coarse allow-all harnesses (cursor/commandcode/
            // opencode have no path sandbox), codex's sandbox is genuinely PATH-scoped: it recons
            // fine but the `<id>.md` write is REJECTED ("operation not permitted") and the run never
            // settles (verified live 2026-06-08). Grant each run dir with codex's own `--add-dir`
            // (writable alongside the primary workspace). `--add-dir` implies workspace-write, so set
            // `-s workspace-write` whenever we add a dir — even in report-only — else a read-only
            // default config still blocks the report write.
            if write_mode || !extra_dirs.is_empty() {
                args.push("-s".into());
                args.push("workspace-write".into());
            }
            for d in extra_dirs {
                args.push("--add-dir".into());
                args.push(d.to_string_lossy().into_owned());
            }
            WorkerSpawn { program: "codex".into(), args, prompt_via_stdin: false }
        }
        Harness::CommandCode => {
            // `-p`/--print runs non-interactive AND TAKES THE TASK AS ITS QUERY — so it MUST be the
            // LAST arg, since the caller appends the task as the trailing positional. With `-p` first
            // + a stray trailing task, commandcode drops to its interactive "Ready. What's the task?"
            // banner and never runs (verified live 2026-06-08). --skip-onboarding -t = no startup
            // prompts; --max-turns caps a runaway loop.
            //
            // WRITE posture: commandcode REFUSES file/shell edits headlessly under --permission-mode
            // auto-accept — it explicitly demands `--yolo`/--dangerously-skip-permissions (verified:
            // "I am unable to modify files... requires the --yolo flag"). So write-mode (and any run
            // that must write the fan-in report — extra_dirs present) needs --yolo. ⚠️ SECURITY:
            // --yolo is a COARSE bypass (can push) — the §9.2 structural push-denial is owed before
            // any non-throwaway commandcode write-mode use.
            //
            // The fan-in <id>.md lives OUTSIDE the cwd worktree → grant each run dir via --add-dir.
            let mut args: Vec<String> =
                vec!["--skip-onboarding".into(), "-t".into(), "--max-turns".into(), "30".into()];
            if write_mode || !extra_dirs.is_empty() {
                args.push("--yolo".into());
            }
            for d in extra_dirs {
                args.push("--add-dir".into());
                args.push(d.to_string_lossy().into_owned());
            }
            if let Some(m) = &m {
                args.push("-m".into());
                args.push(m.clone());
            }
            args.push("-p".into()); // LAST: the caller's appended task becomes -p's query
            WorkerSpawn { program: "commandcode".into(), args, prompt_via_stdin: false }
        }
        Harness::OpenCode => {
            // `opencode run` = headless run-to-completion; --format json = machine output;
            // --dangerously-skip-permissions = auto-approve (opencode has no finer CLI flag; its
            // normal permission model is config-based). Model is `provider/model`.
            //
            // ⚠️ ISOLATION (live-verified 2026-06-09): opencode IGNORES the spawn cwd — it resolves
            // the git project root by following the worktree's `.git` FILE back to the main repo and
            // edits/commits THERE, escaping the isolated worktree (it committed straight onto the
            // parent repo's `main`, polluting it + collapsing the PR-gate diff → no PR). Unlike
            // claude/codex/commandcode which honor cwd. FIX: pass `--dir <worktree>` (opencode's own
            // "directory to run in" flag) so its file ops + git stay in the worktree. Until this is
            // live-verified to actually CONFINE writes, the controller GATES opencode to report-only
            // (see `effective_write_mode`) — so write_mode is false here in practice, but --dir is
            // emitted in BOTH modes (report-only also must read the worktree, not the main checkout).
            let mut args: Vec<String> = vec![
                "run".into(),
                "--format".into(),
                "json".into(),
                "--dir".into(),
                cwd.to_string_lossy().into_owned(),
            ];
            // --dangerously-skip-permissions is needed for write_mode AND for any run that must write
            // the fan-in report (extra_dirs present) — WITHOUT it headless opencode auto-REJECTS its
            // own tool calls ("The user rejected permission to use this specific tool call.") and the
            // report is never written → the run times out (live-verified 2026-06-09). Same shape as
            // commandcode's --yolo / codex's workspace-write: report-only STILL must write the report.
            // The COMMIT step stays gated off in report-only (the task carries no commit instruction)
            // and --dir keeps git ops in the worktree.
            if write_mode || !extra_dirs.is_empty() {
                args.push("--dangerously-skip-permissions".into());
            }
            if let Some(m) = &m {
                args.push("-m".into());
                args.push(m.clone());
            }
            WorkerSpawn { program: "opencode".into(), args, prompt_via_stdin: false }
        }
        Harness::Bash => {
            // bash is NOT an agentic worker (no model, no edit loop). The flywheel UI must not
            // offer it; if one slips through, this no-op exits cleanly (the controller's
            // non-committer guard then surfaces it as "produced no commit").
            WorkerSpawn { program: "true".into(), args: vec![], prompt_via_stdin: false }
        }
    }
}

/// The when-to-delegate discovery nudge appended to claude human panes (P1.8). Honest about the
/// gate ("when available" — `team_delegate` is absent until the triple gate is armed) and the
/// use-case trigger (≥2 INDEPENDENT slices). STATIC SSOT — no untrusted text templated in.
const DELEGATE_NUDGE: &str = "When the `team_delegate` MCP tool is available, reach for it the \
moment a task splits into 2 or more INDEPENDENT slices you would otherwise do serially (e.g. \
compare/audit/survey N things, or check M call-sites). Call it with just a goal — \
`team_delegate{goal}` — and keep working; results return as ONE summarized line. It spawns \
throwaway workers in isolated worktrees that are swept when done, so it fits judgment-not-the-diff \
fan-out, NOT sequential or dependent subtasks (do those inline).";

/// Build claude's `--append-system-prompt` argv: the 17-01 role persona + the P1.8 when-to-delegate
/// nudge, composed into ONE flag. claude's `--append-system-prompt` is LAST-WINS (a 2nd flag
/// silently drops the 1st — verified), so the persona and the nudge MUST share a single flag or one
/// clobbers the other. CLAUDE ONLY: cursor's persona is a rule file, bash/codex/commandcode have no
/// CLI system-prompt channel → `[]` (parity with the old `role_args(false, _)` == `[]`). The nudge
/// is appended for NON-worker panes only — a worker must never be told to recurse (depth>1 is
/// rejected and a worker has no sidecar anyway). Pure → unit-tested below.
fn append_system_prompt_args(is_claude: bool, role: Option<roles::AgentRole>, is_worker: bool) -> Vec<String> {
    if !is_claude {
        return Vec::new();
    }
    let mut payload = String::new();
    if let Some(r) = role {
        payload.push_str(roles::persona(r)); // persona FIRST so the role framing leads
    }
    if !is_worker {
        if !payload.is_empty() {
            payload.push_str("\n\n");
        }
        payload.push_str(DELEGATE_NUDGE);
    }
    if payload.is_empty() {
        Vec::new()
    } else {
        vec!["--append-system-prompt".to_string(), payload]
    }
}

/// A git worktree created for a workspace.
pub struct Worktree {
    /// where the agent runs — the selected subfolder inside the worktree, or
    /// the worktree root when the selected folder IS the repo root.
    pub cwd: PathBuf,
    /// the worktree root (what `git worktree remove` operates on).
    pub root: PathBuf,
    /// the repo's git toplevel (run git worktree commands from here).
    pub git_root: PathBuf,
    pub branch: String,
}

fn git_out(dir: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("git").current_dir(dir).args(args).output()
}

/// The `env` fragment to merge into a CLAUDE pane's injected `settings.local.json`.
///
/// `state_adapter::inject` writes the worktree's `.claude/settings.local.json` from a
/// hooks-only template. A fresh worktree has no `.claude/` of its own (`.claude/` is
/// gitignored → never in the checkout), so any per-repo `env` the operator keeps in the
/// SOURCE repo's `.claude/settings.local.json` — the Bedrock switch
/// (`CLAUDE_CODE_USE_BEDROCK` / `AWS_PROFILE` / `ANTHROPIC_DEFAULT_*`), proxies, etc. —
/// would be dropped and the pane would silently fall back to the account default.
///
/// Resolve the source repo (the worktree's main working tree = the parent of the common
/// git dir, via `git rev-parse --git-common-dir`), read its `settings.local.json`, and
/// return ONLY its top-level `env` object as a `,\n  "env": { … }` fragment ready to
/// splice into the template's `{{ENV_BLOCK}}` slot. Returns `""` (the prior clobber
/// behavior) when there is no source file, no `env` key, an empty `env`, or anything
/// unparseable — never an error: a missing env must not fail a spawn. Only the `env`
/// block is merged; the operator's permissions / MCP toggles stay the pane's own (the
/// app intentionally sets its own hooks + `disabledMcpjsonServers`).
fn source_repo_claude_env_block(worktree: &Path) -> String {
    let Ok(out) = git_out(worktree, &["rev-parse", "--git-common-dir"]) else {
        return String::new();
    };
    if !out.status.success() {
        return String::new();
    }
    let common = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if common.is_empty() {
        return String::new();
    }
    // `--git-common-dir` is relative to the worktree when not absolute.
    let common_path = {
        let p = PathBuf::from(&common);
        if p.is_absolute() { p } else { worktree.join(p) }
    };
    // main repo root = parent of `<root>/.git`
    let Some(main_root) = common_path.parent() else {
        return String::new();
    };
    let settings = main_root.join(".claude").join("settings.local.json");
    let Ok(body) = std::fs::read_to_string(&settings) else {
        return String::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) else {
        return String::new();
    };
    let Some(env) = v.get("env").and_then(|e| e.as_object()) else {
        return String::new();
    };
    if env.is_empty() {
        return String::new();
    }
    let Ok(env_json) = serde_json::to_string_pretty(env) else {
        return String::new();
    };
    // indent nested lines two spaces so the object sits under the template's top level
    let indented = env_json.replace('\n', "\n  ");
    format!(",\n  \"env\": {indented}")
}

/// Create an isolated git worktree for `selected`, scoped to only that folder.
///
/// If `selected` is a SUBDIRECTORY of a larger repo (git root != selected), the
/// worktree is created with `--no-checkout` + cone sparse-checkout so ONLY that
/// subtree (+ repo-root files) materializes — instead of cloning the whole repo
/// (a large monorepo/vault would otherwise copy 100s of MB per pane). The agent
/// runs in `<worktree>/<subpath>`. If `selected` IS the repo root, a normal full
/// worktree is created. Errs if `selected` isn't inside a git repo (caller falls
/// back to running in the folder directly). The repo must have ≥1 commit.
pub fn add_worktree(selected: &Path, id: &str) -> std::io::Result<Worktree> {
    let branch = format!("agent-teams/{id}");

    // git toplevel — errs (→ caller fallback) if `selected` isn't in a git repo
    let top = git_out(selected, &["rev-parse", "--show-toplevel"])?;
    if !top.status.success() {
        return Err(io_err(format!(
            "not a git repo: {}",
            String::from_utf8_lossy(&top.stderr)
        )));
    }
    let git_root = PathBuf::from(String::from_utf8_lossy(&top.stdout).trim().to_string());

    // subpath of `selected` within the repo ("" if selected == git root)
    let canon_sel = std::fs::canonicalize(selected).unwrap_or_else(|_| selected.to_path_buf());
    let canon_root = std::fs::canonicalize(&git_root).unwrap_or_else(|_| git_root.clone());
    let subpath = canon_sel
        .strip_prefix(&canon_root)
        .map(|p| p.to_path_buf())
        .unwrap_or_default();

    let root = git_root.join(".agent-teams-worktrees").join(id);

    // Reuse (Plan 04-02): if a live worktree already sits at `root` — e.g. one the
    // startup dirty-sweep kept, or a same-session reopen — don't re-`worktree add`
    // (which would error "already exists" → caller falls back to the raw repo dir →
    // wrong cwd → resume keys the wrong conversation). Recompute cwd and return.
    if root.exists() {
        // Reuse ONLY a GENUINE worktree rooted exactly at `root`. `--is-inside-work-tree`
        // is `true` for ANY dir under the main checkout, so a plain (non-worktree) dir
        // squatting at this path would be wrongly "reused" → a Worktree rooted at the
        // MAIN checkout (a pane then editing main = the multi-session-collision hazard).
        // The sound check: a real linked worktree's `--show-toplevel` IS `root`; a plain
        // subdir's resolves to the main git_root. Canonicalize both (macOS /var symlink).
        let canon_root = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let is_genuine_worktree = git_out(&root, &["rev-parse", "--show-toplevel"])
            .ok()
            .filter(|o| o.status.success())
            .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim().to_string()))
            .and_then(|tl| std::fs::canonicalize(&tl).ok())
            .map(|tl| tl == canon_root)
            .unwrap_or(false);
        if is_genuine_worktree {
            let cwd = if subpath.as_os_str().is_empty() {
                root.clone()
            } else {
                root.join(&subpath)
            };
            return Ok(Worktree { cwd, root, git_root, branch });
        }
        // The path exists but is NOT a genuine worktree (a plain dir squatting it). Fail
        // LOUD rather than silently returning a main-rooted Worktree, and rather than
        // letting `git worktree add` below error opaquely. The operator removes the dir
        // or picks another id.
        return Err(io_err(format!(
            "worktree path occupied by a non-worktree dir: {} (remove it or use another id)",
            root.display()
        )));
    }

    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // create the worktree but don't populate it yet (sparse decides what lands)
    let add = git_out(
        &git_root,
        &["worktree", "add", "--no-checkout", "-B", &branch, &root.to_string_lossy()],
    )?;
    if !add.status.success() {
        if let Some(parent) = root.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        return Err(io_err(format!(
            "git worktree add failed: {}",
            String::from_utf8_lossy(&add.stderr)
        )));
    }

    // helper: run a git step in the worktree; on failure, unwind the worktree
    let run = |args: &[&str]| -> std::io::Result<()> {
        let r = git_out(&root, args)?;
        if !r.status.success() {
            let _ = remove_worktree(&git_root, id, &root);
            return Err(io_err(format!(
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&r.stderr)
            )));
        }
        Ok(())
    };

    let cwd = if subpath.as_os_str().is_empty() {
        run(&["checkout"])?; // repo-root target → full checkout
        root.clone()
    } else {
        let sub = subpath.to_string_lossy().to_string();
        run(&["sparse-checkout", "init", "--cone"])?;
        run(&["sparse-checkout", "set", sub.as_str()])?;
        run(&["checkout"])?; // materialize only the sparse subtree
        root.join(&subpath)
    };

    Ok(Worktree { cwd, root, git_root, branch })
}

/// Remove a workspace worktree and its branch (best-effort).
pub fn remove_worktree(repo: &Path, id: &str, path: &Path) -> std::io::Result<()> {
    let branch = format!("agent-teams/{id}");
    Command::new("git")
        .current_dir(repo)
        .args(["worktree", "remove", "--force"])
        .arg(path)
        .output()?;
    Command::new("git")
        .current_dir(repo)
        .args(["branch", "-D", &branch])
        .output()?;
    Ok(())
}

/// Derive the WORKSPACE key shared by a team's panes from a pane id (enablement
/// slice — C7 / 4c). Pane ids are `<workspace>-p<N>` (e.g. `ws28901x0-p3`); the
/// workspace key is the `<workspace>` prefix, SHARED by every pane of that team.
/// Used to pin the memory repo-key so a team's panes share ONE memory store rather
/// than fragmenting into per-worktree (per-cwd) partitions. Falls back to the whole
/// id when there is no `-p<digits>` suffix (degrades to per-pane = unshared, never
/// wrong). PURE — split out so it is unit-tested and computed exactly once at spawn.
pub fn workspace_key(pane_id: &str) -> &str {
    pane_id
        .rsplit_once("-p")
        .filter(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        .map(|(ws, _)| ws)
        .unwrap_or(pane_id)
}

// ───────────────────────────── bounded pane output ──────────────────────────────

/// Retained output bytes per pane. xterm keeps its own 5000-line scrollback on the
/// frontend; this buffer only needs (a) enough tail to repaint a TUI + recent
/// scrollback into a fresh xterm on app reload / re-attach, and (b) poll-gap cover
/// (the frontend reads deltas every ~120ms; 4 MiB ≈ 14s of cover at a 300 KB/s
/// repaint burst). 8 panes ⇒ ≤48 MiB resident worst-case (cap + compaction slack).
pub const RETAIN_CAP: usize = 4 * 1024 * 1024;

/// Bounded pane output: a retained byte tail + the ABSOLUTE stream offset (since
/// pane start) of its first byte. Replaces the unbounded `Vec<u8>` that grew
/// forever (perf-2026-06-10 A): the old whole-buffer `snapshot()` clone per pane
/// per 120ms poll was O(scrollback) under BOTH the pane mutex and the app's
/// registry mutex — typing queued behind multi-ms holds and the reader thread
/// stalled (PTY backpressure). Absolute offsets let the app layer serve exact
/// deltas (`delta(since)`), so a poll costs O(new bytes), never O(history).
pub struct PaneBuffer {
    buf: Vec<u8>,
    /// Absolute stream offset of `buf[0]` — advances only when `push` compacts.
    base: u64,
    /// Retention target: compaction drains the front back down to ~this many bytes.
    cap: usize,
}

impl PaneBuffer {
    /// `cap` = retention target ([`RETAIN_CAP`] in production; tests shrink it).
    pub fn new(cap: usize) -> Self {
        Self { buf: Vec::new(), base: 0, cap: cap.max(4) }
    }

    /// Append reader-thread bytes; compact (with hysteresis) once the buffer
    /// outgrows the cap by 50% — drain the front back to `cap`, advancing the cut
    /// FORWARD to the next UTF-8 char boundary (≤3 extra bytes) so the retained
    /// window never starts mid-codepoint. Hysteresis amortizes the drain (one
    /// sub-ms memmove every ~cap/2 bytes of output, not per push).
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
        if self.buf.len() > self.cap + self.cap / 2 {
            let mut cut = self.buf.len() - self.cap;
            // A UTF-8 continuation byte is 0b10xxxxxx; a valid stream has ≤3 in a
            // row, so advance ≤3 (binary garbage: stop after 3, lossy handles it).
            let mut steps = 0;
            while steps < 3 && cut < self.buf.len() && self.buf[cut] & 0xC0 == 0x80 {
                cut += 1;
                steps += 1;
            }
            self.buf.drain(..cut);
            self.base += cut as u64;
        }
    }

    /// Absolute offset of the first retained byte.
    pub fn base(&self) -> u64 {
        self.base
    }

    /// Absolute end offset — the total bytes ever pushed (`base` + retained len).
    pub fn end(&self) -> u64 {
        self.base + self.buf.len() as u64
    }

    /// The retained window itself (for bounded whole-window reads, e.g. `snapshot`).
    pub fn retained(&self) -> &[u8] {
        &self.buf
    }

    /// The retained window as a bounded [`ByteRing`] (08-T4): the `ByteRing::recent`
    /// "recent scrollback" substrate behind [`Supervisor::snapshot`] / the daemon's
    /// `handle_read_output`. This is the WHOLE-WINDOW snapshot read — NOT the delta
    /// cursor (that stays on [`PaneBuffer::delta`], which the GUI `read_output_delta`
    /// byte-cursor protocol depends on). The ring's capacity is exactly the retained
    /// length, so `ring.recent()` returns the same bytes as [`retained`](Self::retained),
    /// just through the bounded type a future daemon re-attach reads.
    pub fn recent_ring(&self) -> agent_teams_ringbuf::ByteRing {
        let mut ring = agent_teams_ringbuf::ByteRing::with_capacity(self.buf.len());
        ring.push(&self.buf);
        ring
    }

    /// Raw bytes from absolute offset `since`, clamped to the retained window.
    /// Returns `(start, bytes)` — `start` is the absolute offset of `bytes[0]`.
    /// Clamping (perf-2026-06-10 CONTRACT seam 1):
    ///   since < base → bytes were evicted under the caller → whole window from base
    ///   since > end  → STALE cursor (respawned pane id / reload desync) → whole window
    ///   else         → exact [since..end) — the steady-state O(new bytes) path
    /// `start != since` is the caller's truncation signal. Never an error — every
    /// desync self-heals into a full-window replay.
    pub fn delta(&self, since: u64) -> (u64, Vec<u8>) {
        if since < self.base || since > self.end() {
            return (self.base, self.buf.clone());
        }
        let off = (since - self.base) as usize;
        (since, self.buf[off..].to_vec())
    }
}

/// A live PTY-backed agent session.
pub struct Supervisor {
    pub id: String,
    pub harness: Harness,
    /// 17-01: the pane's typed role, captured from `spec.role` at spawn. The live,
    /// id-keyed home for a pane's role — so orchestrate can render it role-aware even
    /// after a pane close (the frontend's index-keyed `roles[]` drifts on close).
    /// `None` = a homogeneous pane (today's default).
    pub role: Option<roles::AgentRole>,
    /// 16/Phase-16 autonomous workers: true iff this pane is a delegate WORKER (spawned
    /// by `socket_delegate`'s detached controller, not a human). Default false. Set
    /// app-side in `do_spawn` after construction (the supervisor crate has no notion of
    /// delegation). Lets the human-facing surfaces (queue / orchestrate set) exclude
    /// workers, and lets delegation cleanup identify the panes it owns.
    pub is_worker: bool,
    /// 06-11: the model the pane was spawned with (`spec.model`), kept for report
    /// attribution so the fan-in can label each contribution by harness + model. `None`
    /// = account default (no `--model` pinned at spawn).
    pub model: Option<String>,
    master: Box<dyn MasterPty + Send>, // kept for resize (sync PTY size to the UI terminal)
    child: Box<dyn Child + Send + Sync>,
    writer: Box<dyn Write + Send>,
    output: Arc<Mutex<PaneBuffer>>,
}

/// Write a synthetic `SessionStart` event for a STATE-BLIND harness (codex /
/// commandcode / opencode) so the state-adapter sees the pane the instant it spawns.
///
/// These harnesses have no native `SessionStart` hook (unlike claude/cursor), so they
/// otherwise produce ZERO `events.jsonl` and are INVISIBLE to the ranked queue — the bug
/// surfaced by dogfooding against a real repo (codex/commandcode panes had no state dir
/// at all). This appends the EXACT line shape `state-writer.sh` writes
/// (`{ts,harness,event,workspace_id,decision,payload}`) so the existing reader
/// (`watch::parse_latest_line`) + `normalize` map it to `Working` — the same baseline
/// claude/cursor get from their real `SessionStart`.
///
/// Best-effort: a write failure must NEVER fail the spawn (parity with the inject
/// blocks). `wire` is the harness's `descriptor().wire` string ("codex" etc.).
fn write_spawn_ready_event(state_root: &Path, wsid: &str, wire: &str) -> std::io::Result<()> {
    let dir = state_root.join(wsid);
    std::fs::create_dir_all(&dir)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    // Same JSONL shape state-writer.sh appends; payload is an (escaped) empty object.
    let line = format!(
        "{{\"ts\":{ts},\"harness\":\"{wire}\",\"event\":\"SessionStart\",\"workspace_id\":\"{wsid}\",\"decision\":\"na\",\"payload\":\"{{}}\"}}\n"
    );
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("events.jsonl"))?;
    f.write_all(line.as_bytes())
}

/// Pre-seed cursor-agent's workspace-trust marker so a freshly-spawned cursor PANE
/// (the interactive TUI) does NOT block on the "Workspace Trust Required" modal. The
/// `--trust` CLI flag can't help here — it errors outside `--print`/headless mode (and
/// we only pass it on the worker leg), so the interactive pane stalls until trust is
/// granted. cursor stores trust as a file `.workspace-trusted` under
/// `${CURSOR_DATA_DIR:-~/.cursor}/projects/<slug>/` and gates on the file's EXISTENCE,
/// so the JSON body is cosmetic. Best-effort + idempotent. Reads `$HOME` but never
/// CHANGES it (the spawn env-HOME invariant). slug rule + path decompiled from the
/// cursor-agent bundle and verified against on-disk markers.
fn preseed_cursor_trust(worktree: &Path) -> std::io::Result<()> {
    let base = match std::env::var_os("CURSOR_DATA_DIR").filter(|s| !s.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(
            std::env::var_os("HOME")
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "HOME unset"))?,
        )
        .join(".cursor"),
    };
    let abs = worktree
        .canonicalize()
        .unwrap_or_else(|_| worktree.to_path_buf());
    let abs_str = abs.to_string_lossy();
    let dir = base.join("projects").join(cursor_trust_slug(&abs_str));
    std::fs::create_dir_all(&dir)?;
    let path_json = abs_str.replace('\\', "\\\\").replace('"', "\\\"");
    let body = format!(
        "{{\"trustedAt\":\"{}\",\"workspacePath\":\"{}\",\"trustMethod\":\"agent-teams-preseed\"}}",
        iso8601_utc_now(),
        path_json,
    );
    std::fs::write(dir.join(".workspace-trusted"), body)
}

/// cursor's project-slug rule (decompiled): every non-alphanumeric char → '-', runs of
/// '-' collapsed to one, leading/trailing '-' trimmed.
fn cursor_trust_slug(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut prev_dash = false;
    for c in path.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Minimal UTC ISO-8601 (second precision) from the wall clock — no chrono dep. The
/// cursor trust marker checks only file EXISTENCE, so this is cosmetic, but we emit a
/// real valid value (Howard Hinnant's civil-from-days).
fn iso8601_utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Serializes the read-modify-write of the SHARED `~/.claude.json` so concurrent claude
/// pane spawns can't corrupt the operator's real config.
static CLAUDE_JSON_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Pure: given the existing `~/.claude.json` text + an absolute project path, return the
/// patched JSON with `projects[path]` carrying the trust/onboarding keys claude gates on.
/// Preserves all other content losslessly (serde round-trip). Errs if the input is not a
/// JSON object, so the caller SKIPS rather than clobbering a malformed/foreign file.
fn claude_trust_patched_json(existing: &str, project_path: &str) -> Result<String, String> {
    let mut root: serde_json::Value =
        serde_json::from_str(existing).map_err(|e| format!("parse: {e}"))?;
    let obj = root.as_object_mut().ok_or("~/.claude.json is not a JSON object")?;
    let projects = obj
        .entry("projects")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()))
        .as_object_mut()
        .ok_or("projects is not an object")?;
    let entry = projects
        .entry(project_path.to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()))
        .as_object_mut()
        .ok_or("project entry is not an object")?;
    entry.insert("hasTrustDialogAccepted".into(), serde_json::Value::Bool(true));
    entry.insert("hasCompletedProjectOnboarding".into(), serde_json::Value::Bool(true));
    let seen_ok = entry
        .get("projectOnboardingSeenCount")
        .and_then(|v| v.as_u64())
        .map_or(false, |n| n >= 1);
    if !seen_ok {
        entry.insert("projectOnboardingSeenCount".into(), serde_json::Value::from(1));
    }
    serde_json::to_string(&root).map_err(|e| format!("serialize: {e}"))
}

/// Pre-seed Claude's per-project trust so a freshly-spawned claude PANE (interactive TUI)
/// doesn't block on the first-launch "Do you trust the files in this folder?" dialog — the
/// pane's cwd is a brand-new per-workspace worktree absent from ~/.claude.json, so the dialog
/// fires and EATS the first dispatched input (a second send works once it's dismissed). claude
/// exposes NO interactive trust-skip flag, so (mirroring [`preseed_cursor_trust`]) we pre-seed
/// the config keys it gates on. Best-effort + idempotent; serialized ([`CLAUDE_JSON_LOCK`]) +
/// atomic (tmp+rename) so a concurrent spawn never corrupts the real config. Reads `$HOME`,
/// never changes it. Skips (Err) if ~/.claude.json is absent/unparseable — never writes a
/// partial config that could shadow the operator's real one.
fn preseed_claude_trust(worktree: &Path) -> std::io::Result<()> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "HOME unset"))?;
    let cfg = PathBuf::from(home).join(".claude.json");
    let abs = worktree
        .canonicalize()
        .unwrap_or_else(|_| worktree.to_path_buf());
    let key = abs.to_string_lossy();

    let _guard = CLAUDE_JSON_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let existing = std::fs::read_to_string(&cfg)?; // absent ⇒ Err ⇒ best-effort skip upstream
    let patched = claude_trust_patched_json(&existing, &key)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = cfg.with_extension("json.agent-teams.tmp");
    std::fs::write(&tmp, patched)?;
    std::fs::rename(&tmp, &cfg)
}

/// codex turn-end wiring. codex's ONLY turn signal is its `notify` hook, so the
/// supervisor overrides it PER-PANE (keeping the user's GLOBAL `notify` — e.g.
/// BridgeSpace — untouched) to point at `codex-notify.sh`, which appends a `notify`
/// event the state-adapter maps to `Done`/`TurnEnd`. (The synthetic `SessionStart` only
/// covers spawn/ready; this covers turn-end.) Returns the `-c notify=[...]` override
/// args; `[]` for non-codex / worker panes. `wsid` + `state_root` ride as args
/// (deterministic — does NOT rely on the notify subprocess inheriting the pane env);
/// codex appends its own JSON payload after these. The value is TOML (codex `-c` parses
/// it; arrays supported, verified against codex-cli 0.139).
fn codex_notify_args(
    harness: Harness,
    is_worker: bool,
    hooks_dir: &Path,
    wsid: &str,
    state_root: &Path,
) -> Vec<String> {
    if is_worker || !matches!(harness, Harness::Codex) {
        return vec![];
    }
    let script = hooks_dir.join("codex-notify.sh");
    // TOML array; `{:?}` double-quotes each element. macOS paths/wsid carry no quotes or
    // backslashes, so Rust debug-quoting is valid TOML — and a space inside a quoted
    // element is fine (codex passes each array element as a separate argv to `bash`).
    let value = format!(
        "notify=[\"bash\", {:?}, {:?}, {:?}]",
        script.to_string_lossy(),
        wsid,
        state_root.to_string_lossy(),
    );
    vec!["-c".to_string(), value]
}

/// opencode turn-end wiring. opencode has no hook config, but it AUTO-LOADS plugins from
/// `~/.config/opencode/plugins/`. Ensure-install `opencode-state-plugin.js` there
/// (idempotent, copy-always so updates land) BEFORE an opencode pane spawns; on
/// `session.idle` it appends a `stop` event the state-adapter maps to Done/TurnEnd.
/// The plugin is GUARDED on `AGENT_TEAMS_PANE_ID` (set on the opencode process env), so
/// it no-ops for the user's own opencode sessions. Best-effort: a failure never fails
/// the spawn. (commandcode has no equivalent hook surface, so it gets no turn-end wiring.)
fn ensure_opencode_plugin(hooks_dir: &Path) -> std::io::Result<()> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no HOME"))?;
    install_opencode_plugin(hooks_dir, &home.join(".config/opencode/plugins"))
}

/// The copy step (split from HOME resolution so it unit-tests without env mutation):
/// stage `opencode-state-plugin.js` from `hooks_dir` into `dest_dir` as the
/// auto-loaded `agent-teams-state.js`. Idempotent (copy-always overwrites).
fn install_opencode_plugin(hooks_dir: &Path, dest_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dest_dir)?;
    std::fs::copy(
        hooks_dir.join("opencode-state-plugin.js"),
        dest_dir.join("agent-teams-state.js"),
    )?;
    Ok(())
}

/// Whether a Bash pane should launch the user's LOGIN shell (rich prompt + rc) vs a bare,
/// deterministic `bash`. ON when `AGENT_TEAMS_SHELL_LOGIN` is set to anything but `"0"`/empty
/// (the Tauri app sets `"1"` at startup); OFF by default so the integration tests keep the bare
/// shell their assertions expect (a login shell re-derives PATH via zsh `path_helper`, which would
/// defeat `spawn_injects_dev_path`).
fn shell_login_enabled() -> bool {
    std::env::var("AGENT_TEAMS_SHELL_LOGIN")
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false)
}

/// The user's interactive login shell for a Bash ("Shell") pane. A GUI-launched app inherits a
/// minimal env, and a hardcoded non-login `bash` never sources `~/.zshrc`/starship → a bare
/// `bash-5.2$` prompt. Resolving `$SHELL` (then launching it `-l`) renders the user's real shell +
/// prompt instead. Resolution: `$SHELL` if set + present; else first existing of `/bin/zsh` →
/// `/bin/bash` → `/bin/sh`; else bare `"bash"` (PATH-resolved). The injected `harness_path` is still
/// set as the child PATH at spawn, so brew/.local binaries resolve even if a profile doesn't.
fn login_shell() -> String {
    if let Ok(sh) = std::env::var("SHELL") {
        if !sh.is_empty() && Path::new(&sh).exists() {
            return sh;
        }
    }
    for cand in ["/bin/zsh", "/bin/bash", "/bin/sh"] {
        if Path::new(cand).exists() {
            return cand.to_string();
        }
    }
    "bash".to_string()
}

impl Supervisor {
    /// Inject hooks (unless Bash test harness), open a PTY, spawn the harness in
    /// the worktree with `AGENT_TEAMS_STATE_DIR` set, and start draining output.
    pub fn spawn(
        spec: &WorkspaceSpec,
        hooks_dir: &Path,
        state_root: &Path,
        sidecar_bin: &Path,
    ) -> std::io::Result<Self> {
        // The team-shared memory key (C7) and per-pane task scope (4c), derived ONCE
        // so the InjectConfig env block and the cmd.env below can never disagree.
        let ws_key = workspace_key(&spec.id).to_string();

        // Per-pane MCP config path for claude (set by the inject block below; None
        // for cursor/bash or if inject fails → mcp_args degrades to no flag, AC-6).
        let mut claude_mcp_cfg: Option<PathBuf> = None;
        if let Some(ih) = spec.harness.inject_harness() {
            let cfg = InjectConfig {
                workspace_id: spec.id.clone(),
                repo_dir: spec.worktree.clone(),
                writer_path: hooks_dir.join("state-writer.sh"),
                templates_dir: hooks_dir.to_path_buf(),
                state_root: state_root.to_path_buf(),
                // Enablement slice (C2/C7/4c): the sidecar reads these from its OWN
                // process env, which the harness sets from the injected mcp.json
                // `env` block (the PROVEN channel — STATE_DIR rides it). pane_id =
                // provenance (Actor::Pane); repo_key = the team-shared memory store;
                // task_scope = the pane's own-task transition scope.
                pane_id: spec.id.clone(),
                repo_key: ws_key.clone(),
                task_scope: spec.id.clone(),
            };
            // Merge the SOURCE repo's per-repo `env` (Bedrock etc.) into a CLAUDE pane's
            // settings.local.json — the hooks template alone would clobber it (see the fn
            // doc). Cursor's template has no {{ENV_BLOCK}} slot → "" is a no-op there.
            let env_block = match ih {
                InjectHarness::Claude => source_repo_claude_env_block(&spec.worktree),
                _ => String::new(),
            };
            inject(&cfg, ih, &env_block)?;
            // Inject the read-only stdio MCP sidecar (16-01 / D56). SEPARATE from
            // hook injection. Claude → staged sibling path (used by --mcp-config);
            // cursor → in-worktree .cursor/mcp.json (+git-excluded) → None. A
            // failure here is best-effort: degrade to "no MCP in the pane" rather
            // than failing the spawn (parity with whisper being optional, AC-6).
            // Phase-16: a delegate WORKER does NOT get the sidecar — worker_args'
            // --allowedTools excludes mcp__agent-teams__* (the worker can't call it),
            // so injecting it would only spawn an unused sidecar process at startup.
            if !spec.is_worker {
                match inject_mcp_config(&cfg, ih, sidecar_bin) {
                    Ok(path) => claude_mcp_cfg = path,
                    Err(e) => eprintln!(
                        "[agent-teams] inject_mcp_config failed (pane will have no MCP): {e}"
                    ),
                }
            }
            // 17-01: a CURSOR pane with a role gets its persona as a project-local
            // Cursor rule file (.cursor/rules/agent-role.mdc) — cursor-agent has NO
            // --append-system-prompt flag, so a written rule is its only persistent
            // steering. Additive sibling to the MCP block above (do NOT fold in).
            // Claude does NOT get a rule file — it gets the --append-system-prompt
            // CLI flag below; bash gets neither. Best-effort: a write failure degrades
            // to "no persona in this cursor pane" rather than failing the spawn.
            // Claude pane: pre-seed per-project trust so the interactive TUI doesn't stall on
            // the first-launch "Do you trust the files in this folder?" dialog (no CLI flag
            // skips it — see preseed_claude_trust). Best-effort, mirrors the cursor pre-seed.
            if matches!(spec.harness, Harness::Claude) {
                if let Err(e) = preseed_claude_trust(&spec.worktree) {
                    eprintln!(
                        "[agent-teams] preseed_claude_trust failed (claude pane may show the trust dialog): {e}"
                    );
                }
            }
            if matches!(spec.harness, Harness::Cursor) {
                // Pre-seed cursor's workspace-trust marker BEFORE the pane spawns, so the
                // interactive TUI doesn't stall on the "Workspace Trust Required" modal
                // (--trust only works in --print/headless mode — see preseed_cursor_trust).
                // Unconditional for cursor (not role-gated). Best-effort like the sibling
                // injects: a failure degrades to "pane may prompt for trust", never a
                // failed spawn.
                if let Err(e) = preseed_cursor_trust(&spec.worktree) {
                    eprintln!(
                        "[agent-teams] preseed_cursor_trust failed (cursor pane may block on the trust modal): {e}"
                    );
                }
                if let Some(role) = spec.role {
                    if let Err(e) = inject_cursor_role(
                        &spec.worktree,
                        hooks_dir,
                        roles::persona(role),
                    ) {
                        eprintln!(
                            "[agent-teams] inject_cursor_role failed (cursor pane will have no role persona): {e}"
                        );
                    }
                }
            }
        }

        // commandcode is state-blind (no InjectHarness, so it skips the block above) but
        // a first-class MCP CLIENT: write its project-local `.mcp.json` at the pane cwd
        // (auto-discovered) so it reads the queue + the gated memory/task tools like
        // cursor/codex (D56/D60). SEPARATE from hook injection (codex proved a state-blind
        // harness still gets MCP). Best-effort — a write failure degrades to "no MCP in
        // the pane", never a failed spawn (parity with the inject block above, AC-6).
        // Gated on `!is_worker` to mirror the inject_mcp_config gate above (PR #137 —
        // autonomous workers skip the sidecar); commandcode panes are never workers
        // today (workers are claude-only), so this is defensive consistency.
        if !spec.is_worker && matches!(spec.harness, Harness::CommandCode) {
            if let Err(e) = inject_commandcode_mcp(
                &spec.worktree,
                hooks_dir,
                sidecar_bin,
                state_root,
                &spec.id,
                &ws_key,
            ) {
                eprintln!(
                    "[agent-teams] inject_commandcode_mcp failed (commandcode pane will have no MCP): {e}"
                );
            }
        }

        // State-blind harnesses (codex/commandcode/opencode) have no native SessionStart
        // hook → they'd produce no events and be invisible to the ranked queue. Write a
        // synthetic ready event at spawn so the adapter sees them (as Working, like
        // claude/cursor's real SessionStart). Skips claude/cursor (they fire their own),
        // Bash (a test harness, not an agent), and workers (human-invisible by design).
        // Best-effort — a write failure never fails the spawn.
        if spec.harness.inject_harness().is_none()
            && !matches!(spec.harness, Harness::Bash)
            && !spec.is_worker
        {
            if let Err(e) =
                write_spawn_ready_event(state_root, &spec.id, spec.harness.descriptor().wire)
            {
                eprintln!(
                    "[agent-teams] write_spawn_ready_event failed (pane may stay state-blind): {e}"
                );
            }
        }

        // opencode turn-end: ensure the auto-loaded plugin is installed BEFORE the
        // opencode process starts (it writes `stop` on session.idle → Done/TurnEnd).
        // Non-worker opencode panes only; best-effort.
        if matches!(spec.harness, Harness::OpenCode) && !spec.is_worker {
            if let Err(e) = ensure_opencode_plugin(hooks_dir) {
                eprintln!(
                    "[agent-teams] ensure_opencode_plugin failed (opencode pane has no turn-end): {e}"
                );
            }
        }

        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 30,
                cols: 100,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(io_err)?;

        // A Bash pane is the user's interactive SHELL, not an agent CLI — so launch their login
        // shell (`$SHELL -l`), like Terminal.app/iTerm2, so the profile + rc render the user's REAL
        // prompt (starship/powerline), aliases, and rc-env. The old bare `bash` (non-login) sourced
        // none of that → the unconfigured `bash-5.2$`. Gated on `AGENT_TEAMS_SHELL_LOGIN` (the app
        // sets it at startup) so direct-`Harness::Bash` integration tests keep a deterministic bare
        // bash (a login zsh re-derives PATH via path_helper, defeating `spawn_injects_dev_path`).
        // Every other harness keeps its exact descriptor command (an agent binary, never a shell).
        let mut cmd = if matches!(spec.harness, Harness::Bash) && shell_login_enabled() {
            let mut c = CommandBuilder::new(login_shell());
            c.arg("-l"); // login → profile + rc (the PTY tty already makes it interactive)
            c
        } else {
            spec.harness.command()
        };
        // create dictates a session id; reopen resumes it (Plan 04-02)
        for arg in session_args(spec.harness, spec.session_id.as_deref(), spec.resume) {
            cmd.arg(arg);
        }
        // per-harness static spawn flags (commandcode --skip-onboarding -t). A pure
        // constant of the variant (descriptor), appended AFTER session_args so the
        // conversation-selection argv is unchanged; [] for every other harness.
        for arg in spec.harness.descriptor().spawn_args {
            cmd.arg(arg);
        }
        // inject the read-only MCP sidecar flags (16-01 / D56): claude additive
        // --mcp-config <abs>, cursor --approve-mcps, bash none. Appended AFTER
        // session_args so the existing conversation-selection argv is unchanged.
        for arg in mcp_args(spec.harness, claude_mcp_cfg.as_deref()) {
            cmd.arg(arg);
        }
        // model-at-spawn: optional per-pane model override (flags mirror the headless
        // worker_spawn arms). [] when unset → account default, argv byte-identical.
        for arg in model_args(spec.harness, spec.model.as_deref()) {
            cmd.arg(arg);
        }
        // inject the per-role persona (17-01) + the P1.8 when-to-delegate nudge for CLAUDE as ONE
        // --append-system-prompt (claude's flag is LAST-WINS — a 2nd flag would silently clobber the
        // 1st, so persona+nudge MUST share a single flag). Appended AFTER session + mcp args (sibling
        // to those builders, never rewriting them). Cursor's persona is a rule file (written above);
        // bash/codex/commandcode are no-ops → []. The nudge is for non-worker panes only.
        for arg in append_system_prompt_args(
            matches!(spec.harness, Harness::Claude),
            spec.role,
            spec.is_worker,
        ) {
            cmd.arg(arg);
        }
        // Phase-16: an UNATTENDED worker gets restrictive permission flags so it never
        // hits an approval prompt no human will answer. Composed LAST (the variadic
        // --allowedTools runs to the end of argv); a no-op (`[]`) for human panes.
        // PTY workers are never flywheel write-mode (write-mode is the headless flywheel path
        // in spawn_headless_worker); report-only allowlist here.
        for arg in worker_args(spec.harness, spec.is_worker, false, &spec.extra_dirs) {
            cmd.arg(arg);
        }
        // codex turn-end: per-pane `-c notify=...` override → codex-notify.sh appends a
        // `notify` event (→ Done/TurnEnd). `[]` for non-codex / worker panes; the user's
        // global notify is untouched.
        for arg in codex_notify_args(spec.harness, spec.is_worker, hooks_dir, &spec.id, state_root) {
            cmd.arg(arg);
        }
        cmd.cwd(&spec.worktree);
        cmd.env("AGENT_TEAMS_STATE_DIR", state_root);
        // Pane provenance (threat-model C2/C7): the sidecar's memory/task WRITE tools
        // stamp Actor::Pane from this — server-set here at spawn, NEVER an agent-supplied
        // arg. Without it every agent write attributes to the "unknown" sentinel, hollowing
        // the audit floor. It is an advisory HINT (a pane could re-export it), not auth.
        cmd.env("AGENT_TEAMS_PANE_ID", &spec.id);
        // Enablement slice (C7 / 4c): the team-shared memory repo-key + the per-pane
        // task scope. Belt-and-suspenders alongside the injected mcp.json `env` block
        // (the sidecar's authoritative channel) — set here too so an inheriting child
        // sees them and the two never diverge (ws_key is computed once above).
        cmd.env("AGENT_TEAMS_MEMORY_REPO_KEY", &ws_key);
        cmd.env("AGENT_TEAMS_TASK_SCOPE", &spec.id);
        // a real terminal type so the harness TUIs (claude/cursor) paint
        cmd.env("TERM", "xterm-256color");
        // GUI launch loses the shell PATH → inject one so claude/cursor resolve
        cmd.env("PATH", harness_path());

        let child = pair.slave.spawn_command(cmd).map_err(io_err)?;
        drop(pair.slave); // let EOF propagate when the child exits

        let mut reader = pair.master.try_clone_reader().map_err(io_err)?;
        let writer = pair.master.take_writer().map_err(io_err)?;

        let output = Arc::new(Mutex::new(PaneBuffer::new(RETAIN_CAP)));
        let sink = output.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut o) = sink.lock() {
                            o.push(&buf[..n]);
                        }
                    }
                }
            }
        });

        Ok(Supervisor {
            id: spec.id.clone(),
            harness: spec.harness,
            // 17-01: capture the role (Copy) so orchestrate can read it per live pane.
            role: spec.role,
            // Phase-16: carried from the spec at construction (B5). worker_args above
            // already keyed the permission flags off spec.is_worker.
            is_worker: spec.is_worker,
            model: spec.model.clone(),
            master: pair.master,
            child,
            writer,
            output,
        })
    }

    /// Send input to the PTY (what the user types into the session).
    pub fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(data)?;
        self.writer.flush()
    }

    /// Resize the PTY to match the UI terminal (sends SIGWINCH → the harness
    /// TUI repaints at the new size). Call whenever xterm fits/resizes.
    pub fn resize(&self, rows: u16, cols: u16) {
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    /// All RETAINED output (lossy UTF-8) — bounded by [`RETAIN_CAP`], so output older
    /// than the window is gone. 08-T4: the read goes through the bounded
    /// [`ByteRing::recent`](agent_teams_ringbuf::ByteRing::recent) substrate
    /// ([`PaneBuffer::recent_ring`]) — the "recent scrollback" a daemon-side cold
    /// re-attach repaints from. The GUI's steady-state reads stay on the exact
    /// delta byte-cursor via [`Self::output_handle`] + [`PaneBuffer::delta`]; this
    /// whole-window snapshot is for the daemon's `handle_read_output` + this crate's
    /// own PTY tests / probe example.
    pub fn snapshot(&self) -> String {
        self.output
            .lock()
            .map(|o| String::from_utf8_lossy(&o.recent_ring().recent()).to_string())
            .unwrap_or_default()
    }

    /// Cheap clone of the pane's output buffer handle, so the app layer can read
    /// OUTSIDE its registry lock (perf-2026-06-10 A2 lock-shedding): O(1) under the
    /// map lock, then lock only THIS pane's buffer for the µs-scale delta copy —
    /// typing (`send_input` → the same registry mutex) never queues behind a read.
    pub fn output_handle(&self) -> Arc<Mutex<PaneBuffer>> {
        self.output.clone()
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

/// Reset a (reused) worktree's branch back to `target` and remove untracked files,
/// so a Bridge pane never starts on a STALE base (07-03 / D41, RC-2). DESTRUCTIVE:
/// `git reset --hard` + `git clean -fd` discard any uncommitted prior-run work in
/// the worktree. The caller MUST gate this on an explicit opt-in — never the normal
/// reopen path, which keeps uncommitted files (D19). The worktree's PATH, id, and
/// branch are UNCHANGED (so cursor `md5(cwd)` + claude resume keys still resolve —
/// Approach A: freshen the base in place, no identity churn).
///
/// `target` is pinned to a SHA first (a concurrent `main` move can't shift it
/// mid-reset). No-op (Ok) when the worktree is already at that SHA — so calling it
/// on a freshly-created worktree (already at `main`) does nothing destructive.
pub fn freshen_worktree(wt: &Worktree, target: &str) -> std::io::Result<()> {
    // pin target → SHA
    let sha_out = git_out(&wt.root, &["rev-parse", "--verify", target])?;
    if !sha_out.status.success() {
        return Err(io_err(format!(
            "freshen: cannot resolve '{target}': {}",
            String::from_utf8_lossy(&sha_out.stderr)
        )));
    }
    let sha = String::from_utf8_lossy(&sha_out.stdout).trim().to_string();

    // already fresh? (a just-created worktree is at main) → no destructive op (AC-3).
    // HEAD == sha is NOT sufficient: a reused worktree can sit AT the target SHA yet
    // be DIRTY (uncommitted tracked edits + untracked files, never committed → HEAD
    // never moved off the base). The contract is to discard exactly that prior-run
    // state, so only short-circuit when `git status --porcelain` is also empty;
    // otherwise fall through to the destructive reset + clean below.
    let head_out = git_out(&wt.root, &["rev-parse", "HEAD"])?;
    let head = String::from_utf8_lossy(&head_out.stdout).trim().to_string();
    if head_out.status.success() && head == sha {
        let status = git_out(&wt.root, &["status", "--porcelain"])?;
        if status.status.success() && status.stdout.is_empty() {
            return Ok(());
        }
    }

    // discard ALL prior-run state: branch → pinned base, then remove untracked
    let reset = git_out(&wt.root, &["reset", "--hard", &sha])?;
    if !reset.status.success() {
        return Err(io_err(format!(
            "freshen: reset --hard failed: {}",
            String::from_utf8_lossy(&reset.stderr)
        )));
    }
    let clean = git_out(&wt.root, &["clean", "-fd"])?;
    if !clean.status.success() {
        return Err(io_err(format!(
            "freshen: clean -fd failed: {}",
            String::from_utf8_lossy(&clean.stderr)
        )));
    }
    // keep a sparse worktree sparse (reset honors the cone, but reapply is the guard)
    if let Ok(list) = git_out(&wt.root, &["sparse-checkout", "list"]) {
        if list.status.success() && !list.stdout.is_empty() {
            let _ = git_out(&wt.root, &["sparse-checkout", "reapply"]);
        }
    }
    Ok(())
}

fn io_err<E: std::fmt::Display>(e: E) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // ───────────── PaneBuffer (perf-2026-06-10 A: bounded buffer + delta) ─────────────
    // Tiny caps so the compaction hysteresis (compact when len > cap + cap/2,
    // drain back to cap) is exercised without MiB-scale fixtures.

    /// Plain appends below the hysteresis threshold never move `base`; crossing it
    /// drains the front back to `cap` and advances `base` by exactly the cut.
    #[test]
    fn pane_buffer_append_then_compaction_advances_base() {
        let mut b = PaneBuffer::new(8); // compact when len > 12 → retain 8
        b.push(b"abcdefgh");
        assert_eq!((b.base(), b.end()), (0, 8));
        b.push(b"ijkl"); // len 12 — AT the threshold, not over → no compaction
        assert_eq!((b.base(), b.end()), (0, 12));
        b.push(b"m"); // len 13 > 12 → cut 5, retain "fghijklm"
        assert_eq!((b.base(), b.end()), (5, 13));
        assert_eq!(b.retained(), b"fghijklm");
    }

    // Dogfood fix: a state-blind harness (codex/commandcode/opencode) gets a SYNTHETIC
    // SessionStart at spawn so the adapter isn't blind to it. Assert the helper writes
    // the exact JSONL shape `state-writer.sh` produces, under <root>/<wsid>/events.jsonl,
    // and APPENDS (never clobbers) on a repeat call.
    #[test]
    fn write_spawn_ready_event_appends_sessionstart_line() {
        let root = std::env::temp_dir().join(format!(
            "at-ready-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        write_spawn_ready_event(&root, "ws9-p1", "codex").expect("write ready event");

        let log = root.join("ws9-p1/events.jsonl");
        let body = std::fs::read_to_string(&log).expect("events.jsonl written");
        assert_eq!(body.lines().count(), 1, "exactly one synthetic event: {body:?}");
        let l = body.lines().next().unwrap();
        assert!(l.contains(r#""harness":"codex""#), "harness wire: {l}");
        assert!(l.contains(r#""event":"SessionStart""#), "event: {l}");
        assert!(l.contains(r#""workspace_id":"ws9-p1""#), "wsid: {l}");
        assert!(l.contains(r#""decision":"na""#), "decision: {l}");

        // a second call APPENDS (does not clobber) — same contract as the shell writer
        write_spawn_ready_event(&root, "ws9-p1", "codex").expect("append again");
        let body2 = std::fs::read_to_string(&log).unwrap();
        assert_eq!(body2.lines().count(), 2, "second call appends");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cursor_trust_slug_matches_cursor_rule() {
        // every non-alphanumeric → '-', runs collapsed, ends trimmed (verified vs the
        // decompiled cursor-agent rule + on-disk markers).
        assert_eq!(
            cursor_trust_slug("/Users/jeffrymilan/Memory"),
            "Users-jeffrymilan-Memory"
        );
        assert_eq!(
            cursor_trust_slug(
                "/Users/jeffrymilan/Personal/agent-teams/.agent-teams-worktrees/ws28901x0-p5"
            ),
            "Users-jeffrymilan-Personal-agent-teams-agent-teams-worktrees-ws28901x0-p5"
        );
        // leading/trailing separators trimmed; dots + repeated separators collapse to one
        assert_eq!(cursor_trust_slug("/a//b.c/"), "a-b-c");
    }

    #[test]
    fn iso8601_utc_now_is_well_formed() {
        let s = iso8601_utc_now();
        assert_eq!(s.len(), 20, "YYYY-MM-DDTHH:MM:SSZ: {s}");
        assert!(s.ends_with('Z'), "trailing Z: {s}");
        assert_eq!(s.as_bytes()[10], b'T', "date/time separator: {s}");
        assert!(&s[0..4] >= "2020", "year sane: {s}");
    }

    #[test]
    fn claude_trust_patch_sets_keys_and_preserves_existing() {
        // a real config has auth + other projects — all must survive the patch.
        let existing = r#"{"oauthAccount":{"token":"SECRET"},"projects":{"/old":{"hasTrustDialogAccepted":true}}}"#;
        let v: serde_json::Value =
            serde_json::from_str(&claude_trust_patched_json(existing, "/new/worktree").unwrap()).unwrap();
        assert_eq!(v["oauthAccount"]["token"], "SECRET"); // preserved
        assert_eq!(v["projects"]["/old"]["hasTrustDialogAccepted"], true); // preserved
        assert_eq!(v["projects"]["/new/worktree"]["hasTrustDialogAccepted"], true);
        assert_eq!(v["projects"]["/new/worktree"]["hasCompletedProjectOnboarding"], true);
        assert_eq!(v["projects"]["/new/worktree"]["projectOnboardingSeenCount"], 1);
    }

    #[test]
    fn claude_trust_patch_creates_projects_map_and_keeps_higher_seen_count() {
        // no projects map → created
        let v: serde_json::Value = serde_json::from_str(&claude_trust_patched_json("{}", "/w").unwrap()).unwrap();
        assert_eq!(v["projects"]["/w"]["hasTrustDialogAccepted"], true);
        // a pre-existing higher seen count is NOT clobbered down to 1
        let pre = serde_json::json!({"projects":{"/w":{"projectOnboardingSeenCount":5}}}).to_string();
        let v2: serde_json::Value = serde_json::from_str(&claude_trust_patched_json(&pre, "/w").unwrap()).unwrap();
        assert_eq!(v2["projects"]["/w"]["projectOnboardingSeenCount"], 5);
        assert_eq!(v2["projects"]["/w"]["hasTrustDialogAccepted"], true);
    }

    #[test]
    fn claude_trust_patch_rejects_non_object() {
        // never clobber a malformed/foreign ~/.claude.json — skip (Err) instead.
        assert!(claude_trust_patched_json("[1,2,3]", "/w").is_err());
        assert!(claude_trust_patched_json("not json", "/w").is_err());
    }

    // codex turn-end: the `-c notify=[...]` override is emitted ONLY for a codex human
    // pane, carries the script + wsid + (spaced) state dir, and is empty for non-codex
    // and for codex WORKERS (human-invisible) — so the user's global notify is untouched.
    #[test]
    fn codex_notify_args_overrides_only_codex_human_panes() {
        let hooks = std::path::Path::new("/abs/hooks");
        let state = std::path::Path::new("/Users/x/Application Support/agent-teams");

        let a = codex_notify_args(Harness::Codex, false, hooks, "ws7-p1", state);
        assert_eq!(a.len(), 2, "two args: -c <value>");
        assert_eq!(a[0], "-c");
        assert!(a[1].starts_with("notify=["), "TOML notify array: {}", a[1]);
        assert!(a[1].contains("/abs/hooks/codex-notify.sh"), "script path: {}", a[1]);
        assert!(a[1].contains("ws7-p1"), "wsid: {}", a[1]);
        assert!(
            a[1].contains("Application Support/agent-teams"),
            "state dir (spaced path preserved): {}",
            a[1]
        );

        // non-codex panes + codex workers → no override (global notify untouched)
        assert!(codex_notify_args(Harness::Claude, false, hooks, "ws7-p0", state).is_empty());
        assert!(codex_notify_args(Harness::CommandCode, false, hooks, "ws7-p3", state).is_empty());
        assert!(codex_notify_args(Harness::Codex, true, hooks, "ws7-w1", state).is_empty());
    }

    // opencode turn-end: the plugin stages into the (auto-load) dest dir as
    // agent-teams-state.js, idempotently (copy-always overwrites on a repeat call).
    #[test]
    fn install_opencode_plugin_stages_into_dest() {
        let root = std::env::temp_dir().join(format!(
            "at-ocplugin-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let hooks = root.join("hooks");
        let dest = root.join("plugins");
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::write(hooks.join("opencode-state-plugin.js"), "// plugin v1\n").unwrap();

        install_opencode_plugin(&hooks, &dest).expect("install");
        let out = dest.join("agent-teams-state.js");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "// plugin v1\n");

        // copy-always: a changed source overwrites on the next call (idempotent install)
        std::fs::write(hooks.join("opencode-state-plugin.js"), "// plugin v2\n").unwrap();
        install_opencode_plugin(&hooks, &dest).expect("install again");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "// plugin v2\n");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// `end()` always equals the TOTAL bytes ever pushed, across many compactions —
    /// the absolute-offset invariant the delta protocol depends on.
    #[test]
    fn pane_buffer_end_is_total_pushed_across_compactions() {
        let mut b = PaneBuffer::new(8);
        let mut total = 0u64;
        for i in 0..100u8 {
            let chunk = vec![b'a' + (i % 26); 7];
            b.push(&chunk);
            total += 7;
            assert_eq!(b.end(), total, "end() drifted at push {i}");
            assert!(b.retained().len() <= 12, "len exceeded cap+slack at push {i}");
            assert_eq!(b.base() + b.retained().len() as u64, b.end());
        }
    }

    /// Delta clamp matrix (CONTRACT seam 1): since < base → whole window from base;
    /// in-window → exact range; since == end → empty; since > end → whole window.
    #[test]
    fn pane_buffer_delta_clamp_matrix() {
        let mut b = PaneBuffer::new(8);
        b.push(b"abcdefghijklm"); // compacts → base 5, retained "fghijklm", end 13
        assert_eq!((b.base(), b.end()), (5, 13));
        // since < base → evicted under the caller → full retained window
        assert_eq!(b.delta(0), (5, b"fghijklm".to_vec()));
        // in-window → exact [since..end)
        assert_eq!(b.delta(9), (9, b"jklm".to_vec()));
        // since == end → in-window, empty (steady-state idle poll)
        assert_eq!(b.delta(13), (13, Vec::new()));
        // since > end → stale cursor (respawn/reload desync) → full window replay
        assert_eq!(b.delta(99), (5, b"fghijklm".to_vec()));
    }

    /// 08-T4: the `ByteRing::recent` snapshot substrate behind `Supervisor::snapshot`.
    /// `recent_ring()` mirrors the retained window into a bounded ring whose capacity is
    /// exactly the retained length, so `ring.recent()` byte-for-byte equals `retained()`
    /// at the snapshot boundaries: empty buffer, under-cap (no eviction), and after a
    /// compaction has dropped the front (recent reflects the TAIL, not the lost history).
    #[test]
    fn pane_buffer_recent_ring_matches_retained_at_boundaries() {
        // empty buffer → empty ring (with_capacity(0) retains nothing)
        let b = PaneBuffer::new(8);
        assert_eq!(b.recent_ring().recent(), b.retained());
        assert!(b.recent_ring().recent().is_empty());

        // under cap → ring holds the whole window, recent() == retained()
        let mut b = PaneBuffer::new(8);
        b.push(b"abcdef"); // 6 < threshold → no compaction
        let ring = b.recent_ring();
        assert_eq!(ring.capacity(), b.retained().len(), "cap == retained len");
        assert_eq!(ring.recent(), b.retained());
        assert_eq!(ring.recent(), b"abcdef");

        // in the HYSTERESIS window → buf.len() > cap but <= cap + cap/2, so compaction
        // has NOT yet fired and the whole over-cap window is still retained. recent_ring()
        // builds a ByteRing::with_capacity(buf.len()) and the push hits the
        // `bytes.len() >= cap` branch (clear + extend the whole tail). recent() must STILL
        // equal the full retained window — the snapshot is never lossy inside this window.
        let mut b = PaneBuffer::new(8);
        b.push(b"abcdefghij"); // 10 bytes: > cap(8) but <= 12 → no compaction
        assert_eq!(b.retained(), b"abcdefghij", "no compaction inside the hysteresis window");
        let ring = b.recent_ring();
        assert_eq!(ring.recent(), b"abcdefghij");
        assert_eq!(ring.recent(), b.retained());

        // after a compaction dropped the front → recent() is the retained TAIL only
        let mut b = PaneBuffer::new(8);
        b.push(b"abcdefghijklm"); // compacts → retained "fghijklm" (base 5)
        assert_eq!(b.retained(), b"fghijklm");
        let ring = b.recent_ring();
        assert_eq!(ring.recent(), b"fghijklm", "recent reflects the bounded tail");
        assert_eq!(ring.len(), 8);
        // and that is exactly what snapshot() reads (lossy UTF-8 of the recent window)
        assert_eq!(
            String::from_utf8_lossy(&ring.recent()).to_string(),
            "fghijklm"
        );
    }

    /// 08-T4: drive the EXACT `Supervisor::snapshot` read chain — lock the
    /// `Arc<Mutex<PaneBuffer>>`, go through `recent_ring().recent()`, lossy-decode —
    /// without a PTY. `Supervisor::snapshot` owns nothing but `self.output` for this
    /// read, so replicating the expression over a hand-built buffer proves the new
    /// ByteRing route end-to-end (the live-PTY pty.rs tests only cover it incidentally).
    #[test]
    fn snapshot_read_chain_through_mutex_matches_recent_ring() {
        let output = Arc::new(Mutex::new(PaneBuffer::new(8)));
        output.lock().unwrap().push(b"abcdefghijklm"); // compacts → tail "fghijklm"

        // the exact body of Supervisor::snapshot()
        let snap = output
            .lock()
            .map(|o| String::from_utf8_lossy(&o.recent_ring().recent()).to_string())
            .unwrap_or_default();
        assert_eq!(snap, "fghijklm");

        // empty buffer → empty snapshot (the cold-reattach-before-output case)
        let empty = Arc::new(Mutex::new(PaneBuffer::new(8)));
        let snap = empty
            .lock()
            .map(|o| String::from_utf8_lossy(&o.recent_ring().recent()).to_string())
            .unwrap_or_default();
        assert_eq!(snap, "");

        // a poisoned lock is recovered to the empty default (matches snapshot's
        // .unwrap_or_default()), never a panic.
        let poisoned = Arc::new(Mutex::new(PaneBuffer::new(8)));
        poisoned.lock().unwrap().push(b"xyz");
        let p2 = poisoned.clone();
        let _ = std::thread::spawn(move || {
            let _g = p2.lock().unwrap();
            panic!("poison it");
        })
        .join();
        let snap = poisoned
            .lock()
            .map(|o| String::from_utf8_lossy(&o.recent_ring().recent()).to_string())
            .unwrap_or_default();
        assert_eq!(snap, "", "poisoned lock → default empty (snapshot never panics)");
    }

    /// The compaction cut never lands mid-codepoint: it advances over UTF-8
    /// continuation bytes so the retained window starts on a char boundary.
    #[test]
    fn pane_buffer_compaction_cut_advances_to_char_boundary() {
        let mut b = PaneBuffer::new(8);
        // 10 ASCII + "€€€" (3×3 bytes) = 19 > 12 → natural cut 11 = mid-first-€;
        // the boundary walk advances it to the second € (offset 13).
        b.push(b"aaaaaaaaaa");
        b.push("€€€".as_bytes());
        assert_eq!(b.base(), 13, "cut must skip the 2 continuation bytes");
        assert_eq!(b.retained(), "€€".as_bytes());
        assert!(std::str::from_utf8(b.retained()).is_ok());
        assert_eq!(b.end(), 19);
    }

    /// `workspace_key` strips the `-p<N>` pane suffix to the team-shared key (C7),
    /// and falls back safely when there is no digit-suffixed `-p` segment.
    #[test]
    fn workspace_key_strips_pane_suffix() {
        // canonical pane id → workspace prefix (shared by every pane of the team)
        assert_eq!(workspace_key("ws28901x0-p3"), "ws28901x0");
        assert_eq!(workspace_key("ws96745x1-p0"), "ws96745x1");
        assert_eq!(workspace_key("ws89069x2-p12"), "ws89069x2");
        // a workspace id with a hyphen-p in its NAME → only the trailing pane suffix
        // is stripped (rsplit takes the LAST "-p"; the digit filter guards the rest).
        assert_eq!(workspace_key("my-project-p1-p0"), "my-project-p1");
        assert_eq!(workspace_key("my-project"), "my-project"); // "-project" not digits
        // no pane suffix → whole id (degrades to per-pane, never wrong)
        assert_eq!(workspace_key("ws28901x0"), "ws28901x0");
        assert_eq!(workspace_key("plain"), "plain");
        // `-p` with a non-numeric tail is not a pane suffix
        assert_eq!(workspace_key("ws-prod"), "ws-prod");
        assert_eq!(workspace_key("ws-p"), "ws-p"); // empty numeric tail
    }

    /// model_args mirrors the live-verified worker_spawn flags per harness; None/empty
    /// → [] so an unset model leaves the spawn argv byte-identical (back-compat).
    #[test]
    fn model_args_per_harness_flags() {
        assert_eq!(model_args(Harness::Claude, Some("claude-opus-4-8")), vec!["--model", "claude-opus-4-8"]);
        assert_eq!(model_args(Harness::Cursor, Some("gpt-5.4")), vec!["--model", "gpt-5.4"]);
        assert_eq!(model_args(Harness::Codex, Some("gpt-5.4-mini")), vec!["-m", "gpt-5.4-mini"]);
        assert_eq!(model_args(Harness::CommandCode, Some("k3.5")), vec!["-m", "k3.5"]);
        assert_eq!(model_args(Harness::OpenCode, Some("openai/gpt-5.4-mini")), vec!["-m", "openai/gpt-5.4-mini"]);
        assert_eq!(model_args(Harness::Bash, Some("anything")), Vec::<String>::new());
        for h in Harness::all() {
            assert_eq!(model_args(h, None), Vec::<String>::new(), "{h:?} None → []");
            assert_eq!(model_args(h, Some("")), Vec::<String>::new(), "{h:?} empty → []");
        }
    }

    #[test]
    fn session_args_claude_create_dictates_id() {
        assert_eq!(
            session_args(Harness::Claude, Some("abc"), false),
            vec!["--session-id", "abc"]
        );
        // no id tracked on create → let claude pick its own
        assert!(session_args(Harness::Claude, None, false).is_empty());
    }

    #[test]
    fn session_args_claude_reopen_resumes_id() {
        assert_eq!(
            session_args(Harness::Claude, Some("abc"), true),
            vec!["--resume", "abc"]
        );
        // reopen without a tracked id → continue most-recent-in-cwd
        assert_eq!(session_args(Harness::Claude, None, true), vec!["--continue"]);
    }

    #[test]
    fn session_args_cursor_create_none_reopen_continue() {
        assert!(session_args(Harness::Cursor, Some("abc"), false).is_empty());
        // cursor has no settable id; an id is ignored even on reopen
        assert_eq!(session_args(Harness::Cursor, Some("abc"), true), vec!["--continue"]);
        assert_eq!(session_args(Harness::Cursor, None, true), vec!["--continue"]);
    }

    #[test]
    fn session_args_bash_never() {
        assert!(session_args(Harness::Bash, Some("abc"), false).is_empty());
        assert!(session_args(Harness::Bash, Some("abc"), true).is_empty());
    }

    #[test]
    fn session_args_codex_never() {
        // codex spawns bare (no settable id, no resume flag wired) on both create + reopen.
        assert!(session_args(Harness::Codex, Some("abc"), false).is_empty());
        assert!(session_args(Harness::Codex, Some("abc"), true).is_empty());
        assert!(session_args(Harness::Codex, None, true).is_empty());
    }

    #[test]
    fn session_args_commandcode_never() {
        // commandcode resume is deferred → no session/resume args (like codex). Its
        // startup-suppression flags live in descriptor().spawn_args, NOT here.
        assert!(session_args(Harness::CommandCode, Some("abc"), false).is_empty());
        assert!(session_args(Harness::CommandCode, Some("abc"), true).is_empty());
        assert!(session_args(Harness::CommandCode, None, true).is_empty());
    }

    #[test]
    fn commandcode_descriptor_spawn_args_suppress_startup() {
        // the ONE thing that distinguishes commandcode from codex: static spawn flags.
        let cc = Harness::CommandCode.descriptor();
        assert_eq!(cc.command, "commandcode");
        assert_eq!(cc.wire, "commandcode");
        assert!(cc.inject.is_none(), "commandcode is state-blind (no hook injection)");
        assert_eq!(cc.spawn_args, &["--skip-onboarding", "-t"]);
        // every OTHER harness has no static spawn args (so the spawn loop is a no-op).
        for h in [Harness::Claude, Harness::Cursor, Harness::Bash, Harness::Codex] {
            assert!(h.descriptor().spawn_args.is_empty(), "{h:?} has no spawn_args");
        }
    }

    #[test]
    fn harness_catalog_includes_codex_and_is_internally_consistent() {
        let all = Harness::all();
        assert_eq!(all.len(), 6, "Claude, Cursor, Bash, Codex, CommandCode, OpenCode");
        assert!(all.contains(&Harness::Codex));
        assert!(all.contains(&Harness::CommandCode));
        assert!(all.contains(&Harness::OpenCode));
        let oc = Harness::OpenCode.descriptor();
        assert_eq!(oc.command, "opencode");
        assert_eq!(oc.wire, "opencode");
        assert!(oc.inject.is_none(), "opencode is state-blind today (no hook injection)");
        // every descriptor is complete, wires are unique, and each round-trips through
        // the wire id (the table-driven parse_harness keys on exactly this).
        let mut wires: Vec<&str> = all.iter().map(|h| h.descriptor().wire).collect();
        let n = wires.len();
        wires.sort_unstable();
        wires.dedup();
        assert_eq!(wires.len(), n, "harness wire ids are unique");
        let codex = Harness::Codex.descriptor();
        assert_eq!(codex.command, "codex");
        assert_eq!(codex.wire, "codex");
        assert!(codex.inject.is_none(), "codex is state-blind today (no hook injection)");
    }

    // 16-01 / D56: mcp_args mirrors session_args (pure, per-harness). Claude with a
    // resolved config → --mcp-config + --strict (06-06: only agent-teams, suppress the
    // setup-issues banner that hangs the pane); cursor → --approve-mcps; bash → none;
    // claude with None (resolution/inject failed) → none (degrade, AC-6).
    #[test]
    fn mcp_args_claude_strict_mcp_config() {
        let p = PathBuf::from("/staged/ws1-claude-mcp.json");
        assert_eq!(
            mcp_args(Harness::Claude, Some(&p)),
            vec!["--mcp-config", "/staged/ws1-claude-mcp.json", "--strict-mcp-config"]
        );
        // 06-06: strict IS present — claude loads only the agent-teams sidecar, so the
        // operator's user-scoped servers can't raise the "N setup issues: MCP" banner that
        // eats the first dispatched input.
        assert!(mcp_args(Harness::Claude, Some(&p))
            .iter()
            .any(|a| a == "--strict-mcp-config"));
    }

    #[test]
    fn mcp_args_claude_none_degrades_to_empty() {
        // resolution/inject failed → no flag, never a broken spawn (AC-6).
        assert!(mcp_args(Harness::Claude, None).is_empty());
    }

    #[test]
    fn mcp_args_cursor_approve_mcps() {
        // cursor discovers .cursor/mcp.json by path; the flag auto-approves it.
        assert_eq!(mcp_args(Harness::Cursor, None), vec!["--approve-mcps"]);
        // a claude cfg path is irrelevant to cursor (it ignores it).
        let p = PathBuf::from("/staged/x.json");
        assert_eq!(mcp_args(Harness::Cursor, Some(&p)), vec!["--approve-mcps"]);
    }

    #[test]
    fn mcp_args_bash_never() {
        assert!(mcp_args(Harness::Bash, None).is_empty());
        let p = PathBuf::from("/staged/x.json");
        assert!(mcp_args(Harness::Bash, Some(&p)).is_empty());
    }

    #[test]
    fn mcp_args_codex_never() {
        // codex consumes MCP via its own ~/.codex config, not a spawn-time CLI flag.
        assert!(mcp_args(Harness::Codex, None).is_empty());
        let p = PathBuf::from("/staged/x.json");
        assert!(mcp_args(Harness::Codex, Some(&p)).is_empty());
    }

    #[test]
    fn mcp_args_commandcode_never() {
        // commandcode consumes MCP via its own config, not a spawn-time CLI flag.
        assert!(mcp_args(Harness::CommandCode, None).is_empty());
        let p = PathBuf::from("/staged/x.json");
        assert!(mcp_args(Harness::CommandCode, Some(&p)).is_empty());
    }

    #[test]
    fn worker_args_only_for_claude_workers_and_carries_the_no_stall_contract() {
        // Human panes (is_worker=false) stay interactive — NO permission flags, any harness.
        assert!(worker_args(Harness::Claude, false, false, &[]).is_empty());
        assert!(worker_args(Harness::Cursor, false, false, &[]).is_empty());
        // A non-claude worker gets nothing (the flags are claude-specific; MVP spawns claude).
        assert!(worker_args(Harness::Bash, true, false, &[]).is_empty());
        assert!(worker_args(Harness::Codex, true, false, &[]).is_empty());

        let dir = PathBuf::from("/repo/bridge/delegate-1");
        let a = worker_args(Harness::Claude, true, false, std::slice::from_ref(&dir));
        let joined = a.join(" ");
        // dontAsk is load-bearing: it AUTO-DENIES (no prompt) non-allowlisted tools, so an
        // unattended worker fails fast instead of hanging — default/acceptEdits would prompt.
        assert!(a.windows(2).any(|w| w[0] == "--permission-mode" && w[1] == "dontAsk"),
            "worker must run --permission-mode dontAsk, got: {joined}");
        // Write is the catastrophic-if-missing tool (no Write ⇒ no report ⇒ guaranteed timeout).
        assert!(a.iter().any(|s| s == "Write"), "allow set MUST include Write");
        assert!(a.iter().any(|s| s == "Read") && a.iter().any(|s| s == "Edit"));
        // read-only git for the report's BASE/CHANGED sections; cargo for VERIFIED.
        assert!(a.iter().any(|s| s == "Bash(git diff:*)") && a.iter().any(|s| s == "Bash(cargo test:*)"));
        // git push is explicitly denied (deny > allow, fail-fast).
        assert!(a.windows(2).any(|w| w[0] == "--disallowedTools" && w[1] == "Bash(git push:*)"));
        // the report dir (sibling of the worktree) is granted as a writable scope.
        assert!(a.windows(2).any(|w| w[0] == "--add-dir" && w[1] == "/repo/bridge/delegate-1"),
            "worker must --add-dir the report dir, got: {joined}");
        // --allowedTools is LAST (variadic to end-of-argv) — nothing may follow it.
        let allow_pos = a.iter().position(|s| s == "--allowedTools").unwrap();
        assert!(a[allow_pos + 1..].iter().all(|s| !s.starts_with("--")),
            "no flag may follow the variadic --allowedTools");
        // report-only (write_mode=false) must NOT grant add/commit — a worker that can't change
        // the repo is the report-only default; write is the deliberate Phase-2 escalation.
        assert!(!a.iter().any(|s| s == "Bash(git add:*)" || s == "Bash(git commit:*)"),
            "report-only worker must NOT be able to git add/commit");
    }

    // Flywheel write-mode (Phase 2): the ONLY delta vs report-only is +git add +git commit, so the
    // worker can commit its fix on its branch for the controller to fold. git push STAYS denied
    // (local-only escalation); --allowedTools stays variadic-last. Pure → unit-pinned.
    #[test]
    fn worker_args_write_mode_adds_local_commit_but_never_push() {
        let dir = PathBuf::from("/repo/bridge/flywheel-1");
        let w = worker_args(Harness::Claude, true, true, std::slice::from_ref(&dir));
        // the write-mode escalation: add + commit are now allowed.
        assert!(w.iter().any(|s| s == "Bash(git add:*)"), "write-mode must allow git add");
        assert!(w.iter().any(|s| s == "Bash(git commit:*)"), "write-mode must allow git commit");
        // push is STILL denied — a worker can never publish; the PR is the controller's action.
        assert!(w.windows(2).any(|p| p[0] == "--disallowedTools" && p[1] == "Bash(git push:*)"),
            "write-mode must STILL deny git push");
        let allow_pos = w.iter().position(|s| s == "--allowedTools").unwrap();
        assert!(!w[allow_pos..].iter().any(|s| s.contains("git push")),
            "git push must never be in the allow set");
        // --allowedTools stays LAST (no flag after the added tools).
        assert!(w[allow_pos + 1..].iter().all(|s| !s.starts_with("--")),
            "no flag may follow --allowedTools even in write-mode");
        // a non-worker is still empty regardless of write_mode.
        assert!(worker_args(Harness::Claude, false, true, &[]).is_empty());
    }

    #[test]
    fn worker_spawn_claude_no_model_is_byte_identical_to_the_pre_reroute_argv() {
        // REGRESSION GUARD: claude was rerouted from a hardcoded `Command::new("claude")` + inline
        // args to worker_spawn. With NO model picked, the spawned argv MUST be byte-identical to the
        // path that shipped + worked before — else claude flywheel silently breaks. Reconstruct the
        // old hardcoded argv and assert equality for both report-only and write modes.
        let dir = PathBuf::from("/repo/bridge/fw-1");
        for write_mode in [false, true] {
            let mut expected: Vec<String> = vec![
                "-p".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
                "--no-session-persistence".into(),
            ];
            expected.extend(worker_args(Harness::Claude, true, write_mode, std::slice::from_ref(&dir)));
            let s = worker_spawn(Harness::Claude, None, write_mode, std::slice::from_ref(&dir), std::path::Path::new("/wt"));
            assert_eq!(s.program, "claude");
            assert!(s.prompt_via_stdin, "claude still feeds the prompt on stdin");
            assert_eq!(
                s.args, expected,
                "claude no-model argv must match the pre-reroute spawn (write_mode={write_mode})"
            );
        }
    }

    #[test]
    fn worker_spawn_claude_threads_model_and_keeps_stdin_prompt_and_allowlist_last() {
        let dir = PathBuf::from("/repo/bridge/fw-1");
        let s = worker_spawn(
            Harness::Claude,
            Some("claude-haiku-4-5"),
            true,
            std::slice::from_ref(&dir),
            std::path::Path::new("/wt"),
        );
        assert_eq!(s.program, "claude");
        assert!(s.prompt_via_stdin, "claude feeds the prompt on stdin");
        // --model threaded.
        assert!(
            s.args.windows(2).any(|p| p[0] == "--model" && p[1] == "claude-haiku-4-5"),
            "claude must carry the chosen --model"
        );
        // write-mode commit posture present, push still denied, --allowedTools still last.
        assert!(s.args.iter().any(|a| a == "Bash(git commit:*)"));
        assert!(s.args.windows(2).any(|p| p[0] == "--disallowedTools" && p[1] == "Bash(git push:*)"));
        let allow = s.args.iter().position(|a| a == "--allowedTools").unwrap();
        assert!(
            s.args[allow + 1..].iter().all(|a| !a.starts_with("--")),
            "nothing (incl --model) may follow the variadic --allowedTools"
        );
    }

    #[test]
    fn worker_spawn_non_claude_uses_positional_prompt_model_and_commit_posture() {
        // Each non-claude harness: right binary, prompt NOT via stdin, --model threaded,
        // and write_mode adds the harness's autonomous-commit mode.
        let cases: &[(Harness, &str, &str, &[&str])] = &[
            (Harness::Cursor, "cursor-agent", "composer-2.5-fast", &["--force", "--trust"]),
            // codex exec has NO -a flag (deep-verify: passing it = exit 2). write-mode = exec -s workspace-write.
            (Harness::Codex, "codex", "gpt-5.5", &["exec", "workspace-write"]),
            (Harness::CommandCode, "commandcode", "gpt-5", &["--yolo", "--skip-onboarding"]),
            // opencode also carries --dir (it ignores cwd → escapes the worktree without it).
            (Harness::OpenCode, "opencode", "github-copilot/claude-haiku-4.5", &["run", "--dangerously-skip-permissions", "--dir"]),
        ];
        for (h, prog, model, must_have) in cases {
            let s = worker_spawn(*h, Some(model), true, &[], std::path::Path::new("/wt"));
            assert_eq!(&s.program, prog, "{prog}: program");
            assert!(!s.prompt_via_stdin, "{prog}: non-claude takes the prompt as a positional arg");
            assert!(
                s.args.iter().any(|a| a == model) || s.args.windows(2).any(|p| p[1] == *model),
                "{prog}: must carry the chosen model"
            );
            for tok in *must_have {
                assert!(s.args.iter().any(|a| a == tok), "{prog}: missing autonomous-commit token {tok}");
            }
        }
        // opencode --dir must carry the worktree cwd (it ignores the spawn cwd and would otherwise
        // resolve the git root to the parent repo + escape the worktree — live-verified 2026-06-09).
        let oc = worker_spawn(Harness::OpenCode, Some("x/y"), true, &[], std::path::Path::new("/wt"));
        assert!(
            oc.args.windows(2).any(|p| p[0] == "--dir" && p[1] == "/wt"),
            "opencode must pass --dir <worktree> so it stays inside the sandbox"
        );
        // codex must NEVER carry `-a` (codex exec has no such flag → exit 2), in either mode.
        for wm in [true, false] {
            let c = worker_spawn(Harness::Codex, Some("gpt-5.5"), wm, &[], std::path::Path::new("/wt"));
            assert!(!c.args.iter().any(|a| a == "-a"), "codex exec has no -a flag (write_mode={wm})");
        }
        // report-only (write_mode=false) with NO run dir drops the autonomous-commit escalation
        // (codex -s workspace-write).
        let ro = worker_spawn(Harness::Codex, Some("gpt-5.5"), false, &[], std::path::Path::new("/wt"));
        assert!(!ro.args.iter().any(|a| a == "workspace-write"), "report-only codex must not pass -s workspace-write");
        // BUT codex MUST grant each run dir as a writable root (--add-dir) AND enable workspace-write
        // when a run dir is present — its sandbox is path-scoped (unlike the allow-all harnesses), so
        // without this it cannot write the fan-in <id>.md outside the worktree and the run never
        // settles (live-verified 2026-06-08). True in BOTH report-only and write mode.
        let rd = std::path::PathBuf::from("/tmp/run-xyz");
        for wm in [true, false] {
            let c = worker_spawn(Harness::Codex, Some("gpt-5.5"), wm, std::slice::from_ref(&rd), std::path::Path::new("/wt"));
            assert!(
                c.args.windows(2).any(|p| p[0] == "--add-dir" && p[1] == "/tmp/run-xyz"),
                "codex must --add-dir the run dir so it can write the fan-in report (write_mode={wm})"
            );
            assert!(
                c.args.iter().any(|a| a == "workspace-write"),
                "codex with a run dir must enable workspace-write so --add-dir is writable (write_mode={wm})"
            );
        }
        // commandcode: `-p` MUST be the FINAL arg (the caller's appended task becomes its query;
        // else it drops to the interactive "Ready. What's the task?" banner — live-verified). And
        // write-mode needs --yolo (auto-accept is REFUSED headlessly — live-verified).
        let cc = worker_spawn(Harness::CommandCode, Some("gpt-5.5"), true, &[], std::path::Path::new("/wt"));
        assert_eq!(cc.args.last().map(String::as_str), Some("-p"), "commandcode -p must be the LAST arg");
        assert!(cc.args.iter().any(|a| a == "--yolo"), "commandcode write-mode needs --yolo");
        assert!(!cc.args.iter().any(|a| a == "auto-accept"), "auto-accept is refused headlessly — must NOT be used");
        // commandcode --add-dir's each run dir so it can write the fan-in report outside cwd; and a
        // run-dir-present run gets --yolo even in report-only (it must write the report).
        let ccd = worker_spawn(Harness::CommandCode, Some("gpt-5.5"), false, std::slice::from_ref(&rd), std::path::Path::new("/wt"));
        assert!(ccd.args.windows(2).any(|p| p[0] == "--add-dir" && p[1] == "/tmp/run-xyz"), "commandcode must --add-dir the run dir");
        assert!(ccd.args.iter().any(|a| a == "--yolo"), "commandcode with a run dir needs --yolo to write the report");
        assert_eq!(ccd.args.last().map(String::as_str), Some("-p"), "commandcode -p stays LAST with extra_dirs");
    }

    // P3: report-only symmetry for the coarse auto-approve harnesses. WITHOUT write_mode (and no
    // run dir), cursor/opencode must NOT carry the §9.2 push-capable auto-approve flags — a
    // report-only worker reads + writes its fan-in report and never auto-commits. Mirrors the
    // codex report-only assertion above. (cursor/opencode have no path sandbox, so unlike codex a
    // run dir alone doesn't force the escalation — only write_mode does.)
    #[test]
    fn worker_spawn_report_only_drops_autocommit_for_cursor_and_opencode() {
        let wt = std::path::Path::new("/wt");
        let cur = worker_spawn(Harness::Cursor, Some("auto"), false, &[], wt);
        assert!(!cur.args.iter().any(|a| a == "--force"), "report-only cursor must not --force");
        assert!(!cur.args.iter().any(|a| a == "--trust"), "report-only cursor must not --trust");
        let oc = worker_spawn(Harness::OpenCode, Some("github-copilot/x"), false, &[], wt);
        assert!(
            !oc.args.iter().any(|a| a == "--dangerously-skip-permissions"),
            "report-only opencode with NO run dir doesn't skip permissions"
        );
        // report-only opencode STILL carries --dir (it must read the worktree, not the main checkout).
        assert!(oc.args.windows(2).any(|p| p[0] == "--dir" && p[1] == "/wt"), "report-only opencode keeps --dir");
        // BUT report-only WITH a run dir (the real controller path) MUST skip permissions, else headless
        // opencode auto-rejects its own tool calls and never writes the fan-in report → timeout
        // (live-verified). Mirrors commandcode's --yolo-even-in-report-only.
        let rd = std::path::PathBuf::from("/tmp/run-oc");
        let ocr = worker_spawn(Harness::OpenCode, Some("x/y"), false, std::slice::from_ref(&rd), wt);
        assert!(
            ocr.args.iter().any(|a| a == "--dangerously-skip-permissions"),
            "report-only opencode WITH a run dir must skip permissions to write the report"
        );
        // write_mode flips both auto-approve postures ON (the push-capable §9.2 floor).
        let curw = worker_spawn(Harness::Cursor, Some("auto"), true, &[], wt);
        assert!(
            curw.args.iter().any(|a| a == "--force") && curw.args.iter().any(|a| a == "--trust"),
            "write-mode cursor carries --force --trust"
        );
        let ocw = worker_spawn(Harness::OpenCode, Some("github-copilot/x"), true, &[], wt);
        assert!(
            ocw.args.iter().any(|a| a == "--dangerously-skip-permissions"),
            "write-mode opencode carries --dangerously-skip-permissions"
        );
    }

    // §9.2: the worker push-denial env denies BOTH transports (no credential.helper for HTTPS, no
    // ssh identity/agent for SSH, no prompts) while preserving commit (synthetic identity injected).
    #[test]
    fn worker_git_deny_env_blocks_push_keeps_commit() {
        let (sets, removes) = worker_git_deny_env();
        let get = |k: &str| sets.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        // push-denial: no prompt, no askpass, no global/system config (→ no credential.helper).
        assert_eq!(get("GIT_TERMINAL_PROMPT"), Some("0"));
        assert_eq!(get("GIT_ASKPASS"), Some("/usr/bin/false"));
        assert_eq!(get("GIT_CONFIG_NOSYSTEM"), Some("1"));
        assert_eq!(get("GIT_CONFIG_GLOBAL"), Some("/dev/null"));
        // ssh transport replaced with an always-failing command — airtight (the ssh-flag approach
        // let a push through in live-verify because a ~/.ssh/config host-alias IdentityFile survived).
        assert_eq!(get("GIT_SSH_COMMAND"), Some("/usr/bin/false"), "git ssh transport must always fail");
        // ssh-agent socket removed entirely.
        assert!(removes.contains(&"SSH_AUTH_SOCK"), "ssh-agent identities removed");
        // commit preserved: synthetic identity present (GIT_CONFIG_GLOBAL=/dev/null dropped user.name).
        assert_eq!(get("GIT_AUTHOR_NAME"), Some("flywheel-worker"));
        assert_eq!(get("GIT_AUTHOR_EMAIL"), Some("flywheel@localhost"));
        assert_eq!(get("GIT_COMMITTER_NAME"), Some("flywheel-worker"));
        assert_eq!(get("GIT_COMMITTER_EMAIL"), Some("flywheel@localhost"));
    }

    // The write-mode downgrade seam: with no harness currently unproven, EVERY harness honors the
    // requested mode (opencode's 2026-06-09 gate was lifted after `--dir` confinement was
    // live-verified — worker edit landed in its isolated worktree, parent main untouched).
    #[test]
    fn effective_write_mode_honors_request_for_all_harnesses() {
        for h in Harness::all() {
            assert!(effective_write_mode(h, true), "{h:?} honors requested write-mode");
            assert!(!effective_write_mode(h, false), "{h:?} honors report-only");
        }
    }

    // 17-01 / AC2: a claude spec's role yields the --append-system-prompt persona
    // arg; a cursor/bash spec yields none on the CLI (cursor → rule file; bash no-op).
    // The arg builder is `roles::role_args` keyed on Harness::Claude — assert the
    // composition the supervisor performs at the spec level (the PTY is the operator
    // probe; cargo-green is necessary but not sufficient — router-bug lesson).
    #[test]
    fn role_args_claude_spec_appends_persona_others_do_not() {
        // claude + role → 2-elem --append-system-prompt vec, persona payload last.
        let a = roles::role_args(
            matches!(Harness::Claude, Harness::Claude),
            roles::AgentRole::Coordinator,
        );
        assert!(a.iter().any(|x| x == "--append-system-prompt"));
        assert_eq!(a.last().map(String::as_str), Some(roles::persona(roles::AgentRole::Coordinator)));

        // cursor spec → NO CLI role arg (its persona is the .cursor/rules file).
        let cursor = roles::role_args(
            matches!(Harness::Cursor, Harness::Claude),
            roles::AgentRole::Coordinator,
        );
        assert!(cursor.is_empty(), "cursor gets no --append-system-prompt: {cursor:?}");

        // bash spec → NO CLI role arg.
        let bash = roles::role_args(
            matches!(Harness::Bash, Harness::Claude),
            roles::AgentRole::Builder,
        );
        assert!(bash.is_empty());
    }

    // P1.8: the combined --append-system-prompt builder. claude's flag is LAST-WINS, so the persona
    // and the when-to-delegate nudge MUST ride in ONE flag (these tests guard that regression).
    #[test]
    fn append_prompt_claude_noworker_norole_is_nudge_only() {
        let a = append_system_prompt_args(true, None, false);
        assert_eq!(a.len(), 2, "exactly one --append-system-prompt flag (k/v): {a:?}");
        assert_eq!(a[0], "--append-system-prompt");
        assert!(a[1].contains("team_delegate"), "payload carries the nudge: {}", a[1]);
    }

    #[test]
    fn append_prompt_claude_noworker_role_has_both_persona_and_nudge() {
        // The regression guard: a role'd claude pane must keep its persona AND gain the nudge in the
        // SINGLE flag (last-wins would otherwise drop one).
        let a = append_system_prompt_args(true, Some(roles::AgentRole::Coordinator), false);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], "--append-system-prompt");
        assert!(a[1].contains(roles::persona(roles::AgentRole::Coordinator)),
            "persona preserved (not clobbered): {}", a[1]);
        assert!(a[1].contains("team_delegate"), "nudge present: {}", a[1]);
    }

    #[test]
    fn append_prompt_claude_worker_has_persona_not_nudge() {
        // A worker keeps its persona but is NEVER nudged to delegate (no recursion).
        let a = append_system_prompt_args(true, Some(roles::AgentRole::Builder), true);
        assert_eq!(a[0], "--append-system-prompt");
        assert!(a[1].contains(roles::persona(roles::AgentRole::Builder)));
        assert!(!a[1].contains("team_delegate"), "worker is NOT nudged: {}", a[1]);
    }

    #[test]
    fn append_prompt_nonclaude_is_empty() {
        // cursor/bash/codex/commandcode have no CLI system-prompt channel → no flag, no nudge.
        assert!(append_system_prompt_args(false, Some(roles::AgentRole::Scout), false).is_empty());
        assert!(append_system_prompt_args(false, None, false).is_empty());
    }

    fn git(dir: &Path, args: &[&str]) -> std::process::Output {
        Command::new("git").current_dir(dir).args(args).output().expect("git")
    }

    fn test_nonce() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    // Fix-B: source_repo_claude_env_block lifts the SOURCE repo's `.claude/settings.local.json`
    // `env` into a splice-ready fragment for a worktree pane — so Bedrock (and any per-repo env)
    // survives worktree isolation instead of being clobbered by the hooks-only template.
    #[test]
    fn source_env_block_lifts_source_env_for_worktree() {
        let repo = std::env::temp_dir().join(format!("at-envblk-{}", test_nonce()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@t"]);
        git(&repo, &["config", "user.name", "t"]);
        std::fs::write(repo.join("base.txt"), "v1").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "base"]);

        // operator's per-repo env: written UNCOMMITTED (real `.claude/` is gitignored), so
        // `git worktree add` — which materializes only tracked HEAD content — won't copy it.
        std::fs::create_dir_all(repo.join(".claude")).unwrap();
        std::fs::write(
            repo.join(".claude/settings.local.json"),
            r#"{"permissions":{"allow":[]},"env":{"CLAUDE_CODE_USE_BEDROCK":"1","AWS_PROFILE":"staging"}}"#,
        )
        .unwrap();

        let wt = add_worktree(&repo, "envblk1").expect("add_worktree");
        // precondition that MOTIVATES the merge: the worktree has no settings.local.json of its own
        assert!(
            !wt.root.join(".claude/settings.local.json").exists(),
            "worktree must NOT carry the source's untracked settings.local.json"
        );

        let frag = source_repo_claude_env_block(&wt.root);
        assert!(frag.starts_with(",\n"), "leading comma to splice after hooks: {frag:?}");
        assert!(frag.contains("CLAUDE_CODE_USE_BEDROCK"), "bedrock switch lifted: {frag:?}");
        // splice into a minimal template stand-in → must be valid JSON carrying ONLY env (not perms)
        let merged = format!("{{\n  \"hooks\": {{}}{frag}\n}}");
        let v: serde_json::Value = serde_json::from_str(&merged).expect("merged is valid JSON");
        assert_eq!(v["env"]["AWS_PROFILE"], "staging", "aws profile merged");
        assert!(v.get("permissions").is_none(), "only env is lifted, not the whole file");

        let _ = std::fs::remove_dir_all(&repo);
    }

    // Fix-B: no source settings (or no `env` key) → empty fragment = prior clobber behavior, never err.
    #[test]
    fn source_env_block_empty_when_no_source_settings() {
        let repo = std::env::temp_dir().join(format!("at-envblk-none-{}", test_nonce()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@t"]);
        git(&repo, &["config", "user.name", "t"]);
        std::fs::write(repo.join("base.txt"), "v1").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "base"]);

        let wt = add_worktree(&repo, "envblk2").expect("add_worktree");
        assert_eq!(source_repo_claude_env_block(&wt.root), "", "no source env → empty fragment");

        let _ = std::fs::remove_dir_all(&repo);
    }

    // 07-03 / D41: freshen_worktree resets a diverged + dirty worktree back to the
    // pinned base (discarding committed-ahead work AND untracked files) while leaving
    // the path/branch unchanged; and is a no-op when already at the target.
    #[test]
    fn freshen_worktree_resets_diverged_and_dirty_to_base() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let repo = std::env::temp_dir().join(format!("at-freshen-test-{nonce}"));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();

        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@t"]);
        git(&repo, &["config", "user.name", "t"]);
        std::fs::write(repo.join("base.txt"), "v1").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        let base_sha = String::from_utf8_lossy(&git(&repo, &["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_string();

        let wt = add_worktree(&repo, "freshen1").expect("add_worktree");
        assert!(wt.branch.contains("freshen1"));

        // diverge: commit an edit on the worktree branch, then leave it dirty
        std::fs::write(wt.root.join("base.txt"), "v2-EDITED").unwrap();
        std::fs::write(wt.root.join("committed-ahead.txt"), "ahead").unwrap();
        git(&wt.root, &["add", "-A"]);
        git(&wt.root, &["commit", "-q", "-m", "diverged"]);
        std::fs::write(wt.root.join("untracked-dirty.txt"), "dirty").unwrap();
        let diverged = String::from_utf8_lossy(&git(&wt.root, &["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_string();
        assert_ne!(diverged, base_sha, "precondition: worktree is ahead of base");

        freshen_worktree(&wt, &base_sha).expect("freshen");

        // back to base: HEAD == base, tracked file restored, BOTH ahead-commit file
        // and untracked file gone — branch + path unchanged.
        let head = String::from_utf8_lossy(&git(&wt.root, &["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_string();
        assert_eq!(head, base_sha, "HEAD reset to pinned base");
        assert_eq!(std::fs::read_to_string(wt.root.join("base.txt")).unwrap(), "v1");
        assert!(!wt.root.join("committed-ahead.txt").exists(), "ahead commit's file gone");
        assert!(!wt.root.join("untracked-dirty.txt").exists(), "untracked cleaned");
        let branch = String::from_utf8_lossy(&git(&wt.root, &["rev-parse", "--abbrev-ref", "HEAD"]).stdout)
            .trim()
            .to_string();
        assert!(branch.contains("freshen1"), "branch unchanged: {branch}");

        // idempotent no-op when already at target
        freshen_worktree(&wt, &base_sha).expect("freshen no-op");
        assert_eq!(std::fs::read_to_string(wt.root.join("base.txt")).unwrap(), "v1");

        let _ = remove_worktree(&repo, "freshen1", &wt.root);
        let _ = std::fs::remove_dir_all(&repo);
    }

    // 07-03 / D41 regression guard: a REUSED worktree can sit AT the target SHA yet
    // be dirty (uncommitted tracked edit + untracked file, never committed → HEAD
    // never moved off the base). freshen MUST still discard that — the head==sha
    // early-return is gated on a clean `git status --porcelain`, not HEAD alone.
    #[test]
    fn freshen_worktree_cleans_dirty_tree_at_target_sha() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let repo = std::env::temp_dir().join(format!("at-freshen-dirty-{nonce}"));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();

        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@t"]);
        git(&repo, &["config", "user.name", "t"]);
        std::fs::write(repo.join("base.txt"), "v1").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        let base_sha = String::from_utf8_lossy(&git(&repo, &["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_string();

        let wt = add_worktree(&repo, "freshen2").expect("add_worktree");

        // dirty WITHOUT committing → HEAD stays at base_sha (the dangerous reuse state)
        std::fs::write(wt.root.join("base.txt"), "UNCOMMITTED").unwrap();
        std::fs::write(wt.root.join("untracked2.txt"), "wip").unwrap();
        let head = String::from_utf8_lossy(&git(&wt.root, &["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_string();
        assert_eq!(head, base_sha, "precondition: worktree HEAD is AT the target SHA");

        freshen_worktree(&wt, &base_sha).expect("freshen");

        // dirty-at-target must be CLEANED, not skipped by the head==sha early return
        assert_eq!(
            std::fs::read_to_string(wt.root.join("base.txt")).unwrap(),
            "v1",
            "uncommitted tracked edit discarded"
        );
        assert!(!wt.root.join("untracked2.txt").exists(), "untracked file cleaned");

        let _ = remove_worktree(&repo, "freshen2", &wt.root);
        let _ = std::fs::remove_dir_all(&repo);
    }
}
