#!/usr/bin/env python3
"""AiOS v0.3.0 verification on a fresh ENLARGED copy of the shipped
image (growroot test): login, desktop, settings app, audio stack,
network tools, NVIDIA modules present, USB automount, IME toggle,
Kirihari/Kasane launch, settings persistence across reboot.
Usage: verify-v030.py <img> <outdir>
"""
import os, shutil, socket, subprocess, sys, time
from pathlib import Path
SRC, OUT = Path(sys.argv[1]), Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
IMG = OUT / "aios-v030-copy.img"
IMG.unlink(missing_ok=True)
print("copying image...", flush=True)
shutil.copyfile(SRC, IMG)
# enlarge by 4GiB to test first-boot auto-grow
with open(IMG, "ab") as f:
    f.truncate(IMG.stat().st_size + 4 * 1024**3)
# USB stick image (FAT, label USBTEST, one file)
USB = OUT / "usbtest.img"
USB.unlink(missing_ok=True)
subprocess.run(["dd", "if=/dev/zero", f"of={USB}", "bs=1M", "count=64", "status=none"], check=True)
subprocess.run(["mkfs.vfat", "-F", "16", "-n", "USBTEST", str(USB)], check=True,
               stdout=subprocess.DEVNULL)
hello = OUT / "hello-usb.txt"
hello.write_text("AiOS USB automount test\n")
subprocess.run(["mcopy", "-i", str(USB), str(hello), "::hello-usb.txt"], check=True)

for f in ["monitor.sock", "serial.sock"]:
    (OUT / f).unlink(missing_ok=True)
shutil.copyfile("/usr/share/OVMF/OVMF_VARS_4M.fd", OUT / "OVMF_VARS.fd")

def boot():
    return subprocess.Popen([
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
    ], stdout=open(OUT / "qemu-stdout.log", "ab"), stderr=subprocess.STDOUT)

qemu = boot()
time.sleep(3)
ser = socket.socket(socket.AF_UNIX); ser.connect(str(OUT / "serial.sock")); ser.settimeout(2)
log = open(OUT / "serial-v030.log", "wb")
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
send("echo ==GROW==; df -h / | tail -1; lsblk -o NAME,SIZE,TYPE,MOUNTPOINT | head -8", 6)
send("echo ==GPU==; journalctl -u aios-gpu --no-pager | tail -3; modinfo -F version nvidia; modinfo -F vermagic nvidia; ls /usr/lib/modules/6.12.123-creative1/updates/dkms/", 6)
send("echo ==NET==; ip -brief address; nmcli -t -f DEVICE,TYPE,STATE device", 6)
send("echo ==USB==; ls /run/media/creator/ /media/creator/ 2>/dev/null; findmnt -t vfat -o SOURCE,TARGET", 6)
# GUI login
mkeys("creative"); mkey("ret", 35); shot("02-desktop")
ENV = "/tmp/creator-env.sh"
send("pid=$(pgrep -u creator -f 'creative-desktop shell' | head -1); "
     "tr '\\0' '\\n' < /proc/$pid/environ | grep -E '^(DBUS|DISPLAY|GTK_IM|QT_IM|XMODIFIERS|SDL_IM|XDG_RUNTIME)' "
     "| sed 's/^/export /' > /tmp/creator-env.sh; cat /tmp/creator-env.sh", 6)
send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; echo ==AUDIO==; wpctl status 2>&1 | head -20; wpctl get-volume @DEFAULT_AUDIO_SINK@'", 8)
# settings app screenshot
send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup creative-desktop settings >/tmp/settings.log 2>&1 &'", 14)
shot("03-settings-display")
# persist a wallpaper + scheme choice the same way Settings does, then reboot later
send("runuser -u creator -- bash -c 'mkdir -p ~/.config/creative; printf \"wallpaper=2\\nkb_layout=jp\\nblank_min=10\\n\" > ~/.config/creative/settings.conf; echo 1 > ~/.config/creative/scheme; cat ~/.config/creative/settings.conf'", 5)
# Kirihari + Kasane launch
send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup kirihari >/tmp/kirihari.log 2>&1 &'", 20)
shot("04-kirihari")
send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup kasane >/tmp/kasane.log 2>&1 &'", 20)
shot("05-kasane")
send("pgrep -af 'kirihari|kasane|creative-desktop' | head -8", 5)
# IME toggle in terminal
send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup alacritty >/tmp/app.log 2>&1 &'", 12)
shot("06-terminal")
send(f"runuser -u creator -- bash -c 'source {ENV}; echo IMSTATE-before=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)
mkey("ctrl-spc", 3)
send(f"runuser -u creator -- bash -c 'source {ENV}; echo IMSTATE-after=$(fcitx5-remote) $(fcitx5-remote -n)'", 5)
mkeys("ai"); mkey("spc", 3); shot("07-ime-candidates")
mkey("ret", 3)
# reboot: settings + grown fs must persist
send("reboot", 5); drain(20)
ok &= expect("login:", 300); drain(20); shot("08-login-after-reboot")
send("root", 1); expect("パスワード", 90); send("creative", 1); expect("#", 90)
send("echo ==PERSIST==; cat /home/creator/.config/creative/settings.conf; cat /home/creator/.config/creative/scheme; df -h / | tail -1", 6)
mkeys("creative"); mkey("ret", 35); shot("09-desktop-after-reboot")
send("poweroff", 5); drain(15)
qemu.wait(timeout=180)
print("VERIFY DONE ok=", ok, flush=True)
