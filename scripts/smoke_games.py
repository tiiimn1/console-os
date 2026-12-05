"""A FAT disk image with fake game folders, for the QEMU smoke test.

Nothing in it is a real game: the eboot.bin files are a few bytes of text.
  Games/CRASHTEST  title "Smoke Test Crash", TEST00001, with icon0.png,
                   pic1.png and a 48 MiB data file (so the import takes a
                   moment). The real shadPS4 refuses its eboot.bin, which
                   tests the crash path.
  Games/HOLDTEST   title "Smoke Test Hold", TEST00002, no art (generated
                   tile). The smoke test makes the launcher run the stand-in
                   emulator for this title ID, to test force quit.

The pictures are drawn here (gradients and circles), the param.sfo files
follow the format read by launcher/src-tauri/src/sfo.rs. Needs mtools.
Only uses the Python standard library.
"""

import os
import struct
import subprocess
import tempfile
import zlib

CRASH_TITLE_ID = "TEST00001"
HOLD_TITLE_ID = "TEST00002"
IMAGE_MIB = 128


def param_sfo(entries):
    """entries: list of (key, str) pairs; all values NUL-terminated UTF-8."""
    keys = b""
    values = b""
    table = b""
    for key, value in entries:
        data = value.encode() + b"\0"
        max_len = (len(data) + 3) // 4 * 4
        table += struct.pack("<HHIII", len(keys), 0x0204, len(data), max_len, len(values))
        keys += key.encode() + b"\0"
        values += data + b"\0" * (max_len - len(data))
    keys += b"\0" * (-len(keys) % 4)
    key_table = 20 + len(table)
    data_table = key_table + len(keys)
    header = b"\0PSF" + struct.pack("<IIII", 0x0101, key_table, data_table, len(entries))
    return header + table + keys + values


def png(width, height, pixel):
    """A PNG from pixel(x, y) -> (r, g, b)."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            rows.extend(pixel(x, y))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b""))


def mix(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def art(width, height, top, bottom, circle):
    """Diagonal gradient with a soft light circle at circle=(cx, cy, r)."""
    cx, cy, r = circle

    def pixel(x, y):
        colour = mix(top, bottom, (x / width + y / height) / 2)
        d = ((x - cx) ** 2 + (y - cy) ** 2) ** 0.5
        if d < r:
            colour = mix(colour, (255, 255, 255), 0.25 * (1 - d / r) + 0.1)
        return colour

    return png(width, height, pixel)


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


def build_tree(root):
    crash = os.path.join(root, "Games", "CRASHTEST")
    write(os.path.join(crash, "eboot.bin"), b"console-os smoke test: not an executable\n")
    write(os.path.join(crash, "sce_sys", "param.sfo"), param_sfo(
        [("CATEGORY", "gd"), ("TITLE", "Smoke Test Crash"), ("TITLE_ID", CRASH_TITLE_ID)]))
    write(os.path.join(crash, "sce_sys", "icon0.png"),
          art(256, 256, (40, 70, 110), (200, 110, 60), (170, 90, 60)))
    write(os.path.join(crash, "sce_sys", "pic1.png"),
          art(480, 270, (20, 60, 70), (120, 60, 110), (330, 120, 110)))
    with open(os.path.join(crash, "data.bin"), "wb") as f:
        f.truncate(48 << 20)

    hold = os.path.join(root, "Games", "HOLDTEST")
    write(os.path.join(hold, "eboot.bin"), b"console-os smoke test: not an executable\n")
    write(os.path.join(hold, "sce_sys", "param.sfo"), param_sfo(
        [("CATEGORY", "gd"), ("TITLE", "Smoke Test Hold"), ("TITLE_ID", HOLD_TITLE_ID)]))


def build_image(path):
    """Write a FAT32 image with the test games to path."""
    with open(path, "wb") as f:
        f.truncate(IMAGE_MIB << 20)
    subprocess.run(["mformat", "-i", path, "-F", "-v", "SMOKETEST", "::"], check=True)
    with tempfile.TemporaryDirectory() as tree:
        build_tree(tree)
        subprocess.run(["mcopy", "-i", path, "-s", os.path.join(tree, "Games"), "::/"], check=True)
        # Asks the console to copy its logs here after boot
        # (/usr/lib/console-os/collect-logs-on-boot).
        trigger = os.path.join(tree, "console-os-collect-logs")
        open(trigger, "w").close()
        subprocess.run(["mcopy", "-i", path, trigger, "::/"], check=True)
    listing = subprocess.run(["mdir", "-i", path, "-/", "::/Games"], check=True,
                             capture_output=True, text=True).stdout
    for name in ("eboot.bin", "param.sfo", "icon0.png", "pic1.png"):
        if name.split(".")[0].upper() not in listing.upper():
            raise RuntimeError(f"{name} missing on the test stick:\n{listing}")
    return path


if __name__ == "__main__":
    import sys
    print(build_image(sys.argv[1] if len(sys.argv) > 1 else "smoke-games.img"))
