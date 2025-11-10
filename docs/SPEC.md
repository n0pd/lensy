# VRChat Photo Manager 仕様書 v2.0
**Bun + Tauri + Rust Edition**

---

## 1. 概要

VRChatのVirtualLens2で撮影した写真に、OSC経由で取得したカメラパラメータを自動記録・管理するデスクトップアプリケーションです。

### 設計思想
- **完全ローカル動作**: プライバシー保護を最優先
- **高パフォーマンス**: Rust + Bunによる高速処理
- **モダンUI**: React + shadcn/uiによるGoogle Photosライクな直感的インターフェース
- **軽量**: 10-20MBの実行ファイル、30-50MBのメモリ使用量

---

## 2. 技術スタック

### 2.1 Backend (Rust)
| 技術 | 用途 |
|------|------|
| **Tauri 1.5+** | デスクトップアプリフレームワーク |
| **tokio** | 非同期ランタイム |
| **rusqlite** | SQLiteデータベース |
| **rosc** | OSC（Open Sound Control）通信 |
| **notify** | ファイルシステム監視 |
| **image** | 画像処理・サムネイル生成 |
| **serde / serde_json** | シリアライゼーション |
| **chrono** | 日時処理 |
| **anyhow** | エラーハンドリング |

### 2.2 Frontend (Bun + TypeScript)
| 技術 | 用途 |
|------|------|
| **Bun 1.0+** | 高速JavaScriptランタイム・パッケージマネージャー |
| **React 18** | UIライブラリ（Hooks） |
| **Vite** | ビルドツール |
| **TypeScript** | 型安全な開発 |
| **Tailwind CSS** | ユーティリティファーストCSS |
| **shadcn/ui** | UIコンポーネントライブラリ |
| **@tauri-apps/api** | RustバックエンドとのIPC |

---

## 3. アーキテクチャ

### 3.1 システム構成

```
┌─────────────────────────────────────────┐
│         Tauri Window (Webview)          │
│  ┌───────────────────────────────────┐  │
│  │  React + TypeScript Frontend      │  │
│  │  - Photo Grid View                │  │
│  │  - Tag Management                 │  │
│  │  - Settings UI                    │  │
│  └───────────────┬───────────────────┘  │
│                  │ Tauri IPC             │
│  ┌───────────────┴───────────────────┐  │
│  │      Rust Backend (Tokio)         │  │
│  │  ┌─────────┬─────────┬──────────┐ │  │
│  │  │   OSC   │  Log    │ Thumbnail│ │  │
│  │  │Listener │ Monitor │ Generator│ │  │
│  │  └─────────┴─────────┴──────────┘ │  │
│  │  ┌──────────────────────────────┐ │  │
│  │  │   SQLite Database            │ │  │
│  │  └──────────────────────────────┘ │  │
│  └───────────────────────────────────┘  │
└─────────────────────────────────────────┘
         │              │
         ▼              ▼
    OSC Input     VRChat Log Files
   (UDP:9001)     (%LocalAppData%Low/VRChat)
```

### 3.2 マルチスレッド構成

Tokioによる非同期処理で以下を並行実行:
1. **OSCリスナースレッド**: UDPポート監視
2. **ログモニタースレッド**: VRChatログファイル監視
3. **Tauriメインスレッド**: UI処理とIPC
4. **サムネイル生成スレッド**: 画像処理（オンデマンド）

---

## 4. ディレクトリ構成

