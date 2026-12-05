# Project: console-style Linux ISO with shadPS4

## Goal
Build a bootable x86_64 Linux ISO that turns a regular PC into a living-room
console: it boots straight into a fullscreen, controller-driven launcher with a
PS4-inspired layout (horizontal game row, settings, power menu) and launches
games through the open-source shadPS4 emulator.

## Hard rules
- Work and write everything in English (code, comments, commits, docs).
- No Sony firmware, BIOS, keys, system modules, sounds, fonts, logos or other
  Sony assets. The UI is inspired by the PS4 layout, but all artwork,
  animations and sounds are original. Do not use "PlayStation" or the PS logo
  anywhere in the product.
- No piracy helpers: no PKG decryption, no download sources for games. Users
  supply their own dumped games.
- Everything is built from source or from pinned, checksummed upstream
  releases. Record name, version, license and SHA256 of every third-party
  binary in `THIRD_PARTY.md`. Respect the GPL (shadPS4 is GPLv2): link to the
  exact upstream source for every bundled binary.
- No hardcoded passwords. The default user has no root password; sudo is
  configured explicitly and documented.
- Secure Boot should keep working where possible (use signed shim/grub from
  Debian).

## Dev environment
- The main dev loop is local: WSL2 (Debian trixie, amd64) on the developer's
  Windows PC, with the repo in the WSL file system (not under `/mnt/c`).
  - `scripts/build-local.sh` builds the ISO (apt package cache in
    `/var/cache/console-os-build`, `--clean` drops it) and copies it to
    `/mnt/c/VMs/console-os.iso` for VMware (override with `VM_ISO_PATH`;
    `--copy-only` retries just the copy).
  - `scripts/test-local.sh` boots the ISO in QEMU (BIOS, UEFI, UEFI Secure
    Boot) and saves screenshots to `smoke/`. Look at them.
  - The build needs root through `sudo`, which asks for a password. If you
    cannot enter it, ask the user; do not work around it.
- GitHub Actions (`ubuntu-latest`) stays for release builds: tags `v*` attach
  the ISO to a GitHub release.
- Verification of all work is local: `scripts/build-local.sh`, then
  `scripts/test-local.sh`. Never trigger GitHub workflows yourself (no
  `gh workflow run`, no pushing `v*` tags) and never use `gh run watch`,
  unless the user explicitly asks for a release build.
- CI and local builds share one code path: build steps go in
  `scripts/build-iso.sh`, package lists in `scripts/lib/common.sh`. Do not
  copy them into the workflow or the local wrappers.
- Do NOT try to build the ISO on macOS (Apple Silicon is arm64).

## Architecture
- Base: Debian stable (trixie) built with `live-build`, hybrid ISO, boots on
  UEFI and legacy BIOS.
- Session: autologin user `player` on tty1, which starts a Wayland kiosk
  compositor (start with `cage`; evaluate `gamescope` later if fullscreen
  game switching is better there).
- Launcher: Tauri v2 app, React + TypeScript frontend, Rust backend.
  - Controller input is read in the Rust backend (`gilrs` crate) and sent to
    the frontend as events. Do not rely on the browser Gamepad API in
    WebKitGTK.
  - The backend owns: game library scan, launching/killing shadPS4, system
    actions (shutdown, reboot, volume, network status).
- Emulator: shadPS4, pinned to a specific stable release. Check that
  release's actual CLI (how to launch a game folder or eboot.bin, fullscreen
  flag) before writing integration code; do not guess flags.
- Games: extracted game folders containing `eboot.bin` in
  `/home/player/games/<game>/`. Show a game tile per folder; read title and
  icon from `sce_sys/param.sfo` and `sce_sys/icon0.png` when present.
- Graphics: Mesa with RADV (AMD), ANV (Intel), NVK (NVIDIA), Vulkan loader.
  Proprietary NVIDIA driver is out of scope for v1, document it.
- Audio: PipeWire + WirePlumber. Bluetooth: BlueZ (DualShock 4 / DualSense).

## Repo layout
```
iso/            live-build config (auto/, config/package-lists, hooks, includes.chroot)
launcher/       Tauri app (src/ frontend, src-tauri/ backend)
scripts/        build + QEMU test helpers
.github/workflows/build-iso.yml
THIRD_PARTY.md
README.md
```

