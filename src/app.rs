use crate::config::Settings;
use crate::error::{json_error, AppError};
use crate::handlers::{self, library::ScanLock};
use crate::services::RateLimiter;
use crate::{middleware, web_ui};
use actix_web::http::StatusCode;
use actix_web::middleware::{Compress, DefaultHeaders, Logger};
use actix_web::{web, HttpResponse};
use actix_web_httpauth::middleware::HttpAuthentication;
use sqlx::PgPool;
use std::time::Duration;

/// Login / register attempts allowed per client IP per minute.
pub const AUTH_ATTEMPTS_PER_MINUTE: u32 = 10;

/// Content-Security-Policy for the web UI: everything from this origin only,
/// no inline scripts or styles.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; img-src 'self' data:; \
     media-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; \
     object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// State shared by all workers. Each field is an `Arc` (via `web::Data`), so
/// cloning shares it: the rate limiter and scan lock must be process-wide.
#[derive(Clone)]
pub struct AppState {
    pub pool: web::Data<PgPool>,
    pub settings: web::Data<Settings>,
    pub auth_limiter: web::Data<RateLimiter>,
    pub scan_lock: web::Data<ScanLock>,
}

impl AppState {
    pub fn new(pool: PgPool, settings: Settings) -> Self {
        Self {
            pool: web::Data::new(pool),
            settings: web::Data::new(settings),
            auth_limiter: web::Data::new(RateLimiter::new(
                AUTH_ATTEMPTS_PER_MINUTE,
                Duration::from_secs(60),
            )),
            scan_lock: web::Data::new(ScanLock::default()),
        }
    }

    /// Replace the login / register rate limit (tests).
    pub fn with_auth_limit(mut self, max_per_window: u32, window: Duration) -> Self {
        self.auth_limiter = web::Data::new(RateLimiter::new(max_per_window, window));
        self
    }
}

/// Register all routes and shared data. Used by `main` and the integration tests.
///
/// Route layout:
/// - `/`, `/static/*`: web UI (public; it logs in through the API)
/// - `/health`: public
/// - `/api/auth/*`: public, rate limited
/// - `/api/stream/{id}`, `/api/albums/{id}/cover`: access token or `?token=` media token
/// - everything else under `/api`: access token
pub fn configure_app(cfg: &mut web::ServiceConfig, state: AppState) {
    cfg.app_data(state.pool)
        .app_data(state.settings)
        .app_data(state.auth_limiter)
        .app_data(state.scan_lock)
        // Extractor failures use the same JSON error format as AppError.
        .app_data(web::QueryConfig::default().error_handler(|err, _| {
            AppError::BadRequest(format!("Invalid query parameters: {}", err)).into()
        }))
        .app_data(
            web::JsonConfig::default()
                .limit(64 * 1024)
                .error_handler(|err, _| {
                    AppError::BadRequest(format!("Invalid request body: {}", err)).into()
                }),
        )
        .app_data(
            web::PathConfig::default().error_handler(|_, _| {
                AppError::BadRequest("Invalid id in path".to_string()).into()
            }),
        )
        .route("/health", web::get().to(health_check))
        .configure(web_ui::configure)
        .service(
            web::scope("/api")
                .configure(handlers::auth::configure)
                // Media: not compressed (already-compressed formats, Range requests).
                .service(
                    web::resource("/stream/{id}")
                        .wrap(HttpAuthentication::with_fn(middleware::media_validator))
                        .route(web::get().to(handlers::stream::stream_track)),
                )
                .service(
                    web::resource("/albums/{id}/cover")
                        .wrap(HttpAuthentication::with_fn(middleware::media_validator))
                        .route(web::get().to(handlers::covers::album_cover)),
                )
                // Everything else: access token required; JSON responses compressed.
                .service(
                    web::scope("")
                        .wrap(Compress::default())
                        .wrap(HttpAuthentication::with_fn(middleware::validator))
                        .configure(handlers::auth::configure_protected)
                        .configure(handlers::library::configure)
                        .configure(handlers::artists::configure)
                        .configure(handlers::albums::configure)
                        .configure(handlers::tracks::configure)
                        .configure(handlers::search::configure)
                        .configure(handlers::playlists::configure),
                ),
        )
        .default_service(web::to(not_found));
}

/// Security headers for every response.
pub fn security_headers() -> DefaultHeaders {
    DefaultHeaders::new()
        .add(("X-Content-Type-Options", "nosniff"))
        .add(("X-Frame-Options", "DENY"))
        // Also keeps `?token=` media URLs out of Referer headers.
        .add(("Referrer-Policy", "no-referrer"))
        .add(("Content-Security-Policy", CONTENT_SECURITY_POLICY))
}

/// Access log without query strings, so media tokens (`?token=`) are never logged.
pub fn request_logger() -> Logger {
    Logger::new(r#"%a "%{method}xi %U" %s %b %Dms"#)
        .custom_request_replace("method", |req| req.method().to_string())
}

async fn health_check() -> HttpResponse {
    HttpResponse::Ok().json(serde_json::json!({
        "status": "ok",
        "service": "music-server"
    }))
}

async fn not_found() -> HttpResponse {
    json_error(StatusCode::NOT_FOUND, "not_found", "Resource not found")
}
