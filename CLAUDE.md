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
- The developer works on an Apple Silicon Mac. Do NOT try to build the ISO
  locally on macOS. ISO builds run in GitHub Actions on `ubuntu-latest`
  (amd64, sudo available).
- Local work on the Mac: edit code, run the launcher frontend in dev mode,
  run unit tests, push, then read CI results with `gh`.
- Use `gh run watch` / `gh run view --log-failed` to check builds instead of
  asking the user.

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

## CI
- `build-iso.yml`: builds the launcher (Linux amd64 release), installs it
  into the chroot, builds the ISO, uploads it as an artifact (short
  retention) and attaches it to a GitHub release on tags.
- Smoke test job: boot the ISO in QEMU with OVMF (no KVM needed, it is slow,
  that is fine), wait for the launcher, take a screenshot via QMP
  `screendump`, upload the PNG as an artifact. A build only counts as green
  if the screenshot shows the launcher.

## Milestones (finish and verify one before starting the next)
1. Minimal ISO: boots in QEMU (UEFI + BIOS), autologin, `cage` shows a
   placeholder fullscreen page. CI + QEMU screenshot working.
2. Launcher UI: animated original background, home row with tiles,
   settings screen, power menu, full controller + keyboard navigation.
3. shadPS4 integration: library scan, launch game fullscreen, return to the
   launcher when the game exits, a controller combo to force-quit a game.
4. Hardware: Vulkan drivers, firmware packages for common Wi-Fi chips,
   PipeWire audio output selection, Bluetooth controller pairing screen.
5. Install-to-disk flow with a clear "this erases the drive" confirmation.

## Working style
- Small commits with clear messages. Push after each working step.
- After every change that affects the ISO, check CI and the QEMU screenshot
  yourself before reporting success.
- If something cannot be verified in QEMU (real GPU, Bluetooth, Wi-Fi), say so
  and list what the user must test on real hardware.
