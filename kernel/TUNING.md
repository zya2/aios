# カーネルチューニング — Linux 6.12 LTS「-creative1」

対象: クリエイティブデスクトップ OS v0.1（x86_64、Debian 13 trixie glibc ベース）
実機ターゲット: Surface Laptop 5（Intel Iris Xe）／ GTX 1060 6GB デスクトップ、QEMU 検証併用。
土台: kernel.org 公式 `linux-6.12.123.tar.xz`（6.12 LTS 系列、2026-12-19 リリース分）
＋ `arch/x86/configs/x86_64_defconfig` ＋ `creative.fragment`（このフォルダ）→ `make olddefconfig`。
確定 config は `config-creative-6.12`（ビルドに使ったものそのまま）。再現は `./build-kernel.sh`。

方針: 起動に必須なもの（GPU・ストレージ・入力・有線LAN）は組み込み `=y` にして
initramfs を最小化し、差し替えたいもの（nouveau・iwlwifi・Bluetooth・KVM・UVC）は
モジュール `=m` にして rootfs 側のファームウェア／プロプライエタリドライバと
共存・交換できるようにする。

## スケジューラ／レイテンシ

- `CONFIG_PREEMPT=y`（完全プリエンプション）: 描画・音声・入力の応答を優先。
  代償はスループット数%と消費電力。`CONFIG_PREEMPT_DYNAMIC=y` も有効（6.12 既定、起動時 `preempt=` で切替可）。
  RT カーネル（PREEMPT_RT）は入れていない
  （デスクトップ用途では過剰で、ドライバ互換性のリスクがある）。
- `CONFIG_HZ_1000=y` ＋ `CONFIG_HIGH_RES_TIMERS=y`: タイマ分解能 1ms。
  代償は割り込み回数増（アイドル時は下記の tickless で相殺）。
- `CONFIG_NO_HZ_IDLE=y`（`NO_HZ_FULL` は不採用）: アイドル CPU の tick 停止で省電力。
  NO_HZ_FULL は単一スレッド描画に効く場合があるが、RCU offload 等の設定が増え
  効果がワークロード依存のため v0.1 では見送り（正直なトレードオフ）。
- `CONFIG_SCHED_AUTOGROUP=y`: セッション単位の自動グループ化で、
  レンダリング中のデスクトップ操作のカクつきを抑える。
- `CONFIG_PSI=y`: メモリ／CPU／IO 圧力情報を userspace（systemd-oomd 等）へ公開。

## CPU 周波数／アイドル

- 既定ガバナ `schedutil`（`CPU_FREQ_DEFAULT_GOV_SCHEDUTIL`）＋ `performance` も有効:
  通常は schedutil で応答と省電力の両立、書き出し時は performance へ切替可能。
  defconfig 既定の `userspace` ガバナはデスクトップには不向きなため変更。
- `CONFIG_X86_INTEL_PSTATE=y`（Surface / Intel デスクトップ）＋
  `CONFIG_X86_ACPI_CPUFREQ=y`（汎用 ACPI P-state）、`CONFIG_INTEL_IDLE=y`。

## メモリ

- `CONFIG_TRANSPARENT_HUGEPAGE=y`（既定 madvise）: 大きな画像／動画バッファの
  TLB 圧を下げる。常時 always にしないのは、断片化とレイテンシの跳ねを避けるため。
- `CONFIG_ZRAM=y`、既定圧縮 zstd（`ZRAM_DEF_COMP_ZSTD`、lz4 も有効）:
  スワップを圧縮 RAM に置き、書き出し中のメモリ圧迫でも SSD を叩かない。
  有効化（サイズ決定）は userspace 側（systemd-zram-generator 等）の仕事。
- `CONFIG_NUMA` 無効、`CONFIG_NR_CPUS=32`: 単一ソケット機専用として軽量化。
  32 コア超の機材では使えない（ターゲット外）。

## ブロック／ストレージ

- `CONFIG_BLK_DEV_NVME=y`、`CONFIG_SATA_AHCI=y`、`CONFIG_ATA_GENERIC=y`、
  SCSI ディスク／光学、`CONFIG_USB_STORAGE=y` ＋ `CONFIG_USB_UAS=y`: 全部組み込み。
  root が NVMe / SATA / USB のどれでも initramfs なしに近い形で起動できる。
