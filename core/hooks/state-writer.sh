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

HARNESS="${1:-unknown}"
EVENT="${2:-unknown}"
WSID="${3:-unknown}"
PAYLOAD="$(cat 2>/dev/null)"

STATE_DIR="${AGENT_TEAMS_STATE_DIR:-$HOME/Library/Application Support/agent-teams}/$WSID"
mkdir -p "$STATE_DIR" 2>/dev/null
LOG="$STATE_DIR/events.jsonl"
TS="$(python3 -c 'import time;print(int(time.time()*1000))' 2>/dev/null || echo 0)"

# --- policy: decide allow vs defer for cursor interceptions ---
decision="na"
case "$HARNESS:$EVENT" in
  cursor:beforeShellExecution|cursor:preToolUse)
    CMD="$(printf '%s' "$PAYLOAD" | python3 -c 'import sys,json
try:
    d=json.load(sys.stdin)
    print(d.get("command") or (d.get("tool_input") or {}).get("command","") or "")
except Exception:
    print("")' 2>/dev/null)"
    # allowlist: read-only / inspection commands auto-allow; all else defers to you
    if printf '%s' "$CMD" | grep -Eq '^[[:space:]]*(ls|cat|pwd|echo|grep|rg|find|head|tail|wc|which|stat|file|git (status|diff|log|show|branch))([[:space:]]|$)'; then
      decision="allow"
    else
      decision="defer"
    fi
    ;;
esac

# --- append the tagged event (payload re-serialised compact, or truncated on parse failure) ---
PJSON="$(printf '%s' "$PAYLOAD" | python3 -c 'import sys,json
data=sys.stdin.read()
try:
    print(json.dumps(json.loads(data)))
except Exception:
    print(json.dumps(data[:500]))' 2>/dev/null)"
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
