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
	curl python3
)

# Needed by scripts/qemu_smoke.py (the QEMU smoke test); mtools writes the
# test USB stick of scripts/smoke_games.py.
TEST_PACKAGES=(qemu-system-x86 qemu-utils ovmf python3 mtools)

# Needed to build the launcher (Tauri v2). Rust itself comes from rustup.
LAUNCHER_BUILD_PACKAGES=(
	nodejs npm rustup
	build-essential pkg-config ca-certificates file
	libwebkit2gtk-4.1-dev libudev-dev librsvg2-dev libssl-dev
)

# Only needed on a development machine: screenshots of the launcher frontend.
DEV_PACKAGES=(chromium)

# shadPS4, the emulator. A pinned upstream release, checked against its
# SHA256 and unpacked into the image by scripts/build-iso.sh. When changing
# the version, update all four values and THIRD_PARTY.md.
SHADPS4_VERSION=0.21.0
SHADPS4_COMMIT=11557f2eb60b3b00712c8887c30852de7615d6df
SHADPS4_URL=https://github.com/shadps4-emu/shadPS4/releases/download/v.0.21.0/shadps4-linux-sdl-0.21.0.zip
SHADPS4_SHA256=7c41c58254461d742b5edf564e23795697b63e9e46de11d0e1ed67bd2cbaae68

# The proprietary NVIDIA driver (open kernel modules, needed for GeForce RTX 50
# series cards). One pinned release from NVIDIA's Debian 13 repository: the
# .debs are downloaded by scripts/build-iso.sh, refused unless they match the
# SHA256 below, and installed by iso/config/hooks/normal/0300-nvidia.hook.chroot,
# which builds the kernel module for the image's kernel with DKMS.
# To change the version: scripts/nvidia-pins.py <version> prints the list
# (after checking NVIDIA's signed index); update THIRD_PARTY.md too
# (scripts/nvidia-pins.py <version> --markdown).
NVIDIA_VERSION=595.112.13
NVIDIA_REPO=https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64
# "<file> <sha256>"; nvidia-driver-cuda is only unpacked for nvidia-smi.
NVIDIA_DEBS=(
	"nvidia-kernel-open-dkms_595.112.13-1_amd64.deb 4583d265a878c743f89baff901c6470c1ec060b7c166bfe83739159c530417ae"
	"firmware-nvidia-gsp_595.112.13-1_amd64.deb 33d967b6f6200a28bdfec170b89674eb5de44b91101cbf4a70112494495c6106"
	"nvidia-kernel-support_595.112.13-1_amd64.deb 6f3e844380363b111cc995f48861c2b120f08d4d193b93500037cfd949a4570c"
	"nvidia-modprobe_595.112.13-1_amd64.deb ecb178dd79cbbf75a8ab717667425a1c99bf2544bbed9b75cc8bd98bab57f4a5"
	"libnvidia-eglcore_595.112.13-1_amd64.deb 6078bc02a1275c589337142379ded4fe8d8a0c1c8ac2a0e9d19267f39ea4029a"
	"libnvidia-glcore_595.112.13-1_amd64.deb 71f5a8a418dbe93c2b14fb42608c1299f2438b7c3927d8d1aea1cd257d28eab3"
	"libnvidia-glvkspirv_595.112.13-1_amd64.deb 54ead92e563e539d0c77e0f36b064c252ba5a7da8f3e7eea1f34f78b1c0b7e91"
	"libnvidia-gpucomp_595.112.13-1_amd64.deb dafaf2263083f61e2758d0390d6fde7bf1da89795936aa7ba7a8f2fc4ee1b55c"
	"libnvidia-ml1_595.112.13-1_amd64.deb 2b6362df6c5d350c549294a3a0953d2eaf36c72f0fb7478deb8c0ab467e39efc"
	"libnvidia-rtcore_595.112.13-1_amd64.deb 279cb25c52e4a238c8854ff6b160f85d404152b6f31eb0c46cbefa9f49fe4c34"
	"libnvidia-allocator1_595.112.13-1_amd64.deb 3aec7a61d5e091a3516a41bb74cd4e7b23c3d79f715be21ccdbb17c545efdef9"
	"libegl-nvidia0_595.112.13-1_amd64.deb 25fa68e4d1d5e0e887f80ef44755acce561a7d27569238d2b451c2d7049491b3"
	"nvidia-egl-icd_595.112.13-1_amd64.deb 1c06324ecb0f922272728fec105d0a75c311787d9fb8f91425df1ed65fd9e977"
	"libgles-nvidia2_595.112.13-1_amd64.deb c54bf511b2983eba7b99aedcf3427760c4363bdc536a516730ca8db1b2dabd41"
	"libglx-nvidia0_595.112.13-1_amd64.deb a3ca83c6bdec51f9a1cbf8ced55afbd14b7866eb52809d88da6c403ab5892bcf"
	"nvidia-vulkan-icd_595.112.13-1_amd64.deb af3365b628364e35bdecbd76d087986af5a5ae57de3be2de2bc25bcbd54578eb"
	"nvidia-driver-cuda_595.112.13-1_amd64.deb 49674b4c8ac47efa2dd87dcd271e5ad5d274e400e00d8c4b647951db72358079"
	"libnvidia-egl-gbm1_1.1.4-2_amd64.deb 85f75639d0b564aa950579db92e0a05316c1229139ea3be9221650267cd120a7"
	"libnvidia-egl-wayland21_1.0.2-1_amd64.deb 9d2a85edbb4cdf726b505ae62565225dc971b34da956a5d36966860099e25c1c"
)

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
