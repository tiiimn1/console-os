# Console OS

A bootable x86_64 Linux ISO (Debian trixie) that turns a PC into a
living-room console: it boots straight into a fullscreen, controller-driven
launcher and runs games through the open-source shadPS4 emulator.
Users supply their own dumped games; nothing here helps obtain them.

**Status: milestone 3.5** – the ISO boots (UEFI, UEFI with Secure Boot,
legacy BIOS), logs in automatically as `player` and shows the launcher
fullscreen in the `cage` kiosk compositor. The launcher lists the games in
`~/games`, imports game folders from USB drives and starts them with the
bundled shadPS4 0.21.0. NVIDIA GPUs, including the GeForce RTX 50 series,
run on the proprietary NVIDIA driver 595.112.13 (see
[Graphics hardware](#graphics-hardware)).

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
  `SDL_VIDEODRIVER=wayland` (SDL would otherwise use Xwayland under cage) and
  `SDL_AUDIO_DRIVER=pipewire,pulseaudio,alsa,dummy`: the image has no sound
  server yet (milestone 4), and without any SDL audio driver games paused for
  seconds to forever right after opening their audio outputs; `dummy` plays
  into nothing at the normal rate. If a game prints nothing for 10 s during
  its first 4 minutes, the launcher logs the state, kernel wait channel and
  CPU time of each of its threads (up to 3 times).
  **Detailed emulator log:** with an empty file `console-os-shadps4-debug-log`
  in the top folder of a plugged-in USB drive, games start with shadPS4's
  log at debug level (`*:debug Kernel.Event:trace`; a first line in the file
  such as `*:info Lib.Ngs2:debug` replaces that filter; through the per-game
  config `~/.local/share/shadPS4/custom_configs/<title ID>.json`, marked
  `console_os_debug_log`). Without the drive the launcher removes that file
  again; per-game configs it did not write are never touched.
  cage shows the game on top; the launcher shows "Now playing" underneath
  and ignores input. When the game ends it is back on the same tile; if
  shadPS4 failed, it shows the reason and the last log lines. Logs of the
  last 5 runs per game: `~/.local/share/console-os/logs/<title ID>/`, every
  output line with the seconds since the start in front;
  shadPS4's own log and saves: `~/.local/share/shadPS4/`.
- **After each run** the launcher checks what the run left behind and
  writes it to the end of the run's log (`post-exit check`): game processes
  still alive, also ones that left the process group (every game process
  carries `CONSOLE_OS_GAME_RUN=<run>` in its environment, so they are found
  and ended: SIGTERM, then SIGKILL; zombies and processes stuck in the
  kernel are named as such), which processes hold GPU, input or sound
  devices, MemAvailable before and after, the launcher's own open files and
  threads, and files, lock files and sockets written during the run under
  `~/.local/share/shadPS4`, `~/.cache`, `~/.config`, `/tmp`, `/dev/shm` and
  `$XDG_RUNTIME_DIR`. The same check runs before each launch.
  `~/.local/share/console-os/logs/runs.tsv` has one line per run (last 300):
  start time, game, outcome, the GPU setting, the Vulkan device and driver
  shadPS4 used (its `GPU_Model`/`GPU_Vulkan_Driver` lines) and after how
  many seconds it chose it, the kernel driver, the display GPU, leftovers
  before and after, and MemAvailable before and after. Use it to compare
  runs, e.g. the same game on the integrated and the dedicated GPU.
- **Logs for bug reports:** Settings > Logs copies the game logs (with
  `games/runs.tsv`), shadPS4's
  log, this boot's system journal and hardware details (GPU, driver, Vulkan,
  the graphics driver choice, Secure Boot state, loaded GPU modules, and with
  the NVIDIA driver `nvidia-smi -q` plus NVIDIA's `nvidia-bug-report.log.gz`)
  to a plugged-in USB drive, into a new folder `console-os-logs-<UTC time>`.
  **When the screen stays black** and Settings cannot be reached: put an
  empty file named `console-os-collect-logs` in the top folder of a second
  USB stick (FAT32, exFAT or NTFS; not the boot stick), plug it in, boot,
  wait 5 minutes and power off. The system copies the logs onto that stick
  90 seconds and 4 minutes after boot
  (`/usr/lib/console-os/collect-logs-on-boot`, `console-os-collect-logs.timer`),
  and again after every game run (`export-logs --quick`: without NVIDIA's
  slow report), so the logs of each run survive the power-off even when
  Settings > Logs is forgotten.
  Otherwise, Settings > Logs is the only time a USB drive is written to:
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
RTX 50 series cards are not supported by the versions in trixie. AMD and
Intel GPUs use the open drivers (amdgpu, i915/xe with Mesa RADV/ANV).

### NVIDIA

NVIDIA GPUs (Turing / GeForce 16 series and newer) use the proprietary NVIDIA
driver **595.112.13** with NVIDIA's open kernel modules and GSP firmware.
Debian 13's own driver (550) does not support the RTX 50 series.

- **Where it comes from:** the `.deb` packages of NVIDIA's official Debian 13
  repository, pinned by SHA256 in `scripts/lib/common.sh` (`NVIDIA_DEBS`) and
  listed in `THIRD_PARTY.md`. The image has no NVIDIA apt source and never
  updates the driver by itself.
- **Kernel module:** built by DKMS for the image's exact kernel during the
  image build (`iso/config/hooks/normal/0300-nvidia.hook.chroot`); nothing is
  compiled on the user's PC. The compilers and kernel headers are removed
  from the image afterwards, so the module cannot be rebuilt there; the live
  system never gets a different kernel.
- **Choosing the driver at boot:** neither `nvidia` nor `nouveau` is loaded
  automatically (`/etc/modprobe.d/console-os-gpu.conf`; the initramfs does not
  contain them at all). `/usr/lib/console-os/gpu-setup`
  (`console-os-gpu.service`) runs early at boot:
  - no NVIDIA display device: nothing happens, AMD/Intel GPUs are untouched;
  - NVIDIA GPU: loads `nvidia-drm` with `modeset=1`; if it does not load or
    does not take the GPU, it falls back to nouveau + NVK;
  - boot menu entry **Safe graphics (open drivers)**: loads nouveau + NVK, and
    the kernel refuses the NVIDIA modules (`module_blacklist=`). Use it if
    the screen stays black or the UI fails with the NVIDIA driver.

  The choice is recorded in `/run/console-os/graphics` and shown in
  **Settings > System info** ("Graphics driver", e.g.
  "NVIDIA 595.112.13 (proprietary)", or why the open drivers are used).
- **PCs with two GPUs** (e.g. a Ryzen iGPU and a GeForce card): the session
  renders on the GPU the monitor is connected to (first in
  `WLR_DRM_DEVICES`, followed by the other GPUs so their outputs keep
  working), not on whichever GPU happens to be `card0`. The choice and its reason are in the
  journal (`journalctl -t console-session | grep gpu-setup`) and in System
  info ("Display GPU").
- **NVIDIA userspace only with the NVIDIA driver:** when gpu-setup did not
  load the NVIDIA driver (no NVIDIA GPU, Safe graphics, Secure Boot
  fallback), the session hides NVIDIA's EGL and Vulkan drivers
  (`__EGL_VENDOR_LIBRARY_FILENAMES`, `VK_LOADER_DRIVERS_DISABLE`, from
  `gpu-setup session-env`). Without its kernel driver NVIDIA's EGL library
  fails, and libglvnd asks it before Mesa: the screen stayed black on nouveau.
- **Launcher rendering:** with the NVIDIA driver the launcher starts without
  WebKitGTK's DMA-BUF renderer, which is known to fail on that driver.
- **Updating the driver:** `scripts/nvidia-pins.py <version>` checks NVIDIA's
  signed repository index and prints the new `NVIDIA_DEBS` list
  (`--markdown`: the table for `THIRD_PARTY.md`); update `NVIDIA_VERSION` too.
  The build fails if the module does not build for the image's kernel.

### Secure Boot

The ISO still boots with Secure Boot on (shim and GRUB signed by Debian), but
**the NVIDIA driver needs Secure Boot off**: its kernel module is built
during the image build and not signed by a key the firmware trusts, so the
kernel refuses it. With Secure Boot on, NVIDIA GPUs fall back to nouveau +
NVK, and System info says "NVIDIA driver blocked by Secure Boot". AMD and
Intel GPUs are not affected. Signing the module (with a key enrolled through
MOK) is left for later.

The QEMU smoke test cannot cover real GPUs. It checks that gpu-setup leaves
QEMU's GPU alone and that the Safe graphics entry passes its parameters.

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

The boot menu has a second entry, **Safe graphics (open drivers)** (hotkey
`S`), see [NVIDIA](#nvidia).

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
- `test-local.sh` first runs `scripts/test-gpu-setup.sh` (the NVIDIA/open
  driver choice and the display GPU choice against a fake `/sys`), then tests
  BIOS, UEFI, UEFI with Secure Boot, and the Safe graphics boot entry with
  BIOS and UEFI (`bios-safe-graphics`, `uefi-safe-graphics`); name modes to
  run only some (`scripts/test-local.sh uefi bios`). It uses KVM when
  `/dev/kvm` exists and TCG emulation otherwise. The Secure Boot mode always
  uses TCG: its firmware hangs in GRUB under KVM nested in WSL2.
- The build checks the finished image: the NVIDIA module exists for the
  image's kernel in the pinned version, no compiler is left, and the
  initramfs contains neither nouveau nor nvidia but the blacklist.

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

In every mode the guest also writes the graphics driver choice, the loaded
NVIDIA kernel modules and its kernel command line to the serial port (QEMU
passes `-fw_cfg name=opt/console-os/serial-report`). QEMU has no NVIDIA GPU,
so neither nvidia nor nouveau may be loaded. With
`--boot-entry safe-graphics` the test presses the entry's hotkey while the
boot menu (GRUB or ISOLINUX) is on screen, and the kernel must have received
the entry's parameters.

With `--games` (used by `scripts/test-local.sh` for the uefi mode) it first
plugs in a generated USB stick with two fake games (`scripts/smoke_games.py`),
imports both, starts one with the real shadPS4 (it must fail and the error
must be shown) and one that must keep the "Now playing" screen up until Home
is held. That second one runs `/usr/lib/console-os/test-emulator` instead of
shadPS4: the launcher does this only for the title ID that QEMU passes as
`-fw_cfg name=opt/console-os/test-stub-title`, which no real PC has. The
stand-in is started three times in a row; each time it leaves a helper in
its own session behind, which the post-exit check must find and end, so that
`runs.tsv` shows 0 leftovers before and 1 after each of the three runs. Last,
it copies the logs to the stick through Settings > Logs, and afterwards copies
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

- Secure Boot with the NVIDIA driver (signing its module, see
  [Secure Boot](#secure-boot)).
- Any Sony firmware, keys, BIOS files or assets.
