#!/usr/bin/env python3
"""Print the pins of the NVIDIA driver packages for scripts/lib/common.sh.

Usage: scripts/nvidia-pins.py VERSION [--markdown]

Reads NVIDIA's package index for Debian 13 and prints, for the packages the
image needs, one "file sha256" line per .deb for the NVIDIA_DEBS array. With
--markdown it prints the table rows for THIRD_PARTY.md instead. Review the
output before committing it: the build trusts these checksums, not NVIDIA's
repository.

The index is checked like apt does: InRelease must carry a valid signature by
NVIDIA's repository key (fingerprint below, keyring from NVIDIA's
cuda-keyring package, verified with sqv), and Packages.gz must match the
SHA256 listed there. Needs sqv and dpkg-deb (both in Debian trixie).

The package list is the minimal userspace for a Wayland kiosk with Vulkan
games: kernel module source (built by DKMS during the image build), GSP
firmware, EGL/GLES/GLX/Vulkan, GBM and the Wayland EGL platform. No X driver,
no CUDA. nvidia-driver-cuda is only fetched for its nvidia-smi binary.
"""

import gzip
import hashlib
import re
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

REPO = "https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64"
KEYRING_DEB = "cuda-keyring_1.1-1_all.deb"
KEY_FINGERPRINT = "02182E60104FCDC26EAE1B8597A5D4CB8793F200"

# Packages built from the driver release; they carry the driver version.
DRIVER_PACKAGES = [
    "nvidia-kernel-open-dkms",
    "firmware-nvidia-gsp",
    "nvidia-kernel-support",
    "nvidia-modprobe",
    "libnvidia-eglcore",
    "libnvidia-glcore",
    "libnvidia-glvkspirv",
    "libnvidia-gpucomp",
    "libnvidia-ml1",
    "libnvidia-rtcore",
    "libnvidia-allocator1",
    "libegl-nvidia0",
    "nvidia-egl-icd",
    "libgles-nvidia2",
    "libglx-nvidia0",
    "nvidia-vulkan-icd",
    "nvidia-driver-cuda",
]

# Separately versioned libraries; the version nvidia-driver-libs of the same
# release depends on.
PLATFORM_PACKAGES = ["libnvidia-egl-gbm1", "libnvidia-egl-wayland21"]


def parse(text):
    entries, entry = [], {}
    for line in text.splitlines():
        if not line:
            if entry:
                entries.append(entry)
            entry = {}
        elif not line[0].isspace() and ": " in line:
            key, value = line.split(": ", 1)
            entry[key] = value
    if entry:
        entries.append(entry)
    return [e for e in entries if e.get("Architecture") in ("amd64", "all")]


def fetch(name):
    with urllib.request.urlopen(f"{REPO}/{name}", timeout=120) as response:
        return response.read()


def verified_index():
    """Packages.gz content, after checking the signed InRelease."""
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        (tmp / "keyring.deb").write_bytes(fetch(KEYRING_DEB))
        subprocess.run(["dpkg-deb", "-x", tmp / "keyring.deb", tmp / "keyring"], check=True)
        keyring = tmp / "keyring/usr/share/keyrings/cuda-archive-keyring.gpg"
        (tmp / "InRelease").write_bytes(fetch("InRelease"))
        result = subprocess.run(
            ["sqv", "--keyring", keyring, "--cleartext", "--output", tmp / "Release", tmp / "InRelease"],
            capture_output=True,
            text=True,
        )
        signers = result.stdout.split()
        if result.returncode != 0 or KEY_FINGERPRINT not in signers:
            sys.exit(f"InRelease is not signed by {KEY_FINGERPRINT}: {result.stderr.strip()} {signers}")
        release = (tmp / "Release").read_text()
    sha256 = release.split("\nSHA256:\n", 1)[1]
    expected = re.search(r"^ ([0-9a-f]{64}) +\d+ Packages\.gz$", sha256, re.M)
    if not expected:
        sys.exit("InRelease lists no SHA256 for Packages.gz")
    index = fetch("Packages.gz")
    if hashlib.sha256(index).hexdigest() != expected.group(1):
        sys.exit("Packages.gz does not match the SHA256 in the signed InRelease")
    return index


def version_key(version):
    # Good enough for these packages: compare numeric runs.
    return [int(part) if part.isdigit() else part for part in re.split(r"(\d+)", version)]


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if len(args) != 1:
        sys.exit(__doc__)
    driver = args[0]
    markdown = "--markdown" in sys.argv
    entries = parse(gzip.decompress(verified_index()).decode())

    chosen = []
    for name in DRIVER_PACKAGES:
        matches = [e for e in entries if e["Package"] == name and e["Version"].startswith(driver + "-")]
        if not matches:
            sys.exit(f"{name} {driver} is not in {REPO}")
        chosen.append(max(matches, key=lambda e: version_key(e["Version"])))

    libs = next(
        e for e in entries if e["Package"] == "nvidia-driver-libs" and e["Version"].startswith(driver + "-")
    )
    for name in PLATFORM_PACKAGES:
        # nvidia-driver-libs states only a minimum version; take the newest.
        if name not in libs.get("Depends", ""):
            sys.exit(f"nvidia-driver-libs {driver} no longer depends on {name}; review the package list")
        matches = [e for e in entries if e["Package"] == name]
        chosen.append(max(matches, key=lambda e: version_key(e["Version"])))

    for e in chosen:
        filename = e["Filename"].removeprefix("./")
        if markdown:
            print(f"| `{filename}` | `{e['SHA256']}` |")
        else:
            print(f"\t\"{filename} {e['SHA256']}\"")


if __name__ == "__main__":
    main()