```
lensy/
├── src-tauri/                   # Rustバックエンド
│   ├── src/
│   │   ├── main.rs              # エントリーポイント
│   │   ├── commands.rs          # Tauriコマンド定義
│   │   ├── state.rs             # グローバル状態管理
│   │   ├── config.rs            # 設定ファイル管理
│   │   ├── database/
│   │   │   ├── mod.rs
│   │   │   ├── schema.rs        # テーブル定義
│   │   │   └── queries.rs       # SQLクエリ
│   │   ├── osc/
│   │   │   ├── mod.rs
│   │   │   ├── listener.rs      # OSC受信
│   │   │   └── params.rs        # パラメータ変換
│   │   ├── log_monitor/
│   │   │   ├── mod.rs
│   │   │   └── watcher.rs       # ログ監視
│   │   ├── thumbnail/
│   │   │   ├── mod.rs
│   │   │   └── generator.rs     # サムネイル生成
│   │   └── models.rs            # データ構造定義
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   └── icons/
├── src/                         # Reactフロントエンド
│   ├── main.tsx                 # エントリーポイント
│   ├── App.tsx                  # ルートコンポーネント
│   ├── index.css                # グローバルスタイル
│   ├── components/
│   │   ├── ui/                  # shadcn/uiコンポーネント
│   │   ├── PhotoGrid.tsx        # 写真グリッド表示
│   │   ├── PhotoDetail.tsx      # 詳細モーダル
│   │   ├── TagManager.tsx       # タグ管理
│   │   ├── FilterBar.tsx        # フィルター
│   │   └── SettingsPanel.tsx    # 設定画面
│   ├── hooks/
│   │   ├── usePhotos.ts         # 写真データ取得
│   │   ├── useTags.ts           # タグ操作
│   │   ├── useSettings.ts       # 設定管理
│   │   └── useTauri.ts          # Tauri IPC wrapper
│   ├── lib/
│   │   └── utils.ts             # ユーティリティ関数
│   └── types/
│       └── index.ts             # TypeScript型定義
├── public/
├── docs/
│   ├── SPEC.md                  # 本ドキュメント
│   ├── API.md                   # Tauriコマンド一覧
│   └── DEVELOPMENT.md           # 開発ガイド
├── .github/
│   └── workflows/
│       └── build.yml            # CI/CDパイプライン
├── package.json
├── bun.lockb
├── bunfig.toml
├── vite.config.ts
├── tsconfig.json
├── tsconfig.node.json
├── tailwind.config.js
├── postcss.config.js
├── components.json              # shadcn/ui設定
├── README.md
└── .gitignore
```

**ユーザーデータディレクトリ** (自動生成):
```
%LOCALAPPDATA%/lensy/
├── config.json
├── photos.db
└── logs/
```

**VRChat写真フォルダ**:
```
%USERPROFILE%/Pictures/VRChat/
├── 2024-11/
│   ├── VRChat_2024-11-01_12-30-45.123.png
│   └── .thumbnails/              # 自動生成
│       └── VRChat_2024-11-01_12-30-45.123.jpg
└── 2024-12/
```

---

## 5. データベース仕様

### 5.1 スキーマ定義

```sql
-- 写真テーブル
CREATE TABLE photos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    filepath TEXT NOT NULL UNIQUE,
    filename TEXT NOT NULL,
    taken_at DATETIME NOT NULL,
    
    -- VirtualLens2パラメータ (正規化値 0.0-1.0)
    zoom_normalized REAL,
    aperture_normalized REAL,
    exposure_normalized REAL,
    distance_normalized REAL,
    
    -- カメラ範囲情報
    zoom_min REAL,
    zoom_max REAL,
    aperture_min REAL,
    aperture_max REAL,
    exposure_range REAL,
    distance_min REAL,
    distance_max REAL,
    
    -- 物理値（計算済み）
    focal_length REAL,           -- 焦点距離 (mm)
    f_number REAL,               -- F値
    exposure_compensation REAL,  -- 露出補正 (EV)
    focus_distance REAL,         -- フォーカス距離 (m)
    
    -- 撮影モード設定
    af_mode TEXT,                -- AF/MF
    af_speed TEXT,               -- Fast/Normal/Slow
    tracking_speed TEXT,         -- Fast/Normal/Slow
    focus_lock INTEGER,          -- 0/1
    stabilizer TEXT,             -- On/Off/Auto
    position_mode TEXT,          -- Fixed/Follow
    
    -- ファイル情報
    filesize INTEGER,
    width INTEGER,
    height INTEGER,
    
    -- メタデータ
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- タグテーブル
CREATE TABLE tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    color TEXT DEFAULT '#3B82F6',  -- Tailwind blue-500
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- 写真-タグ関連テーブル
CREATE TABLE photo_tags (
    photo_id INTEGER NOT NULL,
    tag_id INTEGER NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (photo_id, tag_id),
    FOREIGN KEY (photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (tag_id) REFERENCES tags(id) ON DELETE CASCADE
);

-- インデックス
CREATE INDEX idx_photos_taken_at ON photos(taken_at DESC);
CREATE INDEX idx_photos_filepath ON photos(filepath);
CREATE INDEX idx_photos_focal_length ON photos(focal_length);
CREATE INDEX idx_photos_f_number ON photos(f_number);
CREATE INDEX idx_photo_tags_photo ON photo_tags(photo_id);
CREATE INDEX idx_photo_tags_tag ON photo_tags(tag_id);

-- フルテキスト検索 (将来実装)
CREATE VIRTUAL TABLE photos_fts USING fts5(
    filename,
    content='photos',
    content_rowid='id'
);
```

---

## 6. 設定ファイル (config.json)

