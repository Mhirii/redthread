# The git rules in docs/development.md, shared by the git hooks.

check_name() { # name
  if echo "$1" | grep -qiE 'claude|anthropic'; then
    echo "refused: \"$1\" names an AI. Use a name without it." >&2
    return 1
  fi
}

check_message() { # message, what it belongs to
  if echo "$1" | grep -qiE 'claude|anthropic'; then
    echo "refused: the message of $2 mentions Claude or Anthropic, file names included" >&2
    return 1
  fi
  if echo "$1" | grep -qiE '^(co-authored-by|signed-off-by|generated (with|by))'; then
    echo "refused: the message of $2 has a signature or co-author line" >&2
    return 1
  fi
  title=$(echo "$1" | head -1)
  if [ "${#title}" -gt 72 ]; then
    echo "refused: the title of $2 is longer than 72 characters" >&2
    return 1
  fi
}
