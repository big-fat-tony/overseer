#!/usr/bin/env bash
# left-out.sh [DIR]: the everyday tests run with `cargo test --workspace --lib`, which builds no program. A test outside the
# libraries would never run: this names it and ends with a fault. DIR: src-tauri.
set -euo pipefail
cd "${1:-src-tauri}"
bad=
# programs, examples and build scripts
files=$(find . -name target -prune -o \( -path '*/src/main.rs' -o -path '*/src/bin/*.rs' -o -path '*/examples/*.rs' -o -name build.rs \) -print)
for f in $files; do
  if grep -nE '^[[:space:]]*#!?\[(cfg\(.*\btest\b|([a-z_]+::)*test\b)' "$f"; then bad+=" $f"; fi
done
# folders of tests of their own
for d in $(find . -name target -prune -o -type d \( -name tests -o -name benches \) -print | grep -v '/src/' || true); do
  echo "a folder of tests"; bad+=" $d"
done
# examples in comments (a block that says it is text is none)
while IFS= read -r f; do
  if awk '/^[[:space:]]*\/\/[\/!][[:space:]]*```/ { if (open) open = 0; else { open = 1; if ($0 !~ /```(text|ignore|toml|json|sh)/) { print FILENAME ":" FNR ": " $0; found = 1 } } } END { exit !found }' "$f"; then bad+=" $f"; fi
done < <(find . -name target -prune -o -name '*.rs' -print)
if [ -n "$bad" ]; then echo "::error::cargo test --lib would not run the tests in:$bad. Move them into a library"; exit 1; fi
echo "no test outside the libraries"
