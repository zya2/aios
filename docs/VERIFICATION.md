# 検証記録 v0.1.0（2026-12-29）

## 成果物（最終ファイル自体から再計算）
- `indigo-creative-os-v0.1.0.img` 6,981,419,008 B
  SHA256 `1141a7485abe9ca4e587554204f806d7483a74ade08f3de2feedd1912d5e3708`
- `indigo-creative-os-v0.1.0-qemu-windows.zip` 874,175,551 B
  SHA256 `d0c881adde6a5755588cae82aaf8876296267d35e8eb0edf58850528389263cb`
  中身: img / run-qemu-windows.bat（ASCII名・引用符罠なし・WHPX→TCGフォールバック）
  / OVMF_CODE.fd / OVMF_VARS.fd / README_JA.md
  zipを別場所へ再展開し、imgのSHA256が上記と一致することを確認済み。

## QEMU最終イメージ検証（コピーで起動、原本ハッシュ不変）
QEMU 8.2.2 / q35 / 4GB / 2vCPU / virtio-vga（GLなし、ゲストllvmpipe）/ OVMF。
シリアルコンソール＋ゲスト内xdotoolで操作、モニタscreendumpで撮影。

確認済み:
- systemd-boot → 自前カーネル `6.12.123-creative1` 起動、`root=PARTLABEL=CREATIVE-ROOT`
- ログイン画面（日本語豆腐なし）→ creator/creative でデスクトップへ
- デスクトップ: Toolchest、Desksバー、アイコン（Kirihari/Kasane/ホーム/
  ブラウザ/端末/モニタ/ゴミ箱）、時計
- ファイルマネージャ（ホーム表示、Projects/Desktop、ゴミ箱(0)）
- Kirihari v0.8.3 全画面UI（日本語）、Kasane v0.11.2 UI（日本語）
- システム/GPUモニタ: カーネル表示、CPU/メモリ、GPU使用率は
  「この環境では取得できません（QEMU仮想GPU等）」と正直表示
- GPUデモ: OpenGL回転キューブ描画
  `llvmpipe (LLVM 19.1.7, 128 bits) / 4.5 (Core Profile) Mesa 25.0.7-2+deb13u1`
  ※QEMU内はソフトウェア描画。実GPU検証ではない
- glxinfo: `OpenGL renderer string: llvmpipe (LLVM 19.1.7, 128 bits)`、
  `Accelerated: no`（QEMUのため当然）
- ffmpegエンコーダ実測: libx264 / h264_nvenc / h264_qsv / h264_vaapi 存在
  （実HWエンコードは未検証）
- デモ素材: ~/Projects/demo/kirihari（demo.kirihari＋mp4×2）、
  kasane（demo.kasane＋素材）
- 永続化: ホームに書いたファイルが再起動後も残ることを確認
- systemctl poweroff で正常終了

スクリーンショット: `~/workspace/your_files/indigo-creative-os-v0.1.0-screenshots/`
01-login / 02c-toolchest-apps / 03-filemanager / 04-kirihari /
05-kasane / 06-monitor / 07-gpudemo

## テスト件数
- desktop（creative-desktop）: 2 passed
- Kirihari（コピー）: 194 passed / 0 failed / 1 ignored
- Kasane（コピー）: 194 passed / 0 failed / 3 ignored
- Xvfbスモーク: デスクトップ（ログイン→シェル→Toolchest）、
  Kirihari/Kasaneデモ表示、日本語UI正常

## 未検証（正直リスト）
- 実機全般: Surface Laptop 5（Iris Xe / Wi-Fi / HiDPI / スリープ /
  タッチパッド）、GTX 1060/1070 Ti/3070 Ti
- NVIDIAプロプライエタリドライバ（nouveau同梱のみ、次版で層追加）
- VAAPI/QSV/NVENC実エンコード、Vulkan実GPU
- fcitx5+mozc実入力（同梱・起動は確認、変換操作は未確認）
- 音声出力（PipeWire同梱、実音は未確認）、ブラウザ実操作
- Desks切替の実操作（バー表示・カテゴリ選択は確認、面切替は未確認）
- Toolchestサブメニュー展開の撮影（カテゴリ選択表示まで確認）
- Windows実機でのスターター.bat実行（構文確認のみ）
- ログインはデモ用ゲート（PAMではない）。初期パスワード creative、
  rootも creative。実機常用前に変更推奨
- whisper-cli未同梱（Debian trixieに無い。Kirihari字幕は
  whisper-cliを置けば使える状態、無ければ明確なエラー）

## v0.2.0 藍OS (AiOS)（2026-12-30）

- 改名: ログイン/デスクトップ/Toolchest/設定「このOSについて」/ブートメニュー
  「藍OS (AiOS) 0.2.0」/ホスト名 `aios`/os-release `PRETTY_NAME="藍OS (AiOS) 0.2.0"`
  をQEMU画面とシリアルで確認。配布名 `aios-v0.2.0-*`
- ロゴ: 藍染め濃淡の立方体＋「藍」（オリジナル、scripts/make-logo.py、
  assets/aios-logo.svg）。候補3案シートを your_files に保存、採用は立方体
- ログイン画面: グラデーション＋ロゴ＋ユーザー選択＋再起動/電源ボタン。
  creator/creative でログイン成功を複数回確認。ログイン窓はIMEを通さない
  （@im=none）ため、mozc有効でもパスワード入力が壊れない
- 日本語入力: fcitx5+mozc 自動起動、初期状態 keyboard-jp（直接入力）、
  GTKフロントエンド同梱（im-fcitx5.so 確認）、jp配列、画面下「あ/A」
  インジケータ（クリック切替で mozc 有効化を確認）
  - 端末: Ctrl+Space で mozc 有効化 → ai → スペース候補 → 愛 確定を
    スクリーンショット確認。Ctrl+Space で無効化も確認
  - テキストエディタ（egui）: 有効化後に あい プリedit＋候補 愛 表示を確認
  - Firefox: GTKフロントエンド同梱だが、QEMU/TCGのフォーカス・描画
    タイミングで確定画面までは未確認
  - Kirihari/Kasane: 起動確認（ウィンドウ表示）。テキスト欄でのIME確定は
    未確認（egui同一スタックのためエディタと同経路の見込み、と断定しない）
- テスト: desktop 2 passed。Kirihari/Kasane は v0.1.0 時点の結果から
  変更なし（コピー側のみ、原本無変更）
- 未検証: Windows実機での v0.2.0 bat 実行、実機GPU/ハードウェア全般
  （v0.1.0 と同じ範囲）、半角/全角キー実機確認
