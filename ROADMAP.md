# 藍OS (AiOS) ロードマップ

## v0.2.0（今回）
- 正式名称「藍OS (AiOS)」決定、ロゴ作成、ログイン画面全面作り直し
- 日本語入力（fcitx5+mozc、GTKフロントエンド、Ctrl+Space/半角・全角、画面下インジケータ）を実用化

## v0.1.0
- Debian 13 glibc 土台＋自前ビルド・専用チューンLinuxカーネル
- 自作デスクトップ（ログイン / Toolchest / Desks / ファイルマネージャ / 設定 / モニタ）
- Kirihari / Kasane 標準搭載、Firefox ESR、fcitx5+mozc、PipeWire
- QEMUイメージ＋Windowsスターター

## 次
- 実機インストーラー（内蔵ディスクへ、起動ディスク除外・二重確認）
- NVIDIAプロプライエタリドライバ層（GTX 1060/1070 Ti/3070 Ti、NVENC実機確認）
- Surface Laptop 5 実機確認（Wi-Fi / Iris Xe / HiDPI / スリープ / タッチパッド）
- software-tbc / hybrid-sim-studio 同梱
- Kasane wgpuレンダラー（GPUゴリゴリの本丸）
- アップデート機構（YadoOS式A/Bスロット＋自動ロールバック）
- GitHub公開判断（名前は藍OSに決定済み、公開は未判断）
- PAMログイン（現在はデモ用ゲート）、Secure Boot対応
