# Third-party software

## Debian packages

The ISO is assembled by `live-build` from Debian trixie (main, contrib,
non-free-firmware). All packages are downloaded from the official Debian
archive (`deb.debian.org`, `security.debian.org`) and verified by apt against
the Debian archive signing keys. Each package keeps its own license under
`/usr/share/doc/<package>/copyright` inside the image.

The exact list of packages and versions of a build is in the live-build
manifest (`iso/chroot.packages.live` during the build). Source code for every
Debian package is available at <https://sources.debian.org/> and, for exact
versions, at <https://snapshot.debian.org/>.

The graphics stack (Linux kernel, Mesa, libdrm, GPU firmware) comes from
`trixie-backports` instead, see `iso/config/archives/backports.pref.chroot`.

Notable components:

| Component | Source | License | Upstream source |
|-----------|--------|---------|-----------------|
| live-build (build tool, not shipped) | Debian trixie `live-build` | GPL-3.0+ | https://salsa.debian.org/live-team/live-build |
| live-boot | Debian trixie `live-boot` | GPL-3.0+ | https://salsa.debian.org/live-team/live-boot |
| cage (kiosk compositor) | Debian trixie `cage` 0.2.0 | MIT | https://github.com/cage-kiosk/cage |
| WebKitGTK (launcher web view) | Debian trixie `libwebkit2gtk-4.1-0` | LGPL-2.1+ and BSD | https://webkitgtk.org |
| shim-signed / grub-efi-amd64-signed | Debian trixie | GPL-3.0+ (GRUB), BSD-2 (shim) | https://salsa.debian.org/efi-team/shim, https://salsa.debian.org/grub-team/grub |
| firmware-amd-graphics / firmware-intel-graphics / firmware-nvidia-graphics (GPU firmware, no source code) | Debian trixie-backports `non-free-firmware` | proprietary, redistributable (see each package's `copyright` file) | https://salsa.debian.org/kernel-team/firmware-nonfree |

## Compiled into the launcher

`console-launcher` is built from `launcher/` in this repository. Its
dependencies are pinned with checksums in `launcher/package-lock.json` and
`launcher/src-tauri/Cargo.lock`. The direct ones:

| Component | Version | License | Source |
|-----------|---------|---------|--------|
| Inter (UI font, via `@fontsource-variable/inter`) | 5.3.0 | OFL-1.1 | https://github.com/rsms/inter |
| React, React DOM | 19.3.1 | MIT | https://github.com/facebook/react |
| `@tauri-apps/api` | 2.13.0 | Apache-2.0 OR MIT | https://github.com/tauri-apps/tauri |
| tauri (crate) | 2.13.0 | Apache-2.0 OR MIT | https://github.com/tauri-apps/tauri |
| gilrs (crate) | 0.11.2 | Apache-2.0 OR MIT | https://gitlab.com/gilrs-project/gilrs |
| serde (crate) | 1.0.229 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |

The build uses Rust 1.100.1 (`launcher/rust-toolchain.toml`),
downloaded and verified by rustup, and Node.js from Debian.

Icons, background animation and UI sounds are original work in this
repository.

## Binaries from outside Debian

Every binary that is not a Debian package is listed here. The pins live in
`scripts/lib/common.sh`; `scripts/build-iso.sh` downloads the file, refuses it
unless the SHA256 matches, and unpacks it into the image.

| Name | Version | License | SHA256 (download) | Source |
|------|---------|---------|-------------------|--------|
| shadPS4 (`shadps4-linux-sdl-0.21.0.zip`, installed to `/opt/shadps4`) | 0.21.0 (tag `v.0.21.0`, commit `11557f2eb60b3b00712c8887c30852de7615d6df`) | GPL-2.0 | `7c41c58254461d742b5edf564e23795697b63e9e46de11d0e1ed67bd2cbaae68` | https://github.com/shadps4-emu/shadPS4/tree/11557f2eb60b3b00712c8887c30852de7615d6df ([release](https://github.com/shadps4-emu/shadPS4/releases/tag/v.0.21.0)) |

The release zip contains an AppImage. Only its contents are installed, the
AppImage runtime itself is not shipped. Those contents, as published upstream:

| File in `/opt/shadps4` | What it is | License | Source |
|------------------------|------------|---------|--------|
| `usr/bin/shadps4` | the emulator; its statically linked externals (SDL3, fmt, Vulkan headers, ...) are listed in the upstream `externals/` directory of the commit above | GPL-2.0 (externals: their own licenses, see the source tree) | see above |
| `usr/lib/libcap.so.2` | libcap, copied from the upstream build host (Ubuntu) | BSD-3-Clause or GPL-2.0 | https://git.kernel.org/pub/scm/libs/libcap/libcap.git, copyright in `usr/share/doc/libcap2/copyright` |
| `usr/lib/libudev.so.1` | libudev from systemd, copied from the upstream build host (Ubuntu) | LGPL-2.1-or-later | https://github.com/systemd/systemd, copyright in `usr/share/doc/libudev1/copyright` |
| `usr/optional/libstdc++.so.6`, `usr/optional/libgcc_s.so.1` | GCC runtime, used only when newer than the system's | GPL-3.0 with GCC Runtime Library Exception | https://gcc.gnu.org |
| `AppRun`, `usr/optional/exec.so` | start script and helper from linuxdeploy-plugin-checkrt | MIT | https://github.com/linuxdeploy/linuxdeploy-plugin-checkrt |

The image contains `/usr/share/doc/shadps4/README` with the same source links.

No firmware, system modules, keys or fonts of the original console are
bundled; shadPS4 runs without them, and games that need them do not work.
