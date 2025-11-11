# Lensy

<div align="center">

VRChat Photo Manager - VRChatで撮影した写真を自動収集・管理するデスクトップアプリケーション

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Tauri](https://img.shields.io/badge/Tauri-1.8-24C8D8?logo=tauri)](https://tauri.app/)
[![React](https://img.shields.io/badge/React-18.3-61DAFB?logo=react)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.9-3178C6?logo=typescript)](https://www.typescriptlang.org/)

</div>

---

## ✨ 主な機能

### 📸 自動写真収集
- VRChatのログファイルを監視し、スクリーンショット撮影を自動検出
- 撮影日時、ワールド情報、カメラパラメータを自動抽出
- SQLiteデータベースで効率的に管理

### 🖼️ 高速プレビュー
- 400x400pxのサムネイルを自動生成
- キャッシュによる高速表示
- グリッド表示で一覧性抜群

### 🎨 モダンなUI
- **ダークモード対応** (Light/Dark/System切り替え)
- **2カラムレイアウト** - 左サイドバーですべての操作に素早くアクセス
- **統計情報ダッシュボード** - 総写真数、総容量、最近の撮影枚数を一目で確認
- **柔軟なフィルタリング** - 日付範囲、ソート順、グリッド密度を自由に調整
- **キーボードショートカット** - 効率的な操作をサポート

### ⚙️ カスタマイズ可能
- VRChatフォルダパスの設定
- OSC連携設定 (VirtualLens2対応)
- サムネイル品質・フォーマット設定
- モニタリング設定
- パフォーマンスチューニング

---

## 🚀 クイックスタート

### 必要な環境

- **OS**: Windows 10/11
- **VRChat**: インストール済み
- **開発環境** (開発者向け):
  - [Bun](https://bun.sh/) 1.2+
  - [Rust](https://www.rust-lang.org/) (latest stable)

### インストール（一般ユーザー向け）

1. [Releases](https://github.com/mochi-kobo/lensy/releases)から最新版をダウンロード
2. インストーラーを実行
3. 初回起動時にVRChatフォルダのパスを設定
4. ログモニタリングを有効化

### 開発環境のセットアップ（開発者向け）

```bash
# リポジトリをクローン
git clone https://github.com/mochi-kobo/lensy.git
cd lensy

# 依存関係のインストール
bun install

# 開発サーバーの起動
bun run tauri:dev

# プロダクションビルド
bun run tauri:build
```

---

## 📖 使い方

### 初回設定

1. **設定画面を開く** (Ctrl + ,)
2. **VRChat写真フォルダ**を設定 (通常: `%USERPROFILE%/Pictures/VRChat`)
3. **VRChatログフォルダ**を設定 (通常: `%LOCALAPPDATA%Low/VRChat/VRChat`)
4. **ログモニタリング**を有効化
5. 設定を保存

### 写真の閲覧

- **フィルタリング**: 左サイドバーで日付範囲を指定
- **ソート**: 新しい順/古い順/ファイル名順で並び替え
- **グリッド密度**: コンパクト/標準/ゆったりから選択
- **詳細表示**: 写真をクリックして詳細モーダルを表示
- **ナビゲーション**: 矢印キー (←/→) で前後の写真に移動

### キーボードショートカット

| ショートカット | 動作 |
|--------------|------|
| `Ctrl + ,` | 設定画面を開く |
| `Ctrl + 1` | 写真画面を開く |
| `Esc` | モーダルを閉じる |
| `←` | 前の写真へ |
| `→` | 次の写真へ |

---

## 🛠️ 技術スタック

### フロントエンド
- **フレームワーク**: React 18.3.1
- **言語**: TypeScript 5.9.3
- **ビルドツール**: Vite 5.4.21
- **UI**: Tailwind CSS 3.4.18 + shadcn/ui
- **アイコン**: lucide-react 0.553.0
- **通知**: Sonner (Toast)

### バックエンド
- **フレームワーク**: Tauri 1.8.3
- **言語**: Rust (edition 2021)
- **データベース**: rusqlite 0.32
- **画像処理**: image 0.25
- **非同期ランタイム**: tokio 1.43
- **OSC**: rosc 0.10

### ランタイム・ツール
- **パッケージマネージャー**: Bun 1.2.23
- **リンター**: ESLint
- **フォーマッター**: Prettier

---

## 📁 プロジェクト構成

```
lensy/
├── src/                      # Reactフロントエンド
│   ├── components/          # UIコンポーネント
│   │   ├── ui/             # shadcn/uiコンポーネント
│   │   ├── PhotoGrid.tsx   # 写真グリッド表示
│   │   ├── PhotoDetailModal.tsx  # 写真詳細モーダル
│   │   ├── Settings.tsx    # 設定画面
│   │   ├── ThemeProvider.tsx  # テーマ管理
│   │   └── ModeToggle.tsx  # ダークモード切り替え
│   ├── types/              # TypeScript型定義
│   ├── App.tsx             # メインアプリケーション
│   └── main.tsx            # エントリーポイント
├── src-tauri/               # Rustバックエンド
│   ├── src/
│   │   ├── commands.rs     # Tauriコマンド
│   │   ├── config.rs       # 設定管理
│   │   ├── ingest.rs       # データ取り込み
│   │   ├── database/       # データベース層
│   │   ├── log_monitor/    # ログ監視
│   │   └── osc/            # OSC通信
│   ├── Cargo.toml          # Rust依存関係
│   └── tauri.conf.json     # Tauri設定
└── docs/
    └── SPEC.md             # 詳細仕様

```

---

## 🤝 コントリビューション

プルリクエストを歓迎します！大きな変更の場合は、まずissueを開いて変更内容を議論してください。

### 開発の流れ

1. このリポジトリをフォーク
2. フィーチャーブランチを作成 (`git checkout -b feature/amazing-feature`)
3. 変更をコミット (`git commit -m 'feat: Add amazing feature'`)
4. ブランチをプッシュ (`git push origin feature/amazing-feature`)
5. プルリクエストを作成

---

## 📄 ライセンス

MIT License - 詳細は [LICENSE](LICENSE) ファイルを参照してください。

---

## 🙏 謝辞

- [VirtualLens2](https://vlens2.logilabo.dev/) - VRChatカメラ向けアバターギミック
- [Tauri](https://tauri.app/) - デスクトップアプリケーションフレームワーク
- [shadcn/ui](https://ui.shadcn.com/) - UIコンポーネントライブラリ

## 類似しているプロジェクト

- [Kipcha](https://kipcha.com/) - VRChat内で撮影した写真を自動で転送し、フレンドと自動共有することができるアプリケーション
  - 本ソフトウェアの実装と衝突する可能性があります。現在検証中です。


---

<div align="center">

Made with ❤️ by [mochi-kobo](https://github.com/mochi-kobo)

</div>
