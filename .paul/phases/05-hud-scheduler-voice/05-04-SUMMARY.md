---
phase: 05-hud-scheduler-voice
plan: 04
type: summary
status: DRAFT — code-complete + machine-verified; GUI/TCC gate PENDING (see below)
branch: feat/05-04-mic
---

# 05-04 SUMMARY — Live mic dictation (BridgeVoice voice INPUT)

Wires the voice-INPUT half deferred from 05-03 (D36): **push-to-talk mic capture →
whisper.cpp file-only sidecar → the existing 05-03 Voice Reply field**. Model-A is
unchanged — the transcript only FILLS the field; the human still reviews + presses
Speak & Send. No new send/inject path.

## What shipped (machine-verified in this env)

### Static, relocatable whisper-cli (the core thesis, PROVEN)
- Homebrew's `whisper-cli` is NOT bundle-able: `otool -L` shows `@rpath/libwhisper.dylib`
  + `/opt/homebrew/opt/ggml/lib/*.dylib`. Confirmed.
- Built from source STATIC + Metal-embedded (`scripts/build-whisper-cli.sh`):
  `cmake -DBUILD_SHARED_LIBS=OFF -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON …`
  → a **3.2 MB arm64 binary** whose `otool -L` depends ONLY on system frameworks
  (Accelerate / Metal / MetalKit / libSystem / libc++) — **0 @rpath, 0 Cellar deps**.
- Committed as the Tauri externalBin at `app/src-tauri/binaries/whisper-cli-aarch64-apple-darwin`.

### Backend (`app/src-tauri/src/lib.rs`)
- `start_dictation` / `stop_dictation` / `transcribe` commands (registered in
  `generate_handler!`).
- cpal input stream lives on a DEDICATED capture thread (a cpal `Stream` is `!Send`, so
  it can never live in the Send+Sync `AppState`). AppState holds only a `Dictation`
  control handle (stop `AtomicBool` + `JoinHandle` + raw-WAV path). Dropping the stream
  when the thread exits stops capture.
- Capture writes device-native PCM via hound; `stop_dictation` shells `/usr/bin/afconvert`
  (`-f WAVE -d LEI16@16000 -c 1`) to whisper's required **16 kHz mono s16le** (cpal+hound
  can't resample → afconvert, zero new Rust deps). WAVs are SIBLINGS of state_root (survive
  the startup wipe).
- `transcribe` shells the bundled whisper-cli (`-m … -f … -nt -np`) via the existing
  `run_capture_cmd` kill-timeout (D43) → trimmed transcript.
- `prewarm_whisper` runs once at launch (off-thread, after `live_registry_write`) to skip
  the ~3s first-run Metal shader compile (D35); silently no-ops if the binary/model isn't
  resolvable.
- Mic DENY / no-device → typed `Err` surfaced synchronously (a stream-open error on
  macOS), NEVER a panic — mirrors the 05-01 notification auth-degrade.
- Resolution seams (mirror `AGENT_TEAMS_HOOKS_DIR`): `AGENT_TEAMS_WHISPER_BIN` /
  `AGENT_TEAMS_WHISPER_MODEL` overrides → bundled (externalBin beside exe; model via
  `BaseDirectory::Resource`) → typed Err.

### Frontend (`main.js` / `index.html` / `styles.css`)
- Push-to-talk mic button on the Speak & Send modal: hold (pointer or Space/Enter) →
  `start_dictation`; release → `stop_dictation` + `transcribe` → APPEND the transcript
  into the reply textarea. The human still edits + presses Speak & Send.
- Reuses the existing `#i-mic` Lucide glyph + D27 tokens / D28 AA. Recording state =
  an explicit danger-accent fill + a soft pulse (NOT a status-queue color, per the lane
  rule); `prefers-reduced-motion` honored.
- Mic-deny / capture error → the button disables + a toast; typed replies keep working
  (AC-4). No auto-send (Model-A).

### Bundling
- `tauri.conf.json`: added `bundle.externalBin: ["binaries/whisper-cli"]` (Tauri appends
  the host triple). `NSMicrophoneUsageDescription` via a NEW `app/src-tauri/Info.plist`
  (Tauri auto-merges `src-tauri/Info.plist`; tauri v2 has no inline plist-dict config key).
- `capabilities/default.json` NOT touched — cpal is raw CoreAudio/TCC, not a Tauri plugin
  (confirmed: speak/send_input already work with no capability entry).
