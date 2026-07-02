# Phase 08 — 08-T9 Daemon Bundle (bundled-but-inert) — SUMMARY

*Branch `feat/08-t9-daemon-bundle` (off `origin/main`). Lands the `agent-teams-daemon`
Mach-O into the packaged app — mirroring the `agent-teams-mcp` staging pattern — so the
packaged 08-T9 AC-1..6 GUI-verify is RUNNABLE, while keeping production INERT. PR owed
(opened by the main thread).*

## Why this lane exists

The packaged 08-T9 GUI-verify (detached-PTY survives Cmd+Q, no double-spawn,
idle-shutdown) was blocked on one agent-codeable prerequisite: the daemon binary had to
be PRESENT in the shipped bundle to be exercisable. Until now `agent-teams-daemon` was
deliberately absent from `tauri.conf` `externalBin` (the gated-OFF posture documented in
`core/daemon/src/main.rs`). This lane stages it the same way `agent-teams-mcp` is staged,
without adding any auto-launch wiring.

## What changed

| File | Change |
|------|--------|
| `app/src-tauri/tauri.conf.json` | `externalBin` gains `"binaries/agent-teams-daemon"` (now 3 entries: whisper-cli + agent-teams-mcp + agent-teams-daemon). Tauri appends the host triple to find the committed prebuilt and strips it at stage time → runtime path `Contents/MacOS/agent-teams-daemon`. |
| `scripts/build-daemon-sidecar.sh` (NEW) | Near-verbatim mirror of `build-mcp-sidecar.sh`, **simpler** — `core/daemon/Cargo.toml` has no `[features]`, so the build is unconditional (`cargo build --release -p agent-teams-daemon`). Copies `target/release/agent-teams-daemon` → `binaries/agent-teams-daemon-$TRIPLE`, `chmod 755`, asserts Mach-O. No codesign/xattr (those happen at install, same as the other sidecars). |
| `app/src-tauri/binaries/agent-teams-daemon-aarch64-apple-darwin` (NEW, committed) | The 776K release prebuilt `tauri build` bundles (there is no `beforeBuildCommand`, so the committed blob is mandatory). |
| `scripts/install-app.sh` | **Load-bearing inertness fix.** Decoupled the daemon LaunchAgent gate from mere binary-PRESENCE. |

## The inertness contract (production stays inert)

All three auto-run vectors remain closed even though the Mach-O is now bundled:

1. **No auto-run by Tauri.** Listing a binary in `externalBin` only STAGES the Mach-O
   into `Contents/MacOS/` — Tauri never executes externalBins. There is no
   `Command::new_sidecar` / `resolve_daemon_bin` / MCP template that references
   `agent-teams-daemon`. The only app references are the LIBRARY type
   `agent_teams_daemon::sups::DaemonSups` (`app/src-tauri/src/lib.rs:37`,
   `daemon_client.rs:22`) and the Cargo path-dep — never the binary. The app never
   spawns it. (Verified: `grep -rn 'agent-teams-daemon\|agent_teams_daemon'
   app/src-tauri/src/` shows only the library use.)

2. **No LaunchAgent auto-register.** This is the change that makes bundling ≠ un-gating.
   The old gate was `elif [[ ! -x "$_DAEMON_BINARY" ]]` — true ONLY because the binary
   was absent. The moment the binary ships, `-x` flips TRUE → the `else` branch would
   fire → `launchctl bootstrap` → launchd binds `SockPathName` (the SAME
   `agent-teams-mcp.sock` the running app's MCP server binds → a socket-ownership race).
   The new gate is:
   ```bash
   elif [[ ! -x "$_DAEMON_BINARY" || "${AGENT_TEAMS_DAEMON_LAUNCHAGENT:-0}" != "1" ]]; then
     echo "==> daemon LaunchAgent registration gated OFF (set AGENT_TEAMS_DAEMON_LAUNCHAGENT=1 to enable) — skipping"
   ```
   A default `./scripts/install-app.sh` lands in the SKIP branch — no plist written, no
   `launchctl bootstrap`, no socket bind. Registration now requires a deliberate,
   security-reviewed opt-in (`AGENT_TEAMS_DAEMON_LAUNCHAGENT=1`). The plist-writing body
   (RunAtLoad=false / KeepAlive=false / SockPathName) is unchanged and unreachable by
   default.

3. **No self-bind without `--dev`.** `core/daemon/src/main.rs` is A1-launchd-only and
   fails LOUD: run the bundled binary with no flag and it selects A1 socket-activation,
   finds no `LISTEN_FDS` outside launchd, logs, and `exit(1)` — no A2 fallback. Verified:
   `./binaries/agent-teams-daemon-aarch64-apple-darwin` → `acquire listener failed …
   rc=3 … exiting`, `exit=1`. Only the explicit `--dev` flag self-binds (A2), which is
   the intentional GUI-verify escape hatch.

`allow_mutations` is untouched — a separate axis. The daemon's per-request gate still
reads the app-written `mcp-config.json`; this lane touches none of it.

## 08-T9 packaged GUI-verify — now RUNNABLE (operator-owed)

With the binary present + signed/de-quarantined by `install-app.sh`'s recursive
`codesign --force --deep` + `xattr -dr com.apple.quarantine`, the operator can now run
the packaged AC-1..6 check:

1. `./scripts/install-app.sh` (default — daemon staged, LaunchAgent stays gated OFF).
2. Exercise the developer escape hatch: `"<App>.app/Contents/MacOS/agent-teams-daemon"
   --dev` (A2 self-bind) and confirm the launch/socket posture.

Caveat: the FULL live AC-1 (a detached PTY surviving Cmd+Q because the *daemon* owns it)
still depends on Q4 spawn / PTY-ownership-transfer, which is deferred by design
(`08-SUBBUILD3-SUMMARY.md`). This lane unblocks the bundle + launch-posture verify; it
does not itself implement the role-inversion handover.

## Gates (all green)

- `cargo build -p agent-teams-daemon --release` — compiles.
- `cargo check --workspace` — clean.
- `tauri.conf.json` parses (`json.load`); `externalBin` = 3 entries.
- `bash -n scripts/install-app.sh` + `bash -n scripts/build-daemon-sidecar.sh` — OK.
- `file …agent-teams-daemon-aarch64-apple-darwin` → `Mach-O 64-bit executable arm64`.

## Risks / follow-ups

- **Single-arch lock:** only `aarch64-apple-darwin` is committed — same pre-existing
  constraint as mcp + whisper. An x86_64 / universal build would need the matching
  prebuilt.
- **Prebuilt staleness:** with no `beforeBuildCommand`, `tauri build` bundles the
  committed blob as-is. Re-run `scripts/build-daemon-sidecar.sh` and re-commit when
  `core/daemon` source changes, or GUI-verify tests a stale daemon.
- **Soft gate:** `AGENT_TEAMS_DAEMON_LAUNCHAGENT=1` is an env opt-in, not a compile-time
  exclusion. Anyone who sets it (or a future edit that drops the condition) instantly
  re-opens the socket-activation path — call this out as the single deliberate flip in
  the role-inversion security review (08-T5/T6/T7).
