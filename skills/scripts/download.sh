#!/bin/sh
# Saves a file of the report: sh download.sh <path from download_report> <where to put it>
# The token never shows.
set +x
if [ "$#" -ne 2 ]; then
  echo "Use: sh download.sh <path from download_report> <where to put it>" >&2
  exit 1
fi
: "${REDTHREAD_URL:?has no address. Set it with /plugin configure redthread@redthread}"
: "${REDTHREAD_TOKEN:?has no token. Set it with /plugin configure redthread@redthread}"
case "$1" in
  /api/*) ;;
  *) echo "The path has to begin with /api/, as download_report gives it." >&2; exit 1 ;;
esac

part="$2.part"
status=$(curl -sS --connect-timeout 20 --max-time 600 -K /dev/fd/3 -o "$part" -w '%{http_code}' "${REDTHREAD_URL%/}$1" 3<<END
header = "Authorization: Bearer $REDTHREAD_TOKEN"
END
)
if [ "$status" != 200 ]; then
  echo "The server refused it: $status $(head -c 400 "$part" 2>/dev/null)" >&2
  rm -f "$part"
  exit 1
fi
mv "$part" "$2" && echo "Saved $2, $(wc -c < "$2" | tr -d ' ') bytes."
