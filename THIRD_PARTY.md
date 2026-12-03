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

The build uses Rust 1.100.1 (`launcher/src-tauri/rust-toolchain.toml`),
downloaded and verified by rustup, and Node.js from Debian.

Icons, background animation and UI sounds are original work in this
repository.

## Binaries from outside Debian

None yet. Every binary that is not a Debian package (for example the shadPS4
release in milestone 3) must be listed here with name, version, license,
SHA256 and a link to the exact upstream source.

| Name | Version | License | SHA256 | Source |
|------|---------|---------|--------|--------|
| – | – | – | – | – |
