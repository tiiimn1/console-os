# Console OS

A bootable x86_64 Linux ISO (Debian trixie) that turns a PC into a
living-room console: it boots straight into a fullscreen, controller-driven
launcher and runs games through the open-source shadPS4 emulator.
Users supply their own dumped games; nothing here helps obtain them.

**Status: milestone 2** – the ISO boots (UEFI, UEFI with Secure Boot,
legacy BIOS), logs in automatically as `player` and shows the launcher
fullscreen in the `cage` kiosk compositor. Starting games arrives with
milestone 3.

## Download

The `build-iso` workflow runs for `v*` tags and when started by hand
(release builds only; local verification uses the scripts below). The ISO is a workflow
artifact (`console-os-iso`, kept 5 days); tagged versions (`v*`) attach it to
a GitHub release. Write it to a USB stick with any raw image writer, e.g.:

```sh
sudo dd if=console-os-amd64.iso of=/dev/sdX bs=4M status=progress oflag=sync
```

## Controls

| Action | Keyboard | Controller |
|--------|----------|------------|
| Move | Arrow keys | D-pad, left stick |
| Select | Enter, Space | South button |
| Back | Esc, Backspace | East button |
| Options (unused so far) | Tab | Start |
| Home | H, Home | Mode / guide button |

Shutting down and restarting go through `systemctl`; `polkitd` allows this for
the user of the active local session, without sudo.

## Launcher development

Once per machine: `sudo scripts/setup-dev.sh`. Then, in `launcher/`:

```sh
npm ci
npm run dev        # browser preview: http://localhost:5173/?demo
npm test           # frontend logic tests
(cd src-tauri && cargo test)
```

`?demo` fills the game row with invented titles. `scripts/build-launcher.sh`
builds the release binary; the ISO build runs it automatically.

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

## Building locally (WSL2)

The main development loop runs in WSL2 with Debian trixie. Clone the
repository into the WSL file system (for example `~/console-os`), not onto a
Windows drive. One-time setup, so QEMU may use KVM:

```sh
sudo usermod -aG kvm "$USER"   # then: wsl --shutdown (in PowerShell)
```

The package lists are in `scripts/lib/common.sh`; if packages are missing, the
scripts print the `apt-get install` command to run.

Then, as your normal user:

```sh
scripts/build-local.sh    # build out/console-os-amd64.iso
scripts/test-local.sh     # boot it in QEMU, screenshots in smoke/
```

- Both scripts check their prerequisites first and say what is missing.
- `build-local.sh` asks for your `sudo` password (live-build needs root). It
  builds in `/var/cache/console-os-build`, which keeps the apt package cache,
  so rebuilds are much faster. `--clean` deletes the cache first. The log is
  `out/build-local.log`, build durations are in `out/build-times.log`.
- After a successful build the ISO is copied to `/mnt/c/VMs/console-os.iso`
  for use in a Windows VM (VMware). Set `VM_ISO_PATH` to use another path:
  `VM_ISO_PATH=/mnt/d/iso/console.iso scripts/build-local.sh`. If a running
  VM has the old ISO locked, the script says so; power the VM off and run
  `scripts/build-local.sh --copy-only`.
- `test-local.sh` tests BIOS, UEFI and UEFI with Secure Boot; name modes to
  run only some (`scripts/test-local.sh uefi bios`). It uses KVM when
  `/dev/kvm` exists and TCG emulation otherwise. The Secure Boot mode always
  uses TCG: its firmware hangs in GRUB under KVM nested in WSL2.

## Building in CI

GitHub Actions (`.github/workflows/build-iso.yml`) is used for release builds.
It runs the same `scripts/build-iso.sh` as the local build, in a
`debian:trixie` container. Do not build on an Apple Silicon Mac: Docker there
runs arm64 images, and the x86 boot loader packages (GRUB for BIOS/UEFI,
syslinux) do not exist for arm64.

## Smoke test

`scripts/qemu_smoke.py` boots the ISO in QEMU (BIOS, UEFI or UEFI with
Secure Boot using OVMF with Microsoft keys), takes screenshots via QMP
`screendump` and waits for the launcher (dark screen, amber focus ring, text).
It then uses the keyboard to open Settings and the power menu, saves a
screenshot of each, and expects "Shut down" to power the machine off. CI
uploads the screenshots and serial log as the `smoke-<mode>` artifacts.

```sh
python3 scripts/qemu_smoke.py --iso out/console-os-amd64.iso --mode uefi --out smoke
```

## Layout

```
iso/        live-build config (auto/, config/package-lists, hooks, includes.chroot)
launcher/   Tauri app (src/ frontend, src-tauri/ backend)
scripts/    build + QEMU test helpers
.github/workflows/build-iso.yml
THIRD_PARTY.md
```

## Not in scope for v1

- The proprietary NVIDIA driver (NVIDIA GPUs use Mesa NVK).
- Any Sony firmware, keys, BIOS files or assets.
