#!/usr/bin/env bash
# ort-in-place.sh DIR...: ort-sys has cargo watch the DLLs that it puts into these folders (target/release, its examples and deps):
# links to its own download. Some of them are missing after a cache, and the download is a moment younger than the build that made
# it: either way ort was compiled again each time, and all that uses it after it. So the download gets an old date, and what is
# missing is put back. Nothing to do without a download.
set -euo pipefail
shopt -s nullglob
for dll in "${ORT:-$HOME/AppData/Local/ort.pyke.io}"/dfbin/*/*/*.dll; do
  touch -t 200101010000 "$dll"
  for dir in "$@"; do
    mkdir -p "$dir"; to=$dir/${dll##*/}
    [ -e "$to" ] || { rm -f "$to"; cp -p "$dll" "$to"; }
    ls -lL "$to"
  done
done
