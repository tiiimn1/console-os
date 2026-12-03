#!/bin/bash
# One-time setup of a development machine (Debian trixie, WSL2): install all
# packages needed to build the launcher and the ISO and to test it.
#
# Usage: sudo scripts/setup-dev.sh
#
# This does not install a Rust toolchain: rustup fetches the version pinned in
# launcher/src-tauri/rust-toolchain.toml for your user, without root.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=scripts/lib/common.sh
. "$repo_root/scripts/lib/common.sh"

[ "$(id -u)" -eq 0 ] || die "this installs packages: sudo scripts/setup-dev.sh"

apt-get update
apt-get install -y --no-install-recommends \
	"${LAUNCHER_BUILD_PACKAGES[@]}" "${DEV_PACKAGES[@]}" \
	"${BUILD_PACKAGES[@]}" "${TEST_PACKAGES[@]}"
