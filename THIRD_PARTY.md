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
The NVIDIA driver is not a Debian package, see "Binaries from outside
Debian" below.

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

### NVIDIA driver 595.112.13

The proprietary NVIDIA driver with the open kernel modules (needed for
GeForce RTX 50 series cards; Debian 13's own driver is too old). Downloaded
from NVIDIA's official Debian 13 repository,
<https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64/>,
and pinned by SHA256 in `scripts/lib/common.sh` (`NVIDIA_DEBS`). The pins were
taken from the repository's package index after checking its signed
`InRelease` against NVIDIA's repository key
`02182E60104FCDC26EAE1B8597A5D4CB8793F200` (`scripts/nvidia-pins.py`). The image
contains no NVIDIA apt source, so it never updates the driver by itself.

| Name | Version | License |
|------|---------|---------|
| NVIDIA open GPU kernel modules (`nvidia-kernel-open-dkms`; built by DKMS during the image build, installed to `/lib/modules/<kernel>/updates/dkms`, source kept in `/usr/src/nvidia-595.112.13`) | 595.112.13 | MIT; the linked kernel modules are dual MIT/GPL-2.0. Source: <https://github.com/NVIDIA/open-gpu-kernel-modules/tree/595.112.13> (tag `595.112.13`, commit `8c8e0a62b6b8825daf8afb3a2860ca33c2061793`) |
| GSP firmware (`firmware-nvidia-gsp`, `/lib/firmware/nvidia/595.112.13`) | 595.112.13 | NVIDIA Driver License Agreement, no source code |
| Driver userspace: EGL, GLES, GLX, Vulkan, GBM allocator, NVML, `nvidia-modprobe`, `nvidia-bug-report.sh` | 595.112.13 | NVIDIA Driver License Agreement, no source code |
| `nvidia-smi` (unpacked from `nvidia-driver-cuda`, without its CUDA dependencies) | 595.112.13 | NVIDIA Driver License Agreement, no source code |
| `libnvidia-egl-gbm1` (EGL GBM platform) | 1.1.4-2 | MIT, <https://github.com/NVIDIA/egl-gbm> |
| `libnvidia-egl-wayland21` (EGL Wayland platform, version 2) | 1.0.2-1 | MIT, <https://github.com/NVIDIA/egl-wayland2> |

The NVIDIA Driver License Agreement is in each package's
`/usr/share/doc/<package>/copyright` inside the image (for `nvidia-smi`:
`/usr/share/doc/nvidia-smi-console-os/copyright`). Its section 1.d allows to
"distribute the SOFTWARE provided for use with operating system kernels
distributed under the terms of an OSI-approved open source license [...],
provided that (i) the binary files thereof are not modified in any way [...]
and (ii) this Agreement is provided to each SOFTWARE recipient". The image
installs the packages unmodified and keeps the agreement next to them.

To build the module, the image build temporarily installs the kernel headers,
g++ and pahole from Debian and removes them again; the local stand-in package
`console-os-nvidia-prebuilt` (built by
`iso/config/hooks/normal/0300-nvidia.hook.chroot`, no files) takes the place
of g++ so that the DKMS package stays installed.

Downloaded files and their SHA256:

| File | SHA256 |
|------|--------|
| `nvidia-kernel-open-dkms_595.112.13-1_amd64.deb` | `4583d265a878c743f89baff901c6470c1ec060b7c166bfe83739159c530417ae` |
| `firmware-nvidia-gsp_595.112.13-1_amd64.deb` | `33d967b6f6200a28bdfec170b89674eb5de44b91101cbf4a70112494495c6106` |
| `nvidia-kernel-support_595.112.13-1_amd64.deb` | `6f3e844380363b111cc995f48861c2b120f08d4d193b93500037cfd949a4570c` |
| `nvidia-modprobe_595.112.13-1_amd64.deb` | `ecb178dd79cbbf75a8ab717667425a1c99bf2544bbed9b75cc8bd98bab57f4a5` |
| `libnvidia-eglcore_595.112.13-1_amd64.deb` | `6078bc02a1275c589337142379ded4fe8d8a0c1c8ac2a0e9d19267f39ea4029a` |
| `libnvidia-glcore_595.112.13-1_amd64.deb` | `71f5a8a418dbe93c2b14fb42608c1299f2438b7c3927d8d1aea1cd257d28eab3` |
| `libnvidia-glvkspirv_595.112.13-1_amd64.deb` | `54ead92e563e539d0c77e0f36b064c252ba5a7da8f3e7eea1f34f78b1c0b7e91` |
| `libnvidia-gpucomp_595.112.13-1_amd64.deb` | `dafaf2263083f61e2758d0390d6fde7bf1da89795936aa7ba7a8f2fc4ee1b55c` |
| `libnvidia-ml1_595.112.13-1_amd64.deb` | `2b6362df6c5d350c549294a3a0953d2eaf36c72f0fb7478deb8c0ab467e39efc` |
| `libnvidia-rtcore_595.112.13-1_amd64.deb` | `279cb25c52e4a238c8854ff6b160f85d404152b6f31eb0c46cbefa9f49fe4c34` |
| `libnvidia-allocator1_595.112.13-1_amd64.deb` | `3aec7a61d5e091a3516a41bb74cd4e7b23c3d79f715be21ccdbb17c545efdef9` |
| `libegl-nvidia0_595.112.13-1_amd64.deb` | `25fa68e4d1d5e0e887f80ef44755acce561a7d27569238d2b451c2d7049491b3` |
| `nvidia-egl-icd_595.112.13-1_amd64.deb` | `1c06324ecb0f922272728fec105d0a75c311787d9fb8f91425df1ed65fd9e977` |
| `libgles-nvidia2_595.112.13-1_amd64.deb` | `c54bf511b2983eba7b99aedcf3427760c4363bdc536a516730ca8db1b2dabd41` |
| `libglx-nvidia0_595.112.13-1_amd64.deb` | `a3ca83c6bdec51f9a1cbf8ced55afbd14b7866eb52809d88da6c403ab5892bcf` |
| `nvidia-vulkan-icd_595.112.13-1_amd64.deb` | `af3365b628364e35bdecbd76d087986af5a5ae57de3be2de2bc25bcbd54578eb` |
| `nvidia-driver-cuda_595.112.13-1_amd64.deb` | `49674b4c8ac47efa2dd87dcd271e5ad5d274e400e00d8c4b647951db72358079` |
| `libnvidia-egl-gbm1_1.1.4-2_amd64.deb` | `85f75639d0b564aa950579db92e0a05316c1229139ea3be9221650267cd120a7` |
| `libnvidia-egl-wayland21_1.0.2-1_amd64.deb` | `9d2a85edbb4cdf726b505ae62565225dc971b34da956a5d36966860099e25c1c` |

No firmware, system modules, keys or fonts of the original console are
bundled; shadPS4 runs without them, and games that need them do not work.
