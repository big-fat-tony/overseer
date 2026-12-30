#!/usr/bin/env bash
# unpack.sh: unpacks the crates that came with the cache, eight side by side. cargo would do it by itself, but one after another: some 20 s on
# GitHub's Windows machines, and a minute on one with a slow disk. Only a head start: `cargo fetch` comes after it, and does again what lacks
# cargo's own mark for a whole one. So this never fails. (All files keep the dates they have in the crates, or 1970: were one of today,
# the build scripts would run again.)
set -uo pipefail
home=${CARGO_HOME:-$HOME/.cargo}; [ ! -x "$(command -v cygpath)" ] || home=$(cygpath -u "$home")
# Windows' own tar, by its whole path: bash there finds the one of Git first, which is slow with many small files.
tar=tar; [ ! -x /c/Windows/System32/tar.exe ] || tar=/c/Windows/System32/tar.exe

# One of the rows, in the folder of the sources: all its crates through one tar, as starting a program takes longer than most of them.
# (No path here has a drive in it: some tars take what is before a colon for the name of a computer.)
row() {
  local all=() crate
  # (what is there already is left alone)
  while read -r crate; do [ -e "$crate" ] || all+=("$crate"); done < <(awk -v n="$1" -v of="$rows" 'NR % of == n' "$list")
  [ ${#all[@]} -gt 0 ] || return 0
  if (cd "../../cache/$index" && cat "${all[@]/%/.crate}") | "$tar" -xzf - --ignore-zeros; then
    # (cargo's mark comes last, and only for a whole one)
    for crate in "${all[@]}"; do if [ -f "$crate/Cargo.toml" ]; then printf '{"v":1}' > "$crate/.cargo-ok"; else rm -rf "./$crate"; fi; done
  else
    echo "${#all[@]} crates are left to cargo"; rm -rf "${all[@]/#/./}"
  fi
}

rows=${AT_ONCE:-8} list=$(mktemp)
for from in "$home"/registry/cache/*/; do
  index=$(basename "$from"); to=$home/registry/src/$index
  if ! { [ -d "$from" ] && mkdir -p "$to" && cd "$to"; }; then continue; fi
  # (by size, so that all rows are about as long)
  (cd "$from" && ls -S) | sed -n 's/\.crate$//p' > "$list"
  for ((n = 0; n < rows; n++)); do row $n & done
  wait
done
rm -f "$list"
# (to see in the log whether this is worth it: with what cargo does after it, it should be less than the 20 s that cargo took alone)
echo "unpacked in $SECONDS s"
exit 0