```json
{
  "version": "1.0.0",
  "paths": {
    "vrchat_photos": "%USERPROFILE%/Pictures/VRChat",
    "vrchat_log": "%LOCALAPPDATA%Low/VRChat/VRChat",
    "database": "%LOCALAPPDATA%/VRChatPhotoManager/photos.db"
  },
  "osc": {
    "enabled": true,
    "port": 9001,
    "address": "127.0.0.1"
  },
  "thumbnail": {
    "size": [400, 400],
    "quality": 85,
    "format": "jpeg",
    "cache_enabled": true
  },
  "ui": {
    "theme": "auto",
    "grid_columns": "auto",
    "thumbnail_size": "medium",
    "show_metadata_overlay": true
  },
  "monitoring": {
    "auto_start": true,
    "scan_on_startup": true,
    "watch_log_file": true
  },
  "performance": {
    "max_thumbnail_cache_mb": 500,
    "concurrent_thumbnail_generation": 4
  }
}
```

---

## 7. 機能仕様

### 7.1 OSC受信機能

#### OSCアドレス仕様
VirtualLens2から送信されるOSCパラメータ:

```
/avatar/parameters/VL2_Zoom          (float 0.0-1.0)
/avatar/parameters/VL2_Aperture      (float 0.0-1.0)
/avatar/parameters/VL2_Exposure      (float 0.0-1.0)
/avatar/parameters/VL2_Distance      (float 0.0-1.0)
/avatar/parameters/VL2_ZoomMin       (float)
/avatar/parameters/VL2_ZoomMax       (float)
/avatar/parameters/VL2_ApertureMin   (float)
/avatar/parameters/VL2_ApertureMax   (float)
/avatar/parameters/VL2_ExposureRange (float)
/avatar/parameters/VL2_DistanceMin   (float)
/avatar/parameters/VL2_DistanceMax   (float)
/avatar/parameters/VL2_AFMode        (int 0=AF, 1=MF)
/avatar/parameters/VL2_Stabilizer    (int 0=Off, 1=On, 2=Auto)
```

#### 機能
- UDPポート9001でOSCメッセージを受信
- カメラパラメータをリアルタイムで記録
- 正規化値から物理値を計算

### 7.2 VRChatログ監視機能

#### ログフォーマット
```
2024.11.10 12:34:56 Log        -  [VRChatPhotographer] Took screenshot to: C:\Users\...\VRChat_2024-11-10_12-34-56.123.png
```

#### 機能
- VRChatログファイルをリアルタイムで監視
- 「Took screenshot」を検出して撮影イベントを捕捉
- 撮影時刻とOSCパラメータのスナップショットを保存

### 7.3 サムネイル生成機能

#### 仕様
- サイズ: 400×400px
- フォーマット: JPEG
- 品質: 85
- 保存場所: 元画像と同じフォルダ内の `.thumbnails/` サブディレクトリ
- 生成タイミング: UIから要求された際にオンデマンド生成

### 7.4 パラメータ計算

#### 焦点距離計算
- 正規化値と最小値・最大値から実焦点距離（mm）を算出

#### F値計算
- 正規化値と絞り範囲から実F値を算出

#### 露出補正計算
- 正規化値と露出範囲からEV値を算出

#### フォーカス距離計算
- 正規化値と距離範囲から実距離（m）を算出

---

## 8. Tauri Commands (IPC API)

### 8.1 写真管理コマンド
- `get_photos`: 写真一覧取得（フィルター、ページネーション対応）
- `get_photo_detail`: 写真詳細とタグ情報取得
- `get_thumbnail`: サムネイル画像取得（バイナリ）
- `delete_photo`: 写真削除（DBのみ/ファイル含む選択可）

### 8.2 タグ管理コマンド
- `get_tags`: 全タグ取得
- `create_tag`: 新規タグ作成
- `update_tag`: タグ名・色変更
- `delete_tag`: タグ削除
- `add_photo_tag`: 写真にタグ追加
- `remove_photo_tag`: 写真からタグ削除

### 8.3 設定管理コマンド
- `get_settings`: 設定取得
- `update_settings`: 設定更新
- `reset_settings`: デフォルト設定に戻す

### 8.4 監視制御コマンド
- `start_monitoring`: OSC/ログ監視開始
- `stop_monitoring`: 監視停止
- `get_monitoring_status`: 監視状態取得

### 8.5 統計情報コマンド
- `get_statistics`: 写真統計情報取得（総枚数、タグ別枚数、カメラパラメータ分布など）

---

## 9. フロントエンド仕様

### 9.1 主要コンポーネント

