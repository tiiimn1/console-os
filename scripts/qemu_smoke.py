#!/usr/bin/env python3
"""Boot the ISO in QEMU and wait until the kiosk UI is on screen.

Takes screenshots through QMP `screendump` and waits for the launcher: a mostly
dark screen with the amber focus ring and some bright text. It then drives the
launcher with the keyboard (Settings, then Power, then Shut down), saving a
screenshot of each, and expects the machine to power off. Screenshots and the
serial log go into --out.

With --games it first tests the game library (scripts/smoke_games.py): it
plugs in a USB stick with two fake games, imports both from the Library,
starts the first one with the real shadPS4 (which must fail and report it),
then starts the second one, which runs a stand-in emulator (enabled for its
title ID through QEMU's fw_cfg), after choosing QEMU's GPU under Settings >
Graphics card: the "Now playing" screen must show until holding the Home key
ends it, and the stand-in must have received MESA_VK_DEVICE_SELECT. Last, Settings > Logs copies the logs to the
stick; the folder is copied out of the stick image into --out afterwards.

Usage:
  scripts/qemu_smoke.py --iso out/console-os-amd64.iso --mode uefi --out smoke/

Modes: bios, uefi, uefi-secureboot. Uses KVM when /dev/kvm is usable,
otherwise plain TCG emulation (slow, give it a long --timeout).

Only uses the Python standard library.
"""

import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import time

import smoke_games

# Must match launcher/src/theme/tokens.css: a dark background and the accent
# colour #f5b14c of the focus ring.
ACCENT = (245, 177, 76)
ACCENT_TOLERANCE = 30
DARK_LIMIT = 90          # every channel below this counts as background
MIN_DARK_RATIO = 0.60
MIN_ACCENT_RATIO = 0.0005
MIN_TEXT_RATIO = 0.0005  # some bright text is visible...
MAX_TEXT_RATIO = 0.20    # ...but the screen is not mostly white
# Boot menus and the text console use 800x600 or less; the kiosk session uses
# the display's preferred mode.
MIN_UI_WIDTH = 1024
# The UI must match this many screenshots in a row: a single frame of a boot
# menu can look similar.
STABLE_FRAMES = 3

OVMF_CANDIDATES = {
    "uefi": (
        ["/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_CODE.fd"],
        ["/usr/share/OVMF/OVMF_VARS_4M.fd", "/usr/share/OVMF/OVMF_VARS.fd"],
    ),
    # Secure Boot firmware with Microsoft keys enrolled (Debian's shim is
    # signed by the Microsoft UEFI CA).
    "uefi-secureboot": (
        ["/usr/share/OVMF/OVMF_CODE_4M.secboot.fd", "/usr/share/OVMF/OVMF_CODE_4M.ms.fd"],
        ["/usr/share/OVMF/OVMF_VARS_4M.ms.fd"],
    ),
}


def first_existing(paths):
    for path in paths:
        if os.path.exists(path):
            return path
    sys.exit(f"none of these firmware files exist: {paths}")


def kvm_usable():
    return os.access("/dev/kvm", os.R_OK | os.W_OK)


def qemu_command(args, qmp_path, serial_path, workdir):
    kvm = args.accel != "tcg" and kvm_usable()
    machine = "q35,smm=on" if args.mode == "uefi-secureboot" else "q35"
    cmd = [
        "qemu-system-x86_64",
        "-name", f"console-os-smoke-{args.mode}",
        "-machine", machine,
        "-accel", "kvm" if kvm else "tcg",
        "-cpu", "host" if kvm else "max",
        "-m", str(args.memory),
        "-smp", "2",
        "-cdrom", args.iso,
        "-boot", "d",
        "-vga", args.vga,
        "-display", "none",
        "-nic", "user,model=e1000",
        "-serial", f"file:{serial_path}",
        "-qmp", f"unix:{qmp_path},server=on,wait=off",
        "-no-reboot",
    ]
    if args.games:
        stick = smoke_games.build_image(os.path.join(workdir, "smoke-games.img"))
        cmd += [
            "-device", "qemu-xhci,id=xhci",
            # Plugged in later with device_add, like a real stick.
            "-drive", f"if=none,id=stick,format=raw,file={stick}",
            "-fw_cfg", f"name=opt/console-os/test-stub-title,string={smoke_games.HOLD_TITLE_ID}",
        ]
    if args.mode in OVMF_CANDIDATES:
        code_candidates, vars_candidates = OVMF_CANDIDATES[args.mode]
        code = first_existing(code_candidates)
        vars_template = first_existing(vars_candidates)
        vars_copy = os.path.join(workdir, "ovmf_vars.fd")
        shutil.copyfile(vars_template, vars_copy)
        if args.mode == "uefi-secureboot":
            cmd += ["-global", "driver=cfi.pflash01,property=secure,value=on"]
        cmd += [
            "-drive", f"if=pflash,format=raw,unit=0,readonly=on,file={code}",
            "-drive", f"if=pflash,format=raw,unit=1,file={vars_copy}",
        ]
    print(f"accel: {'kvm' if kvm else 'tcg'}", flush=True)
    return cmd


