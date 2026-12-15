//! End-to-end API tests against a real PostgreSQL.
//!
//! Set `TEST_DATABASE_URL` to a connection URL whose user may create databases,
//! e.g. `TEST_DATABASE_URL=postgres://localhost/postgres cargo test`. Each test
//! creates its own `music_test_<uuid>` database, runs the migrations and drops
//! it at the end. Without `TEST_DATABASE_URL` the tests are skipped.

use actix_web::body::MessageBody;
use actix_web::dev::{Service, ServiceResponse};
use actix_web::http::{header, StatusCode};
use actix_web::test::{self, TestRequest};
use actix_web::web::Bytes;
use actix_web::App;
use music_server::app::{configure_app, security_headers, AppState};
use music_server::config::{
    DatabaseSettings, JwtSettings, LibrarySettings, ServerSettings, Settings,
};
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;
use tempfile::TempDir;
use uuid::Uuid;

// ------------------------------------------------------------------ fixtures

struct TestDb {
    admin: PgPool,
    name: String,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Option<Self> {
        let url = std::env::var("TEST_DATABASE_URL").ok()?;
        let options = PgConnectOptions::from_str(&url).expect("invalid TEST_DATABASE_URL");
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect_with(options.clone())
            .await
            .expect("cannot connect to TEST_DATABASE_URL");
        let name = format!("music_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&admin)
            .await
            .expect("cannot create test database");
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(options.database(&name))
            .await
            .unwrap();
        music_server::db::run_migrations(&pool)
            .await
            .expect("migrations");
        Some(Self { admin, name, pool })
    }

    async fn drop_db(self) {
        self.pool.close().await;
        sqlx::query(&format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.name
        ))
        .execute(&self.admin)
        .await
        .unwrap();
    }
}

struct Fixture {
    db: TestDb,
    music: TempDir,
    covers: TempDir,
}

impl Fixture {
    async fn new() -> Option<Self> {
        Some(Self {
            db: TestDb::create().await?,
            music: tempfile::tempdir().unwrap(),
            covers: tempfile::tempdir().unwrap(),
        })
    }

    fn settings(&self) -> Settings {
        Settings {
            server: ServerSettings {
                host: "127.0.0.1".into(),
                port: 0,
            },
            database: DatabaseSettings {
                url: String::new(),
                max_connections: 5,
            },
            jwt: JwtSettings {
                secret: "integration-test-secret-0123456789abcdef".into(),
                expiration_hours: 24,
            },
            library: LibrarySettings {
                music_folder: self.music.path().to_string_lossy().into(),
                cover_art_folder: self.covers.path().to_string_lossy().into(),
            },
        }
    }

    fn state(&self) -> AppState {
        AppState::new(self.db.pool.clone(), self.settings())
    }
}

macro_rules! fixture {
    () => {
        match Fixture::new().await {
            Some(f) => f,
            None => {
                eprintln!("TEST_DATABASE_URL not set; skipping integration test");
                return;
            }
        }
    };
}

macro_rules! init_app {
    ($state:expr) => {{
        let state = $state;
        test::init_service(
            App::new()
                .wrap(security_headers())
                .configure(move |cfg| configure_app(cfg, state)),
        )
        .await
    }};
}

/// Minimal 16-bit mono PCM WAV (no tags: title comes from the file name).
fn write_wav(path: &Path, seconds: u32) {
    let rate = 8000u32;
    let samples = rate * seconds;
    let data_len = samples * 2;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..samples {
        let v = ((i as f32 / 10.0).sin() * 8000.0) as i16;
        b.extend_from_slice(&v.to_le_bytes());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, b).unwrap();
}

// ------------------------------------------------------------------ request helpers

struct Resp {
    status: StatusCode,
    headers: header::HeaderMap,
    body: Bytes,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|_| panic!("not JSON ({}): {:?}", self.status, self.body))
    }
    fn header(&self, name: header::HeaderName) -> String {
        self.headers
            .get(name)
            .map(|v| v.to_str().unwrap().to_string())
            .unwrap_or_default()
    }
}

