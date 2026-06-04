#!/usr/bin/env bash
# fetch-whisper-model.sh — download the ggml-tiny.en whisper model into the Tauri
# resource dir at BUILD time (Plan 05-04, AC-5). The model is ~74 MB and is NEVER
# committed to git (it's gitignored). Run this once before `bun tauri build` (or wire
# it into the build step) so the bundle picks up models/ggml-tiny.en.bin as a resource.
#
# Idempotent: skips the download if the model already exists and is non-trivial.
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MODEL_DIR="$REPO/app/src-tauri/models"
MODEL="$MODEL_DIR/ggml-tiny.en.bin"
# Official Hugging Face mirror used by whisper.cpp's own download-ggml-model.sh.
URL="https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin"

mkdir -p "$MODEL_DIR"

if [[ -f "$MODEL" ]] && [[ "$(stat -f%z "$MODEL" 2>/dev/null || stat -c%s "$MODEL")" -gt 1000000 ]]; then
  echo "==> ggml-tiny.en.bin already present ($(du -h "$MODEL" | cut -f1)) — skipping."
  exit 0
fi

echo "==> downloading ggml-tiny.en.bin (~74 MB) -> $MODEL"
curl -L --fail --progress-bar -o "$MODEL" "$URL"
echo "==> done: $(du -h "$MODEL" | cut -f1)"
