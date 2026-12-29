#!/bin/sh
# Sends a file that upload_file announced: sh upload.sh <file ID> <path>
# Run it again if it stops: it sends only what is missing. The token never shows.
set +x
if [ "$#" -ne 2 ] || [ ! -f "$2" ]; then
  echo "Use: sh upload.sh <file ID from upload_file> <path of the file>" >&2
  exit 1
fi
file=$2
: "${REDTHREAD_URL:?has no address. Set it with /plugin configure redthread@redthread}"
: "${REDTHREAD_TOKEN:?has no token. Set it with /plugin configure redthread@redthread}"
url="${REDTHREAD_URL%/}/api/files/$1"

# Prints the answer, a space and the status. No list of processes shows the token.
call() {
  curl -sS --connect-timeout 20 --max-time 600 -K /dev/fd/3 -w ' %{http_code}' "$@" 3<<END
header = "Authorization: Bearer $REDTHREAD_TOKEN"
END
}

# Ends the script, unless trying again can help.
check() {
  case "${1##* }" in
    2??|000|408|409|429|5??) ;;
    *) echo "The server refused it: $1" >&2; exit 1 ;;
  esac
}

tries=0
while :; do
  answer=$(call -d '' "$url/complete")
  check "$answer"
  if [ "${answer##* }" = 200 ]; then
    echo "The whole file arrived."
    exit 0
  fi
  tries=$((tries + 1))
  if [ "$tries" -gt 7 ]; then
    echo "It doesn't go on: $answer. Run this again later." >&2
    exit 1
  fi
  [ "$tries" -eq 1 ] || sleep $((tries * 5))
  for number in $(printf '%s\n' "$answer" | sed -n 's/.*"missing":\[\([0-9,]*\)\].*/\1/p' | tr , ' '); do
    sent=$(dd if="$file" bs=8388608 skip=$((number - 1)) count=1 2>/dev/null |
      call -X PUT -H 'Content-Type: application/octet-stream' --data-binary @- "$url/parts/$number")
    check "$sent"
    [ "${sent##* }" = 204 ] || break
    tries=0
  done
done
