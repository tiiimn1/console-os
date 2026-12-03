#!/bin/bash
# Build the launcher release binary into out/console-launcher. build-iso.sh
# runs this for CI and local builds; it needs no root.
#
# Usage: scripts/build-launcher.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"

cd "$repo_root/launcher"
# Exactly the versions in package-lock.json and Cargo.lock.
npm ci --no-fund --no-audit
npm test
(cd src-tauri && cargo test --locked)
npm run tauri build -- --no-bundle -- --locked

mkdir -p "$repo_root/out"
install -m 0755 src-tauri/target/release/console-launcher "$repo_root/out/console-launcher"
ls -lh "$repo_root/out/console-launcher"
