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

# install_shadps4 <directory>
# Download the pinned shadPS4 release (cached between builds), check its
# SHA256 and unpack the AppImage inside it into <directory>. Unpacking at
# build time means the image needs no FUSE to run it.
install_shadps4() {
	local dest="$1" downloads="$work/downloads" zip tmp appimage offset
	zip="$downloads/shadps4-linux-sdl-$SHADPS4_VERSION.zip"
	mkdir -p "$downloads"
	if ! echo "$SHADPS4_SHA256  $zip" | sha256sum --quiet --status -c - 2>/dev/null; then
		echo "Downloading shadPS4 $SHADPS4_VERSION ..."
		curl -fsSL --retry 3 -o "$zip.part" "$SHADPS4_URL"
		echo "$SHADPS4_SHA256  $zip.part" | sha256sum --quiet -c - ||
			die "shadPS4 download does not match the pinned SHA256 ($SHADPS4_URL)"
		mv "$zip.part" "$zip"
	fi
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

chmod 0755 "$work"/auto/* "$work"/config/hooks/normal/*.hook.chroot \
	"$work"/config/includes.chroot/usr/local/bin/* \
	"$work"/config/includes.chroot/usr/lib/console-os/*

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

mkdir -p "$repo_root/out"
mv "$iso" "$repo_root/out/console-os-amd64.iso"
cd "$repo_root/out"
sha256sum console-os-amd64.iso >console-os-amd64.iso.sha256
# Hand the results to the owner of the checkout, not to root.
chown --reference="$repo_root" . console-os-amd64.iso console-os-amd64.iso.sha256
cat console-os-amd64.iso.sha256
ls -lh console-os-amd64.iso
