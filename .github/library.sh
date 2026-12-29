#!/usr/bin/env bash
# library.sh: the sum of all that the app's library (src-tauri/app) and our other crates in it are compiled from. release.yml takes them as
# compiled under this name, caches.yml makes them. Not in it: what is new in every version (src-tauri/src/main.rs brings that).
# The sum only says which to fetch. Whether they fit is for cargo to say: it looks at the content of every source, and compiles what is not the same.
set -euo pipefail
cd "$(dirname "$0")/.."
git ls-files -s -- src-tauri viewer/crates/format viewer/crates/mouse viewer/Cargo.toml changes/tool .github/boxed-tauri.sh .github/library.sh \
  ':!src-tauri/src/main.rs' ':!src-tauri/build.rs' ':(exclude,glob)src-tauri/*.json' ':!src-tauri/icons' ':!src-tauri/capabilities' | sha256sum | cut -d' ' -f1
