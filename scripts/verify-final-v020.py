#!/usr/bin/env python3
"""AiOS v0.2.0 final verification on a fresh copy of the shipped image:
login redesign, desktop/Toolchest rename, Japanese input in editor
(Ctrl+Space), terminal, Firefox; Kirihari/Kasane launch.
Usage: verify-final-v020.py <img> <outdir>
"""
import shutil, socket, subprocess, sys, time
from pathlib import Path
SRC, OUT = Path(sys.argv[1]), Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
IMG = OUT / "aios-final-copy.img"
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
log = open(OUT / "serial-final.log", "wb")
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
XD = "DISPLAY=:0 xdotool"
ENV = "/tmp/creator-env.sh"
def launch(cmd, wait):
    send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup {cmd} >/tmp/app.log 2>&1 &'", wait)
def imstate(tag):
    send(f"runuser -u creator -- bash -c 'source {ENV}; echo IMSTATE-{tag}=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)

expect("login:"); drain(20); shot("01-login")
send("root", 1); expect("パスワード", 90); send("creative", 1); expect("#", 90)
send("hostname; head -2 /etc/os-release; cat /home/creator/.config/fcitx5/config", 5)
send(f"{XD} search --name 'ログイン' windowactivate --sync", 3)
send(f"{XD} mousemove 792 628 click 1", 3)
mkeys("creative"); shot("01b-login-typed")
mkey("ret", 35); shot("02-desktop")
send("pid=$(pgrep -u creator -f 'creative-desktop shell' | head -1); "
     "tr '\\0' '\\n' < /proc/$pid/environ | grep -E '^(DBUS|DISPLAY|GTK_IM|QT_IM|XMODIFIERS|SDL_IM|XDG_RUNTIME)' "
     "| sed 's/^/export /' > /tmp/creator-env.sh; cat /tmp/creator-env.sh", 6)
imstate("initial")
# Toolchest アプリ menu
send(f"{XD} mousemove 110 118 click 1", 4); shot("03-toolchest")
send(f"{XD} mousemove 110 118 click 1", 3)

# editor IME via Ctrl+Space (real key path)
launch("creative-desktop editor", 12)
send(f"{XD} search --name 'テキストエディタ' windowactivate --sync", 3)
send(f"{XD} mousemove 700 400 click 1", 3)
mkey("ctrl-spc", 3); imstate("editor-ctrlspace")
mkeys("ai"); shot("04-editor-preedit")
mkey("spc", 3); shot("05-editor-candidates")
mkey("ret", 3); shot("06-editor-committed")
send(f"{XD} search --name 'テキストエディタ' windowclose", 4)

# firefox IME
send("printf '<html><body style=\"font-size:32px\"><textarea rows=6 cols=40 autofocus></textarea></body></html>' > /tmp/ime.html", 2)
launch("firefox-esr file:///tmp/ime.html", 85); shot("07-firefox")
send(f"{XD} search --name 'Mozilla Firefox' windowactivate --sync", 3)
send(f"{XD} mousemove 300 200 click 1", 3)
mkey("ctrl-spc", 3); imstate("firefox-ctrlspace")
mkeys("nihongo"); shot("08-firefox-preedit")
mkey("spc", 3); shot("09-firefox-candidates")
mkey("ret", 3); shot("10-firefox-committed")
send(f"{XD} search --name 'Mozilla Firefox' windowclose", 4)

# flagship apps launch
launch("kirihari", 40)
send(f"{XD} search --name 'Kirihari' windowactivate --sync", 3); shot("11-kirihari")
launch("kasane", 40)
send(f"{XD} search --name 'Kasane' windowactivate --sync", 3); shot("12-kasane")
send(f"{XD} mousemove 48 431 click 1", 6); shot("13-kasane-textlayer")
send(f"{XD} mousemove 1468 134 click 1", 4); shot("14-kasane-texttab")
send("systemctl poweroff", 20)
try: qemu.wait(timeout=30)
except subprocess.TimeoutExpired: qemu.kill()
print("done")
