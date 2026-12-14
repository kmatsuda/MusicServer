# Music Server セットアップガイド

## 必要なもの

- Rust 1.50+ (推奨: 1.70+)
- PostgreSQL 12+
- 音楽ファイル（MP3, FLAC, AAC, OGG, M4A形式）

## セットアップ手順

### 1. PostgreSQLのセットアップ

#### macOSの場合（Homebrewを使用）:
```bash
brew install postgresql
brew services start postgresql

# データベースとユーザーの作成
createdb musicdb
createuser musicuser
psql -d musicdb -c "ALTER USER musicuser WITH PASSWORD 'musicpass';"
psql -d musicdb -c "GRANT ALL PRIVILEGES ON DATABASE musicdb TO musicuser;"
```

#### Linuxの場合:
```bash
sudo apt-get install postgresql postgresql-contrib
sudo systemctl start postgresql

# データベースとユーザーの作成
sudo -u postgres createdb musicdb
sudo -u postgres createuser musicuser
sudo -u postgres psql -d musicdb -c "ALTER USER musicuser WITH PASSWORD 'musicpass';"
sudo -u postgres psql -d musicdb -c "GRANT ALL PRIVILEGES ON DATABASE musicdb TO musicuser;"
```

### 2. プロジェクトのセットアップ

```bash
# リポジトリをクローン
git clone <repository-url>
cd MusicServer

# 環境変数ファイルをコピーして編集
cp .env.example .env
nano .env  # または好みのエディタで編集

# 設定ファイルをコピー（オプション）
cp config.toml.example config.toml
nano config.toml
```

### 3. 環境変数の設定

`.env`ファイルを編集して、以下の項目を設定してください：

```bash
# データベース接続URL
MUSIC_SERVER__DATABASE__URL=postgres://musicuser:musicpass@localhost/musicdb

# 音楽フォルダのパス（絶対パスまたは相対パス）
MUSIC_SERVER__LIBRARY__MUSIC_FOLDER=/path/to/your/music

# アルバムアートの保存先
MUSIC_SERVER__LIBRARY__COVER_ART_FOLDER=./data/covers

# JWT秘密鍵（本番環境では必ず変更してください！）
MUSIC_SERVER__JWT__SECRET=your-very-secret-key-change-this

# サーバー設定
MUSIC_SERVER__SERVER__HOST=127.0.0.1
MUSIC_SERVER__SERVER__PORT=8080
```

### 4. ビルドと実行

```bash
# 依存関係のダウンロードとビルド（初回は時間がかかります）
cargo build --release

# サーバーの起動
cargo run --release
```

サーバーが起動すると、以下のようなログが表示されます：
```
INFO  music_server: Starting Music Server...
INFO  music_server: Configuration loaded successfully
INFO  music_server: Database connection pool created
INFO  music_server: Database migrations completed successfully
INFO  music_server: Starting file watcher service for: /path/to/your/music
INFO  music_server: File watcher is now monitoring: /path/to/your/music
INFO  music_server: Starting HTTP server at 127.0.0.1:8080
```

## 使い方

### 1. ユーザー登録

```bash
curl -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"username": "admin", "password": "admin123"}'
```

レスポンスからJWTトークンを保存してください。

### 2. ライブラリのスキャン

```bash
curl -X POST http://localhost:8080/api/library/scan \
  -H "Authorization: Bearer YOUR_JWT_TOKEN"
```

これにより、設定した音楽フォルダが再帰的にスキャンされ、メタデータがデータベースに保存されます。

### 3. 音楽の閲覧

```bash
# アーティスト一覧
curl http://localhost:8080/api/artists

# アルバム一覧
curl http://localhost:8080/api/albums

# トラック一覧
curl http://localhost:8080/api/tracks

# 検索
curl "http://localhost:8080/api/search?q=beatles"
```

### 4. 音楽の再生

ブラウザで以下のURLにアクセス：
```
http://localhost:8080/api/stream/{track_id}
```

## トラブルシューティング

### データベース接続エラー

- PostgreSQLが起動しているか確認: `pg_isready`
- 接続URL（ユーザー名、パスワード、データベース名）が正しいか確認
- PostgreSQLのログを確認: `/usr/local/var/log/postgresql@14.log` (macOS Homebrew)

### ビルドエラー

- Rustのバージョンを確認: `rustc --version`
- 依存関係のキャッシュをクリア: `cargo clean`
- 再ビルド: `cargo build --release`

### 音楽ファイルがスキャンされない

- 音楽フォルダのパスが正しいか確認
- 対応フォーマット（MP3, FLAC, AAC, OGG, M4A）か確認
- ファイルのパーミッションを確認
- ログを確認: `RUST_LOG=debug cargo run`

### ファイルウォッチャーが動作しない

- ファイルシステムの通知機能がサポートされているか確認
- ファイル数が多すぎる場合は、システムの制限を引き上げる必要がある場合があります

## 開発モード

開発時は、以下のコマンドでホットリロード付きで実行できます：

```bash
cargo watch -x run
```

（cargo-watchのインストールが必要: `cargo install cargo-watch`）

## 次のステップ

- Web UIの実装（現在APIのみ）
- プレイリスト機能の追加
- トランスコーディング機能
- マルチユーザー対応の強化
- モバイルアプリのサポート
