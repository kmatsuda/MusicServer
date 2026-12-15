# Music Server 開発進捗レポート

## 完了したタスク（Task 1-8）

### ✅ Task 1: プロジェクト初期化とデータベーススキーマ設計
- Cargoプロジェクトの作成と依存関係設定
- データベーススキーマ設計（users, artists, albums, tracks, playlists, playlist_tracks）
- マイグレーションファイルの実装
- 設定管理システム（環境変数 + config file）
- エラーハンドリングの基礎実装
- データベース接続プールの設定

**成果物:**
- `Cargo.toml` - プロジェクト依存関係
- `migrations/001_initial_schema.sql` - データベーススキーマ
- `src/config/mod.rs` - 設定管理
- `src/db/mod.rs` - データベース接続
- `src/error.rs` - エラー型定義
- `src/models/` - データモデル定義

### ✅ Task 2: ユーザー認証システムの実装
- Userモデルとリポジトリ
- Argon2によるパスワードハッシュ化
- JWT生成・検証ロジック
- 認証ミドルウェア（`/api/auth` 以外の全 `/api` エンドポイントに適用）
- ユーザー登録とログインAPIエンドポイント
- 入力検証（ユーザー名 3〜32 文字・英数字と `_` `-` `.`、パスワード 8〜128 文字）

**成果物:**
- `src/services/auth.rs` - 認証サービス
- `src/middleware/auth.rs` - JWT認証ミドルウェア
- `src/handlers/auth.rs` - 認証ハンドラー

**APIエンドポイント:**
- `POST /api/auth/register` - ユーザー登録
- `POST /api/auth/login` - ログイン

### ✅ Task 3: 音楽メタデータ抽出機能の実装
- loftyを使ったメタデータ抽出モジュール
- 対応フォーマット: MP3, FLAC, AAC, OGG, M4A, OPUS, WAV
- アルバムアート画像の抽出と保存
- エラーハンドリング（破損ファイル、未対応フォーマット）

**成果物:**
- `src/services/metadata.rs` - メタデータ抽出サービス

**機能:**
- タイトル、アーティスト、アルバム、トラック番号、年、再生時間の抽出
- アルバムアート画像の抽出（JPEG/PNG）
- ファイル形式の判定と検証

### ✅ Task 4: ライブラリスキャナーの実装
- ファイルシステムの再帰的スキャン
- メタデータからartist、album、trackの識別とDB保存
- 重複チェック（file_path基準）
- スキャン進捗のログ出力
- 手動スキャンAPIエンドポイント

**成果物:**
- `src/services/scanner.rs` - ライブラリスキャナー
- `src/handlers/library.rs` - ライブラリ管理ハンドラー

**APIエンドポイント:**
- `POST /api/library/scan` - 手動ライブラリスキャン（要認証）

**機能:**
- アーティストの自動作成/取得
- アルバムの自動作成/取得
- トラックのデータベース登録
- アルバムアートの抽出と保存

### ✅ Task 5: ファイルシステム監視サービスの実装
- notifyを使ったファイルシステム監視
- ファイル追加・変更・削除イベントのハンドリング
- バックグラウンドタスクとしてTokioで実行（tokio mpsc で受信し、ランタイムをブロックしない）
- パス単位のイベントデバウンス処理（最後のイベントから 2 秒後に 1 回だけ処理）
- 変更時は既存トラックを UPSERT で更新（トラック ID を維持）

**成果物:**
- `src/services/watcher.rs` - ファイルウォッチャーサービス

**機能:**
- リアルタイムファイル監視
- 自動メタデータ抽出
- データベースの自動更新
- ファイル削除時の自動クリーンアップ

### ✅ Task 6: ライブラリ閲覧APIの実装
- アーティスト、アルバム、トラックのCRUD API
- ページネーション対応（`page` >= 1、`limit` 1〜200。範囲外は 400）
- 詳細情報取得
- 関連データの取得（アーティストのアルバム、アルバムのトラックなど）

**成果物:**
- `src/handlers/artists.rs` - アーティストAPI
- `src/handlers/albums.rs` - アルバムAPI
- `src/handlers/tracks.rs` - トラックAPI

**APIエンドポイント:**
- `GET /api/artists` - アーティスト一覧
- `GET /api/artists/{id}` - アーティスト詳細
- `GET /api/artists/{id}/albums` - アーティストのアルバム一覧
- `GET /api/albums` - アルバム一覧
- `GET /api/albums/{id}` - アルバム詳細
- `GET /api/albums/{id}/tracks` - アルバムのトラック一覧
- `GET /api/tracks` - トラック一覧
- `GET /api/tracks/{id}` - トラック詳細

### ✅ Task 7: 検索機能の実装
- 全文検索API（アーティスト、アルバム、トラック横断）
- PostgreSQLのILIKE演算子による部分一致検索
- 検索結果の型別グループ化

**成果物:**
- `src/handlers/search.rs` - 検索ハンドラー

**APIエンドポイント:**
- `GET /api/search?q=query` - 横断検索

### ✅ Task 8: ストリーミング再生機能の実装
- トラックストリーミングエンドポイント
- HTTP Range Requestのサポート（シーク操作対応）
- actix-filesのNamedFileによる効率的な配信
- 適切なContent-Typeヘッダーの設定

