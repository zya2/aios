#!/usr/bin/env python3
"""Build the AiOS （藍OS) disk image.

Base: Debian 13 (trixie) glibc userland — chosen because NVIDIA's
proprietary driver, Mesa, Firefox and fcitx5/mozc all need glibc;
Alpine/musl (SabaOS/TokiOS pattern) cannot host them.
Kernel: own-built, dedicated-tuned (kernel/); falls back to the Debian
kernel package only if the own build is absent, and says so loudly.
Desktop/session/apps: written from scratch in this repo (desktop/,
apps/kirihari, apps/kasane copies).

Layout: GPT, p1 ESP 512MiB FAT32 (systemd-boot + kernel),
p2 root ext4 label CREATIVE-ROOT (writable; home persists).
No initramfs: boot-critical drivers are built into the kernel.
"""
import binascii
import os
import shutil
import struct
import subprocess
import sys
import uuid
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD = ROOT / "build"
ROOTFS = BUILD / "rootfs"
OVERLAY = ROOT / "rootfs-overlay"
VERSION = "0.3.6"
# Unique per build: boot entries use root=PARTUUID= so an installed
# disk and the USB stick can both be attached without ambiguity.
ROOT_PARTUUID = uuid.uuid4()
CODENAME = "indigo-creative-os"  # internal only
DISTNAME = "aios"

PACKAGES = [
    "systemd", "systemd-sysv", "systemd-boot", "udev", "dbus", "polkitd",
    "sudo", "kmod", "locales", "tzdata", "ca-certificates", "curl", "git",
    "zip", "unzip", "pciutils", "usbutils", "e2fsprogs", "dosfstools",
    "network-manager", "wpasupplicant", "bluez", "udisks2",
    "pipewire", "pipewire-pulse", "pipewire-alsa", "wireplumber", "alsa-utils",
    "xserver-xorg-core", "xserver-xorg-input-libinput", "xserver-xorg-input-evdev",
    "xserver-xorg-video-nouveau", "xserver-xorg-video-intel",
    "xserver-xorg-video-qxl", "xserver-xorg-video-fbdev",
    "x11-xserver-utils", "x11-utils", "xinit", "xdotool",
    # Lightweight compositor (v0.3.5): without one, moving a window
    # leaves trails because the fullscreen shell only repaints on
    # its 800ms poll, and NVIDIA output tears. picom keeps window
    # pixmaps and presents with vsync; no shadows/fading, so the
    # Indigo-style look is unchanged.
    "picom",
    "libgl1-mesa-dri", "mesa-utils", "mesa-vulkan-drivers", "vulkan-tools",
    "mesa-va-drivers", "intel-media-va-driver", "vainfo",
    "firmware-linux-free", "firmware-misc-nonfree", "firmware-iwlwifi",
    "firmware-realtek", "firmware-intel-graphics",
    # GP10x (GTX 1060) signed firmware: without it nouveau has
    # modesetting only and Mesa renders via llvmpipe (v0.3.3).
    "firmware-nvidia-graphics",
    "firefox-esr", "alacritty", "ffmpeg",
    "fonts-noto-cjk", "fonts-noto-color-emoji", "fonts-dejavu-core",
    "fcitx5", "fcitx5-mozc", "fcitx5-frontend-gtk3", "fcitx5-frontend-gtk4",
    "xdg-desktop-portal", "xdg-desktop-portal-gtk", "xdg-utils",
    "shared-mime-info", "desktop-file-utils",
    "libasound2t64", "libx11-6", "libxcb1", "libxkbcommon0", "libxkbcommon-x11-0", "libwayland-client0",
    "zram-tools",
    # v0.3.0 usability / real-hardware pass
    "iproute2", "fdisk", "cloud-guest-utils", "udiskie", "rsync",
    "xinput", "pulseaudio-utils", "systemd-timesyncd",
    # NVIDIA proprietary userspace (550.163.01, last branch with
    # Pascal/GTX 1060 support in trixie). Kernel modules are built
    # for our custom kernel and installed separately below; the
    # nvidia-kernel-dkms package itself is not installed (it would
    # try to build against Debian kernel headers in the chroot).
    "nvidia-driver-libs", "nvidia-driver-bin", "xserver-xorg-video-nvidia",
    "nvidia-vdpau-driver", "nvidia-alternative", "nvidia-support",
    "libnvidia-encode1", "nvidia-vaapi-driver", "nvidia-settings",
    "libcuda1", "nvidia-smi", "nvidia-kernel-common",
]


