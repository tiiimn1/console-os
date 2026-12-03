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
chmod 0755 "$work"/auto/* "$work"/config/hooks/normal/*.hook.chroot \
	"$work"/config/includes.chroot/usr/local/bin/*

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
