#!/bin/sh
# Hands the address and the token from the plugin's settings to scripts/upload.sh.
# They never go through the conversation.
set -eu
[ -n "${CLAUDE_ENV_FILE:-}" ] && [ -n "${CLAUDE_PLUGIN_OPTION_TOKEN:-}" ] || exit 0

quoted() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }
umask 077
{
  printf 'export REDTHREAD_URL=%s\n' "$(quoted "${CLAUDE_PLUGIN_OPTION_ADDRESS:-http://localhost:8080}")"
  printf 'export REDTHREAD_TOKEN=%s\n' "$(quoted "$CLAUDE_PLUGIN_OPTION_TOKEN")"
} >> "$CLAUDE_ENV_FILE"
