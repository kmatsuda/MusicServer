# Music Server セットアップガイド

## 必要なもの

- Rust stable（1.80+ 推奨）
- PostgreSQL 12+
- 音楽ファイル（MP3, FLAC, AAC, OGG, M4A, OPUS, WAV形式）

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
psql -d musicdb -c "GRANT ALL ON SCHEMA public TO musicuser;"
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
sudo -u postgres psql -d musicdb -c "GRANT ALL ON SCHEMA public TO musicuser;"
```

> **PostgreSQL 15 以降の注意:** `public` スキーマへの CREATE 権限は既定で一般ユーザーに付与されません。
> 上記の `GRANT ALL ON SCHEMA public TO musicuser;` を実行しないと、起動時のマイグレーションが
> `permission denied for schema public` で失敗し、サーバーは起動しません。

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

データベースのテーブルは起動時に `migrations/` から自動作成・更新されます（適用済みのものは `_sqlx_migrations` テーブルで管理）。マイグレーションに失敗した場合、サーバーは起動しません。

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

レスポンスからJWTトークンを保存してください。ユーザー名は 3〜32 文字（英数字と `_` `-` `.`）、パスワードは 8〜128 文字です。

```bash
export TOKEN="<レスポンスの token>"
```

### 2. ライブラリのスキャン

```bash
curl -X POST http://localhost:8080/api/library/scan \
  -H "Authorization: Bearer $TOKEN"
```

これにより、設定した音楽フォルダが再帰的にスキャンされ、メタデータがデータベースに保存されます。

### 3. 音楽の閲覧

```bash
# アーティスト一覧（page は 1 以上、limit は 1〜200）
curl -H "Authorization: Bearer $TOKEN" "http://localhost:8080/api/artists?page=1&limit=50"

# アルバム一覧
curl -H "Authorization: Bearer $TOKEN" http://localhost:8080/api/albums

# トラック一覧
curl -H "Authorization: Bearer $TOKEN" http://localhost:8080/api/tracks

# 検索
curl -H "Authorization: Bearer $TOKEN" "http://localhost:8080/api/search?q=beatles"
```

### 4. 音楽の再生

ストリーミングも認証が必要です。現状はブラウザの URL 直打ちや `<audio src>` では Authorization ヘッダーを付けられないため、curl などで確認してください：
```bash
curl -H "Authorization: Bearer $TOKEN" -o track.mp3 http://localhost:8080/api/stream/{track_id}
```

## トラブルシューティング

### データベース接続エラー

- PostgreSQLが起動しているか確認: `pg_isready`
- 起動時に `permission denied for schema public` が出る場合: `psql -d musicdb -c "GRANT ALL ON SCHEMA public TO musicuser;"` を実行（PostgreSQL 15 以降）
- 接続URL（ユーザー名、パスワード、データベース名）が正しいか確認
- PostgreSQLのログを確認: `/usr/local/var/log/postgresql@14.log` (macOS Homebrew)

### ビルドエラー

- Rustのバージョンを確認: `rustc --version`
- 依存関係のキャッシュをクリア: `cargo clean`
- 再ビルド: `cargo build --release`

### 音楽ファイルがスキャンされない

- 音楽フォルダのパスが正しいか確認
- 対応フォーマット（MP3, FLAC, AAC, OGG, M4A, OPUS, WAV）か確認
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
