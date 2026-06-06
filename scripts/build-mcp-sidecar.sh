#!/usr/bin/env bash
# build-mcp-sidecar.sh — build the DEFAULT-feature (read-only) agent-teams-mcp
# sidecar for the Tauri externalBin (Plan 16-01, item 1). Mirrors
# build-whisper-cli.sh: build → cp to binaries/<host-triple> (the committed
# prebuilt the app bundles). Tauri strips the triple suffix at bundle time →
# Contents/MacOS/agent-teams-mcp.
#
# MODEL-A-SAFE BY CONSTRUCTION: this builds with the DEFAULT feature set — NO
# --features phase-b-mutations, NO memory-notes. The mutation tools
# (team_send_input, team_orchestrate, …) and the memory tools are #[cfg]-compiled
# OUT, so they are not in the binary and cannot be listed or called from a pane
# even in principle. The bundled sidecar exposes ONLY the 3 read tools + the
# developer-guide prompt + the 2 read resources over stdio.
#
# Item 2 (mutation/memory wiring) will RE-RUN this script WITH features + add the
# threat-model controls — a deliberate, separately-reviewed step, never a flip here.
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# host triple — hardcoded aarch64-apple-darwin to match the committed
# whisper-cli-<triple> prebuilt name (macOS aarch64 host only; cross-arch is out
# of scope for item 1).
TRIPLE="aarch64-apple-darwin"
DEST="$REPO/app/src-tauri/binaries/agent-teams-mcp-$TRIPLE"

echo "==> building agent-teams-mcp (DEFAULT features — read-only, NO phase-b-mutations, NO memory-notes)"
# Explicit --no-default-features-style audit: agent-teams-mcp has NO default
# features (its [features] are all opt-in), so a plain build IS the read-only
# build. We pass NEITHER --features nor --all-features — that is the safety
# property. Assert no forbidden feature flag leaked into the invocation.
if [[ "${CARGO_BUILD_FLAGS:-}" == *phase-b-mutations* || "${CARGO_BUILD_FLAGS:-}" == *memory-notes* ]]; then
  echo "ERROR: refusing to build — a mutation/memory feature is set in CARGO_BUILD_FLAGS." >&2
  echo "       item 1's externalBin MUST be the DEFAULT (read-only) build." >&2
  exit 1
fi

cargo build --release -p agent-teams-mcp --manifest-path "$REPO/Cargo.toml"

SRC="$REPO/target/release/agent-teams-mcp"
if [[ ! -x "$SRC" ]]; then
  echo "ERROR: expected built binary not found at $SRC" >&2
  exit 1
fi

mkdir -p "$(dirname "$DEST")"
cp "$SRC" "$DEST"
chmod 755 "$DEST"

echo "==> installed externalBin: $DEST ($(du -h "$DEST" | cut -f1))"
echo "==> mach-o check (want a native aarch64 Mach-O executable):"
file "$DEST"
if ! file "$DEST" | grep -q "Mach-O"; then
  echo "ERROR: $DEST is not a Mach-O executable" >&2
  exit 1
fi
echo "==> OK: read-only sidecar bundled. Commit binaries/agent-teams-mcp-$TRIPLE alongside the source."
