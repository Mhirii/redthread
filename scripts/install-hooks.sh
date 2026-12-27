#!/bin/sh
# Points git at .githooks. A clone doesn't do it by itself, so `just check` and `just dev` do.
if [ "$(git config --local core.hooksPath)" != .githooks ]; then
  git config --local core.hooksPath .githooks
fi
