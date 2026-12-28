#!/usr/bin/env bash
# compiled.sh LOG CRATE...: fails unless cargo's log (-v) shows that each crate was compiled, and none taken as it was
set -euo pipefail
log=$(sed -E $'s/\x1b\\[[0-9;]*m//g' "$1" | tr -d '\r'); shift
for c in "$@"; do
  if ! grep -qE "^ *Compiling $c v" <<< "$log" || grep -qE "^ *Fresh $c v" <<< "$log"; then
    echo "::error::$c was not compiled for this release"; exit 1
  fi
done
echo "compiled for this release: $*"