def run(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), flush=True)
    subprocess.run(cmd, check=True, **kw)


def chroot(cmd):
    run(["chroot", str(ROOTFS), "/bin/sh", "-c", cmd],
        env={**os.environ, "DEBIAN_FRONTEND": "noninteractive", "LC_ALL": "C"})


def mount_chroot():
    for src, dst, fstype in [
        ("proc", "proc", "proc"), ("sysfs", "sys", "sysfs"),
        ("devtmpfs", "dev", "devtmpfs"), ("devpts", "dev/pts", "devpts"),
        ("tmpfs", "run", "tmpfs"),
    ]:
        target = ROOTFS / dst
        target.mkdir(parents=True, exist_ok=True)
        subprocess.run(["mount", "-t", fstype, src, str(target)], check=False)


def umount_chroot():
    for dst in ["dev/pts", "dev", "proc", "sys", "run"]:
        subprocess.run(["umount", "-l", str(ROOTFS / dst)], check=False)


def build_rootfs():
    marker = BUILD / ".rootfs-done"
    if marker.exists() and "--force-rootfs" not in sys.argv:
        print("rootfs already built, skipping (use --force-rootfs to redo)")
        return
    if (ROOTFS / "usr/bin/apt-get").exists():
        print("rootfs exists, reusing (delete build/rootfs for clean rebuild)")
    else:
        ROOTFS.mkdir(parents=True, exist_ok=True)
        run(["debootstrap", "--variant=minbase", "--components=main,contrib,non-free,non-free-firmware",
             "trixie", str(ROOTFS), "http://deb.debian.org/debian"])
    (ROOTFS / "etc/apt/sources.list").write_text(
        "deb http://deb.debian.org/debian trixie main contrib non-free non-free-firmware\n")
    # Build-time networking: inherit host resolver + proxy host entry so
    # apt inside the chroot can reach the archive through the same egress
    # path as the host. Final image hosts are set later below.
    try:
        shutil.copy2("/etc/resolv.conf", ROOTFS / "etc/resolv.conf")
    except OSError:
        (ROOTFS / "etc/resolv.conf").write_text("nameserver 1.1.1.1\n")
    try:
        host_hosts = Path("/etc/hosts").read_text()
        proxy_lines = [l for l in host_hosts.splitlines() if "proxy" in l]
        (ROOTFS / "etc/hosts").write_text(
            "127.0.0.1 localhost\n" + "\n".join(proxy_lines) + "\n")
    except OSError:
        pass
    mount_chroot()
    try:
        chroot("apt-get -o APT::Sandbox::User=root update")
        # Install in batches: one giant resolver run is pathological on
        # small/shared CPUs; batches also localise failures.
        for i in range(0, len(PACKAGES), 12):
            batch = PACKAGES[i:i + 12]
            print(f"apt batch {i // 12 + 1}: {' '.join(batch)}", flush=True)
            chroot("apt-get -o APT::Sandbox::User=root -o Acquire::Retries=3 "
                   "install -y --no-install-recommends " + " ".join(batch))
        # whisper.cpp if Debian trixie carries it (Kirihari subtitles)
        chroot("apt-cache show whisper.cpp >/dev/null 2>&1 && apt-get install -y --no-install-recommends whisper.cpp || echo 'whisper.cpp not in trixie, skipping'")
        chroot("apt-get clean; rm -rf /var/lib/apt/lists/*")
        # locale + timezone
        chroot("sed -i 's/^# ja_JP.UTF-8/ja_JP.UTF-8/' /etc/locale.gen; locale-gen ja_JP.UTF-8; "
               "echo 'LANG=ja_JP.UTF-8' > /etc/locale.conf; "
               "ln -sf /usr/share/zoneinfo/Asia/Tokyo /etc/localtime; echo Asia/Tokyo > /etc/timezone")
        # user
        chroot("id creator >/dev/null 2>&1 || useradd -m -u 1000 -s /bin/bash "
               "-G sudo,audio,video,render,input,plugdev,netdev,bluetooth creator; "
               "echo 'creator:creative' | chpasswd; echo 'root:creative' | chpasswd")
        chroot("echo aios > /etc/hostname; "
               "printf '127.0.0.1 localhost\\n127.0.1.1 aios\\n' > /etc/hosts")
        # services
        chroot("systemctl enable creative-session.service NetworkManager systemd-networkd-wait-online.service 2>/dev/null; "
               "systemctl disable getty@tty1.service 2>/dev/null; "
               "systemctl set-default multi-user.target")
        chroot("update-mime-database /usr/share/mime 2>/dev/null; update-desktop-database 2>/dev/null; fc-cache -f >/dev/null 2>&1; true")
    finally:
        umount_chroot()
    (BUILD / ".rootfs-done").write_text("done\n")