- IO スケジューラ: `mq-deadline`（既定として堅実）＋ `BFQ`（`IOSCHED_BFQ`、
  グループ対応）＋ `kyber` を有効化。6.12 には「既定スケジューラ」の
  Kconfig 選択肢がないため、BFQ を使う場合は `cmdline.txt` の `elevator=bfq`
  か udev ルールで指定する。BFQ は対話応答に強いが、NVMe の最大スループットは
  none/mq-deadline に譲る場合がある（正直なトレードオフ）。

## GPU／表示

- `CONFIG_DRM_I915=y`（組み込み）: Iris Xe の KMS・OpenGL/Vulkan（Mesa）・
  VAAPI/QSV（intel-media-driver）の土台。起動直後から表示できる。
  GuC/HuC ファームウェアは rootfs の linux-firmware から読む
  （`i915.enable_guc=3` は cmdline 参照。ファームウェア不在でも表示は出る）。
- `CONFIG_DRM_NOUVEAU=m`（モジュール）: GTX 1060 のオープンソースドライバ。
  モジュールにした理由は、NVENC を本気で使う場合にプロプライエタリ
  NVIDIA ドライバへ差し替え（nouveau を blacklist）できるようにするため。
  代償: nouveau のみでは GTX 1060 の性能・NVENC は限定的で、
  加速にはファームウェアが要る。NVENC 本命はプロプライエタリ側、が実態。
- `CONFIG_DRM_VIRTIO_GPU=y`、`CONFIG_DRM_BOCHS=y`、`CONFIG_DRM_SIMPLEDRM=y`、
  `CONFIG_FRAMEBUFFER_CONSOLE=y`、`CONFIG_DRM_FBDEV_EMULATION=y`:
  QEMU（virtio-gpu / bochs / UEFI GOP）でも確実に画面が出る。
- `CONFIG_UDMABUF=y`、`CONFIG_SYNC_FILE=y`: Wayland コンポジタ／
  GPU バッファ共有の土台。

## メディア（VAAPI / QSV / NVENC の配管）

- カーネル側の仕事は DRM（i915 / nouveau）と DMA-BUF まで。
  VAAPI/QSV の実体は userspace の intel-media-driver、NVENC は
  NVIDIA ドライバ側。カーネルに「VAAPI 有効化」スイッチは存在しない。
- `CONFIG_MEDIA_SUPPORT=m` ＋ `CONFIG_USB_VIDEO_CLASS=m`（UVC カメラ）、
  `CONFIG_INTEL_MEI=m` ＋ `CONFIG_INTEL_MEI_ME=m`（QSV 周辺の MEI 経路）。

## ネットワーク

- 有線は組み込み: `E1000E` / `R8169` / `IGB` / `VIRTIO_NET`（QEMU）。
- Wi-Fi はモジュール: `CONFIG_IWLWIFI=m` ＋ `CONFIG_IWLMVM=m`
  （cfg80211/mac80211 は組み込み）。ファームウェアは rootfs の
  linux-firmware が必須（無いと Wi-Fi は動かない）。
- Bluetooth はモジュール: `BT` / `BT_HCIBTUSB` / `BT_HCIUART`。

## USB／入力／音声

- `USB_XHCI_HCD` / `EHCI` / `OHCI` / `UHCI` 全部組み込み、`USB4=m`（Thunderbolt）。
- `HID` / `HID_GENERIC` / `USB_HID` / `HIDRAW` 組み込み、PS/2 キーボード／マウス
  （QEMU 用）、`JOYSTICK_XPAD=m`。
- 音声: `SND_HDA_INTEL=y` ＋ Realtek / HDMI / generic コーデック組み込み、
  `SND_USB_AUDIO=y`（USB DAC）、`SND_HRTIMER=y`。

## ファイルシステム

- 組み込み: ext4 / vfat / exfat / ntfs3 / squashfs（zstd・xz）/ overlayfs /
  FUSE / virtiofs / tmpfs / efivarfs / iso9660 / autofs。
  ライブ ISO（squashfs+overlay）と素材ドライブ（exfat/ntfs3）の両対応。
  UDF はモジュール。日本語ファイル名用に `NLS_CODEPAGE_932` を追加。
- 特殊／旧式ファイルシステム（ham radio 含む）は defconfig 既定のまま入れていない。

## プラットフォーム／その他

- EFI スタブ有効（ブートローダなしでも EFI から直接起動可）、
  ACPI バッテリー／ボタン／ファン／サーマル／ビデオ、coretemp、
  Surface 向け `SURFACE_GPE=m` / `SURFACE_HOTPLUG=m`、Intel LPSS I2C、
  RTC をシステム時刻へ（`RTC_HCTOSYS`）、ハイバネーション有効。