#### PhotoGrid.tsx
- Masonry Grid Layout（Pinterest風）
- 仮想スクロール対応
- レスポンシブデザイン
- サムネイルプリロード

#### PhotoDetail.tsx
- モーダルダイアログ
- 画像プレビュー（ズーム・パン対応）
- EXIFデータ表示
- カメラパラメータ可視化（グラフ）
- タグ編集機能

#### TagManager.tsx
- タグ一覧表示
- カラーピッカー
- ドラッグ&ドロップで並び替え
- タグ使用回数表示

#### FilterBar.tsx
- 日付範囲ピッカー
- タグフィルター（複数選択）
- カメラパラメータスライダー
- ファイル名検索ボックス

#### SettingsPanel.tsx
- パス設定
- OSC設定
- UI設定
- サムネイル設定
- 監視設定

---

## 10. システムトレイ

### 10.1 トレイアイコン
- 通常状態: 通常アイコン
- 監視中: アニメーション付きアイコン
- エラー状態: 警告アイコン

### 10.2 トレイメニュー
- ビューワーを開く
- 監視中（チェックボックス）
- 設定
- 終了

### 10.3 通知機能
- 撮影検出時にシステム通知を表示
- 通知をクリックするとビューワーが開く

---

## 11. パフォーマンス要件

| 項目 | 目標値 |
|------|--------|
| OSC受信遅延 | < 100ms |
| ログ検出遅延 | < 1秒 |
| サムネイル生成 | < 1秒/枚 |
| グリッド初回表示 | < 2秒（100枚） |
| フィルタ適用 | < 500ms |
| メモリ使用量（アイドル） | < 50MB |
| メモリ使用量（1000枚表示中） | < 200MB |
| 実行ファイルサイズ | < 20MB |
| データベースサイズ | ~1KB/枚 |

---

## 12. ビルド・配布

### 12.1 開発コマンド

```bash
# 依存関係インストール
bun install

# 開発サーバー起動（ホットリロード）
bun run tauri:dev

# プロダクションビルド
bun run tauri:build

# テスト実行
bun test

# Rustフォーマット・Lint
cd src-tauri && cargo fmt && cargo clippy
```

### 12.2 配布形態

#### Windows
- **MSI Installer**: `lensy_1.0.0_x64.msi`
- **Portable EXE**: `lensy.exe`（単体実行可能）

#### 自動更新
Tauriの自動更新機能を使用（将来実装）

---

## 13. エラーハンドリング

### 13.1 エラーカテゴリ
- データベースエラー
- OSCポート使用中エラー
- VRChatログ未検出エラー
- 写真ファイル未検出エラー
- サムネイル生成失敗エラー
- 設定ファイル読み込みエラー
- IOエラー

### 13.2 リトライ戦略
- **OSCポート**: 9001～9010の範囲で自動探索
- **ログ監視**: 接続失敗時、10秒間隔で再試行
- **サムネイル生成**: 失敗時、プレースホルダ画像を表示
- **データベース**: ロック時、100ms待機して3回まで再試行

---

## 14. セキュリティ・プライバシー

### 14.1 セキュリティポリシー
✅ **完全ローカル動作**: 外部通信一切なし  
✅ **Tauriサンドボックス**: ファイルアクセス制限  
✅ **CSP設定**: XSS対策  
✅ **IPC検証**: コマンド引数の型チェック  
✅ **パス検証**: ディレクトリトラバーサル対策  

### 14.2 許可されたファイルアクセス
- `%USERPROFILE%/Pictures/VRChat/**`
- `%LOCALAPPDATA%/lensy/**`
- `%LOCALAPPDATA%Low/VRChat/VRChat/**`

---

## 15. 将来実装予定機能

### Phase 2 (v1.1)
- [ ] 高度な検索（全文検索、類似画像検索）
- [ ] タグ階層化（親子関係）
- [ ] スマートタグ（自動タグ付け）
- [ ] 写真比較ビュー（2枚並べて表示）

### Phase 3 (v1.2)
- [ ] 統計ダッシュボード拡充
- [ ] エクスポート機能（ZIP、PDF）
- [ ] コレクション管理（アルバム機能）
- [ ] スライドショー

### Phase 4 (v2.0)
- [ ] 機械学習による自動分類
- [ ] 重複検出・削除
- [ ] クラウドバックアップ連携（オプション）
- [ ] VRChat連携強化（World情報自動取得）

---

## ライセンス

**MIT License** 

---

**仕様書バージョン**: 2.0.0  
**最終更新**: 2025-01-10  
**対象プラットフォーム**: Windows 10/11 (x64)