- Model `ggml-tiny.en.bin` (~74 MB) is **gitignored, NOT committed** (AC-5),
  `scripts/fetch-whisper-model.sh` downloads it at build; `scripts/install-app.sh --build`
  fetches it then STAGES it into the **build-output bundle** (`$SRC`) at
  `Contents/Resources/models/ggml-tiny.en.bin` (the exact path `resolve(…, Resource)`
  reads). Staging into `$SRC` (not just `/Applications`) is **load-bearing for the D34
  self-updater**: `apply_update` dittos `$SRC` over `/Applications` on "Update Now", so
  the model must live in `$SRC` to survive an in-app update — else dictation would
  silently degrade after the first self-update. The `$SRC→$DEST` ditto then carries it
  into /Applications, and `codesign --deep` + recursive `xattr -dr` (D17) cover both the
  staged model and the unsigned externalBin.

## Build/test gate (exact exit codes, run in this env)
- `cargo build --manifest-path app/src-tauri/Cargo.toml` → **exit 0**
- `cargo test --manifest-path app/src-tauri/Cargo.toml --no-fail-fast` → **exit 0**
  (39 passed, 1 ignored — the ignored one is the env-gated REAL transcribe test)
- `node --check app/src/main.js` → **exit 0**
- REAL end-to-end transcribe (no mic/TCC): `say -o x.aiff "approve and run the tests"`
  → `afconvert` → static whisper-cli, run through the APP's own arg builders +
  `run_capture_cmd` → "Approve and run the tests." → **the `transcribe_say_roundtrip`
  test passes** (run with the two env overrides + `--ignored`).

### Fresh-clone green (the AC-5-vs-green-gate landmine, RESOLVED)
- `tauri-build` validates BOTH `externalBin` AND declared `resources` at `cargo build`
  time (missing → exit 101). So the model could NOT be a declared resource — it's
  gitignored, and declaring it would break `cargo build` on any fresh clone.
- FIX: the model is NOT in `bundle.resources`; it's staged into the bundle by
  install-app.sh at the runtime-resolved path. **Verified**: with the model moved aside,
  `cargo build` + `cargo test` are still **exit 0**. The committed externalBin is still
  required + present.

## NOT verified here — the human GUI/TCC gate (by design)
These need a real mic + the macOS TCC prompt + a GUI session; they can't run headless:
1. **Hold PTT → speak → transcript appears in the reply field** (live cpal capture +
   the real mic device + warm-path latency).
2. **First-run TCC prompt** ("Agent Teams would like to access the microphone") shows
   from the Info.plist string, and GRANT → capture works.
3. **DENY path** → PTT disables + toast, typed replies + Speak & Send still work, no crash.
4. **Edit transcript → Speak & Send → agent unblocks** (the full BridgeVoice loop).
5. **Sidecar runs with NO sidecar-level permission prompt** (file-only, no TCC).
   - GATE NOTE: the first-run TCC grant can take longer than the backend's 15 s
     `start_dictation` ready-timeout if the tester is slow clicking "Allow" — a timeout
     there is not necessarily a code bug; just hold PTT again after granting.
   - GATE NOTE: dragging the pointer OFF the mic button during the brief `start_dictation`
     window (before `micState` flips to "recording") is guarded out, so that drag-off
     won't stop a capture-in-progress — worth a quick check that hold→release on the
     button itself always stops cleanly.
6. A FULL `tauri build` DMG could not run in this env (`@tauri-apps/cli` is not installed
   in node_modules and `bun install` fails building `sharp`'s native module). The bundle
   wiring is validated only at the `cargo build`/`generate_context!` level. **Build the
   bundle via `bash scripts/install-app.sh --build`** to exercise externalBin + Info.plist
   merge + model staging end-to-end.

## Decision
D36 (already logged as "Plan only" in STATE.md) is now IMPLEMENTED by this branch. STATE.md
itself is left untouched (owned by the main checkout / unify step).

## Open items for the human
- GUI/TCC verification (the 6 items above).
- D34 self-updater interaction: HANDLED — the model is staged into the build-output
  bundle (`$SRC`) so `apply_update` carries it across in-app updates (see Bundling). The
  GUI gate should still confirm dictation survives a rebuild → "Update Now" → relaunch.
- A self-contained RELEASE DMG (one that fetches+bundles the model so a non-dogfood user
  gets dictation without install-app.sh — a raw `tauri build` DMG still ships WITHOUT the
  model) is a release-engineering follow-on — out of scope for this draft.
- Real-mic accuracy: if tiny.en is weak on live speech, base.en (141 MB) is the documented
  fallback (a follow-on, per the plan's scope limits).
