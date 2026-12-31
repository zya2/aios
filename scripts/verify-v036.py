#!/usr/bin/env python3
"""AiOS v0.3.6 verification: slim image growroot (+4GiB), login,
desktop, settings, Kirihari/Kasane, installer GUI screenshot,
install to blank 12GB second disk (boot disk excluded from list),
then boot the target disk alone to login/desktop.
Usage: verify-v035.py <img> <outdir>"""
import os, shutil, socket, subprocess, sys, time
from pathlib import Path
SRC, OUT = Path(sys.argv[1]), Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
IMG = OUT / "aios-v036-copy.img"; IMG.unlink(missing_ok=True)
print("copying image...", flush=True); shutil.copyfile(SRC, IMG)
with open(IMG, "ab") as f: f.truncate(IMG.stat().st_size + 4*1024**3)
TGT = OUT / "target-disk.img"; TGT.unlink(missing_ok=True)
with open(TGT, "wb") as f: f.truncate(12*1024**3)
shutil.copyfile("/home/hatch/workspace/.tools-root/usr/share/OVMF/OVMF_VARS_4M.fd", OUT/"OVMF_VARS.fd")

def boot(drives, usb_first=False):
    args=["/home/hatch/workspace/tools/bin/qemu-system-x86_64","-machine","q35","-m","2048","-smp","2",
      "-drive","if=pflash,format=raw,readonly=on,file=/home/hatch/workspace/.tools-root/usr/share/OVMF/OVMF_CODE_4M.fd",
      "-drive",f"if=pflash,format=raw,file={OUT}/OVMF_VARS.fd"]
    for i,d in enumerate(drives):
        if usb_first and i==0:
            args+=["-drive",f"if=none,id=bootusb,format=raw,file={d}"]
        else:
            args+=["-drive",f"file={d},format=raw,if=virtio"]
    args+=["-vga","std","-display","none",
      "-device","qemu-xhci","-device","usb-tablet","-device","usb-kbd",
      "-netdev","user,id=net0","-device","virtio-net-pci,netdev=net0,rombar=0",
      "-audiodev","none,id=snd0","-device","intel-hda","-device","hda-output,audiodev=snd0",
      "-monitor",f"unix:{OUT}/monitor.sock,server,nowait",
      "-serial",f"unix:{OUT}/serial.sock,server,nowait"]
    if usb_first:
        args+=["-device","usb-storage,drive=bootusb,removable=false"]
    return subprocess.Popen(args, stdout=open(OUT/"qemu-stdout.log","ab"), stderr=subprocess.STDOUT)

class Session:
    def __init__(self, qemu, logname):
        self.qemu=qemu; time.sleep(3)
        self.ser=socket.socket(socket.AF_UNIX); self.ser.connect(str(OUT/"serial.sock")); self.ser.settimeout(2)
        self.log=open(OUT/logname,"wb")
        self.mon=socket.socket(socket.AF_UNIX); self.mon.connect(str(OUT/"monitor.sock")); self.mon.settimeout(5)
    def drain(self, sec):
        end=time.time()+sec
        while time.time()<end:
            try:
                d=self.ser.recv(65536)
                if d: self.log.write(d); self.log.flush()
            except socket.timeout: pass
    def expect(self, needle, timeout=300):
        buf=b""; end=time.time()+timeout
        while time.time()<end:
            try: d=self.ser.recv(65536)
            except socket.timeout: continue
            if d:
                self.log.write(d); self.log.flush(); buf+=d
                if needle.encode() in buf: return True
        print("EXPECT TIMEOUT", needle, flush=True); return False
    def send(self, s, wait=3):
        print(">",s,flush=True); self.ser.sendall((s+"\n").encode()); self.drain(wait)
    def shot(self, name):
        self.mon.sendall(f"screendump {OUT}/{name}.ppm\n".encode()); time.sleep(2)
        subprocess.run(["python3","-c","from PIL import Image;import sys;Image.open(sys.argv[1]).save(sys.argv[2])",str(OUT/f"{name}.ppm"),str(OUT/f"{name}.png")])
        (OUT/f"{name}.ppm").unlink(missing_ok=True); print("shot",name,flush=True)
    def mkey(self,k,wait=1.2):
        self.mon.sendall(f"sendkey {k}\n".encode()); time.sleep(wait)
    def mkeys(self,word):
        for ch in word: self.mkey(ch,0.9)
        time.sleep(2)
    def root_login(self):
        ok=False
        for _ in range(4):
            ok=self.expect("login:",300); self.drain(5)
            self.send("root",2)
            if not self.expect("パスワード",120):
                continue
            self.send("creative",2)
            if self.expect("#",120):
                return True
        return ok
    def gui_login(self):
        time.sleep(20)
        self.mkeys("creative"); self.mkey("ret",60)

