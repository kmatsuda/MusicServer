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

# JWT秘密鍵（32 文字以上のランダムな値に必ず変更してください！）
# 例: openssl rand -base64 48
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
検索高速化のため `pg_trgm` 拡張を作成します（trusted 拡張なので、データベースに CREATE 権限があれば一般ユーザーでも作成できます）。

JWT 秘密鍵がサンプル値のまま、または 32 文字未満の場合は起動時に警告が出ます。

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

### Web UI（推奨）

ブラウザで `http://127.0.0.1:8080/` を開き、「新規登録」でユーザーを作成してください。
サイドバーの「ライブラリをスキャン」で音楽フォルダを取り込むと、アルバム・アーティスト・曲の一覧、
検索、再生（キュー・シーク・音量）、プレイリストの作成・編集ができます。
スペースキーで再生／一時停止、OS のメディアキーにも対応しています。

以下は API を直接使う場合の手順です。

### 1. ユーザー登録

```bash
curl -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"username": "admin", "password": "admin123"}'
```

レスポンスからJWTトークンを保存してください。ユーザー名は 3〜32 文字（英数字と `_` `-` `.`）、パスワードは 8〜128 文字です。
登録・ログインは同一 IP から 1 分あたり 10 回までです（超えると 429）。

```bash
export TOKEN="<レスポンスの token>"
```

### 2. ライブラリのスキャン

```bash
curl -X POST http://localhost:8080/api/library/scan \
  -H "Authorization: Bearer $TOKEN"
```

これにより、設定した音楽フォルダが再帰的にスキャンされ、メタデータとアルバムアートがデータベース・カバーフォルダに保存されます。
削除されたファイルのトラックや空になったアルバム・アーティストも整理されます。`.` で始まるファイル（macOS の `._*` など）は無視します。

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

ストリーミングとアルバムアートも認証が必要です。ヘッダーを付けられる場合はそのまま：
```bash
curl -H "Authorization: Bearer $TOKEN" -o track.mp3 http://localhost:8080/api/stream/{track_id}
```

`<audio>` / `<img>` などヘッダーを付けられない場合は、再生・画像専用のメディアトークン（最長 12 時間有効）を
発行してクエリに付けます（Web UI はこれを自動で行います）：
```bash
MEDIA=$(curl -s -X POST -H "Authorization: Bearer $TOKEN" http://localhost:8080/api/media-token | jq -r .token)
open "http://localhost:8080/api/stream/{track_id}?token=$MEDIA"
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

### スキャン結果の `errors` が 0 にならない

- サーバーログの `Failed to process ...` に対象ファイルと理由が出ます
- タグが壊れているファイルは音声情報のみで取り込みます（タイトルはファイル名）。それでも失敗する場合はファイル自体が破損しています

### 音楽ファイルがスキャンされない

- 音楽フォルダのパスが正しいか確認
- 対応フォーマット（MP3, FLAC, AAC, OGG, M4A, OPUS, WAV）か確認
- ファイルのパーミッションを確認
- ログを確認: `RUST_LOG=debug cargo run`

### ファイルウォッチャーが動作しない

- ファイルシステムの通知機能がサポートされているか確認
- ファイル数が多すぎる場合は、システムの制限を引き上げる必要がある場合があります

## テスト

```bash
# ユニットテスト（DB 不要）
cargo test

# 統合テスト（tests/api.rs）も実行する場合: データベースを作成できるユーザーの接続 URL を指定
TEST_DATABASE_URL=postgres://localhost/postgres cargo test
```

統合テストはテストごとに一時データベース `music_test_<uuid>` を作成してマイグレーションを適用し、
終了時に削除します。`TEST_DATABASE_URL` が未設定の場合、統合テストはスキップされます。
認証・メディアトークン・スキャン・閲覧・検索・ストリーミング（Range）・アルバムアート・
プレイリスト（所有者チェック含む）・レート制限・入力検証・Web UI 配信とセキュリティヘッダーを確認します。

## 開発モード

開発時は、以下のコマンドでホットリロード付きで実行できます：

```bash
cargo watch -x run
```

（cargo-watchのインストールが必要: `cargo install cargo-watch`）

## 次のステップ

- トランスコーディング機能
- マルチユーザー対応の強化（管理者ロール、ライブラリスキャンの権限分離）
- モバイルアプリのサポート
