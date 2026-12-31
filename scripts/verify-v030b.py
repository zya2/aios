#!/usr/bin/env python3
"""AiOS v0.3.0 focused re-check on the already-grown verify copy:
growroot result, USB automount, settings tabs, IME with focus."""
import socket, subprocess, time
from pathlib import Path
OUT = Path("build/verify-v030")
IMG = OUT / "aios-v030-copy.img"
USB = OUT / "usbtest.img"
for f in ["monitor.sock", "serial.sock"]:
    (OUT / f).unlink(missing_ok=True)
qemu = subprocess.Popen([
    "qemu-system-x86_64", "-machine", "q35", "-m", "4096", "-smp", "2",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
    "-drive", f"if=pflash,format=raw,file={OUT}/OVMF_VARS.fd",
    "-drive", f"file={IMG},format=raw,if=virtio",
    "-device", "virtio-vga,xres=1600,yres=900", "-display", "none",
    "-device", "qemu-xhci", "-device", "usb-tablet", "-device", "usb-kbd",
    "-drive", f"if=none,id=usbstick,format=raw,file={USB}",
    "-device", "usb-storage,drive=usbstick",
    "-netdev", "user,id=net0", "-device", "virtio-net-pci,netdev=net0,rombar=0",
    "-audiodev", "none,id=snd0", "-device", "intel-hda",
    "-device", "hda-output,audiodev=snd0",
    "-monitor", f"unix:{OUT}/monitor.sock,server,nowait",
    "-serial", f"unix:{OUT}/serial.sock,server,nowait",
], stdout=open(OUT / "qemu-stdout-b.log", "wb"), stderr=subprocess.STDOUT)
time.sleep(3)
ser = socket.socket(socket.AF_UNIX); ser.connect(str(OUT / "serial.sock")); ser.settimeout(2)
log = open(OUT / "serial-v030b.log", "wb")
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
def cmd(s, wait=8):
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

expect("login:"); drain(15)
cmd("root", 2); expect("パスワード", 60); cmd("creative", 3); expect("#", 60)
cmd("df -h /; lsblk -o NAME,SIZE,MOUNTPOINT", 8)
cmd("journalctl -u aios-growroot -u aios-gpu --no-pager | grep -E 'aios-|growpart|resize' | head -8", 8)
mkeys("creative"); mkey("ret", 30); shot("10-desktop-b")
cmd("pid=$(pgrep -u creator -f 'creative-desktop shell' | head -1); tr '\\0' '\\n' < /proc/$pid/environ | grep -E '^(DBUS|DISPLAY|XDG_RUNTIME)' | sed 's/^/export /' > /tmp/creator-env.sh; cat /tmp/creator-env.sh", 6)
cmd("ls -la /run/media/creator/ 2>/dev/null; findmnt -t vfat; cat /tmp/udiskie.log 2>/dev/null | tail -5; pgrep -af udiskie", 8)
# settings tabs via xdotool clicks (1600x900 guest coords)
cmd("runuser -u creator -- bash -c 'source /tmp/creator-env.sh; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup creative-desktop settings >/tmp/settings.log 2>&1 &'", 12)
cmd("runuser -u creator -- bash -c 'export DISPLAY=:0; xdotool mousemove 385 210 click 1'", 6)
shot("11-settings-network")
cmd("runuser -u creator -- bash -c 'export DISPLAY=:0; xdotool mousemove 350 238 click 1'", 6)
shot("12-settings-audio")
cmd("runuser -u creator -- bash -c 'export DISPLAY=:0; xdotool mousemove 390 395 click 1'", 6)
shot("13-settings-about")
# terminal + IME with explicit focus
cmd("runuser -u creator -- bash -c 'source /tmp/creator-env.sh; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup alacritty >/tmp/app.log 2>&1 &'", 12)
cmd("runuser -u creator -- bash -c 'export DISPLAY=:0; xdotool search --name Alacritty windowactivate --sync; xdotool getactivewindow getwindowname'", 6)
shot("14-terminal-focused")
cmd("runuser -u creator -- bash -c 'source /tmp/creator-env.sh; echo IM-before=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)
mkey("ctrl-spc", 3)
cmd("runuser -u creator -- bash -c 'source /tmp/creator-env.sh; echo IM-after=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)
mkeys("ai"); mkey("spc", 3); shot("15-ime-candidates-b")
mkey("ret", 3); shot("16-ime-committed-b")
cmd("poweroff", 5); drain(15)
qemu.wait(timeout=180)
print("VERIFY-B DONE", flush=True)
