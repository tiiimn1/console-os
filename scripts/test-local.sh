#!/bin/bash
# Boot the locally built ISO in QEMU and take a screenshot, using the same
# scripts/qemu_smoke.py as the CI smoke test.
#
# Usage: scripts/test-local.sh [--iso PATH] [MODE...]
#   MODE: bios, uefi, uefi-secureboot, bios-safe-graphics,
#         uefi-safe-graphics (default: all five)
#
# The uefi mode also tests the game library: USB import, a failing game
# (real shadPS4) and force quit (qemu_smoke.py --games). The *-safe-graphics
# modes boot the "Safe graphics (open drivers)" menu entry.
#
# First runs scripts/test-gpu-setup.sh (the GPU driver choice, no QEMU).
#
# Uses KVM when /dev/kvm exists, otherwise slow TCG emulation.
# Screenshots and serial logs are written to smoke/.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=scripts/lib/common.sh
. "$repo_root/scripts/lib/common.sh"
# shellcheck source=scripts/lib/local-checks.sh
. "$repo_root/scripts/lib/local-checks.sh"

usage="usage: scripts/test-local.sh [--iso PATH] [bios|uefi|uefi-secureboot|bios-safe-graphics|uefi-safe-graphics ...]"
iso="$repo_root/out/console-os-amd64.iso"
modes=()
while [ $# -gt 0 ]; do
	case "$1" in
	--iso)
		[ $# -ge 2 ] || die "$usage"
		iso="$2"
		shift
		;;
	bios | uefi | uefi-secureboot | bios-safe-graphics | uefi-safe-graphics) modes+=("$1") ;;
	-h | --help)
		echo "$usage"
		exit 0
		;;
	*) die "unknown argument: $1 ($usage)" ;;
	esac
	shift
done
[ ${#modes[@]} -gt 0 ] || modes=(bios uefi uefi-secureboot bios-safe-graphics uefi-safe-graphics)

"$repo_root/scripts/test-gpu-setup.sh"

check_wsl2
check_repo_location "$repo_root"
check_free_space "$repo_root" 2
check_packages "${TEST_PACKAGES[@]}"
[ -f "$iso" ] || die "no ISO at $iso. Build it first: scripts/build-local.sh"

if [ -e /dev/kvm ]; then
	if [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; then
		die "/dev/kvm exists but $(id -un) may not use it. Run:
  sudo usermod -aG kvm $(id -un)
then close all WSL terminals, run 'wsl --shutdown' in PowerShell and open WSL again."
	fi
	timeout=600
else
	warn "no /dev/kvm: using TCG emulation, this takes several minutes per mode."
	warn "For KVM, set nestedVirtualization=true under [wsl2] in %UserProfile%\\.wslconfig."
	timeout=2400
fi

if [ -f "$iso.sha256" ]; then
	echo "Verifying the ISO checksum ..."
	(cd "$(dirname "$iso")" && sha256sum --quiet -c "$(basename "$iso").sha256") ||
		die "checksum of $iso does not match, rebuild it"
fi

out="$repo_root/smoke"
mkdir -p "$out"
failed=()
for mode in "${modes[@]}"; do
	# Secure Boot firmware needs SMM, which hangs in GRUB under KVM nested in
	# WSL2 (Hyper-V). Plain emulation works, as in CI; it only takes longer.
	accel=auto
	mode_timeout=$timeout
	firmware="${mode%-safe-graphics}"
	extra=()
	[ "$firmware" = "$mode" ] || extra+=(--boot-entry safe-graphics)
	if [ "$mode" = uefi-secureboot ]; then
		accel=tcg
		mode_timeout=2400
	fi
	echo
	echo "=== $mode ==="
	[ "$mode" != uefi ] || extra+=(--games)
	rm -f "$out"/*-"$mode".png "$out/serial-$mode.log"
	python3 "$repo_root/scripts/qemu_smoke.py" \
		--iso "$iso" --mode "$firmware" --out "$out" \
		--accel "$accel" --timeout "$mode_timeout" --interval 5 "${extra[@]}" ||
		failed+=("$mode")
done

echo
echo "Screenshots and serial logs: $out"
[ ${#failed[@]} -eq 0 ] || die "smoke test failed: ${failed[*]}"
echo "Smoke test passed: ${modes[*]}"
