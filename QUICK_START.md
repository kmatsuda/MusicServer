# Music Server クイックスタートガイド

## 手順

### 1. PostgreSQLのセットアップ

```bash
# PostgreSQLのインストール（まだの場合）
brew install postgresql
brew services start postgresql

# データベースの作成
createdb musicdb

# ユーザーの作成と権限設定
psql -d postgres -c "CREATE USER musicuser WITH PASSWORD 'musicpass';"
psql -d musicdb -c "GRANT ALL PRIVILEGES ON DATABASE musicdb TO musicuser;"
psql -d musicdb -c "GRANT ALL ON SCHEMA public TO musicuser;"
```

### 2. 設定ファイルの確認

`.env`ファイルはすでに作成されていますが、以下を確認してください：

```bash
cat .env
```

特に以下の項目を確認：
- `MUSIC_SERVER__DATABASE__URL` - PostgreSQL接続URL
- `MUSIC_SERVER__LIBRARY__MUSIC_FOLDER` - 音楽フォルダのパス
- `MUSIC_SERVER__JWT__SECRET` - 本番環境では必ず変更してください

### 3. サーバーの起動

```bash
# ビルドして起動（DB マイグレーションは起動時に自動適用）
./build.sh && ./target/release/music-server
```

サーバーが起動すると、以下のようなログが表示されます：
```
INFO  music_server: Starting Music Server...
INFO  music_server: Configuration loaded successfully
INFO  music_server: Database connection pool created
INFO  music_server: Database migrations completed successfully
INFO  music_server: Starting HTTP server at 127.0.0.1:8080
```

### 4. Web UI を開く

ブラウザで http://127.0.0.1:8080/ を開き、「新規登録」→「ライブラリをスキャン」で音楽を取り込めば再生できます。

### 5. API での動作確認（任意）

別のターミナルで以下を実行：

```bash
# ヘルスチェック
curl http://localhost:8080/health

# ユーザー登録
curl -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"username": "admin", "password": "admin123"}'

# レスポンスからトークンを保存
export TOKEN="<your-jwt-token-here>"

# ライブラリをスキャン
curl -X POST http://localhost:8080/api/library/scan \
  -H "Authorization: Bearer $TOKEN"

# アーティスト一覧を取得
curl -H "Authorization: Bearer $TOKEN" http://localhost:8080/api/artists

# アルバム一覧を取得
curl -H "Authorization: Bearer $TOKEN" http://localhost:8080/api/albums

# トラック検索
curl -H "Authorization: Bearer $TOKEN" "http://localhost:8080/api/search?q=test"
```

### 6. 音楽ファイルの追加

設定した音楽フォルダに音楽ファイルを追加：

```bash
# 音楽ファイルをコピー（例）
cp /path/to/your/music/*.mp3 /path/to/music_folder/

# サーバーが自動的に検知して取り込みます（コピー完了から約 2 秒後）
# または手動でスキャンAPIを呼び出します
```

## トラブルシューティング

### データベース接続エラー

```bash
# PostgreSQLが起動しているか確認
brew services list | grep postgresql

# 再起動
brew services restart postgresql
```

### ポートが使用中

```bash
# 8080ポートを使用しているプロセスを確認
lsof -i :8080

# または別のポートを使用
export MUSIC_SERVER__SERVER__PORT=8081
```

### ログレベルの変更

```bash
# デバッグログを有効化
export RUST_LOG=debug
./target/release/music-server
```

## APIドキュメント

詳細なAPIドキュメントは`API.md`を参照してください。

主要なエンドポイント（`/api/auth/*` 以外は `Authorization: Bearer <token>` が必要）：
- `POST /api/auth/register` - ユーザー登録
- `POST /api/auth/login` - ログイン  
- `POST /api/library/scan` - ライブラリスキャン
- `GET /api/artists` - アーティスト一覧
- `GET /api/albums` - アルバム一覧
- `GET /api/tracks` - トラック一覧
- `GET /api/search?q=query` - 検索
- `GET /api/stream/{track_id}` - ストリーミング再生
- `GET /api/albums/{id}/cover` - アルバムアート
- `GET/POST /api/playlists` - プレイリスト一覧・作成
- `POST /api/media-token` - `<audio>`/`<img>` 用のメディアトークン発行

Task 1〜17 はすべて実装済みです。詳細は`PROGRESS.md`を参照してください。