- systemd／ブラウザの土台: cgroups、namespaces、user namespace、
  seccomp、BPF syscall、fanotify/inotify、devtmpfs 自動マウント、
  AppArmor（SELinux は無効化。Debian 既定に合わせた）。
- KVM はモジュール（`KVM_INTEL` / `KVM_AMD`）: 仮想マシンも回せる。
- initramfs 圧縮: gzip / xz / zstd / lz4 対応。
- カーネル本体圧縮は zstd（`KERNEL_ZSTD`）: xz より展開が速く起動が短い。
  代償はイメージが少し大きい。モジュール圧縮も zstd。
- `CONFIG_IKCONFIG_PROC=y`: 起動中カーネルの config を `/proc/config.gz` で確認可能。
- ローカルバージョン `-creative1`（`uname -r` は `6.12.123-creative1`）。
  SGI / IRIX の商標は使っていない。

## 削ったもの（ビルド時間・サイズ・攻撃面）

- デバッグ情報（`DEBUG_INFO_NONE`）、BTF、`WERROR`、cgroup/PM/devres デバッグ、
  `KALLSYMS_ALL`、schedstats、IO トレース、プロファイリング、クラッシュダンプ。
  代償: カーネルクラッシュ時の解析はしにくい（v0.1 の割り切り）。
- NUMA、SELinux（AppArmor に一本化）。モジュール署名なし
  （自前ビルドのため。Secure Boot 環境では署名が別途必要）。

## ブートパラメータ（`cmdline.txt`）

```
root=PARTLABEL=CREATIVE-ROOT rw rootwait console=tty0 loglevel=4 i915.enable_guc=3 i915.enable_psr=1 nouveau.modeset=1 elevator=bfq zswap.enabled=0
```

- `quiet` / `splash` は付けない: 起動メッセージが見える方が
  実機トラブルの切り分けが速い（v0.1 方針）。`loglevel=4` で通常の
  情報メッセージは抑え、警告以上を表示。
- `root=PARTLABEL=CREATIVE-ROOT`: initramfs なしで GPT パーティション
  ラベルから root を特定できる。なお 6.12 では `CONFIG_PARTITION_UUIDS`
  という Kconfig シンボル自体が廃止され、PARTLABEL/PARTUUID 解決
  （`block/early-lookup.c`）は常時組み込みになっている（fragment の
  `CONFIG_PARTITION_UUIDS=y` は意図の明示で、olddefconfig で落ちる）。
  前提は `CONFIG_EFI_PARTITION=y`（有効済み）。
- `rootwait`: USB 起動時のデバイス出現待ち。NVMe/SATA では無害。
- `i915.enable_guc=3`: GuC 送信＋HuC 認証（QSV の低電力エンコード等）。
  linux-firmware の GuC/HuC が rootfs にあることが前提。
  問題が出たら `i915.enable_guc=0` に戻すのが第一の切り分け。
- `i915.enable_psr=1`: Panel Self Refresh（Surface の省電力）。ちらつく場合は `=0`。
- `nouveau.modeset=1`: GTX 1060 で KMS を有効化（既定でも有効だが明示）。
  プロプライエタリドライバを使う場合は nouveau 自体を blacklist する。
- `elevator=bfq`: 全ブロックデバイスの既定スケジューラを BFQ に。
  NVMe の最大性能を優先するなら外す（mq-deadline / none になる）。
- `zswap.enabled=0`: zram と二重に圧縮スワップを挟まない。
- `mitigations=off` は入れていない: 性能は上がるが CPU 脆弱性緩和を
  全部切ることになるため、既定では安全側。書き出し専用機として
  割り切る場合のみ、本人の判断で追加すること（性能差は世代依存で数%〜）。

## 未検証（正直な申告）

- 実機（Surface Laptop 5 の Iris Xe、GTX 1060、iwlwifi、Surface 周辺機器）では
  未起動。QEMU 起動確認もこのカーネル単体では未実施（rootfs 組み立て側と合わせる）。
- VAAPI/QSV/NVENC の実エンコードは userspace ドライバと実機が揃って初めて検証可能。
- ファームウェア（i915 GuC/HuC、iwlwifi、nouveau）は rootfs 側で
  linux-firmware を入れることが前提で、このフォルダには含めていない。
