# Console OS

A bootable x86_64 Linux ISO (Debian trixie) that turns a PC into a
living-room console: it boots straight into a fullscreen, controller-driven
launcher and runs games through the open-source shadPS4 emulator.
Users supply their own dumped games; nothing here helps obtain them.

**Status: milestone 3** – the ISO boots (UEFI, UEFI with Secure Boot,
legacy BIOS), logs in automatically as `player` and shows the launcher
fullscreen in the `cage` kiosk compositor. The launcher lists the games in
`~/games`, imports game folders from USB drives and starts them with the
bundled shadPS4 0.21.0.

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
| End the running game | hold Home for 2 s | hold the guide button for 2 s |

Shutting down and restarting go through `systemctl`; `polkitd` allows this for
the user of the active local session, without sudo.

## Games

- **Library:** every folder `/home/player/games/<folder>/` with an
  `eboot.bin` is a game. Title and title ID come from `sce_sys/param.sfo`
  (else the folder name is shown), the tile from `sce_sys/icon0.png`, the
  background of the focused game from `sce_sys/pic1.png`.
- **USB import:** USB drives (FAT, exFAT, NTFS, ext2-4) are mounted
  read-only, `nosuid,nodev,noexec`, under `/media/usb/<device>`. The Library
  lists the extracted game folders on them (up to three folders deep) and
  copies one into the library with a progress bar. Only plain folders are
  copied: no PKG files, no decryption. On the live ISO, `/home` is in RAM,
  so large games only fit after installing to disk (milestone 5).
- **Playing:** the launcher runs `shadps4 --fullscreen true <folder>` with
  `SDL_VIDEODRIVER=wayland` (SDL would otherwise use Xwayland under cage).
  cage shows the game on top; the launcher shows "Now playing" underneath
  and ignores input. When the game ends it is back on the same tile; if
  shadPS4 failed, it shows the reason and the last log lines. Logs of the
  last 5 runs per game: `~/.local/share/console-os/logs/<title ID>/`;
  shadPS4's own log and saves: `~/.local/share/shadPS4/`.
- **Logs for bug reports:** Settings > Logs copies the game logs, shadPS4's
  log, this boot's system journal and hardware details (GPU, driver, Vulkan)
  to a plugged-in USB drive, into a new folder `console-os-logs-<UTC time>`.
  This is the only time a USB drive is written to:
  `/usr/lib/console-os/export-logs` (run through sudo) switches that drive to
  read-write for the copy and back to read-only afterwards.
- **Graphics card for games:** Settings > Graphics card lists the Vulkan
  devices. "Automatic" lets shadPS4 choose (it prefers a dedicated GPU);
  choosing a card starts games with `MESA_VK_DEVICE_SELECT=<vendor>:<device>!`,
  so Mesa's device-select layer shows the game only that card (the launcher
  is not affected). Useful when a game fails on one driver, e.g. NVK, and the
  PC has a second GPU. Saved in `~/.config/console-os/settings.json`.
- **Requirements:** games need a GPU with Vulkan 1.3. Settings > System info
  shows the GPU, driver and Vulkan version, and the home screen warns when
  there is no such GPU (also in QEMU and VMware, where only Mesa's CPU
  driver exists: games cannot run in these VMs).
  No firmware modules or fonts of the original console are included, so
  games that need them do not run.

## Launcher development

Once per machine: `sudo scripts/setup-dev.sh`. Then, in `launcher/`:

```sh
npm ci
npm run dev        # browser preview: http://localhost:5173/?demo
npm test           # frontend logic tests
(cd src-tauri && cargo test)
```

`?demo` fills the game row with invented titles, `?usb` adds a USB drive
with games to import (the import is simulated), `?novulkan` shows the GPU
warning, and `?screen=library` (or `settings`, `power`) opens that screen.
`CONSOLE_GAMES_DIR` and `CONSOLE_EMULATOR` override the games folder and the
emulator for the backend. `scripts/build-launcher.sh`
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

With `--games` (used by `scripts/test-local.sh` for the uefi mode) it first
plugs in a generated USB stick with two fake games (`scripts/smoke_games.py`),
imports both, starts one with the real shadPS4 (it must fail and the error
must be shown) and one that must keep the "Now playing" screen up until Home
is held. That second one runs `/usr/lib/console-os/test-emulator` instead of
shadPS4: the launcher does this only for the title ID that QEMU passes as
`-fw_cfg name=opt/console-os/test-stub-title`, which no real PC has. Last, it
copies the logs to the stick through Settings > Logs, and afterwards copies
that folder out of the stick image into `smoke/exported-logs-uefi/`.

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
