#!/bin/bash
# Build the ISO. This is the one build path for CI and local builds; it must
# run as root on Debian trixie (amd64):
#
#   CI:    in a privileged debian:trixie container,
#          see .github/workflows/build-iso.yml
#   local: through scripts/build-local.sh (WSL2)
#
# Usage: build-iso.sh [--clean]
#   --clean  delete the package and bootstrap cache first
#
# The build runs in /var/cache/console-os-build on a copy of iso/, so the
# checkout is never modified. That directory keeps live-build's apt package
# cache between builds.
#
# Output: out/console-os-amd64.iso and out/console-os-amd64.iso.sha256
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=scripts/lib/common.sh
. "$repo_root/scripts/lib/common.sh"

clean=0
for arg in "$@"; do
	case "$arg" in
	--clean) clean=1 ;;
	*) die "unknown argument: $arg (usage: build-iso.sh [--clean])" ;;
	esac
done

[ "$(id -u)" -eq 0 ] || die "build-iso.sh must run as root (locally: use scripts/build-local.sh)"

arch="$(dpkg --print-architecture)"
if [ "$arch" != "amd64" ]; then
	cat >&2 <<EOF
build-iso.sh must run on an amd64 (x86_64) Debian system, not $arch.
The BIOS/UEFI boot loader packages (grub-pc-bin, grub-efi-amd64-bin,
syslinux) only exist for x86. On an Apple Silicon Mac, Docker pulls the
arm64 debian:trixie image, so the build cannot work there.
Build the ISO in GitHub Actions instead (push, then: gh run watch).
EOF
	exit 1
fi

# live-build mounts proc, sysfs, devpts, ... inside its chroot. In a private
# mount namespace those can never reach the host, and they disappear with the
# build even if it is interrupted.
if [ "${CONSOLE_OS_PRIVATE_MOUNTS:-}" != 1 ]; then
	exec env CONSOLE_OS_PRIVATE_MOUNTS=1 \
		unshare --mount --propagation private -- "$repo_root/scripts/build-iso.sh" "$@"
fi

umask 022
export DEBIAN_FRONTEND=noninteractive

# The CI container starts without any build tools. Local builds have them
# already (build-local.sh checks), so the host system is left alone.
missing="$(missing_packages "${BUILD_PACKAGES[@]}" "${LAUNCHER_BUILD_PACKAGES[@]}")"
if [ -n "$missing" ]; then
	apt-get update
	# shellcheck disable=SC2086 # one package name per word
	apt-get install -y --no-install-recommends $missing
fi

# The launcher is built as the user who owns the checkout (the one who called
# sudo), so that nothing in the repository ends up owned by root.
if [ "${SUDO_UID:-0}" -ne 0 ]; then
	home="$(getent passwd "$SUDO_USER" | cut -d: -f6)"
	runuser -u "$SUDO_USER" -- env HOME="$home" "$repo_root/scripts/build-launcher.sh"
else
	"$repo_root/scripts/build-launcher.sh"
fi

work="$BUILD_WORK_DIR"
mkdir -p "$work"
exec 9>"$work/.lock"
flock -n 9 || die "another build is already using $work"

# fetch_pinned <url> <sha256>
# Download <url> into $work/downloads (cached between builds) unless the
# cached copy matches <sha256>, refuse it if it does not match, and print its
# path.
fetch_pinned() {
	local url="$1" sha256="$2" file
	file="$work/downloads/${url##*/}"
	mkdir -p "$work/downloads"
	if ! echo "$sha256  $file" | sha256sum --quiet --status -c - 2>/dev/null; then
		echo "Downloading ${url##*/} ..." >&2
		curl -fsSL --retry 3 -o "$file.part" "$url"
		echo "$sha256  $file.part" | sha256sum --quiet -c - >&2 ||
			die "download does not match the pinned SHA256: $url"
		mv "$file.part" "$file"
	fi
	echo "$file"
}

