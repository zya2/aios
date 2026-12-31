#!/usr/bin/env python3
"""AiOS v0.2.0 verification: boot a COPY of the final image in QEMU,
drive via serial console + in-guest xdotool, screenshot evidence.
Checks: new login, login works, desktop/Toolchest rename, Japanese
input (fcitx5+mozc) in editor + Firefox + Kasane text, Kirihari launch,
hostname/os-release. Usage: verify-v020.py <img> <outdir>
"""
import shutil
import socket
import subprocess
import sys
import time
from pathlib import Path

SRC = Path(sys.argv[1])
OUT = Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
IMG = OUT / "aios-test-copy.img"
if not IMG.exists():
    print("copying image...", flush=True)
    shutil.copyfile(SRC, IMG)
for f in ["monitor.sock", "serial.sock"]:
    (OUT / f).unlink(missing_ok=True)
shutil.copyfile("/usr/share/OVMF/OVMF_VARS_4M.fd", OUT / "OVMF_VARS.fd")
qemu = subprocess.Popen([
    "qemu-system-x86_64", "-machine", "q35", "-m", "4096", "-smp", "2",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
    "-drive", f"if=pflash,format=raw,file={OUT}/OVMF_VARS.fd",
    "-drive", f"file={IMG},format=raw,if=virtio",
    "-device", "virtio-vga,xres=1600,yres=900", "-display", "none",
    "-device", "qemu-xhci", "-device", "usb-tablet", "-device", "usb-kbd",
    "-netdev", "user,id=net0", "-device", "virtio-net-pci,netdev=net0,rombar=0",
    "-audiodev", "none,id=snd0", "-device", "intel-hda",
    "-device", "hda-output,audiodev=snd0",
    "-monitor", f"unix:{OUT}/monitor.sock,server,nowait",
    "-serial", f"unix:{OUT}/serial.sock,server,nowait",
], stdout=open(OUT / "qemu-stdout.log", "wb"), stderr=subprocess.STDOUT)
time.sleep(3)
ser = socket.socket(socket.AF_UNIX)
ser.connect(str(OUT / "serial.sock"))
ser.settimeout(2)
log = open(OUT / "serial-verify.log", "wb")


def drain(sec):
    end = time.time() + sec
    while time.time() < end:
        try:
            d = ser.recv(65536)
            if d:
                log.write(d)
                log.flush()
        except socket.timeout:
            pass


def send(s, wait=3):
    print(">", s, flush=True)
    ser.sendall((s + "\n").encode())
    drain(wait)


mon = socket.socket(socket.AF_UNIX)
mon.connect(str(OUT / "monitor.sock"))
mon.settimeout(5)


def shot(name):
    mon.sendall(f"screendump {OUT}/{name}.ppm\n".encode())
    time.sleep(2)
    subprocess.run(["python3", "-c", "from PIL import Image;import sys;Image.open(sys.argv[1]).save(sys.argv[2])", str(OUT / f"{name}.ppm"), str(OUT / f"{name}.png")])
    (OUT / f"{name}.ppm").unlink(missing_ok=True)
    print("shot", name, flush=True)


XD = "DISPLAY=:0 xdotool"
# run a command as creator with the real session env (dbus + IM vars
# harvested from the shell process), so IME behaves as for the user
ENV = ("/tmp/creator-env.sh")
LAUNCH = (f"runuser -u creator -- bash -c 'source {ENV}; "
          "export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; ")


def launch(cmd, wait):
    send(LAUNCH + f"nohup {cmd} >/tmp/app.log 2>&1 &'", wait)


def expect(needle, timeout=180):
    """Read serial until needle appears (prompt-synchronised login)."""
    buf = b""
    end = time.time() + timeout
    while time.time() < end:
        try:
            d = ser.recv(65536)
        except socket.timeout:
            continue
        if d:
            log.write(d); log.flush(); buf += d
            if needle.encode() in buf:
                return True
    print("EXPECT TIMEOUT:", needle, flush=True)
    return False


