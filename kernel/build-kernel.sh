#!/bin/bash
# Reproducible build: own-built Linux 6.12 LTS kernel, creative-desktop tuning.
# Usage: ./build-kernel.sh [jobs]    (default jobs=3, shared sandbox)
# Host deps (Debian/Ubuntu): gcc make bc flex bison libelf-dev libssl-dev
#   xz-utils zstd curl cpio kmod perl python3
set -euo pipefail
cd "$(dirname "$0")"
KVER="${KVER:-6.12.123}"
JOBS="${1:-3}"
KDIR="$PWD"
WORK="$PWD/work"
SRC="$WORK/linux-$KVER"
STAGED="$PWD/staged"
mkdir -p "$WORK" "$STAGED"

if [ ! -f "$WORK/linux-$KVER.tar.xz" ]; then
  curl -fL -o "$WORK/linux-$KVER.tar.xz" \
    "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-$KVER.tar.xz"
fi
echo "tarball sha256: $(sha256sum "$WORK/linux-$KVER.tar.xz" | cut -d' ' -f1)"
if [ ! -d "$SRC" ]; then
  tar -xJf "$WORK/linux-$KVER.tar.xz" -C "$WORK"
fi

cd "$SRC"
make x86_64_defconfig
# Apply creative tuning fragment on top of defconfig.
./scripts/kconfig/merge_config.sh -m .config "$KDIR/creative.fragment"
make olddefconfig
cp .config "$KDIR/config-creative-6.12"

export KBUILD_BUILD_USER="${KBUILD_BUILD_USER:-creative}"
export KBUILD_BUILD_HOST="${KBUILD_BUILD_HOST:-indigo}"
time make -j"$JOBS" bzImage modules

REL="$(make -s kernelrelease)"
echo "$REL" > "$STAGED/kernel-version.txt"
cp arch/x86/boot/bzImage "$STAGED/vmlinuz-creative"
cp arch/x86/boot/bzImage "$STAGED/bzImage"
cp System.map "$STAGED/System.map"
cp .config "$STAGED/config"
cp .config "$KDIR/config-creative-6.12"
# Stage modules (nouveau, iwlwifi, bt, kvm, uvc, ...) under staged/lib/modules/<rel>
rm -rf "$STAGED/lib"
make modules_install INSTALL_MOD_PATH="$STAGED" INSTALL_MOD_STRIP=1
# Drop build/source symlinks that point into the build tree.
rm -f "$STAGED/lib/modules/$REL/build" "$STAGED/lib/modules/$REL/source"
depmod -b "$STAGED" "$REL" || true
ln -sfn lib/modules "$STAGED/modules"
echo "=== staged ==="
ls -lh "$STAGED"
echo "kernel release: $REL"
file "$STAGED/vmlinuz-creative"