# install_shadps4 <directory>
# Download the pinned shadPS4 release, check its SHA256 and unpack the
# AppImage inside it into <directory>. Unpacking at build time means the image
# needs no FUSE to run it.
install_shadps4() {
	local dest="$1" zip tmp appimage offset
	zip="$(fetch_pinned "$SHADPS4_URL" "$SHADPS4_SHA256")"
	tmp="$(mktemp -d)"
	python3 -I -m zipfile -e "$zip" "$tmp"
	appimage="$tmp/Shadps4-sdl.AppImage"
	[ -f "$appimage" ] || die "the shadPS4 release no longer contains Shadps4-sdl.AppImage"
	# A type-2 AppImage is an ELF runtime with a squashfs appended: the
	# filesystem starts where the ELF section header table ends.
	offset=$(($(od -An -t u8 -j 40 -N 8 "$appimage") + \
		$(od -An -t u2 -j 58 -N 2 "$appimage") * $(od -An -t u2 -j 60 -N 2 "$appimage")))
	rm -rf "$dest"
	# unsquashfs creates the target directory, but not its parents.
	mkdir -p "$(dirname "$dest")"
	unsquashfs -q -no-xattrs -o "$offset" -d "$dest" "$appimage" >/dev/null
	rm -rf "$tmp"
	chown -R root:root "$dest"
	chmod -R u+rwX,go=rX "$dest"
	[ -x "$dest/AppRun" ] && [ -x "$dest/usr/bin/shadps4" ] ||
		die "unexpected layout of the shadPS4 AppImage"
}

# stage_nvidia <directory>
# Download the pinned NVIDIA driver packages into <directory> of the chroot
# (config/includes.chroot/...). The chroot hook 0300-nvidia installs them,
# builds the kernel module and deletes the directory again.
stage_nvidia() {
	local dest="$1" pin file sha256 cached
	mkdir -p "$dest"
	for pin in "${NVIDIA_DEBS[@]}"; do
		file="${pin% *}"
		sha256="${pin#* }"
		cached="$(fetch_pinned "$NVIDIA_REPO/$file" "$sha256")"
		cp "$cached" "$dest/$file"
	done
	echo "$NVIDIA_VERSION" >"$dest/VERSION"
}

# Fresh copy of the live-build configuration. Everything copied into the image
# (config/includes.chroot, hooks) is owned by root, with modes that do not
# depend on the umask of the checkout.
rm -rf "$work/auto" "$work/config"
cp -R "$repo_root/iso/auto" "$repo_root/iso/config" "$work/"
chmod -R u=rwX,go=rX "$work/auto" "$work/config"
install -D -m 0755 "$repo_root/out/console-launcher" \
	"$work/config/includes.chroot/usr/local/bin/console-launcher"