## CI (release builds only)
- `build-iso.yml`: builds the launcher (Linux amd64 release), installs it
  into the chroot, builds the ISO, uploads it as an artifact (short
  retention) and attaches it to a GitHub release on tags.
- Triggers, for every workflow: pushed tags `v*` and `workflow_dispatch` only,
  never `push` to branches or `pull_request`. A concurrency group cancels an
  older run for the same ref when a new one starts.
- Smoke test job: boot the ISO in QEMU with OVMF (no KVM needed, it is slow,
  that is fine), wait for the launcher, take a screenshot via QMP
  `screendump`, upload the PNG as an artifact. A build only counts as green
  if the screenshot shows the launcher.

## Milestones (finish and verify one before starting the next)
1. [done] Minimal ISO: boots in QEMU (UEFI + BIOS), autologin, `cage` shows a
   placeholder fullscreen page. Local QEMU screenshot working.
2. [done] Launcher UI: animated original background, home row with tiles,
   settings screen, power menu, full controller + keyboard navigation.
3. [done] shadPS4 integration: library scan, launch game fullscreen, return to
   the launcher when the game exits, a controller combo to force-quit a game.
3.5. [done] Proprietary NVIDIA driver (Blackwell, open kernel modules) with a
   "Safe graphics (open drivers)" boot entry; verified on real hardware.
4. Hardware: Vulkan drivers, firmware packages for common Wi-Fi chips,
   PipeWire audio output selection, Bluetooth controller pairing screen.
5. Install-to-disk flow with a clear "this erases the drive" confirmation.

## Decisions and gotchas
- NVIDIA driver: pinned 595.112.13 from NVIDIA's Debian 13 repo, .debs pinned
  by SHA256 in `scripts/lib/common.sh` (helper: `scripts/nvidia-pins.py`); no
  NVIDIA apt source in the image. DKMS builds the module in the chroot
  (`0300-nvidia.hook.chroot`); only compilers/headers are purged afterwards
  (never dkms or the driver package: their prerm deletes the module). The
  module is unsigned: with Secure Boot on, `gpu-setup` falls back to nouveau.
- `gpu-setup load` (boot) is the only place that loads nvidia or nouveau; both
  are blacklisted for udev and kept out of the initramfs (own initramfs hook
  after Debian's `kms` hook; `build-iso.sh` verifies with lsinitramfs).
- Without driver=nvidia, NVIDIA's EGL/Vulkan ICDs must be hidden
  (`gpu-setup session-env`), else cage fails in NVIDIA's EGL (black screen).
- Hybrid GPUs: `gpu-setup display-device` sets WLR_DRM_DEVICES with the GPU
  that has a connected display first (not card0) and logs why.
- WebKitGTK on NVIDIA: the launcher starts without the DMA-BUF renderer.
- No Vulkan GPU (QEMU, VMware): only Mesa's CPU driver (llvmpipe/lavapipe);
  the launcher warns that games will not run. NVK on Blackwell fails games
  with ErrorOutOfDeviceMemory: Safe graphics is a desktop fallback only.
- Slow game launches were a race inside shadPS4 0.21.0 on Linux (game main
  thread misses a signal from its audio thread after `sceAudioOutOpen(PadSpk)`),
  not state left by earlier runs (the post-exit check in `postrun.rs` proves
  that per run). Workaround: a USB stick with `console-os-shadps4-debug-log`
  turns on shadPS4's debug log, whose timing avoids the race. Upstream:
  https://github.com/shadps4-emu/shadPS4/issues/5822.
- Per-driver rendering glitches (RADV vs NVIDIA) are shadPS4 upstream issues;
  `runs.tsv` in the log export records GPU/driver per run for comparison.
- The image has no sound server yet: games get `SDL_AUDIO_DRIVER=...,dummy`.

## Working style
- Small commits with clear messages. Push after each working step.
- After every change that affects the ISO, build and test locally and look at
  the QEMU screenshots yourself before reporting success.
- If something cannot be verified in QEMU (real GPU, Bluetooth, Wi-Fi), say so
  and list what the user must test on real hardware.
