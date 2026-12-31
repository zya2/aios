#!/usr/bin/env python3
"""Boot final image in QEMU; drive guest via serial console + xdotool,
evidence via monitor screendump. (Monitor sendkey/mouse proved unreliable
under TCG timing; in-guest xdotool is deterministic.)"""
import socket, subprocess, sys, time
from pathlib import Path
OUT = Path(sys.argv[2]); OUT.mkdir(parents=True, exist_ok=True)
for f in ["monitor.sock", "serial.sock"]:
    (OUT / f).unlink(missing_ok=True)
subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", str(OUT / "OVMF_VARS.fd")], check=True)
qemu = subprocess.Popen([
    "qemu-system-x86_64", "-machine", "q35", "-m", "4096", "-smp", "2",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
    "-drive", f"if=pflash,format=raw,file={OUT}/OVMF_VARS.fd",
    "-drive", f"file={sys.argv[1]},format=raw,if=virtio",
    "-device", "virtio-vga,xres=1600,yres=900", "-display", "none",
    "-device", "qemu-xhci", "-device", "usb-tablet", "-device", "usb-kbd",
    "-netdev", "user,id=net0", "-device", "virtio-net-pci,netdev=net0",
    "-audiodev", "none,id=snd0", "-device", "intel-hda",
    "-device", "hda-output,audiodev=snd0",
    "-monitor", f"unix:{OUT}/monitor.sock,server,nowait",
    "-serial", f"unix:{OUT}/serial.sock,server,nowait",
], stdout=open(OUT / "qemu-stdout.log", "wb"), stderr=subprocess.STDOUT)
time.sleep(3)
ser = socket.socket(socket.AF_UNIX); ser.connect(str(OUT / "serial.sock")); ser.settimeout(2)
log = open(OUT / "serial-verify.log", "wb")
def drain(sec):
    end = time.time() + sec
    while time.time() < end:
        try:
            d = ser.recv(65536)
            if d: log.write(d); log.flush()
        except socket.timeout:
            pass
def send(s, wait=3):
    print(">", s, flush=True)
    ser.sendall((s + "\n").encode()); drain(wait)
mon = socket.socket(socket.AF_UNIX); mon.connect(str(OUT / "monitor.sock")); mon.settimeout(5)
def shot(name):
    mon.sendall(f"screendump {OUT}/{name}.ppm\n".encode()); time.sleep(2)
    subprocess.run(["convert", str(OUT / f"{name}.ppm"), str(OUT / f"{name}.png")])
    (OUT / f"{name}.ppm").unlink(missing_ok=True)
    print("shot", name, flush=True)
XD = "DISPLAY=:0 xdotool"
print("boot wait", flush=True)
drain(105)
shot("01-login")
send("", 2); send("root", 3); send("creative", 5)
send(f"{XD} mousemove 780 552 click 1", 3)
send(f"{XD} type creative", 3)
shot("01d-typed")
send(f"{XD} mousemove 800 600 click 1", 15)
shot("02-desktop")
# launch apps as creator (same binaries Toolchest launches)
def launch(cmd, wait):
    send(f"runuser -u creator -- env DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000 {cmd} >/tmp/app.log 2>&1 &", wait)
launch("creative-desktop fm /home/creator", 10); shot("03-filemanager")
launch("kirihari", 30); shot("04-kirihari")
launch("kasane", 30); shot("05-kasane")
launch("creative-desktop monitor", 10); shot("06-monitor")
launch("creative-desktop gpudemo", 12); shot("07-gpudemo")
send(f"{XD} mousemove 760 878 click 1", 5); shot("08-desk2")
send(f"{XD} mousemove 700 878 click 1", 5); shot("09-desk1-back")
send("DISPLAY=:0 glxinfo -B | grep -E 'renderer|Device|Version|Accelerated'", 8)
send("ffmpeg -hide_banner -encoders 2>/dev/null | grep -E 'h264_(vaapi|nvenc|qsv)|libx264 '", 5)
send("uname -a; ls /home/creator/Projects/demo/kirihari /home/creator/Projects/demo/kasane", 5)
send("echo persistence-test > /home/creator/persist-check.txt; sync", 5)
send("systemctl poweroff", 20)
try: qemu.wait(timeout=30)
except subprocess.TimeoutExpired: qemu.kill()
print("done")