class QMP:
    def __init__(self, path, timeout=30):
        deadline = time.time() + timeout
        while True:
            try:
                self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                self.sock.connect(path)
                break
            except OSError:
                self.sock.close()
                if time.time() > deadline:
                    raise
                time.sleep(0.5)
        self.file = self.sock.makefile("rw", encoding="utf-8")
        self._read_reply(greeting=True)
        self.execute("qmp_capabilities")

    def _read_reply(self, greeting=False):
        while True:
            line = self.file.readline()
            if not line:
                raise ConnectionError("QMP connection closed")
            msg = json.loads(line)
            if greeting and "QMP" in msg:
                return msg
            if "return" in msg:
                return msg["return"]
            if "error" in msg:
                raise RuntimeError(f"QMP error: {msg['error']}")
            # Asynchronous events are ignored.

    def execute(self, command, **arguments):
        msg = {"execute": command}
        if arguments:
            msg["arguments"] = arguments
        self.file.write(json.dumps(msg) + "\n")
        self.file.flush()
        return self._read_reply()


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read()
    # Header: "P6" <ws> width <ws> height <ws> maxval <single ws> pixels
    fields = []
    pos = 0
    while len(fields) < 4:
        while data[pos:pos + 1].isspace():
            pos += 1
        start = pos
        while not data[pos:pos + 1].isspace():
            pos += 1
        fields.append(data[start:pos])
    pos += 1
    if fields[0] != b"P6" or fields[3] != b"255":
        raise ValueError(f"unexpected PPM header {fields}")
    return int(fields[1]), int(fields[2]), data[pos:]


def analyse(ppm_path):
    width, height, pixels = read_ppm(ppm_path)
    dark = accent = text = total = 0
    step = 7  # sample every 7th pixel, plenty for a ratio
    for i in range(0, width * height, step):
        rgb = pixels[3 * i:3 * i + 3]
        total += 1
        if max(rgb) < DARK_LIMIT:
            dark += 1
        elif all(abs(c - a) <= ACCENT_TOLERANCE for c, a in zip(rgb, ACCENT)):
            accent += 1
        elif min(rgb) > 180:
            text += 1
    return width, height, dark / total, accent / total, text / total


def ui_visible(width, dark, accent, text):
    return (width >= MIN_UI_WIDTH and dark >= MIN_DARK_RATIO and accent >= MIN_ACCENT_RATIO
            and MIN_TEXT_RATIO <= text <= MAX_TEXT_RATIO)


def press(qmp, key, settle):
    qmp.execute("send-key", keys=[{"type": "qcode", "data": key}])
    time.sleep(settle)


def playing_screen(width, dark, accent, text):
    """The launcher's "Now playing" screen: dark, some text, no accent colour.
    The stand-in game opens no window, so this stays on screen while it runs."""
    return width >= MIN_UI_WIDTH and dark >= 0.95 and accent == 0 and 0 < text < 0.05