**成果物:**
- `src/handlers/stream.rs` - ストリーミングハンドラー

**APIエンドポイント:**
- `GET /api/stream/{track_id}` - トラックストリーミング

**機能:**
- Range Request対応（シーク、レジューム再生）
- 効率的なファイル配信
- 自動Content-Type判定

## 技術スタック

| カテゴリ | 技術 | バージョン | 用途 |
|---------|------|-----------|------|
| 言語 | Rust | stable（1.80+ 推奨） | アプリケーション言語 |
| Webフレームワーク | actix-web | 4.x | HTTPサーバー |
| 認証ミドルウェア | actix-web-httpauth | 0.8 | Bearer トークン抽出 |
| 非同期ランタイム | Tokio | 1.x | 非同期処理 |
| データベース | PostgreSQL | 12+ | データストア |
| DB クライアント | SQLx | 0.8 | データベース接続・マイグレーション |
| 認証 | jsonwebtoken | 9.x | JWT生成・検証 |
| パスワードハッシュ | argon2 | 0.5 | パスワードハッシュ化 |
| メタデータ | lofty | 0.21 | 音楽メタデータ抽出 |
| ファイル監視 | notify | 6.x | ファイルシステム監視 |
| ロギング | tracing | 0.1 | 構造化ログ |

## プロジェクト統計

- **Rustソースファイル数**: 26
- **実装済みAPIエンドポイント数**: 13
- **データベーステーブル数**: 6
- **対応音楽フォーマット数**: 7 (MP3, FLAC, AAC, OGG, M4A, OPUS, WAV)

## ファイル構成

```
MusicServer/
├── Cargo.toml                    # プロジェクト設定
├── build.rs                      # migrations/ 変更時の再ビルド指示
├── build.sh                      # リリースビルド用スクリプト（--clean で cargo clean）
├── README.md                     # プロジェクト概要
├── API.md                        # API仕様書
├── SETUP.md                      # セットアップガイド
├── PROGRESS.md                   # 進捗レポート（このファイル）
├── LICENSE                       # ライセンス
├── .gitignore                    # Git除外設定
├── .env                          # 環境変数
├── .env.example                  # 環境変数テンプレート
├── config.toml.example           # 設定ファイルテンプレート
├── migrations/
│   ├── 001_initial_schema.sql   # データベーススキーマ
│   └── 002_unique_library_constraints.sql  # artist/album の一意制約
└── src/
    ├── main.rs                   # エントリーポイント
    ├── error.rs                  # エラー定義
    ├── config/                   # 設定管理
    ├── db/                       # データベース
    ├── models/                   # データモデル
    ├── handlers/                 # HTTPハンドラー
    ├── services/                 # ビジネスロジック
    └── middleware/               # ミドルウェア
```

## コードレビュー対応（ブランチ `fix/review-findings`）

- 認証ミドルウェアを実際のルートに適用（以前は未適用で全 API が公開状態だった）
- ファイル監視・スキャン・ストリーミングのブロッキング I/O を解消（SIGTERM で正常終了するように）
- マイグレーションを `sqlx::migrate!` に移行（`_sqlx_migrations` で管理、失敗時は起動中止）
- artist / album に UNIQUE 制約を追加し、get-or-create とトラック登録を UPSERT 化
- ページネーションと登録入力の検証
- 5xx レスポンスから内部情報（SQL エラー、ファイルパス）を除去し、エラー形式を JSON に統一
- 未使用の依存クレート・コードの削除

## 次のステップ（未実装タスク）

### Task 9: アルバムアート配信の実装
- アルバムアート取得エンドポイント
- 画像キャッシング戦略
- サムネイル生成（オプション）
- デフォルト画像の提供

### Task 10: プレイリスト管理APIの実装
- プレイリストCRUD操作
- トラック追加・削除
- トラックの並び替え
- ユーザー権限チェック

### Task 11-14: Web UI実装
- ベースレイアウト
- ライブラリブラウジング
- 音楽プレーヤー
- 検索とプレイリストUI

### Task 15: エラーハンドリングとロギングの強化
- ~~統一的なエラーレスポンス~~（対応済み）
- 詳細なログ記録
- エラー境界とフォールバック

### Task 16: パフォーマンス最適化とセキュリティ強化
- ~~データベースインデックス~~（対応済み）
- レスポンスに含まれるサーバー上の絶対パス（`file_path` / `album_art_path`）の除去
- 静的ファイル圧縮
- CORS/CSRF対策
- レート制限
- セキュリティヘッダー

### Task 17: 統合テストとドキュメント作成
- エンドツーエンドテスト（現状はユニットテストのみ）
- API仕様書の充実
- デプロイメントガイド

## まとめ

現時点で、Music Serverのバックエンドコア機能（認証、メタデータ抽出、ライブラリ管理、検索、ストリーミング）が実装されています。音楽ファイルのスキャン、管理、ストリーミング再生が可能です（API は認証必須）。

次のフェーズでは、Web UIの実装とプレイリスト機能、そして最適化とセキュリティ強化に取り組みます。
