#!/usr/bin/env python3
"""Boot the final image in QEMU and drive it via the human monitor:
screendump screenshots + sendkey/mouse input. Evidence for VERIFICATION.md.
Usage: verify-qemu.py <img> <outdir> [seconds-to-login]
"""
import socket
import subprocess
import sys
import time
from pathlib import Path

IMG = sys.argv[1]
OUT = Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
W, H = 1600, 900

subprocess.run(["cp","/usr/share/OVMF/OVMF_VARS_4M.fd",str(OUT/"OVMF_VARS.fd")],check=True)
qemu = subprocess.Popen([
    "qemu-system-x86_64", "-machine", "q35", "-m", "4096", "-smp", "2",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
    "-drive", f"if=pflash,format=raw,file={OUT}/OVMF_VARS.fd",
    "-drive", f"file={IMG},format=raw,if=virtio",
    # virtio-vga-gl needs a GL display backend; headless sandbox uses
    # plain virtio-vga (guest Mesa llvmpipe). Windows starter uses -gl.
    "-device", f"virtio-vga,xres={W},yres={H}",
    "-display", "none",
    "-device", "qemu-xhci", "-device", "usb-tablet", "-device", "usb-kbd",
    "-netdev", "user,id=net0", "-device", "virtio-net-pci,netdev=net0",
    "-audiodev", "none,id=snd0", "-device", "intel-hda",
    "-device", "hda-output,audiodev=snd0",
    "-monitor", f"unix:{OUT}/monitor.sock,server,nowait",
    "-serial", f"file:{OUT}/serial.log",
], stdout=open(OUT / "qemu-stdout.log", "wb"), stderr=subprocess.STDOUT)

# wait for monitor
for _ in range(100):
    if (OUT / "monitor.sock").exists():
        break
    time.sleep(0.2)
mon = socket.socket(socket.AF_UNIX)
mon.connect(str(OUT / "monitor.sock"))
mon.settimeout(5)
buf = b""


def cmd(c, wait=0.4):
    global buf
    mon.sendall((c + "\n").encode())
    time.sleep(wait)
    try:
        while True:
            data = mon.recv(65536)
            if not data:
                break
            buf += data
            if len(data) < 65536:
                break
    except socket.timeout:
        pass


def shot(name):
    ppm = OUT / f"{name}.ppm"
    cmd(f"screendump {ppm}", 1.0)
    png = OUT / f"{name}.png"
    subprocess.run(["convert", str(ppm), str(png)], check=False)
    ppm.unlink(missing_ok=True)
    print(f"screenshot {png} exists={png.exists()}", flush=True)


def click(x, y):
    # usb-tablet absolute coordinates are 0..32767
    cmd(f"mouse_move {int(x / W * 32767)} {int(y / H * 32767)}", 0.3)
    cmd("mouse_button 1", 0.3)
    cmd("mouse_button 0", 0.5)


KEYMAP = {" ": "spc", "-": "minus", ".": "dot", "/": "slash", "_": "shift-minus",
          ":": "shift-semicolon", ";": "semicolon", "=": "equal", "'": "apostrophe"}


def type_text(s):
    for ch in s:
        if ch == "\n":
            cmd("sendkey ret", 0.3)
        elif ch.isupper():
            cmd(f"sendkey shift-{ch.lower()}", 0.12)
        else:
            cmd(f"sendkey {KEYMAP.get(ch, ch)}", 0.35)


def key(k):
    cmd(f"sendkey {k}", 0.4)


try:
    print("waiting for boot/login...", flush=True)
    time.sleep(130)
    shot("01-login")
    time.sleep(25)  # let modesetting settle to full resolution
    shot("01b-login-settled")
    click(780, 552)
    time.sleep(3)
    shot("01c-clicked")
    type_text("creative")
    time.sleep(3)
    shot("01d-typed")
    key("ret")
    time.sleep(25)
    shot("02-desktop")
    # Toolchest items (left column): Kirihari ~y175, Kasane ~y205,
    # browser ~235, terminal ~265, files ~295 (1600x900 layout)
    click(70, 295)  # file manager
    time.sleep(12)
    shot("03-filemanager")
    click(70, 175)  # Kirihari
    time.sleep(35)
    shot("04-kirihari")
    click(70, 205)  # Kasane
    time.sleep(35)
    shot("05-kasane")
    # Desks overview: bottom bar buttons; click desk 2 then back
    click(760, 878)
    time.sleep(3)
    shot("06-desk2")
    click(700, 878)
    time.sleep(3)
    shot("07-desk1-back")
    # terminal for glxinfo/ffmpeg evidence
    click(70, 265)
    time.sleep(12)
    shot("08-terminal")
    type_text("glxinfo -B; ffmpeg -hide_banner -encoders | grep -E 'libx264|vaapi|nvenc|qsv'; uname -a\n")
    time.sleep(20)
    shot("09-gpu-evidence")
    cmd("system_powerdown", 2)
    time.sleep(10)
    shot("10-after-powerdown")
finally:
    cmd("quit", 1)
    try:
        qemu.wait(timeout=15)
    except subprocess.TimeoutExpired:
        qemu.kill()
print("done")