async fn send<S, B>(app: &S, req: TestRequest) -> Resp
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    let resp = test::call_service(app, req.to_request()).await;
    let status = resp.status();
    let headers = resp.headers().clone();
    let body = test::read_body(resp).await;
    Resp {
        status,
        headers,
        body,
    }
}

fn get(uri: &str, token: &str) -> TestRequest {
    TestRequest::get()
        .uri(uri)
        .insert_header((header::AUTHORIZATION, format!("Bearer {token}")))
}

fn with_body(req: TestRequest, token: &str, body: Value) -> TestRequest {
    req.insert_header((header::AUTHORIZATION, format!("Bearer {token}")))
        .set_json(body)
}

async fn register<S, B>(app: &S, username: &str) -> String
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    let r = send(
        app,
        TestRequest::post()
            .uri("/api/auth/register")
            .set_json(json!({ "username": username, "password": "password123" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    r.json()["token"].as_str().unwrap().to_string()
}

async fn media_token<S, B>(app: &S, token: &str) -> String
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    let r = send(
        app,
        TestRequest::post()
            .uri("/api/media-token")
            .insert_header((header::AUTHORIZATION, format!("Bearer {token}"))),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    r.json()["token"].as_str().unwrap().to_string()
}

async fn scan<S, B>(app: &S, token: &str) -> Value
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: MessageBody,
{
    let r = send(
        app,
        with_body(
            TestRequest::post().uri("/api/library/scan"),
            token,
            json!({}),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    r.json()
}

// ------------------------------------------------------------------ tests

#[actix_web::test]
async fn auth_flow_token_scopes_ui_and_headers() {
    let f = fixture!();
    let app = init_app!(f.state());

    // Protected API without a token
    let r = send(&app, TestRequest::get().uri("/api/artists")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(r.header(header::WWW_AUTHENTICATE), "Bearer");
    assert_eq!(r.json()["error"], "unauthorized");

    // Register / duplicate / validation / login
    let token = register(&app, "alice").await;
    let dup = send(
        &app,
        TestRequest::post()
            .uri("/api/auth/register")
            .set_json(json!({ "username": "alice", "password": "password123" })),
    )
    .await;
    assert_eq!(dup.status, StatusCode::BAD_REQUEST);
    let weak = send(
        &app,
        TestRequest::post()
            .uri("/api/auth/register")
            .set_json(json!({ "username": "bob", "password": "short" })),
    )
    .await;
    assert_eq!(weak.status, StatusCode::BAD_REQUEST);
    let wrong = send(
        &app,
        TestRequest::post()
            .uri("/api/auth/login")
            .set_json(json!({ "username": "alice", "password": "wrong-password" })),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    let ok = send(
        &app,
        TestRequest::post()
            .uri("/api/auth/login")
            .set_json(json!({ "username": "alice", "password": "password123" })),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.json()["user"]["username"], "alice");

    let me = send(&app, get("/api/me", &token)).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.json()["username"], "alice");

    // Media tokens only work on media endpoints
    let media = media_token(&app, &token).await;
    let r = send(&app, get("/api/artists", &media)).await;
    assert_eq!(
        r.status,
        StatusCode::UNAUTHORIZED,
        "media token must not unlock the API"
    );
    let r = send(
        &app,
        TestRequest::get().uri(&format!("/api/artists?token={media}")),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // Web UI, ETag revalidation, security headers
    let index = send(&app, TestRequest::get().uri("/")).await;
    assert_eq!(index.status, StatusCode::OK);
    assert!(index.header(header::CONTENT_TYPE).starts_with("text/html"));
    assert!(String::from_utf8_lossy(&index.body).contains("Music Server"));
    assert!(index
        .header(header::CONTENT_SECURITY_POLICY)
        .contains("default-src 'self'"));
    assert_eq!(index.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
    assert_eq!(index.header(header::REFERRER_POLICY), "no-referrer");
    let etag = index.header(header::ETAG);
    let again = send(
        &app,
        TestRequest::get()
            .uri("/")
            .insert_header((header::IF_NONE_MATCH, etag)),
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    for asset in ["/static/app.js", "/static/style.css", "/static/favicon.svg"] {
        assert_eq!(
            send(&app, TestRequest::get().uri(asset)).await.status,
            StatusCode::OK,
            "{asset}"
        );
    }

    let missing = send(&app, TestRequest::get().uri("/nope")).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.json()["error"], "not_found");

    f.db.drop_db().await;
}

#[actix_web::test]
async fn scan_browse_search_stream_cover_and_prune() {
    let f = fixture!();
    let music = f.music.path().to_path_buf();
    write_wav(&music.join("Album/one.wav"), 2);
    write_wav(&music.join("Album/two.wav"), 1);
    std::fs::write(music.join("notes.txt"), b"not audio").unwrap();
    // macOS AppleDouble companion files and hidden directories are skipped
    std::fs::write(
        music.join("Album/._one.wav"),
        b"\x00\x05\x16\x07 AppleDouble",
    )
    .unwrap();
    write_wav(&music.join(".Trashes/deleted.wav"), 1);
    let app = init_app!(f.state());
    let token = register(&app, "alice").await;

    let first = scan(&app, &token).await;
    assert_eq!(first["tracks_added"], 2);
    assert_eq!(first["tracks_removed"], 0);
    assert_eq!(first["errors"], 0, "hidden files must not be read");
    assert_eq!(
        scan(&app, &token).await["tracks_added"],
        0,
        "rescan skips known files"
    );

    // Browse: no server paths in responses
    let tracks = send(&app, get("/api/tracks", &token)).await.json();
    let tracks = tracks.as_array().unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0]["title"], "one");
    assert_eq!(tracks[0]["artist_name"], "Unknown Artist");
    assert_eq!(tracks[0]["duration"], 2);
    assert!(
        tracks[0].get("file_path").is_none(),
        "file paths must not be exposed"
    );
    let track_id = tracks[0]["id"].as_str().unwrap().to_string();

    let albums = send(&app, get("/api/albums", &token)).await.json();
    assert_eq!(albums.as_array().unwrap().len(), 1);
    assert_eq!(albums[0]["track_count"], 2);
    assert_eq!(albums[0]["has_cover"], false);
    assert!(albums[0].get("album_art_path").is_none());
    let album_id = albums[0]["id"].as_str().unwrap().to_string();

    let artists = send(&app, get("/api/artists", &token)).await.json();
    assert_eq!(artists[0]["album_count"], 1);
    let album_tracks = send(&app, get(&format!("/api/albums/{album_id}/tracks"), &token))
        .await
        .json();
    assert_eq!(album_tracks.as_array().unwrap().len(), 2);
    assert_eq!(
        send(
            &app,
            get(&format!("/api/albums/{}", Uuid::new_v4()), &token)
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Search (wildcards are literal)
    let s = send(&app, get("/api/search?q=one", &token)).await.json();
    assert_eq!(s["tracks"].as_array().unwrap().len(), 1);
    let s = send(&app, get("/api/search?q=%25", &token)).await.json();
    assert_eq!(
        s["tracks"].as_array().unwrap().len(),
        0,
        "'%' must not match everything"
    );
    assert_eq!(
        send(&app, get("/api/search?q=%20", &token)).await.status,
        StatusCode::BAD_REQUEST
    );

    // Streaming: header token, media token in query, Range, no token
    let size = std::fs::metadata(music.join("Album/one.wav"))
        .unwrap()
        .len() as usize;
    let r = send(&app, get(&format!("/api/stream/{track_id}"), &token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body.len(), size);
    let media = media_token(&app, &token).await;
    let r = send(
        &app,
        TestRequest::get()
            .uri(&format!("/api/stream/{track_id}?token={media}"))
            .insert_header((header::RANGE, "bytes=0-9")),
    )
    .await;
    assert_eq!(r.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(r.body.len(), 10);
    let r = send(
        &app,
        TestRequest::get().uri(&format!("/api/stream/{track_id}")),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = send(
        &app,
        TestRequest::get().uri(&format!("/api/stream/{track_id}?token=garbage")),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // Covers: placeholder, real file, and a path outside the cover folder
    let cover_uri = format!("/api/albums/{album_id}/cover?token={media}");
    let r = send(&app, TestRequest::get().uri(&cover_uri)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header(header::CONTENT_TYPE), "image/svg+xml");

    let png = f.covers.path().join("cover.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\nfake").unwrap();
    sqlx::query("UPDATE albums SET album_art_path = $1")
        .bind(png.to_string_lossy().to_string())
        .execute(&f.db.pool)
        .await
        .unwrap();
    let r = send(&app, TestRequest::get().uri(&cover_uri)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header(header::CONTENT_TYPE), "image/png");
    assert!(r.header(header::CACHE_CONTROL).contains("max-age=86400"));
    assert!(send(&app, get(&format!("/api/albums/{album_id}"), &token))
        .await
        .json()["has_cover"]
        .as_bool()
        .unwrap());

    sqlx::query("UPDATE albums SET album_art_path = $1")
        .bind(music.join("Album/one.wav").to_string_lossy().to_string())
        .execute(&f.db.pool)
        .await
        .unwrap();
    let r = send(&app, TestRequest::get().uri(&cover_uri)).await;
    assert_eq!(
        r.header(header::CONTENT_TYPE),
        "image/svg+xml",
        "files outside the cover folder are never served"
    );

    // Deleted files are pruned on rescan; empty albums/artists are removed
    std::fs::remove_file(music.join("Album/one.wav")).unwrap();
    let r = scan(&app, &token).await;
    assert_eq!(r["tracks_removed"], 1);
    assert_eq!(
        send(&app, get("/api/tracks", &token))
            .await
            .json()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    std::fs::remove_file(music.join("Album/two.wav")).unwrap();
    assert_eq!(scan(&app, &token).await["tracks_removed"], 1);
    assert_eq!(
        send(&app, get("/api/albums", &token))
            .await
            .json()
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        send(&app, get("/api/artists", &token))
            .await
            .json()
            .as_array()
            .unwrap()
            .len(),
        0
    );

    f.db.drop_db().await;
}

#[actix_web::test]
async fn playlists_crud_order_and_ownership() {
    let f = fixture!();
    for name in ["a", "b", "c"] {
        write_wav(&f.music.path().join(format!("{name}.wav")), 1);
    }
    let app = init_app!(f.state());
    let alice = register(&app, "alice").await;
    let bob = register(&app, "bob").await;
    scan(&app, &alice).await;

    let tracks = send(&app, get("/api/tracks", &alice)).await.json();
    let ids: Vec<String> = tracks
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids.len(), 3);

    // Create (and validate the name)
    let r = send(
        &app,
        with_body(
            TestRequest::post().uri("/api/playlists"),
            &alice,
            json!({ "name": "  " }),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = send(
        &app,
        with_body(
            TestRequest::post().uri("/api/playlists"),
            &alice,
            json!({ "name": "Mix" }),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let pid = r.json()["id"].as_str().unwrap().to_string();
    let tracks_uri = format!("/api/playlists/{pid}/tracks");

    // Add tracks; duplicates and unknown tracks are rejected
    for id in &ids {
        let r = send(
            &app,
            with_body(
                TestRequest::post().uri(&tracks_uri),
                &alice,
                json!({ "track_id": id }),
            ),
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    }
    let r = send(
        &app,
        with_body(
            TestRequest::post().uri(&tracks_uri),
            &alice,
            json!({ "track_id": ids[0] }),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = send(
        &app,
        with_body(
            TestRequest::post().uri(&tracks_uri),
            &alice,
            json!({ "track_id": Uuid::new_v4() }),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    let order = |v: &Value| -> Vec<(String, i64)> {
        v["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    t["id"].as_str().unwrap().to_string(),
                    t["position"].as_i64().unwrap(),
                )
            })
            .collect()
    };

    // Reorder
    let new_order = vec![ids[2].clone(), ids[0].clone(), ids[1].clone()];
    let r = send(
        &app,
        with_body(
            TestRequest::put().uri(&tracks_uri),
            &alice,
            json!({ "track_ids": new_order }),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        order(&r.json()),
        vec![
            (ids[2].clone(), 1),
            (ids[0].clone(), 2),
            (ids[1].clone(), 3)
        ]
    );
    let r = send(
        &app,
        with_body(
            TestRequest::put().uri(&tracks_uri),
            &alice,
            json!({ "track_ids": [ids[0]] }),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "must list every track");

    // Remove compacts positions
    let r = send(
        &app,
        get(&format!("{tracks_uri}/{}", ids[0]), &alice).method(actix_web::http::Method::DELETE),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        order(&r.json()),
        vec![(ids[2].clone(), 1), (ids[1].clone(), 2)]
    );

    // Rename and list
    let r = send(
        &app,
        with_body(
            TestRequest::patch().uri(&format!("/api/playlists/{pid}")),
            &alice,
            json!({ "name": "Road trip" }),
        ),
    )
    .await;
    assert_eq!(r.json()["name"], "Road trip");
    let list = send(&app, get("/api/playlists", &alice)).await.json();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["track_count"], 2);
    assert_eq!(list[0]["total_duration"], 2);

    // Another user can neither see nor change it
    assert_eq!(
        send(&app, get(&format!("/api/playlists/{pid}"), &bob))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let r = send(
        &app,
        with_body(
            TestRequest::post().uri(&tracks_uri),
            &bob,
            json!({ "track_id": ids[0] }),
        ),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = send(
        &app,
        get(&format!("/api/playlists/{pid}"), &bob).method(actix_web::http::Method::DELETE),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(
        send(&app, get("/api/playlists", &bob))
            .await
            .json()
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // Delete
    let r = send(
        &app,
        get(&format!("/api/playlists/{pid}"), &alice).method(actix_web::http::Method::DELETE),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        send(&app, get(&format!("/api/playlists/{pid}"), &alice))
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    f.db.drop_db().await;
}

#[actix_web::test]
async fn validation_errors_and_auth_rate_limit() {
    let f = fixture!();
    let app = init_app!(f.state().with_auth_limit(3, Duration::from_secs(60)));

    let login = |ip: &str| {
        TestRequest::post()
            .uri("/api/auth/login")
            .peer_addr(ip.parse().unwrap())
            .set_json(json!({ "username": "nobody", "password": "password123" }))
    };
    for _ in 0..3 {
        assert_eq!(
            send(&app, login("10.0.0.1:5000")).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    let limited = send(&app, login("10.0.0.1:5000")).await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.json()["error"], "too_many_requests");
    assert_eq!(
        send(&app, login("10.0.0.2:5000")).await.status,
        StatusCode::UNAUTHORIZED,
        "other clients unaffected"
    );

    let token = register(&app, "carol").await;
    let r = send(&app, get("/api/albums?page=0", &token)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.json()["error"], "bad_request");
    assert_eq!(
        send(&app, get("/api/albums?limit=201", &token))
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(&app, get("/api/tracks/not-a-uuid", &token))
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    let r = send(
        &app,
        get("/api/playlists", &token)
            .method(actix_web::http::Method::POST)
            .insert_header((header::CONTENT_TYPE, "application/json"))
            .set_payload("{bad"),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    f.db.drop_db().await;
}
