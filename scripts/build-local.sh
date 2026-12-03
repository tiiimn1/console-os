#!/bin/bash
# Build the ISO in WSL2 (Debian trixie) and copy it to Windows for VMware.
# The build itself is scripts/build-iso.sh, the same script CI runs.
#
# Usage: scripts/build-local.sh [--clean | --copy-only]
#   --clean      delete the apt package cache first and build from scratch
#   --copy-only  do not build, only copy the existing ISO to VM_ISO_PATH
#
# Environment:
#   VM_ISO_PATH  where to copy the ISO after a successful build
#                (default: /mnt/c/VMs/console-os.iso)
#
# Run it as your normal user; it calls sudo for the build.
#
# Output: out/console-os-amd64.iso, the log in out/build-local.log and one
# line per successful build in out/build-times.log.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=scripts/lib/common.sh
. "$repo_root/scripts/lib/common.sh"
# shellcheck source=scripts/lib/local-checks.sh
. "$repo_root/scripts/lib/local-checks.sh"
# shellcheck source=scripts/lib/vm-iso.sh
. "$repo_root/scripts/lib/vm-iso.sh"

usage="usage: scripts/build-local.sh [--clean | --copy-only]"
clean=0
copy_only=0
for arg in "$@"; do
	case "$arg" in
	--clean) clean=1 ;;
	--copy-only) copy_only=1 ;;
	-h | --help)
		echo "$usage"
		exit 0
		;;
	*) die "unknown argument: $arg ($usage)" ;;
	esac
done
[ "$clean" -eq 0 ] || [ "$copy_only" -eq 0 ] || die "$usage"

vm_iso_path="${VM_ISO_PATH:-/mnt/c/VMs/console-os.iso}"
iso="$repo_root/out/console-os-amd64.iso"

if [ "$copy_only" -eq 1 ]; then
	publish_vm_iso "$iso" "$vm_iso_path"
	exit
fi

[ "$(id -u)" -ne 0 ] || die "run this as your normal user, not with sudo; it calls sudo itself"

check_wsl2
check_host_distro
check_repo_location "$repo_root"
check_free_space "$BUILD_WORK_DIR" 15
check_free_space "$repo_root" 3
check_windows_drive_space 15
check_packages "${BUILD_PACKAGES[@]}" "${LAUNCHER_BUILD_PACKAGES[@]}"

# Ask for the sudo password now, in the foreground.
if ! sudo -n true 2>/dev/null; then
	[ -t 0 ] || die "sudo needs a password and there is no terminal to ask on. Run scripts/build-local.sh in a WSL terminal."
	sudo -v || die "the build needs root (live-build creates a chroot), sudo failed"
fi

mkdir -p "$repo_root/out"
log="$repo_root/out/build-local.log"
args=()
kind=cached
if [ "$clean" -eq 1 ]; then
	args+=(--clean)
	kind=clean
elif ! sudo test -d "$BUILD_WORK_DIR/cache"; then
	kind=clean
fi

echo "Starting a $kind build, log: $log"
# Never leave an old ISO that could be mistaken for the result of this build.
rm -f "$iso" "$iso.sha256"
start=$SECONDS
if ! sudo "$repo_root/scripts/build-iso.sh" "${args[@]}" 2>&1 | tee "$log"; then
	die "the build failed, see $log. If the cache is damaged, retry with --clean."
fi
elapsed=$((SECONDS - start))
duration="$((elapsed / 60))m$((elapsed % 60))s"

echo "$(date -Iseconds) $kind $duration" >>"$repo_root/out/build-times.log"
echo
echo "Build finished: $kind build took $duration"
echo "ISO: $iso"

publish_vm_iso "$iso" "$vm_iso_path"
