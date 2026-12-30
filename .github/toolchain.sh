#!/usr/bin/env bash
# toolchain.sh [quick]: installs the Rust that rust-toolchain.toml in this folder names. Now and then a download from rust-lang.org stands
# still or trickles, for minutes; it takes 11 to 15 s otherwise. .github/toolchain therefore runs this twice:
# `quick`: one try of 25 s. If that is not through, it fails, and leaves nothing half done.
# Then, with what the cache had (WHOLE=true: all of it was unpacked): if that works, nothing is asked of rust-lang.org. If not, up to three
# tries, each going on from what is downloaded. rustup waits 180 s for more to come, goes on with the rest once by itself, and gives up the
# second time. So: 20 s here, and 40 s for all of it. The last waits as long as rustup does by itself: this fails only where that would.
# (The limits are set here and not in the workflow, as rust-cache has all RUST... variables in the names of the caches.)
set -u
channel=$(sed -n 's/^channel *= *"\(.*\)".*/\1/p' rust-toolchain.toml)
folder() { ls -d "${RUSTUP_HOME:-$HOME/.rustup}/toolchains/$channel"-* 2>/dev/null; }
# What is there in part is no beginning for rustup, nor for the cache. (What rustup has downloaded lies elsewhere, and stays.)
away() { folder | while IFS= read -r f; do rm -rf "$f"; done; }
# With all its parts, and it compiles something. (0: where it is not there, rustup says so and does not install it.)
works() {
  local out how; out=$(mktemp -d) || return
  (export RUSTUP_AUTO_INSTALL=0
    rustc -V && cargo -V && rustfmt -V && cargo clippy -V && echo 'pub fn a() { println!() }' | rustc --crate-type lib --out-dir "$out" -)
  how=$?; rm -rf "$out"; return $how
}
# try STILL ALL: so many seconds without anything more, and for all of it
try() {
  RUSTUP_DOWNLOAD_TIMEOUT=$1 timeout -k 5 "$2" rustup toolchain install && return
  away; return 1
}
if [ "${1:-}" = quick ]; then
  try 20 "${LIMIT:-25}" && exit 0
  echo "::warning::rustup did not get through; now from the cache"; exit 1
fi
if [ -n "$(folder)" ]; then
  [ "${WHOLE:-}" = true ] && works && exit 0
  echo "::warning::the Rust from the cache does not work; installing it"; away
fi
for still in 20 20; do
  try $still "${LIMIT:-40}" && exit 0
  echo "::warning::rustup did not get through; again"; sleep 3
done
exec rustup toolchain install