def ensure_packages():
    """Install any PACKAGES missing from a reused rootfs (e.g. IME
    frontends added after the rootfs was first built)."""
    missing = []
    for pkg in PACKAGES:
        r = subprocess.run(["chroot", str(ROOTFS), "dpkg", "-s", pkg],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if r.returncode != 0:
            missing.append(pkg)
    if not missing:
        print("all packages present in rootfs")
        return
    print(f"installing missing packages: {' '.join(missing)}")
    (ROOTFS / "etc/apt/sources.list").write_text(
        "deb http://deb.debian.org/debian trixie main contrib non-free non-free-firmware\n")
    resolv = ROOTFS / "etc/resolv.conf"
    resolv.unlink(missing_ok=True)
    try:
        shutil.copy2("/etc/resolv.conf", resolv)
    except OSError:
        resolv.write_text("nameserver 1.1.1.1\n")
    try:
        host_hosts = Path("/etc/hosts").read_text()
        proxy_lines = [l for l in host_hosts.splitlines() if "proxy" in l]
        (ROOTFS / "etc/hosts").write_text(
            "127.0.0.1 localhost\n127.0.1.1 aios\n" + "\n".join(proxy_lines) + "\n")
    except OSError:
        pass
    mount_chroot()
    try:
        chroot("apt-get -o APT::Sandbox::User=root update")
        chroot("apt-get -o APT::Sandbox::User=root -o Acquire::Retries=3 "
               "install -y --no-install-recommends " + " ".join(missing))
        chroot("apt-get clean; rm -rf /var/lib/apt/lists/*")
    finally:
        umount_chroot()


def write_identity():
    """Hostname + os-release, rewritten every build so a reused rootfs
    picks up renames/version bumps."""
    (ROOTFS / "etc/hostname").write_text("aios\n")
    (ROOTFS / "etc/hosts").write_text(
        "127.0.0.1 localhost\n127.0.1.1 aios\n")
    os_release = (
        'PRETTY_NAME="藍OS (AiOS) ' + VERSION + '"\n'
        'NAME="藍OS"\n'
        'VERSION_ID="' + VERSION + '"\n'
        'VERSION="' + VERSION + '"\n'
        'ID=aios\n'
        'ID_LIKE=debian\n'
    )
    (ROOTFS / "usr/lib/os-release").write_text(os_release, encoding="utf-8")
    etc_os = ROOTFS / "etc/os-release"
    etc_os.unlink(missing_ok=True)
    etc_os.symlink_to("../usr/lib/os-release")
    (ROOTFS / "etc/issue").write_text(
        "藍OS (AiOS) " + VERSION + " \\n \\l\n", encoding="utf-8")


def install_overlay_and_apps():
    ensure_packages()
    write_identity()
    # overlay
    for src in OVERLAY.rglob("*"):
        if src.is_file():
            dst = ROOTFS / src.relative_to(OVERLAY)
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
    # desktop binary
    desktop = ROOT / "desktop/target/release/creative-desktop"
    if not desktop.exists():
        sys.exit("creative-desktop binary missing: build desktop/ first")
    shutil.copy2(desktop, ROOTFS / "usr/local/bin/creative-desktop")
    # flagship apps (staged by app builder) — warn loudly if absent
    staged = BUILD / "apps-staged"
    for app in ["kirihari", "kasane"]:
        binary = staged / app / app
        if binary.exists():
            shutil.copy2(binary, ROOTFS / f"usr/local/bin/{app}")
            print(f"installed {app} ({binary.stat().st_size} bytes)")
        else:
            print(f"WARNING: {app} binary not staged yet ({binary})")
    # whisper.cpp for Kirihari auto subtitles (v0.3.5): MIT, built
    # from source, base model bundled so subtitles work offline.
    # Kirihari searches beside its binary: /usr/local/bin/whisper/.
    whisper = staged / "whisper"
    if (whisper / "whisper-cli").exists():
        dst = ROOTFS / "usr/local/bin/whisper"
        if dst.exists():
            shutil.rmtree(dst)
        shutil.copytree(whisper, dst)
        os.chmod(dst / "whisper-cli", 0o755)
        print("installed whisper-cli + base model")
    else:
        print("WARNING: whisper-cli not staged; auto subtitles unavailable")
    demo = staged / "demo"
    if demo.exists():
        dst = ROOTFS / "home/creator/Projects/demo"
        if dst.exists():
            shutil.rmtree(dst)
        shutil.copytree(demo, dst)
    # kernel modules (own build) if staged
    modules = ROOT / "kernel/staged/lib/modules"
    if modules.exists():
        dst = ROOTFS / "usr/lib/modules"
        dst.mkdir(parents=True, exist_ok=True)
        subprocess.run(["cp", "-a", str(modules) + "/.", str(dst)], check=True)
        print(f"installed kernel modules from {modules}")
    else:
        print("WARNING: kernel modules not staged")
    # welcome file
    (ROOTFS / "home/creator/Desktop").mkdir(parents=True, exist_ok=True)
    (ROOTFS / "home/creator/Desktop/はじめに.txt").write_text(
        "藍OS (AiOS) v" + VERSION + " へようこそ\n\n"
        "・左上の Toolchest から Kirihari / Kasane / ブラウザ / 端末が開けます\n"
        "・下の Desks で仮想デスクトップを切り替えます\n"
        "・日本語入力: Ctrl+Space または 半角/全角 キーで切替（下の「あ/A」ボタンでも可）\n"
        "・Projects/demo にデモ素材があります\n"
        "・ログインパスワード初期値: creative（設定で変更できます）\n"
        "・実機起動の手順は REAL-HARDWARE_JA.md（zip内）を見てください\n"
        "・内蔵ディスクへ入れる場合は Toolchest→システム→内蔵ディスクへインストール\n",
        encoding="utf-8")
    # enable session + AiOS services (units arrive via overlay)
    wants = ROOTFS / "etc/systemd/system/multi-user.target.wants"
    wants.mkdir(parents=True, exist_ok=True)
    for unit in ["creative-session.service", "aios-gpu.service",
                 "aios-growroot.service"]:
        link = wants / unit
        link.unlink(missing_ok=True)
        link.symlink_to(f"/etc/systemd/system/{unit}")
    # Text login on tty2 always (Ctrl+Alt+F2): fallback if the
    # graphical session cannot start on real hardware.
    getty_wants = ROOTFS / "etc/systemd/system/getty.target.wants"
    getty_wants.mkdir(parents=True, exist_ok=True)
    glink = getty_wants / "getty@tty2.service"
    glink.unlink(missing_ok=True)
    glink.symlink_to("/usr/lib/systemd/system/getty@.service")
    # systemd-timesyncd for NTP setting
    sysinit = ROOTFS / "etc/systemd/system/sysinit.target.wants"
    sysinit.mkdir(parents=True, exist_ok=True)
    link = sysinit / "systemd-timesyncd.service"
    link.unlink(missing_ok=True)
    link.symlink_to("/usr/lib/systemd/system/systemd-timesyncd.service")
    for helper in ["aios-apply-settings", "aios-gpu", "aios-growroot",
                   "aios-set-password", "aios-set-timezone", "aios-install"]:
        hp = ROOTFS / "usr/local/bin" / helper
        if hp.exists():
            os.chmod(hp, 0o755)
    # polkitd (own user) must read its rules; sudoers must be 0440
    for path, mode in [
        ("etc/polkit-1/rules.d/49-aios-creator.rules", 0o644),
        ("etc/sudoers.d/creative-power", 0o440),
        ("etc/modprobe.d/aios-gpu.conf", 0o644),
        # read by creator-session processes (picom, portal);
        # overlay copies can land 0660 root:root and become
        # unreadable, which silently disabled both (v0.3.5)
        ("etc/xdg/picom.conf", 0o644),
        ("etc/xdg-desktop-portal/portals.conf", 0o644),
    ]:
        fp = ROOTFS / path
        if fp.exists():
            os.chmod(fp, mode)
    # NVIDIA proprietary kernel modules built for 6.12.123-creative1
    nv = BUILD / "nvidia-modules"
    kos = sorted(nv.glob("*.ko")) if nv.exists() else []
    if kos:
        dst = ROOTFS / "usr/lib/modules/6.12.123-creative1/updates/dkms"
        dst.mkdir(parents=True, exist_ok=True)
        for ko in kos:
            shutil.copy2(ko, dst / ko.name)
            print(f"installed NVIDIA module {ko.name} ({ko.stat().st_size} bytes)")
        subprocess.run(["chroot", str(ROOTFS), "depmod", "6.12.123-creative1"],
                       check=False)
        dkms_src = nv / "dkms-source"
        if dkms_src.exists():
            dst_src = ROOTFS / "usr/src/nvidia-550.163.01"
            if dst_src.exists():
                shutil.rmtree(dst_src)
            shutil.copytree(dkms_src, dst_src)
            print("installed NVIDIA DKMS source for rebuilds")
    else:
        print("WARNING: NVIDIA modules not built (build/nvidia-modules/*.ko absent); "
              "nouveau fallback only")
    # final image: let NetworkManager own DNS (build-time resolv.conf was
    # inherited from the build host and must not ship)
    resolv = ROOTFS / "etc/resolv.conf"
    resolv.unlink(missing_ok=True)
    resolv.symlink_to("/run/NetworkManager/resolv.conf")
    subprocess.run(["chown", "-R", "1000:1000", str(ROOTFS / "home/creator")], check=False)
    os.chmod(ROOTFS / "usr/local/bin/creative-xsession", 0o755)
    os.chmod(ROOTFS / "usr/local/bin/creative-desktop", 0o755)


def pick_kernel():
    staged = ROOT / "kernel/staged"
    for name in ["bzImage", "vmlinuz-creative", "vmlinuz"]:
        p = staged / name
        if p.exists():
            print(f"kernel: own-built {p}")
            return p, True
    boots = sorted((ROOTFS / "boot").glob("vmlinuz-*"))
    if boots:
        print(f"WARNING: own kernel not staged; falling back to Debian kernel {boots[-1]}")
        return boots[-1], False
    sys.exit("no kernel available (own build missing and no Debian kernel in rootfs)")


def build_esp(kernel_path):
    esp = BUILD / "esp.img"
    esp.unlink(missing_ok=True)
    run(["dd", "if=/dev/zero", f"of={esp}", "bs=1M", "count=128", "status=none"])
    run(["mkfs.vfat", "-F", "32", "-n", "CREATIVEESP", str(esp)])
    boot_efi = None
    for cand in [
        ROOTFS / "usr/lib/systemd/boot/efi/systemd-bootx64.efi",
        ROOTFS / "usr/lib/systemd/boot/efi/systemd-bootx64.efi.signed",
    ]:
        if cand.exists():
            boot_efi = cand
            break
    if boot_efi is None:
        sys.exit("systemd-boot EFI binary not found in rootfs")
    cmdline_file = ROOT / "kernel/cmdline.txt"
    extra = ""
    if cmdline_file.exists():
        # kernel/cmdline.txt is a reference; root/console are set here.
        toks = [t for t in cmdline_file.read_text().split()
                if not t.startswith(("root=", "console=", "loglevel=",
                                     "quiet", "splash")) and t != "rw"]
        extra = " ".join(toks)
    # Visible boot: no quiet, loglevel=7, systemd status on screen, so a
    # black-screen hang shows where it stopped (real-hardware report
    # 2026-12-30: menu then minutes of black). Boot titles are ASCII
    # only: some firmware fonts cannot render the Japanese title.
    base_opts = (f"root=PARTUUID={ROOT_PARTUUID} rw console=ttyS0,115200 "
                 f"console=tty0 loglevel=7 systemd.show_status=1 {extra}")
    entries = {
        "aios.conf": (
            "title AiOS " + VERSION + "\n"
            "linux /vmlinuz-creative\n"
            # modeset+fbdev: documented workaround for the
            # proprietary driver vs simpledrm coexistence issue.
            f"options {base_opts} nvidia-drm.modeset=1 nvidia-drm.fbdev=1\n"
        ),
        "aios-nouveau.conf": (
            "title AiOS " + VERSION + " (nouveau)\n"
            "linux /vmlinuz-creative\n"
            f"options {base_opts} aios.nouveau=1\n"
        ),
        "aios-nopicom.conf": (
            "title AiOS " + VERSION + " (no compositor)\n"
            "linux /vmlinuz-creative\n"
            f"options {base_opts} aios.nopicom=1 "
            "nvidia-drm.modeset=1 nvidia-drm.fbdev=1\n"
        ),
        "aios-safe.conf": (
            "title AiOS " + VERSION + " (safe graphics)\n"
            "linux /vmlinuz-creative\n"
            f"options {base_opts} aios.safe=1 aios.nopicom=1 nomodeset\n"
        ),
    }
    tmp = BUILD / "esp-tmp"
    if tmp.exists():
        shutil.rmtree(tmp)
    (tmp / "EFI/BOOT").mkdir(parents=True)
    (tmp / "loader/entries").mkdir(parents=True)
    shutil.copy2(boot_efi, tmp / "EFI/BOOT/BOOTX64.EFI")
    shutil.copy2(kernel_path, tmp / "vmlinuz-creative")
    (tmp / "loader/loader.conf").write_text("default aios.conf\ntimeout 3\neditor no\n")
    for name, text in entries.items():
        (tmp / "loader/entries" / name).write_text(text)
    for src in sorted(tmp.rglob("*"), key=lambda q: len(q.parts)):
        if src.is_dir():
            rel = src.relative_to(tmp)
            subprocess.run(["mmd", "-i", str(esp), f"::{rel}"], check=False)
    for src in tmp.rglob("*"):
        if src.is_file():
            rel = src.relative_to(tmp)
            run(["mcopy", "-i", str(esp), str(src), f"::{rel}"])
    return esp


def slim_rootfs():
    """Remove safely-droppable bulk before imaging (v0.3.1 lightweight
    pass): non-ja/en locales, man pages, docs except copyright,
    apt caches/lists, journals, user caches. Firmware, NVIDIA,
    Kirihari/Kasane/Firefox/fcitx5-mozc are NOT touched."""
    def du(path):
        if not path.exists():
            return 0
        return int(subprocess.check_output(["du", "-sb", str(path)]).split()[0])
    before = du(ROOTFS)
    removed = {}
    loc = ROOTFS / "usr/share/locale"
    n = 0
    if loc.exists():
        for d in loc.iterdir():
            if d.is_dir() and not (d.name.startswith("ja") or d.name.startswith("en")):
                n += du(d); shutil.rmtree(d, ignore_errors=True)
    removed["locale(non-ja/en)"] = n
    for rel in ["usr/share/man", "var/cache/apt", "var/lib/apt/lists",
                "var/log/journal", "root/.cache", "home/creator/.cache"]:
        d = ROOTFS / rel
        removed[rel] = du(d)
        if d.exists():
            shutil.rmtree(d, ignore_errors=True)
            d.mkdir(parents=True, exist_ok=True)
    doc = ROOTFS / "usr/share/doc"
    n = 0
    if doc.exists():
        for d in doc.iterdir():
            if d.is_dir():
                for f in d.iterdir():
                    if f.is_file() and f.name != "copyright":
                        n += f.stat().st_size; f.unlink(missing_ok=True)
    removed["doc(except copyright)"] = n
    for k, v in removed.items():
        if v:
            print(f"slim: removed {k}: {v/1e6:.1f} MB")
    after = du(ROOTFS)
    print(f"slim: rootfs {before/1e9:.2f} GB -> {after/1e9:.2f} GB "
          f"(-{(before-after)/1e6:.0f} MB)")


def build_root_image():
    root_img = BUILD / "root.img"
    root_img.unlink(missing_ok=True)
    du = int(subprocess.check_output(["du", "-sb", str(ROOTFS)]).split()[0])
    # Slim image (v0.3.1): used + 768MiB headroom for first boot /
    # updates / work. growroot expands to the full medium on first
    # boot, so shipping gigabytes of empty space only slowed the
    # USB write (Rufus writes the zeros too).
    size = du + 768 * 1024 * 1024
    size_mb = size // (1024 * 1024)
    print(f"rootfs {du/1e9:.2f} GB -> root image {size_mb} MiB")
    run(["mke2fs", "-t", "ext4", "-L", "CREATIVE-ROOT", "-m", "1",
         "-d", str(ROOTFS), str(root_img), f"{size_mb}M"])
    return root_img


def assemble_gpt(esp, root_img, out):
    sector = 512
    align = 2048  # 1MiB
    esp_sectors = esp.stat().st_size // sector
    root_sectors = root_img.stat().st_size // sector
    esp_start = align
    root_start = esp_start + esp_sectors
    root_start = (root_start + align - 1) // align * align
    total_sectors = root_start + root_sectors + align
    with open(out, "wb") as f:
        f.truncate(total_sectors * sector)
        # protective MBR
        mbr = bytearray(512)
        mbr[446 + 4] = 0xEE
        struct.pack_into("<I", mbr, 446 + 8, 1)
        struct.pack_into("<I", mbr, 446 + 12, min(total_sectors - 1, 0xFFFFFFFF))
        mbr[510:512] = b"\x55\xaa"
        f.seek(0)
        f.write(mbr)
        disk_guid = uuid.uuid4().bytes_le
        entries = []
        for type_guid, name, start, count, uniq in [
            (uuid.UUID("C12A7328-F81F-11D2-BA4B-00A0C93EC93B"), "ESP", esp_start, esp_sectors, uuid.uuid4()),
            (uuid.UUID("0FC63DAF-8483-4772-8E79-3D69D8477DE4"), "CREATIVE-ROOT", root_start, root_sectors, ROOT_PARTUUID),
        ]:
            e = bytearray(128)
            e[0:16] = type_guid.bytes_le
            e[16:32] = uniq.bytes_le
            struct.pack_into("<QQQ", e, 32, start, start + count - 1, 0)
            name_utf16 = name.encode("utf-16-le")[:72]
            e[56:56 + len(name_utf16)] = name_utf16
            entries.append(bytes(e))
        entries_blob = b"".join(entries).ljust(128 * 128, b"\0")
        entries_crc = binascii.crc32(entries_blob) & 0xFFFFFFFF
        for header_lba, entries_lba, alt_lba in [
            (1, 2, total_sectors - 1),
            (total_sectors - 1, total_sectors - 33, 1),
        ]:
            header = bytearray(512)
            header[0:8] = b"EFI PART"
            struct.pack_into("<IIII", header, 8, 0x00010000, 92, 0, 0)
            struct.pack_into("<QQQQ", header, 24, header_lba, alt_lba, 34, total_sectors - 34)
            header[56:72] = disk_guid
            struct.pack_into("<QIII", header, 72, entries_lba, 128, 128, entries_crc)
            crc = binascii.crc32(bytes(header[:92])) & 0xFFFFFFFF
            struct.pack_into("<I", header, 16, crc)
            f.seek(header_lba * sector)
            f.write(header)
            f.seek(entries_lba * sector)
            f.write(entries_blob)
        # partition contents
        for img, start in [(esp, esp_start), (root_img, root_start)]:
            f.seek(start * sector)
            with open(img, "rb") as src:
                shutil.copyfileobj(src, f, 8 * 1024 * 1024)
    print(f"image: {out} ({out.stat().st_size/1e9:.2f} GB)")
    return out


def starter_zip(img):
    dist = Path.home() / "workspace/your_files"
    dist.mkdir(parents=True, exist_ok=True)
    zip_path = dist / f"{DISTNAME}-v{VERSION}-qemu-windows.zip"
    # Robust fallback starter (v0.1.1): the v0.1.0 single GL-only
    # config failed on stock QEMU for Windows (OpenGL/virglrenderer
    # disabled by default). Template lives in scripts/ so it can be
    # reviewed/tested as a file; keep its IMG name in sync on bump.
    bat = (ROOT / "scripts/run-qemu-windows.bat").read_bytes()
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as z:
        z.write(img, img.name)
        z.writestr("run-qemu-windows.bat", bat)
        for name, src in [
            ("OVMF_CODE.fd", "/usr/share/OVMF/OVMF_CODE_4M.fd"),
            ("OVMF_VARS.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"),
        ]:
            if Path(src).exists():
                z.write(src, name)
        readme = ROOT / "README_JA.md"
        if readme.exists():
            z.write(readme, "README_JA.md")
        guide = ROOT / "REAL-HARDWARE_JA.md"
        if guide.exists():
            z.write(guide, "REAL-HARDWARE_JA.md")
    print(f"starter zip: {zip_path} ({zip_path.stat().st_size/1e9:.2f} GB)")
    return zip_path


def main():
    BUILD.mkdir(parents=True, exist_ok=True)
    build_rootfs()
    install_overlay_and_apps()
    kernel, own = pick_kernel()
    print(f"kernel own-built: {own}")
    esp = build_esp(kernel)
    slim_rootfs()
    root_img = build_root_image()
    out = Path.home() / f"workspace/your_files/{DISTNAME}-v{VERSION}.img"
    out.parent.mkdir(parents=True, exist_ok=True)
    assemble_gpt(esp, root_img, out)
    if "--zip" in sys.argv:
        starter_zip(out)


if __name__ == "__main__":
    main()
