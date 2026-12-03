# shellcheck shell=bash
# shellcheck disable=SC2034 # variables are used by the scripts sourcing this file
# Shared definitions for the build and test scripts. Source it, do not run it.
# CI and local builds both read the package lists from here.

# Needed by scripts/build-iso.sh (the actual ISO build).
BUILD_PACKAGES=(
	live-build debootstrap ca-certificates
	xorriso squashfs-tools mtools dosfstools
	grub-pc-bin grub-efi-amd64-bin
	syslinux syslinux-common syslinux-utils isolinux
	cpio zstd
)

# Needed by scripts/qemu_smoke.py (the QEMU smoke test).
TEST_PACKAGES=(qemu-system-x86 qemu-utils ovmf python3)

# Needed to build the launcher (Tauri v2). Rust itself comes from rustup.
LAUNCHER_BUILD_PACKAGES=(
	nodejs npm rustup
	build-essential pkg-config ca-certificates file
	libwebkit2gtk-4.1-dev libudev-dev librsvg2-dev libssl-dev
)

# Only needed on a development machine: screenshots of the launcher frontend.
DEV_PACKAGES=(chromium)

# live-build work directory, including the apt package cache. It lives outside
# the checkout: the build runs as root and must not change the ownership of
# files in the repository. Not under /var/tmp, which is cleaned by age.
BUILD_WORK_DIR=/var/cache/console-os-build

die() {
	printf 'ERROR: %s\n' "$*" >&2
	exit 1
}

warn() {
	printf 'WARNING: %s\n' "$*" >&2
}

# Print the packages from the arguments that are not installed.
missing_packages() {
	local pkg
	for pkg in "$@"; do
		if [ "$(dpkg-query -W -f='${db:Status-Status}' "$pkg" 2>/dev/null)" != installed ]; then
			echo "$pkg"
		fi
	done
}