ok=True
# ---- phase 1: slim image + blank target ----
s=Session(boot([IMG,TGT],usb_first=True),"serial-phase1.log")
ok&=s.root_login(); s.shot("01-login")
s.send("echo ==GROW==; df -h / | tail -1; lsblk -o NAME,SIZE,TYPE,MOUNTPOINT",6)
s.send("echo ==VERSION==; cat /usr/lib/os-release; creative-desktop --version",5)
s.send("echo ==GPUSTATUS==; cat /run/aios-gpu.status; cat /var/log/aios-gpu.log; ls /sys/class/drm; for d in /sys/class/drm/card[0-9]*; do echo $d $(readlink $d/device/driver); done; ls /etc/X11/xorg.conf.d/; cat /etc/X11/xorg.conf.d/10-aios-gpu.conf; cat /etc/modprobe.d/aios-gpu.conf",8)
s.send("echo ==GPUFW==; ls /usr/lib/firmware/nvidia/gp106/gr/ 2>/dev/null | head; which nvidia-smi; dpkg -l firmware-nvidia-graphics nvidia-smi nvidia-kernel-common 2>/dev/null | grep ^ii; ls /usr/lib/x86_64-linux-gnu/dri/nouveau_dri.so; grep -E 'modesetting|glamor|DRI|llvmpipe' /tmp/xorg.log | head -20",10)
s.send("echo ==INSTALLER-LIST==; runuser -u creator -- sudo /usr/local/bin/aios-install list; echo list-exit=$?",8)
s.send("echo ==AUDIT==; ffmpeg -hide_banner -encoders 2>/dev/null | grep -E 'libx264|h264_nvenc|h264_vaapi|h264_qsv'; ls ~/Projects/demo/kirihari ~/Projects/demo/kasane 2>/dev/null; ls /home/creator/Projects/demo/kirihari /home/creator/Projects/demo/kasane; kirihari --help 2>&1 | head -3; kasane --help 2>&1 | head -3; cat /etc/polkit-1/rules.d/49-aios-creator.rules; ls -l /usr/local/bin/aios-install; grep -c . /proc/cmdline; cat /proc/cmdline",10)
s.gui_login(); s.shot("02-desktop")
ENV="/tmp/creator-env.sh"
s.send("pid=$(pgrep -u creator -f 'creative-desktop shell' | head -1); tr '\\0' '\\n' < /proc/$pid/environ | grep -E '^(DBUS|DISPLAY|XDG_RUNTIME)' | sed 's/^/export /' > /tmp/creator-env.sh; cat /tmp/creator-env.sh",6)
def gui(cmd,wait=14):
    s.send(f"runuser -u creator -- bash -c 'source {ENV}; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000; nohup {cmd} >/tmp/gui.log 2>&1 &'",wait)
gui("creative-desktop settings"); s.shot("03-settings")
s.send("echo ==PICOM==; pgrep -af picom; cat /tmp/picom.log; runuser -u creator -- env DISPLAY=:0 xprop -root _NET_WM_CM_S0 2>&1 | head -3; dpkg -l picom | grep ^ii",8)
s.send("echo ==WATCHDOG==; cat /var/log/aios-session.log; ls -la /var/lib/aios/ 2>/dev/null; cat /var/lib/aios/picom-disabled 2>/dev/null; ls -l /tmp/aios-login-ready; cat /run/aios-session-attempts",8)
# picom-disabled path: flag + session restart must still reach login, no picom
s.send("mkdir -p /var/lib/aios; echo test-disable > /var/lib/aios/picom-disabled; systemctl restart creative-session; sleep 50; echo ==NOPICOM==; pgrep -af picom; ls -l /tmp/aios-login-ready; tail -5 /var/log/aios-session.log",40)
s.shot("03c-login-nopicom")
s.send("rm -f /var/lib/aios/picom-disabled; systemctl restart creative-session; sleep 55; echo ==PICOM-BACK==; pgrep -af picom; ls -l /tmp/aios-login-ready; tail -5 /var/log/aios-session.log",45)
s.shot("03d-login-picom-back")
s.gui_login(); s.shot("03e-desktop-again")
s.send("echo ==XRANDR==; runuser -u creator -- env DISPLAY=:0 xrandr --query | head -20",6)
# FileChooser portal dialog (Kirihari/Kasane rfd path): open via
# gdbus exactly as ashpd does, screenshot, then cancel with Escape.
s.send("runuser -u creator -- bash -c 'source /tmp/creator-env.sh; export DISPLAY=:0 HOME=/home/creator XDG_RUNTIME_DIR=/run/user/1000 XDG_CURRENT_DESKTOP=AiOS; nohup busctl --address=$DBUS_SESSION_BUS_ADDRESS call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.FileChooser OpenFile ssa{sv} \"\" \"open\" 1 handle_token s aios1 >/tmp/portal.log 2>&1 &'",10)
s.shot("03b-portal-filechooser")
s.send("cat /tmp/portal.log; pgrep -af xdg-desktop-portal | head",5)
s.send("runuser -u creator -- env DISPLAY=:0 xdotool key Escape; sleep 2; pkill -f busctl; true",5)

