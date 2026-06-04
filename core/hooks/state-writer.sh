#!/usr/bin/env bash
# Agent Teams — per-workspace state writer + thin allow/defer policy.
# Plan 01-01, Task 3 (D9 / D10 / Model A).
#
# Invoked by an injected harness hook. Args: $1=harness  $2=event  $3=workspace_id
# The hook payload arrives on stdin.
#
# Behaviour:
#   - Appends a tagged JSONL event to $AGENT_TEAMS_STATE_DIR/<id>/events.jsonl
#     (app-support; NEVER the repo — D6). Each line: {ts,harness,event,workspace_id,decision,payload}
#   - For cursor interceptions (beforeShellExecution / preToolUse) it applies a
#     thin allowlist: read-only/safe commands -> decision=allow (emit
#     {"permission":"allow"} so cursor proceeds); everything else -> decision=defer
#     (emit {} so cursor shows its NATIVE prompt — Model A; the human answers in
#     the live PTY). claude blocks arrive natively via the PermissionRequest hook,
#     so for claude this script is a pure logger (emits {} = continue).
#
# A hook must never abort the agent: this script swallows errors and always exit 0.
#
# NO HARD python3 dependency: the millisecond timestamp uses pure `date` (so a
# python3-less machine never silently writes ts=0); the two JSON steps prefer
# python3 when present (unchanged behaviour) and fall back to `jq`, then to a safe
# degrade (defer / empty payload) if neither is installed.

HARNESS="${1:-unknown}"
EVENT="${2:-unknown}"
WSID="${3:-unknown}"
PAYLOAD="$(cat 2>/dev/null)"

STATE_DIR="${AGENT_TEAMS_STATE_DIR:-$HOME/Library/Application Support/agent-teams}/$WSID"
mkdir -p "$STATE_DIR" 2>/dev/null
LOG="$STATE_DIR/events.jsonl"

# --- millisecond timestamp, no interpreter ---
# GNU date supports %3N (ms); BSD/macOS date prints the literal "3N" instead, so
# detect a non-numeric result and fall back to seconds*1000 (still valid ms, just
# .000 fraction). Pure-shell arithmetic — never 0 on any machine with `date`.
TS="$(date +%s%3N 2>/dev/null)"
case "$TS" in
  ''|*[!0-9]*) TS="$(( $(date +%s 2>/dev/null || echo 0) * 1000 ))" ;;
esac

# Extract the shell command from a cursor payload (.command or .tool_input.command).
# python3 (unchanged) -> jq -> "" (=> defer, the safe default).
extract_cmd() {
  if command -v python3 >/dev/null 2>&1; then
    printf '%s' "$1" | python3 -c 'import sys,json
try:
    d=json.load(sys.stdin)
    print(d.get("command") or (d.get("tool_input") or {}).get("command","") or "")
except Exception:
    print("")' 2>/dev/null
  elif command -v jq >/dev/null 2>&1; then
    printf '%s' "$1" | jq -r '.command // .tool_input.command // ""' 2>/dev/null
  fi
}

# Re-serialise the payload compact, or JSON-encode the first 500 chars on parse
# failure. python3 (unchanged) -> jq -> "" (handled by the caller's fallback).
compact_json() {
  if command -v python3 >/dev/null 2>&1; then
    printf '%s' "$1" | python3 -c 'import sys,json
data=sys.stdin.read()
try:
    print(json.dumps(json.loads(data)))
except Exception:
    print(json.dumps(data[:500]))' 2>/dev/null
  elif command -v jq >/dev/null 2>&1; then
    printf '%s' "$1" | jq -c . 2>/dev/null || printf '%s' "$1" | head -c 500 | jq -Rs . 2>/dev/null
  fi
}

# --- policy: decide allow vs defer for cursor interceptions ---
decision="na"
case "$HARNESS:$EVENT" in
  cursor:beforeShellExecution|cursor:preToolUse)
    CMD="$(extract_cmd "$PAYLOAD")"
    # allowlist: read-only / inspection commands auto-allow; all else defers to you
    if printf '%s' "$CMD" | grep -Eq '^[[:space:]]*(ls|cat|pwd|echo|grep|rg|find|head|tail|wc|which|stat|file|git (status|diff|log|show|branch))([[:space:]]|$)'; then
      decision="allow"
    else
      decision="defer"
    fi
    ;;
esac

# --- append the tagged event (payload re-serialised compact, or truncated on parse failure) ---
PJSON="$(compact_json "$PAYLOAD")"
[ -z "$PJSON" ] && PJSON='""'

printf '{"ts":%s,"harness":"%s","event":"%s","workspace_id":"%s","decision":"%s","payload":%s}\n' \
  "$TS" "$HARNESS" "$EVENT" "$WSID" "$decision" "$PJSON" >> "$LOG" 2>/dev/null

# --- respond to the harness ---
if [ "$HARNESS" = "cursor" ] && { [ "$EVENT" = "beforeShellExecution" ] || [ "$EVENT" = "preToolUse" ]; }; then
  if [ "$decision" = "allow" ]; then
    echo '{"permission":"allow"}'
  else
    # {} = no decision -> cursor falls through to its native prompt (Model A).
    # NOTE [AC-6]: confirm this yields a prompt (not a hang) in true interactive mode.
    echo '{}'
  fi
else
  echo '{}'
fi
exit 0