doc="$work/config/includes.chroot/usr/share/doc/console-launcher"
mkdir -p "$doc"
cp "$repo_root"/out/launcher-licenses/* "$doc/"

install_shadps4 "$work/config/includes.chroot/opt/shadps4"
doc="$work/config/includes.chroot/usr/share/doc/shadps4"
mkdir -p "$doc"
cat >"$doc/README" <<EOF
shadPS4 $SHADPS4_VERSION, unpacked from the upstream release:
  $SHADPS4_URL
  SHA256 $SHADPS4_SHA256

shadPS4 is free software under the GNU General Public License, version 2
(see /usr/share/common-licenses/GPL-2). Its complete source code for this
exact release:
  https://github.com/shadps4-emu/shadPS4/tree/$SHADPS4_COMMIT
  https://github.com/shadps4-emu/shadPS4/archive/$SHADPS4_COMMIT.tar.gz

The libraries bundled in /opt/shadps4/usr/lib and /opt/shadps4/usr/optional
keep their own licenses; see /opt/shadps4/usr/share/doc and THIRD_PARTY.md
of console-os.
EOF

stage_nvidia "$work/config/includes.chroot/var/cache/console-os-nvidia"

chmod 0755 "$work"/auto/* "$work"/config/hooks/normal/*.hook.chroot \
	"$work"/config/includes.chroot/usr/local/bin/* \
	"$work"/config/includes.chroot/usr/lib/console-os/* \
	"$work"/config/includes.chroot/etc/initramfs-tools/hooks/*

cd "$work"
# A plain `lb clean` removes the previous chroot and image but keeps cache/.
if [ "$clean" -eq 1 ]; then
	lb clean --purge
else
	lb clean
fi
rm -f ./*.iso
lb config
lb build

iso="$(find . -maxdepth 1 -name '*.iso' | head -n1)"
[ -n "$iso" ] || die "lb build finished without producing an ISO"

# verify_graphics
# Check the finished image (the chroot it was made from, and the initramfs
# that boots it) for what gpu-setup relies on:
# - the NVIDIA module is there, for the image's kernel, in the pinned version;
#   nouveau is there too (Safe graphics);
# - the initramfs contains neither nouveau nor nvidia, nor NVIDIA firmware,
#   loads no GPU module unconditionally (conf/modules), and carries the
#   blacklist, so nothing can load nouveau before gpu-setup runs;
# - the compilers are gone again.
verify_graphics() {
	local chroot="$work/chroot" initrd kver list tmp found
	set -- "$work"/binary/live/initrd.img-*
	[ $# -eq 1 ] && [ -f "$1" ] || die "expected one initrd in binary/live, found: $*"
	initrd="$1"
	kver="${initrd##*/initrd.img-}"
	echo "Checking graphics drivers and initramfs for kernel $kver ..."

	# Tools in the chroot need /dev (only in this private mount namespace).
	mount --bind /dev "$chroot/dev"
	tmp="$(chroot "$chroot" mktemp -d)"
	cp "$initrd" "$chroot$tmp/initrd.img"

	found="$(chroot "$chroot" modinfo -k "$kver" -F version nvidia)" ||
		die "the image has no nvidia module for $kver"
	[ "$found" = "$NVIDIA_VERSION" ] || die "nvidia module is $found, expected $NVIDIA_VERSION"
	chroot "$chroot" modinfo -k "$kver" -n nouveau >/dev/null ||
		die "the image has no nouveau module (needed for Safe graphics)"
	for tool in gcc g++ cc; do
		[ -z "$(chroot "$chroot" sh -c "command -v $tool")" ] ||
			die "$tool is still installed in the image"
	done

	list="$(chroot "$chroot" lsinitramfs "$tmp/initrd.img")" || die "lsinitramfs failed"
	found="$(echo "$list" | grep -E '(^|/)(nouveau|nova[-_][a-z]+|nvidia[^/]*)\.ko|/firmware/nvidia(/|$)' || true)"
	[ -z "$found" ] || die "the initramfs contains NVIDIA drivers or firmware:
$found"
	chroot "$chroot" unmkinitramfs "$tmp/initrd.img" "$tmp/x" || die "unmkinitramfs failed"
	found="$(find "$chroot$tmp/x" -path '*/etc/modprobe.d/console-os-gpu.conf')"
	[ -n "$found" ] && grep -qx 'blacklist nouveau' $found ||
		die "the initramfs lacks /etc/modprobe.d/console-os-gpu.conf with 'blacklist nouveau'"
	# conf/modules: modules the initramfs loads unconditionally.
	found="$(find "$chroot$tmp/x" -path '*/conf/modules' -exec grep -hE '^(nouveau|nova|nvidia)' {} + || true)"
	[ -z "$found" ] || die "the initramfs force-loads: $found"

	echo "Graphics check passed: nvidia $NVIDIA_VERSION for $kver; initramfs without nouveau/nvidia, with the blacklist."
	echo "Space used by the NVIDIA driver in the image:"
	chroot "$chroot" du -sh "/usr/src/nvidia-$NVIDIA_VERSION" /var/lib/dkms \
		"/usr/lib/modules/$kver/updates" /usr/lib/firmware/nvidia/"$NVIDIA_VERSION" || true
	chroot "$chroot" sh -c 'du -ch /usr/lib/x86_64-linux-gnu/libnvidia-* /usr/lib/x86_64-linux-gnu/lib*_nvidia.so.* | tail -n1' || true
	echo "initramfs: $(du -h "$initrd" | cut -f1)"

	rm -rf "${chroot:?}$tmp"
	umount "$chroot/dev"
}
verify_graphics

mkdir -p "$repo_root/out"
mv "$iso" "$repo_root/out/console-os-amd64.iso"
cd "$repo_root/out"
sha256sum console-os-amd64.iso >console-os-amd64.iso.sha256
# Hand the results to the owner of the checkout, not to root.
chown --reference="$repo_root" . console-os-amd64.iso console-os-amd64.iso.sha256
cat console-os-amd64.iso.sha256
ls -lh console-os-amd64.iso