def drive_games(qmp, out, mode, settle):
    """USB import, crash report, force quit. Returns a list of failures."""
    failures = []
    ppm = os.path.join(out, "games.ppm")

    def shot(name):
        path = os.path.join(out, f"{name}-{mode}.png")
        qmp.execute("screendump", filename=path, format="png")
        print(f"screenshot: {path}", flush=True)

    def state():
        qmp.execute("screendump", filename=ppm)
        return analyse(ppm)

    def wait_for(check, what, timeout):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if check(*[v for i, v in enumerate(state()) if i != 1]):
                return True
            time.sleep(1)
        failures.append(what)
        print(f"FAIL: {what}", flush=True)
        return False

    print("plugging in the test USB stick", flush=True)
    qmp.execute("device_add", driver="usb-storage", bus="xhci.0", drive="stick", id="stickdev")
    # Mount, then the launcher's 2 s poll and scan.
    time.sleep(settle * 3)
    shot("usb-hint")

    # Home row (empty) -> function row -> Library. The USB row has the focus.
    for key in ["up", "ret"]:
        press(qmp, key, settle)
    shot("library-usb")
    press(qmp, "ret", settle)
    shot("import-confirm")
    qmp.execute("send-key", keys=[{"type": "qcode", "data": "ret"}])
    time.sleep(0.5)
    shot("import-progress")
    time.sleep(settle * 4)
    shot("import-done")
    # Close the result, then import the second game.
    for key in ["ret", "right", "ret", "ret"]:
        press(qmp, key, settle)
    time.sleep(settle * 2)
    press(qmp, "ret", settle)
    shot("library-imported")

    # Back home: both games on the row, the last import focused.
    for key in ["esc", "down"]:
        press(qmp, key, settle)
    press(qmp, "left", settle)
    time.sleep(1)
    shot("home-games")

    # The real shadPS4 with a fake eboot.bin: it must fail, and the launcher
    # must come back with the error and the log lines.
    print("starting Smoke Test Crash with shadPS4", flush=True)
    press(qmp, "ret", 1)
    time.sleep(settle * 6)
    shot("game-crash")
    press(qmp, "ret", settle)
    wait_for(ui_visible, "the launcher did not come back after the crash", settle * 6)

    # Settings > Graphics card: choose the only device QEMU has (llvmpipe)
    # instead of Automatic. The stand-in game below prints what it got.
    print("choosing the GPU for games", flush=True)
    for key in ["up", "right", "ret"] + ["down"] * 5:
        press(qmp, key, settle)
    shot("graphics-pane")
    press(qmp, "ret", settle)
    press(qmp, "down", settle)
    shot("gpu-chooser")
    press(qmp, "ret", settle)
    shot("graphics-chosen")
    # Back to the game row, on the first game.
    for key in ["esc", "left", "down"]:
        press(qmp, key, settle)

    # The stand-in: the playing screen must show until Home is held.
    print("starting Smoke Test Hold with the stand-in emulator", flush=True)
    press(qmp, "right", settle)
    press(qmp, "ret", 1)
    if wait_for(playing_screen, "the playing screen did not show while the game ran", settle * 6):
        shot("game-running")
        print("holding Home for 3 s", flush=True)
        qmp.execute("send-key", keys=[{"type": "qcode", "data": "home"}], **{"hold-time": 3000})
        time.sleep(3)
        if wait_for(ui_visible, "holding Home did not bring the launcher back", settle * 6):
            time.sleep(settle)
            shot("game-returned")

    # Settings > Logs: copy the logs to the stick (checked after QEMU exits).
    print("copying the logs to the USB stick", flush=True)
    for key in ["up", "right", "ret"] + ["down"] * 6:
        press(qmp, key, settle)
    shot("logs-pane")
    press(qmp, "ret", settle)
    shot("logs-confirm")
    press(qmp, "ret", settle * 4)
    shot("logs-copied")
    # Close the result, leave Settings, back to the first function and the
    # game row, where drive_ui expects the focus.
    for key in ["ret", "esc", "left", "down"]:
        press(qmp, key, settle)
    return failures


def collect_exported_logs(image, out, mode):
    """Copy the logs folder the console wrote to the stick into out/."""
    listing = subprocess.run(["mdir", "-i", image, "-b", "::/"], capture_output=True, text=True).stdout
    folders = [line.strip().lstrip(":/") for line in listing.splitlines() if "console-os-logs-" in line]
    if not folders:
        print("FAIL: no console-os-logs-* folder on the USB stick", flush=True)
        return False
    target = os.path.join(out, f"exported-logs-{mode}")
    shutil.rmtree(target, ignore_errors=True)
    os.makedirs(target)
    subprocess.run(["mcopy", "-i", image, "-s", "-n", f"::/{folders[-1]}", target], check=True)
    exported = os.path.join(target, folders[-1].rstrip("/"))
    print(f"exported logs: {exported}", flush=True)
    ok = True

    def text(*parts):
        try:
            with open(os.path.join(exported, *parts), encoding="utf-8", errors="replace") as f:
                return f.read()
        except OSError:
            return ""

    # vulkaninfo must have listed the device (it failed under sudo before).
    system = text("system.txt")
    if "deviceName" not in system or "AppCreateXcbSurface" in system:
        print("FAIL: system.txt has no vulkaninfo device list", flush=True)
        ok = False
    # The GPU chosen in Settings must have reached the stand-in game.
    hold_dir = os.path.join(exported, "games", smoke_games.HOLD_TITLE_ID)
    hold_logs = sorted(os.listdir(hold_dir)) if os.path.isdir(hold_dir) else []
    hold_log = text("games", smoke_games.HOLD_TITLE_ID, hold_logs[-1]) if hold_logs else ""
    selected = [line for line in hold_log.splitlines() if "test-emulator: MESA_VK_DEVICE_SELECT=" in line]
    if not selected or not selected[-1].rstrip().endswith("!") or "unset" in selected[-1]:
        print(f"FAIL: the chosen GPU did not reach the game: {selected}", flush=True)
        ok = False
    else:
        print(f"game environment: {selected[-1].strip()}", flush=True)
    return ok