print("boot wait", flush=True)
expect("login:", 240)
drain(20)  # let Xorg/login settle
shot("01-login")
send("", 2)
expect("login:", 60)
send("root", 1)
expect("パスワード", 60)
send("creative", 1)
expect("#", 60)
send("echo SERIAL-LOGIN-OK", 4)
send("hostname; cat /etc/os-release; ls /usr/lib/x86_64-linux-gnu/gtk-3.0/3.0.0/immodules/ | grep fcitx", 5)
# login: password field is autofocused; click it too for safety
send(f"{XD} search --name 'ログイン' windowactivate --sync", 3)
send(f"{XD} mousemove 792 628 click 1", 3)
send("for k in c r e a t i v e; do DISPLAY=:0 xdotool key $k; sleep 0.6; done", 10)
shot("01b-login-typed")
send(f"{XD} key Return", 25)
shot("02-desktop")
# harvest creator session env from the shell process
send("pid=$(pgrep -u creator -f 'creative-desktop session' | head -1); echo PID=$pid; ps aux | grep -E 'creative|fcitx' | grep -v grep; "
     "tr '\\0' '\\n' < /proc/$pid/environ | grep -E '^(DBUS|DISPLAY|GTK_IM|QT_IM|XMODIFIERS|SDL_IM|XDG_RUNTIME)' "
     "| sed 's/^/export /' > /tmp/creator-env.sh; cat /tmp/creator-env.sh", 5)
send(f"runuser -u creator -- bash -c 'source {ENV}; fcitx5-remote; fcitx5-remote -n'", 5)
# Toolchest: open アプリ menu for rename evidence
send(f"{XD} mousemove 110 118 click 1", 3)
shot("03-toolchest")
send(f"{XD} mousemove 110 118 click 1", 2)

# --- Japanese input in the bundled editor (egui) ---
launch("creative-desktop editor", 10)
shot("04-editor")
send(f"{XD} mousemove 800 450 click 1", 2)
send(f"{XD} key ctrl+space", 3)
send(f"runuser -u creator -- bash -c 'source {ENV}; echo IMSTATE=$(fcitx5-remote) $(fcitx5-remote -n)'", 4)
send("for k in a i; do DISPLAY=:0 xdotool key $k; sleep 0.6; done", 5)
shot("05-editor-ime-preedit")
send(f"{XD} key space", 3)
shot("06-editor-ime-candidates")
send(f"{XD} key Return", 2)
send("for k in d e s u; do DISPLAY=:0 xdotool key $k; sleep 0.6; done", 6)
send(f"{XD} key space", 3)
send(f"{XD} key Return", 2)
shot("07-editor-ime-committed")

# --- Japanese input in Firefox (GTK frontend) ---
send("printf '<html><body style=\"font-size:32px\"><textarea rows=6 cols=40 autofocus></textarea></body></html>' > /tmp/ime.html", 2)
launch("firefox-esr file:///tmp/ime.html", 35)
shot("08-firefox")
send(f"{XD} mousemove 400 200 click 1", 2)
send("for k in n i h o n g o; do DISPLAY=:0 xdotool key $k; sleep 0.6; done", 8)
shot("09-firefox-ime-preedit")
send(f"{XD} key space", 3)
shot("10-firefox-ime-candidates")
send(f"{XD} key Return", 2)
shot("11-firefox-ime-committed")

# --- Kirihari / Kasane launch + Kasane text IME attempt ---
launch("kirihari", 30)
shot("12-kirihari")
launch("kasane", 30)
shot("13-kasane")
send(f"{XD} mousemove 48 431 click 1", 5)   # テキスト layer button
shot("14-kasane-textlayer")
send(f"{XD} mousemove 1468 134 click 1", 3)  # 文字 tab
shot("15-kasane-texttab")

send("cat /home/creator/.config/fcitx5/profile", 4)
send("systemctl poweroff", 20)
try:
    qemu.wait(timeout=30)
except subprocess.TimeoutExpired:
    qemu.kill()
print("done")
