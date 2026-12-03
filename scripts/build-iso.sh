#!/bin/bash
# Build the ISO. Must run as root on Debian trixie (CI runs it in a
# privileged debian:trixie container, see .github/workflows/build-iso.yml):
#
#   docker run --rm --privileged -v "$PWD:/src" -w /src debian:trixie \
#     scripts/build-iso.sh
#
# Output: out/console-os-amd64.iso and out/console-os-amd64.iso.sha256
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
	echo "build-iso.sh must run as root (inside the build container)" >&2
	exit 1
fi

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo_root"

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
	live-build debootstrap ca-certificates \
	xorriso squashfs-tools mtools dosfstools \
	grub-pc-bin grub-efi-amd64-bin \
	syslinux syslinux-common syslinux-utils isolinux \
	cpio zstd

# Files from the checkout belong to the CI runner's uid; anything copied into
# the image (config/includes.chroot, hooks) must be owned by root.
chown -R root:root iso/config iso/auto
chmod 0755 iso/auto/* iso/config/hooks/normal/*.hook.chroot \
	iso/config/includes.chroot/usr/local/bin/*

cd iso
lb clean --purge
lb config
lb build

iso="$(ls -1 ./*.iso | head -n1)"
mkdir -p "$repo_root/out"
mv "$iso" "$repo_root/out/console-os-amd64.iso"
cd "$repo_root/out"
sha256sum console-os-amd64.iso > console-os-amd64.iso.sha256
cat console-os-amd64.iso.sha256
ls -lh console-os-amd64.iso