def drive_ui(qmp, qemu, out, mode, settle):
    """Navigate with the keyboard and shut the machine down from the menu."""
    def shot(name):
        path = os.path.join(out, f"{name}-{mode}.png")
        qmp.execute("screendump", filename=path, format="png")
        print(f"screenshot: {path}", flush=True)

    # Home -> function row -> Settings -> System info.
    for key in ["up", "right", "ret", "down", "down", "down", "down"]:
        press(qmp, key, settle)
    shot("settings")
    # Back home, on to Power, open the menu (focus starts on "Back to home").
    for key in ["esc", "right", "ret"]:
        press(qmp, key, settle)
    shot("power")
    for key in ["up", "up"]:
        press(qmp, key, settle)
    shot("shutdown")
    qmp.execute("send-key", keys=[{"type": "qcode", "data": "ret"}])
    try:
        qemu.wait(timeout=settle * 40)
    except subprocess.TimeoutExpired:
        shot("shutdown-failed")
        return False
    print("the machine powered off from the power menu", flush=True)
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--iso", required=True)
    parser.add_argument("--mode", required=True, choices=["bios", "uefi", "uefi-secureboot"])
    parser.add_argument("--out", required=True, help="directory for screenshot and logs")
    parser.add_argument("--timeout", type=int, default=1800, help="seconds to wait for the UI")
    parser.add_argument("--interval", type=int, default=10, help="seconds between screenshots")
    parser.add_argument("--accel", default="auto", choices=["auto", "tcg"],
                        help="auto: KVM when usable; tcg: always emulate")
    parser.add_argument("--vga", default="std", choices=["std", "virtio"],
                        help="emulated graphics card")
    parser.add_argument("--memory", type=int, default=4096, help="guest RAM in MiB")
    parser.add_argument("--games", action="store_true",
                        help="also test USB import and launching games (see above)")
    args = parser.parse_args()

    os.makedirs(args.out, exist_ok=True)
    out = os.path.abspath(args.out)
    qmp_path = os.path.join(out, "qmp.sock")
    serial_path = os.path.join(out, f"serial-{args.mode}.log")
    ppm_path = os.path.join(out, "current.ppm")
    png_path = os.path.join(out, f"screenshot-{args.mode}.png")
    if os.path.exists(qmp_path):
        os.unlink(qmp_path)
    failures = []

    cmd = qemu_command(args, qmp_path, serial_path, out)
    print("starting:", " ".join(cmd), flush=True)
    qemu = subprocess.Popen(cmd)
    passed = False
    matches = 0
    try:
        qmp = QMP(qmp_path)
        start = time.time()
        while time.time() - start < args.timeout:
            time.sleep(args.interval)
            if qemu.poll() is not None:
                print(f"QEMU exited early with code {qemu.returncode}", flush=True)
                break
            qmp.execute("screendump", filename=ppm_path)
            width, height, dark, accent, text = analyse(ppm_path)
            elapsed = int(time.time() - start)
            print(f"[{elapsed:5d}s] {width}x{height} dark={dark:.3f} "
                  f"accent={accent:.4f} text={text:.4f}", flush=True)
            # Keep a PNG of the latest frame so a failed run still shows something.
            qmp.execute("screendump", filename=png_path, format="png")
            matches = matches + 1 if ui_visible(width, dark, accent, text) else 0
            if matches >= STABLE_FRAMES:
                print(f"UI visible after {elapsed}s", flush=True)
                settle = 3 if args.accel != "tcg" and kvm_usable() else 20
                # Let entry animations finish before the screenshot that counts.
                time.sleep(settle)
                qmp.execute("screendump", filename=png_path, format="png")
                failures = drive_games(qmp, out, args.mode, settle) if args.games else []
                passed = drive_ui(qmp, qemu, out, args.mode, settle) and not failures
                break
        if qemu.poll() is None:
            try:
                qmp.execute("quit")
            except (ConnectionError, RuntimeError, OSError):
                pass
    finally:
        try:
            qemu.wait(timeout=30)
        except subprocess.TimeoutExpired:
            qemu.kill()
        stick = os.path.join(out, "smoke-games.img")
        if args.games and passed and not collect_exported_logs(stick, out, args.mode):
            passed = False
        for leftover in (ppm_path, os.path.join(out, "games.ppm"), os.path.join(out, "smoke-games.img")):
            if os.path.exists(leftover):
                os.unlink(leftover)
        if os.path.exists(qmp_path):
            os.unlink(qmp_path)

    print(f"screenshot: {png_path}")
    print(f"serial log: {serial_path}")
    if not passed:
        print("FAIL: the UI did not appear, a game library check failed, "
              "or shutting down from it did not work", file=sys.stderr)
        sys.exit(1)
    print("PASS")


if __name__ == "__main__":
    main()
