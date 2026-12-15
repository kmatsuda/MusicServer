# Music Server

Navidrome風のセルフホスト型ミュージックストリーミングサーバー（Rust実装）

## 機能

- 🎵 複数の音楽フォーマットに対応（MP3, FLAC, AAC, OGG, M4A, OPUS, WAV）
- 🔍 アーティスト・アルバム・トラック横断の部分一致検索
- 🔐 JWT認証によるアクセス制御（登録・ログイン以外の全 API で必須）
- 📂 リアルタイムファイルシステム監視（デバウンス付き）
- ⚡ ストリーミング（Range Request対応）
- 🖼️ アルバムアート配信（埋め込み画像を抽出、無い場合はプレースホルダー）
- 📝 プレイリスト管理（作成・名前変更・削除・曲の追加／削除／並び替え）
- 🌐 Web UI（ライブラリ閲覧、検索、再生キュー付きプレーヤー、プレイリスト編集）
- 🛡️ レート制限、セキュリティヘッダー（CSP 等）、レスポンス圧縮

## 技術スタック

- **言語**: Rust (Edition 2021)
- **Webフレームワーク**: Actix-web 4.x
- **データベース**: PostgreSQL + SQLx
- **認証**: JWT + Argon2
- **メタデータ抽出**: lofty
- **ファイルシステム監視**: notify

## セットアップ

詳細なセットアップ手順は以下を参照してください：
- **[QUICK_START.md](QUICK_START.md)** - すぐに始めるためのガイド（推奨）
- **[SETUP.md](SETUP.md)** - 詳細なセットアップ手順

### クイックスタート

1. PostgreSQLのセットアップ:
```bash
createdb musicdb
psql -d postgres -c "CREATE USER musicuser WITH PASSWORD 'musicpass';"
psql -d musicdb -c "GRANT ALL PRIVILEGES ON DATABASE musicdb TO musicuser;"
psql -d musicdb -c "GRANT ALL ON SCHEMA public TO musicuser;"  # PostgreSQL 15+ で必須
```

2. ビルドと起動（DB マイグレーションは起動時に自動適用されます）:
```bash
./build.sh
./target/release/music-server
```

3. ブラウザで http://127.0.0.1:8080/ を開いてユーザー登録し、「ライブラリをスキャン」を押します。

   API で試す場合:
```bash
curl -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"username": "admin", "password": "admin123"}'
```

詳細は [QUICK_START.md](QUICK_START.md) を参照してください。

## API仕様

API仕様の詳細は [API.md](API.md) を参照してください。

### 主要なエンドポイント

`/api/auth/*` 以外はすべて `Authorization: Bearer <token>` が必要です
（ストリーミングとアルバムアートは `?token=<メディアトークン>` も可）。

- `POST /api/auth/register` - ユーザー登録
- `POST /api/auth/login` - ログイン
- `GET /api/me` - ログイン中のユーザー
- `POST /api/media-token` - `<audio>`/`<img>` 用メディアトークン発行
- `POST /api/library/scan` - ライブラリスキャン
- `GET /api/artists` - アーティスト一覧
- `GET /api/albums` - アルバム一覧
- `GET /api/albums/{id}/cover` - アルバムアート
- `GET /api/tracks` - トラック一覧
- `GET /api/search?q=query` - 検索
- `GET /api/stream/{id}` - トラックストリーミング
- `GET/POST /api/playlists`, `GET/PATCH/DELETE /api/playlists/{id}` - プレイリスト
- `POST/PUT /api/playlists/{id}/tracks`, `DELETE /api/playlists/{id}/tracks/{track_id}` - プレイリストの曲

## 実装された機能

### バックエンド（完了）
- ✅ ユーザー認証システム（JWT + Argon2）
- ✅ 音楽メタデータ抽出（MP3, FLAC, AAC, OGG, M4A, OPUS, WAV対応）
- ✅ ライブラリスキャナー（再帰的スキャン）
- ✅ リアルタイムファイルシステム監視
- ✅ RESTful API（アーティスト、アルバム、トラック）
- ✅ 全文検索機能
- ✅ HTTP Range Request対応ストリーミング
- ✅ PostgreSQLデータベース統合（sqlx マイグレーション）
- ✅ 構造化ロギング（アクセスログはクエリ文字列を記録しない）
- ✅ アルバムアート配信API（カバーフォルダ外のファイルは配信しない）
- ✅ プレイリスト管理API（所有者のみ操作可能）
- ✅ レート制限（登録・ログイン）、スキャンの多重実行防止、セキュリティヘッダー
- ✅ 検索・プレイリスト用インデックス（pg_trgm）、JSON/UI のレスポンス圧縮

