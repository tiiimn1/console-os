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
| cog (placeholder web view, milestone 1 only) | Debian trixie `cog` 0.18 | MIT | https://github.com/Igalia/cog |
| shim-signed / grub-efi-amd64-signed | Debian trixie | GPL-3.0+ (GRUB), BSD-2 (shim) | https://salsa.debian.org/efi-team/shim, https://salsa.debian.org/grub-team/grub |
| firmware-amd-graphics / firmware-intel-graphics / firmware-nvidia-graphics (GPU firmware, no source code) | Debian trixie-backports `non-free-firmware` | proprietary, redistributable (see each package's `copyright` file) | https://salsa.debian.org/kernel-team/firmware-nonfree |

## Binaries from outside Debian

None yet. Every binary that is not a Debian package (for example the shadPS4
release in milestone 3) must be listed here with name, version, license,
SHA256 and a link to the exact upstream source.

| Name | Version | License | SHA256 | Source |
|------|---------|---------|--------|--------|
| – | – | – | – | – |