s.send("pkill -f '[c]reative-desktop settings'; sleep 2",5)
gui("creative-desktop installer",35); s.shot("04-installer")
gui("creative-desktop monitor",16); s.shot("04b-monitor")
s.send("pkill -f '[c]reative-desktop monitor'; sleep 2",5)
gui("kirihari",20); s.shot("05-kirihari")
gui("kasane",20); s.shot("06-kasane")
s.send("pgrep -af 'kirihari|kasane|creative-desktop' | head -10",5)
s.send("echo ==WHISPER==; ls -l /usr/local/bin/whisper/ /usr/local/bin/whisper/models/; /usr/local/bin/whisper/whisper-cli --help 2>&1 | head -5; echo whisper-exit=$?; ldd /usr/local/bin/whisper/whisper-cli",10)
s.send("echo ==DIAG==; pgrep -af picom; ls -l /etc/xdg/picom.conf /etc/xdg-desktop-portal/portals.conf; cat /etc/xdg-desktop-portal/portals.conf; ffmpeg -hide_banner -encoders 2>/dev/null | grep -E 'nvenc|vaapi|qsv|libx264'; ls /sys/class/net; cat /sys/power/state 2>/dev/null; runuser -u creator -- bash -c 'source /tmp/creator-env.sh; fcitx5-remote; fcitx5-remote -n'",10)
gui("creative-desktop fm /home/creator",16); s.shot("06b-fm")
gui("creative-desktop editor",14); s.shot("06c-editor")
s.send("runuser -u creator -- env DISPLAY=:0 xdotool search --name . getwindowname %@ 2>/dev/null | head -20; pgrep -af 'creative-desktop (fm|editor)' | head",6)
s.send("pkill -f '[c]reative-desktop fm'; pkill -f '[c]reative-desktop editor'; sleep 2; true",5)

s.send("pkill -x kirihari; pkill -x kasane; pkill -f '[c]reative-desktop settings'; pkill -f '[c]reative-desktop installer'; sleep 2; free -m | head -2",8)
# install exactly as the GUI backend call does (as creator via sudo)
s.send("echo ==INSTALL-START==; runuser -u creator -- sudo /usr/local/bin/aios-install install /dev/vda --confirm-erase /dev/vda; echo install-exit=$?",10)
ok&=s.expect("install-exit=0",3600); s.drain(5)
s.send("echo ==TARGET==; lsblk -o NAME,SIZE,FSTYPE,LABEL,PARTLABEL /dev/vda; blkid /dev/vda2",6)
s.shot("07-after-install")
s.send("poweroff",5); s.drain(15); s.qemu.wait(timeout=180)
print("phase1 done ok=",ok,flush=True)

# ---- phase 2: target disk alone ----
shutil.copyfile("/home/hatch/workspace/.tools-root/usr/share/OVMF/OVMF_VARS_4M.fd", OUT/"OVMF_VARS.fd")
s=Session(boot([TGT]),"serial-phase2.log")
ok&=s.root_login(); s.shot("08-installed-login")
s.send("echo ==INSTALLED==; df -h / | tail -1; lsblk -o NAME,SIZE,TYPE,MOUNTPOINT; cat /proc/cmdline",6)
s.gui_login(); s.shot("09-installed-desktop")
s.send("poweroff",5); s.drain(15); s.qemu.wait(timeout=180)
print("VERIFY DONE ok=",ok,flush=True)
