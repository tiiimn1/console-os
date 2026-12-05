#!/bin/bash
# Tests for iso/config/includes.chroot/usr/lib/console-os/gpu-setup, the
# boot-time choice between the NVIDIA driver and the open drivers, and the
# choice of the display GPU for the session. Runs against a fake /sys, /proc
# and modprobe; no root and no GPU needed. Run by scripts/test-local.sh.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
gpu_setup="$repo_root/iso/config/includes.chroot/usr/lib/console-os/gpu-setup"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

failures=0
fail() {
	echo "FAIL [$case_name]: $*" >&2
	failures=$((failures + 1))
}

# A fake modprobe. Behaviour per module from FAKE_NVIDIA (ok, fail, nobind)
# and FAKE_NOUVEAU (ok, fail); every call is logged.
cat >"$tmp/modprobe" <<'EOF'
#!/bin/bash
echo "$*" >>"$CONSOLE_OS_ROOT/modprobe.log"
sys="$CONSOLE_OS_ROOT/sys"
case "$*" in
nvidia-drm)
	case "$FAKE_NVIDIA" in
	fail)
		echo "modprobe: ERROR: could not insert 'nvidia': Key was rejected by service" >&2
		exit 1
		;;
	nobind) ;;
	ok)
		n=1
		for dev in "$sys"/bus/pci/devices/*; do
			[ "$(cat "$dev/vendor")" = 0x10de ] || continue
			case "$(cat "$dev/class")" in 0x03*) ;; *) continue ;; esac
			ln -sfn ../../../bus/pci/drivers/nvidia "$dev/driver"
			mkdir -p "$dev/drm/card$n"
			n=$((n + 1))
		done
		mkdir -p "$sys/module/nvidia"
		echo 595.112.13 >"$sys/module/nvidia/version"
		;;
	esac
	;;
nouveau)
	if [ "$FAKE_NOUVEAU" = fail ]; then
		echo "modprobe: ERROR: could not insert 'nouveau': No such device" >&2
		exit 1
	fi
	;;
esac
exit 0
EOF
chmod +x "$tmp/modprobe"

# new_case <name>: a fresh fake root.
new_case() {
	case_name="$1"
	root="$tmp/$1"
	mkdir -p "$root/sys/bus/pci/devices" "$root/sys/class/drm" "$root/proc" "$root/run"
	echo "BOOT_IMAGE=/live/vmlinuz boot=live quiet" >"$root/proc/cmdline"
	: >"$root/modprobe.log"
}

# pci <address> <vendor> <class> [driver]
pci() {
	local dev="$root/sys/bus/pci/devices/$1"
	mkdir -p "$dev"
	echo "$2" >"$dev/vendor"
	echo "$3" >"$dev/class"
	[ -z "${4:-}" ] || ln -sfn "../../../bus/pci/drivers/$4" "$dev/driver"
}

# card <name> <pci address or "platform:<driver>"> [boot_vga]
# connector <card> <connector> <status>
card() {
	local dir="$root/sys/class/drm/$1"
	mkdir -p "$dir"
	case "$2" in
	platform:*)
		mkdir -p "$root/sys/devices/platform/$1"
		ln -sfn "../../../bus/platform/drivers/${2#platform:}" "$root/sys/devices/platform/$1/driver"
		ln -sfn "$root/sys/devices/platform/$1" "$dir/device"
		;;
	*)
		ln -sfn "$root/sys/bus/pci/devices/$2" "$dir/device"
		[ -z "${3:-}" ] || echo "$3" >"$root/sys/bus/pci/devices/$2/boot_vga"
		;;
	esac
}
connector() {
	mkdir -p "$root/sys/class/drm/$1-$2"
	echo "$3" >"$root/sys/class/drm/$1-$2/status"
}

# load [FAKE_NVIDIA] [FAKE_NOUVEAU]: run `gpu-setup load`.
load() {
	CONSOLE_OS_ROOT="$root" CONSOLE_OS_MODPROBE="$tmp/modprobe" CONSOLE_OS_BIND_WAIT=0 \
		FAKE_NVIDIA="${1:-ok}" FAKE_NOUVEAU="${2:-ok}" \
		"$gpu_setup" load 2>"$root/stderr" || fail "gpu-setup load exited with $?"
}

# expect_state <key> <value>
expect_state() {
	local got
	got="$(sed -n "s/^$1=//p" "$root/run/console-os/graphics" 2>/dev/null)"
	[ "$got" = "$2" ] || fail "$1: expected '$2', got '$got'"
}

expect_modprobe() {
	local got
	got="$(paste -sd ';' "$root/modprobe.log")"
	[ "$got" = "$1" ] || fail "modprobe calls: expected '$1', got '$got'"
}

# display_device: run `gpu-setup display-device`, output in $display, log in
# $root/stderr.
display_device() {
	display="$(CONSOLE_OS_ROOT="$root" "$gpu_setup" display-device 2>"$root/stderr")" ||
		fail "gpu-setup display-device exited with $?"
}

expect_log() {
	grep -qF -- "$1" "$root/stderr" || fail "log lacks '$1': $(cat "$root/stderr")"
}

# --- gpu-setup load -----------------------------------------------------

new_case amd-only
pci 0000:0c:00.0 0x1002 0x030000 amdgpu
load
expect_state driver open
expect_state reason no-nvidia-gpu
expect_state nvidia_gpus ""
expect_modprobe ""

new_case nvidia-audio-function-only
pci 0000:00:02.0 0x8086 0x030000 i915
pci 0000:01:00.1 0x10de 0x040300 snd_hda_intel
load
expect_state driver open
expect_modprobe ""

new_case hybrid-nvidia-loads
pci 0000:0c:00.0 0x1002 0x030000 amdgpu
pci 0000:01:00.0 0x10de 0x030000
pci 0000:01:00.1 0x10de 0x040300
load ok
expect_state driver nvidia
expect_state version 595.112.13
expect_state reason ""
expect_state requested auto
expect_state nvidia_gpus 0000:01:00.0
expect_modprobe "nvidia-drm"

new_case safe-mode
pci 0000:01:00.0 0x10de 0x030000
echo "BOOT_IMAGE=/live/vmlinuz boot=live console-os.graphics=open module_blacklist=nvidia,nvidia_modeset,nvidia_drm,nvidia_uvm" >"$root/proc/cmdline"
load ok
expect_state driver nouveau
expect_state reason safe-mode
expect_state requested open
expect_modprobe "nouveau"

new_case safe-mode-without-nvidia
pci 0000:0c:00.0 0x1002 0x030000 amdgpu
echo "boot=live console-os.graphics=open" >"$root/proc/cmdline"
load ok
expect_state driver open
expect_state requested open
expect_modprobe ""

new_case secure-boot-rejects-module
pci 0000:01:00.0 0x10de 0x030000
mkdir -p "$root/sys/firmware/efi/efivars"
printf '\x06\x00\x00\x00\x01' >"$root/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"
load fail
expect_state driver nouveau
expect_state reason secure-boot
expect_state error "modprobe: ERROR: could not insert 'nvidia': Key was rejected by service"
expect_modprobe "nvidia-drm;nouveau"

new_case load-fails-secure-boot-off
pci 0000:01:00.0 0x10de 0x030000
mkdir -p "$root/sys/firmware/efi/efivars"
printf '\x06\x00\x00\x00\x00' >"$root/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"
load fail
expect_state driver nouveau
expect_state reason load-failed
expect_modprobe "nvidia-drm;nouveau"

new_case loads-but-no-device
pci 0000:01:00.0 0x10de 0x030000
load nobind
expect_state driver nouveau
expect_state reason no-device
expect_modprobe "nvidia-drm;-r nvidia-drm nvidia-modeset nvidia;nouveau"

new_case nothing-loads
pci 0000:01:00.0 0x10de 0x030000
load fail fail
expect_state driver none
expect_state reason load-failed
expect_state error "modprobe: ERROR: could not insert 'nouveau': No such device"

# --- gpu-setup display-device -----------------------------------------------

new_case hybrid-monitor-on-nvidia
pci 0000:0c:00.0 0x1002 0x030000 amdgpu
pci 0000:01:00.0 0x10de 0x030000 nvidia
card card0 0000:0c:00.0 1
connector card0 HDMI-A-1 disconnected
connector card0 DP-2 disconnected
card card1 0000:01:00.0 0
connector card1 DP-1 connected
connector card1 HDMI-A-2 disconnected
connector card1 Writeback-1 unknown
display_device
[ "$display" = /dev/dri/card1:/dev/dri/card0 ] || fail "expected /dev/dri/card1:/dev/dri/card0, got '$display'"
expect_log "card0 (amdgpu): no display connected"
expect_log "display device: /dev/dri/card1 (nvidia, first GPU with a connected display (the only one)); WLR_DRM_DEVICES=/dev/dri/card1:/dev/dri/card0"

new_case hybrid-monitor-on-igpu
pci 0000:0c:00.0 0x1002 0x030000 amdgpu
pci 0000:01:00.0 0x10de 0x030000 nvidia
card card0 0000:01:00.0 1
connector card0 DP-1 disconnected
card card1 0000:0c:00.0 0
connector card1 HDMI-A-1 connected
display_device
[ "$display" = /dev/dri/card1:/dev/dri/card0 ] || fail "expected /dev/dri/card1:/dev/dri/card0, got '$display'"

new_case two-connected-prefer-boot-vga
pci 0000:0c:00.0 0x1002 0x030000 amdgpu
pci 0000:01:00.0 0x10de 0x030000 nvidia
card card0 0000:0c:00.0 0
connector card0 HDMI-A-1 connected
card card1 0000:01:00.0 1
connector card1 DP-1 connected
display_device
[ "$display" = /dev/dri/card1:/dev/dri/card0 ] || fail "expected /dev/dri/card1:/dev/dri/card0, got '$display'"
expect_log "nvidia, connected display and the firmware's boot GPU"

new_case two-connected-first-is-boot-vga
pci 0000:0c:00.0 0x1002 0x030000 amdgpu
pci 0000:01:00.0 0x10de 0x030000 nvidia
card card0 0000:0c:00.0 1
connector card0 HDMI-A-1 connected
card card1 0000:01:00.0 0
connector card1 DP-1 connected
display_device
[ "$display" = /dev/dri/card0:/dev/dri/card1 ] || fail "expected /dev/dri/card0:/dev/dri/card1, got '$display'"

new_case firmware-framebuffer-ignored
pci 0000:01:00.0 0x10de 0x030000 nvidia
card card0 platform:simple-framebuffer
connector card0 Unknown-1 connected
card card1 0000:01:00.0 1
connector card1 DP-1 connected
display_device
[ "$display" = /dev/dri/card1 ] || fail "expected /dev/dri/card1, got '$display'"
expect_log "card0 (simple-framebuffer): not a PCI GPU, skipped"

new_case nothing-connected
pci 0000:00:02.0 0x8086 0x030000 i915
card card0 0000:00:02.0 1
connector card0 eDP-1 disconnected
display_device
[ -z "$display" ] || fail "expected no device, got '$display'"
expect_log "leaving the choice to the compositor"

new_case qemu-single-gpu
pci 0000:00:01.0 0x1234 0x030000 bochs-drm
card card0 0000:00:01.0 1
connector card0 Virtual-1 connected
display_device
[ "$display" = /dev/dri/card0 ] || fail "expected /dev/dri/card0, got '$display'"

# --- gpu-setup session-env -------------------------------------------------

# session_env <graphics state>: run `gpu-setup session-env`, output in $env.
session_env() {
	mkdir -p "$root/run/console-os" "$root/usr/share/glvnd/egl_vendor.d"
	: >"$root/usr/share/glvnd/egl_vendor.d/50_mesa.json"
	[ -z "$1" ] || printf '%s\n' "$1" >"$root/run/console-os/graphics"
	env="$(CONSOLE_OS_ROOT="$root" "$gpu_setup" session-env 2>"$root/stderr" | paste -sd ' ')" ||
		fail "gpu-setup session-env exited with $?"
}
mesa_only="__EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json VK_LOADER_DRIVERS_DISABLE=nvidia_icd.json"

new_case env-nvidia-loaded
session_env "driver=nvidia"
[ -z "$env" ] || fail "expected no variables with the NVIDIA driver, got '$env'"

for state in "driver=nouveau" "driver=open" "driver=none" ""; do
	new_case "env-${state:-no-state}"
	session_env "$state"
	[ "$env" = "$mesa_only" ] || fail "expected '$mesa_only', got '$env'"
done

if [ "$failures" -gt 0 ]; then
	echo "gpu-setup tests: $failures failure(s)" >&2
	exit 1
fi
echo "gpu-setup tests passed"
