#!/usr/bin/env bash
# boxed-tauri.sh: makes `tauri-boxed/`, the Tauri that nightlies are built with (boxed.toml): the crate as Cargo.lock has it, with
# src-tauri/patches/tauri-VERSION.patch on it. As published, Tauri has the whole of tokio's task code compiled once for every
# command of the app; the patch puts the commands into boxes, as Tauri does in a debug build, so that once is enough.
# Fails when Tauri's version changes. Then: see whether the patch is still right for the new one, and name it after that.
set -euo pipefail
cd "$(dirname "$0")/../src-tauri"
version=$(tr -d '\r' < Cargo.lock | grep -A1 -x 'name = "tauri"' | sed -n 's/^version = "\(.*\)"$/\1/p')
patch=$PWD/patches/tauri-$version.patch
[ -f "$patch" ] || { echo "::error::Tauri is $version now, and src-tauri/patches has no patch for it (see .github/boxed-tauri.sh)"; exit 1; }
cargo fetch "$@"
home=${CARGO_HOME:-$HOME/.cargo}; [ ! -x "$(command -v cygpath)" ] || home=$(cygpath -u "$home")
from=("$home"/registry/src/*/"tauri-$version")
[ ${#from[@]} = 1 ] && [ -f "${from[0]}/Cargo.toml" ]
to=../tauri-boxed; rm -rf "$to"; cp -Rp "${from[0]}" "$to"
tr -d '\r' < "$patch" | patch -d "$to" -p1 --fuzz=0 --no-backup-if-mismatch
# (the build script of a crate in a folder is run again for any file with a newer date, and all that uses the crate compiled again)
find "$to" -type f -exec touch -t 200101010000 {} +
cargo fetch --config boxed.toml "$@"
if grep -q '^source' <(tr -d '\r' < Cargo.lock | grep -A2 -x 'name = "tauri"'); then echo "::error::cargo does not take the patched Tauri"; exit 1; fi
