#!/bin/sh
# Starts a hook with a PATH that has cargo and node. Usage: run.sh <hook>.mjs
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../../scripts/path.sh"
exec node "$here/$1"