### フロントエンド（完了）
- ✅ Web UI（ビルド不要の HTML/CSS/JS をバイナリに埋め込み、`/` で配信）
- ✅ アルバム／アーティスト／曲の一覧と詳細、検索
- ✅ プレーヤー（キュー、シーク、音量、シャッフル、メディアキー、スペースキー）
- ✅ プレイリストの作成・名前変更・削除・曲の追加／削除／並び替え
- ✅ スマートフォン幅のレイアウト

### テスト
- ✅ ユニットテスト（`cargo test`）
- ✅ 統合テスト（`tests/api.rs`、`TEST_DATABASE_URL` 指定時に実 PostgreSQL で実行。詳細は [SETUP.md](SETUP.md#テスト)）

## アーキテクチャ

プロジェクトはレイヤードアーキテクチャを採用しています：

```
src/
├── main.rs              # アプリケーションエントリーポイント
├── lib.rs               # ライブラリクレート（統合テストから利用）
├── app.rs               # ルーティング・共通ミドルウェア（AppState, configure_app）
├── web_ui.rs            # Web UI の配信（static/ を埋め込み、ETag 対応）
├── config/              # 設定管理
├── db/                  # データベース接続・マイグレーション実行
├── error.rs             # エラー処理
├── models/              # データモデル（User, Artist, Album, Track, Playlist）
├── handlers/            # HTTPハンドラー（ルーティング）
│   ├── auth.rs         # 認証エンドポイント
│   ├── library.rs      # ライブラリ管理
│   ├── pagination.rs   # 共通ページネーション
│   ├── artists.rs      # アーティストAPI
│   ├── albums.rs       # アルバムAPI
│   ├── covers.rs       # アルバムアートAPI
│   ├── playlists.rs    # プレイリストAPI
│   ├── tracks.rs       # トラックAPI
│   ├── search.rs       # 検索API
│   └── stream.rs       # ストリーミングAPI
├── services/            # ビジネスロジック
│   ├── auth.rs         # 認証サービス（アクセス／メディアトークン）
│   ├── covers.rs       # カバー画像パスの安全な解決
│   ├── metadata.rs     # メタデータ抽出
│   ├── rate_limit.rs   # IP 単位のレート制限
│   ├── scanner.rs      # ライブラリスキャナー
│   └── watcher.rs      # ファイルシステム監視
└── middleware/          # ミドルウェア
    └── auth.rs         # JWT認証ミドルウェア
static/                  # Web UI（index.html, app.js, style.css, favicon.svg）
tests/api.rs             # 統合テスト
```

- [x] Task 1: プロジェクト初期化とデータベーススキーマ設計
- [x] Task 2: ユーザー認証システムの実装
- [x] Task 3: 音楽メタデータ抽出機能の実装
- [x] Task 4: ライブラリスキャナーの実装
- [x] Task 5: ファイルシステム監視サービスの実装
- [x] Task 6: ライブラリ閲覧APIの実装
- [x] Task 7: 検索機能の実装
- [x] Task 8: ストリーミング再生機能の実装
- [x] Task 9: アルバムアート配信の実装
- [x] Task 10: プレイリスト管理APIの実装
- [x] Task 11: Web UIの基本構造とレイアウト実装
- [x] Task 12: ライブラリブラウジングUIの実装
- [x] Task 13: Web音楽プレーヤーUIの実装
- [x] Task 14: 検索UIとプレイリストUIの実装
- [x] Task 15: エラーハンドリングとロギングの強化
- [x] Task 16: パフォーマンス最適化とセキュリティ強化
- [x] Task 17: 統合テストとドキュメント作成

## ライセンス

See LICENSE file.