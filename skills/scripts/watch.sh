#!/bin/sh
# Waits for a new ZIP or folder in a folder: sh watch.sh <folder>
# Prints its path once it has stopped growing. What was there at the first start doesn't count.
if [ "$#" -ne 1 ] || [ ! -d "$1" ]; then
  echo "Use: sh watch.sh <folder>" >&2
  exit 1
fi
folder=${1%/}
seen="$folder/.redthread-seen"

names() {
  for path in "$folder"/*; do
    case "$path" in
      *.zip|*.ZIP) kind=-f ;;
      *) kind=-d ;;
    esac
    if [ "$kind" "$path" ]; then printf '%s\n' "${path##*/}"; fi
  done
}

# Changes as long as something is still being written.
state() { ls -lnR "$1" 2>/dev/null | cksum; }

if [ ! -f "$seen" ]; then
  names > "$seen" || exit 1
fi

tries=0
while [ "$tries" -lt 54 ]; do
  new=$(names | grep -vxF -f "$seen" | head -n 1)
  if [ -n "$new" ]; then
    before=$(state "$folder/$new")
    sleep 10
    if [ "$before" = "$(state "$folder/$new")" ]; then
      # The folder that a ZIP is unpacked to isn't new either.
      printf '%s\n' "$new" "${new%.[zZ][iI][pP]}" >> "$seen"
      printf 'New: %s\n' "$folder/$new"
      exit 0
    fi
  else
    sleep 10
  fi
  tries=$((tries + 1))
done
echo "Nothing new yet."
