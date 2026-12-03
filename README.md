# Console OS

A bootable x86_64 Linux ISO (Debian trixie) that turns a PC into a
living-room console: it boots straight into a fullscreen, controller-driven
launcher and runs games through the open-source shadPS4 emulator.
Users supply their own dumped games; nothing here helps obtain them.

**Status: milestone 1** – the ISO boots (UEFI, UEFI with Secure Boot,
legacy BIOS), logs in automatically as `player` and shows a fullscreen
placeholder page in the `cage` kiosk compositor.

## Download

Every push to `main` runs the `build-iso` workflow. The ISO is a workflow
artifact (`console-os-iso`, kept 5 days); tagged versions (`v*`) attach it to
a GitHub release. Write it to a USB stick with any raw image writer, e.g.:

```sh
sudo dd if=console-os-amd64.iso of=/dev/sdX bs=4M status=progress oflag=sync
```

## Graphics hardware

Kernel, Mesa and GPU firmware come from `trixie-backports`, because GeForce
RTX 50 series cards are not supported by the versions in trixie. NVIDIA cards
use the open drivers (nouveau + NVK), not the proprietary one. The QEMU smoke
test cannot cover real GPUs.

## How it boots

1. GRUB (UEFI, signed shim + GRUB from Debian) or ISOLINUX (BIOS) boots the
   default entry after 3 seconds.
2. `live-boot` mounts the squashfs root with a RAM overlay (changes are lost
   on reboot until milestone 5 adds install-to-disk).
3. `getty@tty1` logs in `player` automatically
   (`/etc/systemd/system/getty@tty1.service.d/autologin.conf`).
4. `~/.bash_profile` execs `/usr/local/bin/console-session`, which starts
   `cage` with the UI. If the session ends, getty logs in again and the UI
   restarts.

Session logs: `journalctl -t console-session`. The kernel and systemd also
log to the first serial port (`ttyS0`, 115200 baud).

## Accounts and sudo

- `player` and `root` have **no password**: both accounts are locked, so
  nobody can log in with a password on a tty, the serial console or over the
  network. `player` only gets a session through the tty1 autologin.
- `player` has passwordless sudo (`/etc/sudoers.d/player`). Without a
  password there would be no way to administer the live system at all. Anyone
  with physical access to the running console therefore has root, which is
  the same as for any live USB. This will be revisited for the installed
  system in milestone 5.
- We deliberately do **not** use `live-config`: its user setup creates a user
  with the well-known password `live`.

## Building

ISO builds run in GitHub Actions (`.github/workflows/build-iso.yml`). Do not
build on an Apple Silicon Mac: Docker there runs arm64 images, and the x86
boot loader packages (GRUB for BIOS/UEFI, syslinux) do not exist for arm64,
so `scripts/build-iso.sh` stops with an error. On an x86_64 Linux machine
with Docker the same build is:

```sh
docker run --rm --privileged -v "$PWD:/src" -w /src debian:trixie scripts/build-iso.sh
```

The ISO ends up in `out/console-os-amd64.iso`.

## Smoke test

`scripts/qemu_smoke.py` boots the ISO in QEMU (BIOS, UEFI or UEFI with
Secure Boot using OVMF with Microsoft keys), takes screenshots via QMP
`screendump` and passes once the UI is visible (screen mostly in the UI
background colour, with text on it). CI uploads the final screenshot and the
serial log as the `smoke-<mode>` artifacts.

```sh
python3 scripts/qemu_smoke.py --iso out/console-os-amd64.iso --mode uefi --out smoke
```

## Layout

```
iso/        live-build config (auto/, config/package-lists, hooks, includes.chroot)
launcher/   Tauri app (milestone 2)
scripts/    build + QEMU test helpers
.github/workflows/build-iso.yml
THIRD_PARTY.md
```

## Not in scope for v1

- The proprietary NVIDIA driver (NVIDIA GPUs use Mesa NVK).
- Any Sony firmware, keys, BIOS files or assets.
