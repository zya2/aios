#!/usr/bin/env python3
"""AiOS v0.2.0 Japanese-input verification (fcitx5+mozc) in QEMU.
Boots the test-copy image, logs in, then types Japanese in the editor
and Firefox with screenshot evidence. Usage: verify-ime.py <outdir>
"""
import shutil, socket, subprocess, sys, time
from pathlib import Path
OUT = Path(sys.argv[1]); OUT.mkdir(parents=True, exist_ok=True)
for f in ["monitor.sock", "serial.sock"]:
    (OUT / f).unlink(missing_ok=True)
shutil.copyfile("/usr/share/OVMF/OVMF_VARS_4M.fd", OUT / "OVMF_VARS.fd")
qemu = subprocess.Popen([
    "qemu-system-x86_64", "-machine", "q35", "-m", "4096", "-smp", "2",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
    "-drive", f"if=pflash,format=raw,file={OUT}/OVMF_VARS.fd",
    "-drive", f"file={OUT}/aios-test-copy.img,format=raw,if=virtio",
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
log = open(OUT / "serial-ime.log", "wb")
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
XD = "DISPLAY=:0 xdotool"
def mkey(k, wait=1.2):
    mon.sendall(f"sendkey {k}\n".encode()); time.sleep(wait)
def mkeys(word):
    for ch in word:
        mkey(ch, 0.9)
    time.sleep(2)
def keys(word, wait=None):
    send("for k in " + " ".join(word) + "; do DISPLAY=:0 xdotool key $k; sleep 0.7; done",
         wait or (len(word) * 1.2 + 3))
ENV = "/tmp/creator-env.sh"
def launch(cmd, wait):
    send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup {cmd} >/tmp/app.log 2>&1 &'", wait)
def imstate(tag):
    send(f"runuser -u creator -- bash -c 'source {ENV}; echo IMSTATE-{tag}=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)

expect("login:"); drain(15); shot("ime-01-login")
send("root", 1); expect("パスワード", 90); send("creative", 1); expect("#", 90)
send(f"{XD} search --name 'ログイン' windowactivate --sync", 3)
send(f"{XD} mousemove 792 628 click 1", 3)
keys("creative"); shot("ime-02-login-typed")
send(f"{XD} key Return", 30); shot("ime-03-desktop")
# harvest session env from the shell process (has DBUS + IM vars)
send("pid=$(pgrep -u creator -f 'creative-desktop shell' | head -1); echo SHELLPID=$pid; "
     "tr '\\0' '\\n' < /proc/$pid/environ | grep -E '^(DBUS|DISPLAY|GTK_IM|QT_IM|XMODIFIERS|SDL_IM|XDG_RUNTIME)' "
     "| sed 's/^/export /' > /tmp/creator-env.sh; cat /tmp/creator-env.sh", 6)
imstate("initial")
send("cat /home/creator/.config/fcitx5/config", 5)
# Hypothesis: the shipped full fcitx5 config breaks trigger keys.
# Replace with a minimal Behavior-only config and restart fcitx5.
send("printf '[Behavior]\\nActiveByDefault=False\\nShareInputState=All\\nPreeditEnabledByDefault=True\\n' > /home/creator/.config/fcitx5/config; chown creator:creator /home/creator/.config/fcitx5/config; cat /home/creator/.config/fcitx5/config", 5)
send(f"runuser -u creator -- bash -c 'source {ENV}; fcitx5-remote -r; sleep 2; fcitx5 -d; sleep 3; echo restarted'", 10)
imstate("after-config-fix")

# editor (egui) IME via Ctrl+Space
launch("creative-desktop editor", 12); shot("ime-04-editor")
send(f"{XD} search --name 'テキストエディタ' windowactivate --sync", 3)
send(f"{XD} mousemove 700 400 click 1", 3)
mkey("ctrl-spc", 3); imstate("editor-ctrlspace")
shot("ime-05-editor-after-ctrlspace")
mkeys("ai"); shot("ime-06-editor-preedit")
mkey("spc", 3); shot("ime-07-editor-candidates")
mkey("ret", 3); shot("ime-08-editor-committed")

# toggle off/on via the desktop indicator button (bottom bar, あ/A)
send(f"{XD} mousemove 347 863 click 1", 4); imstate("indicator-click1")
shot("ime-09-indicator-click")
send(f"{XD} mousemove 700 400 click 1", 3)
mkeys("desu"); shot("ime-10-editor-preedit2")
mkey("spc", 3)
mkey("ret", 3); shot("ime-11-editor-committed2")
# close editor so Firefox/Kasane are visible
send(f"{XD} mousemove 1179 104 click 1", 4)

# Firefox (GTK frontend)
send("printf '<html><body style=\"font-size:32px\"><textarea rows=6 cols=40 autofocus></textarea></body></html>' > /tmp/ime.html", 2)
launch("firefox-esr file:///tmp/ime.html", 85); shot("ime-12-firefox")
send("ps aux | grep -i firefox | grep -v grep | head -3; cat /tmp/app.log", 5)
send(f"{XD} search --name 'Mozilla Firefox' windowactivate --sync", 3)
send(f"{XD} mousemove 400 220 click 1", 3)
imstate("firefox")
mkey("ctrl-spc", 3); imstate("firefox-ctrlspace")
mkeys("nihongo"); shot("ime-13-firefox-preedit")
mkey("spc", 3); shot("ime-14-firefox-candidates")
mkey("ret", 3); shot("ime-15-firefox-committed")

# Kasane launch + text layer
launch("kasane", 45); shot("ime-16-kasane")
send(f"{XD} search --name 'Kasane' windowactivate --sync", 3)
send(f"{XD} mousemove 48 431 click 1", 6); shot("ime-17-kasane-textlayer")
send(f"{XD} mousemove 1468 134 click 1", 4); shot("ime-18-kasane-texttab")
send("systemctl poweroff", 20)
try: qemu.wait(timeout=30)
except subprocess.TimeoutExpired: qemu.kill()
print("done")
