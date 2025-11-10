# Lensy

VRChat Photo Manager - VirtualLens2で撮影した写真を管理するデスクトップアプリケーション

## 技術スタック

- **Frontend**: React 18 + TypeScript + Tailwind CSS + shadcn/ui
- **Backend**: Rust + Tauri
- **Runtime**: Bun
- **Build**: Vite

## 開発環境のセットアップ

### 必要なツール

- [Bun](https://bun.sh/) 1.0+
- [Rust](https://www.rust-lang.org/) (latest stable)
- [Node.js](https://nodejs.org/) 18+ (Bunをインストールする場合は不要)

### インストール

```bash
# 依存関係のインストール
bun install

# 開発サーバーの起動
bun run tauri:dev

# ビルド
bun run tauri:build
```

## プロジェクト構成

```
lensy/
├── src/              # Reactフロントエンド
├── src-tauri/        # Rustバックエンド
└── docs/             # ドキュメント
```

詳細な仕様については `docs/SPEC.md` を参照してください。

## ライセンス

MIT License
