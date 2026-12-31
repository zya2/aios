#!/usr/bin/env python3
"""AiOS v0.2.2 verification on a fresh copy of the shipped image:
login screen is v0.2.0 layout restored, no wordmark, login to desktop works,
Japanese input toggle (Ctrl+Space) still works.
Usage: verify-v022.py <img> <outdir>
"""
import shutil, socket, subprocess, sys, time
from pathlib import Path
SRC, OUT = Path(sys.argv[1]), Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
IMG = OUT / "aios-v022-copy.img"
IMG.unlink(missing_ok=True)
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
ser = socket.socket(socket.AF_UNIX); ser.connect(str(OUT / "serial.sock")); ser.settimeout(2)
log = open(OUT / "serial-v022.log", "wb")
def drain(sec):
    end = time.time() + sec
    while time.time() < end:
        try:
            d = ser.recv(65536)
            if d: log.write(d); log.flush()
        except socket.timeout: pass
def expect(needle, timeout=240):
    buf = b""; end = time.time() + timeout
    while time.time() < end:
        try: d = ser.recv(65536)
        except socket.timeout: continue
        if d:
            log.write(d); log.flush(); buf += d
            if needle.encode() in buf: return True
    print("EXPECT TIMEOUT", needle, flush=True); return False
def send(s, wait=3):
    print(">", s, flush=True); ser.sendall((s + "\n").encode()); drain(wait)
mon = socket.socket(socket.AF_UNIX); mon.connect(str(OUT / "monitor.sock")); mon.settimeout(5)
def shot(name):
    mon.sendall(f"screendump {OUT}/{name}.ppm\n".encode()); time.sleep(2)
    subprocess.run(["python3", "-c", "from PIL import Image;import sys;Image.open(sys.argv[1]).save(sys.argv[2])",
                    str(OUT / f"{name}.ppm"), str(OUT / f"{name}.png")])
    (OUT / f"{name}.ppm").unlink(missing_ok=True); print("shot", name, flush=True)
def mkey(k, wait=1.2):
    mon.sendall(f"sendkey {k}\n".encode()); time.sleep(wait)
def mkeys(word):
    for ch in word: mkey(ch, 0.9)
    time.sleep(2)

ok = True
ok &= expect("login:"); drain(20); shot("01-login")
send("root", 1); expect("パスワード", 90); send("creative", 1); expect("#", 90)
send("hostname; head -2 /etc/os-release", 5)
# GUI login: password field is auto-focused; type password + Enter
mkeys("creative"); shot("01b-login-typed")
mkey("ret", 35); shot("02-desktop")
send("pgrep -af 'creative-desktop' | head -3", 5)
# IME toggle quick check: open terminal via serial as creator, focus, Ctrl+Space
ENV = "/tmp/creator-env.sh"
send("pid=$(pgrep -u creator -f 'creative-desktop shell' | head -1); "
     "tr '\\0' '\\n' < /proc/$pid/environ | grep -E '^(DBUS|DISPLAY|GTK_IM|QT_IM|XMODIFIERS|SDL_IM|XDG_RUNTIME)' "
     "| sed 's/^/export /' > /tmp/creator-env.sh; cat /tmp/creator-env.sh", 6)
send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup alacritty >/tmp/app.log 2>&1 &'", 12)
shot("03-terminal")
send(f"runuser -u creator -- bash -c 'source {ENV}; echo IMSTATE-before=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)
mkey("ctrl-spc", 3)
send(f"runuser -u creator -- bash -c 'source {ENV}; echo IMSTATE-after-ctrlspace=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)
mkeys("ai"); mkey("spc", 3); shot("04-ime-candidates")
mkey("ret", 3); shot("05-ime-committed")
send("poweroff", 5); drain(15)
qemu.wait(timeout=120)
print("VERIFY DONE ok=", ok, flush=True)
