#!/usr/bin/env bash
# toolchain.sh: installs the Rust that rust-toolchain.toml in this folder names. Now and then a download from rust-lang.org stands still
# for minutes. rustup waits 180 s for more to come, goes on with the rest once by itself, and gives up the second time. So: 20 s here, and
# up to three tries, each going on from what is there. The last waits as long as rustup does by itself: this fails only where that would.
# (The limit is set here and not in the workflow, as rust-cache has all RUST... variables in the names of the caches.)
set -u
for wait in 20 20; do
  RUSTUP_DOWNLOAD_TIMEOUT=$wait rustup toolchain install && exit 0
  echo "::warning::rustup did not get through; again"; sleep 3
done
exec rustup toolchain install
