use crate::config::Settings;
use crate::error::{AppError, AppResult};
use crate::models::user::{CreateUserRequest, LoginRequest};
use crate::services::auth::Claims;
use crate::services::{AuthService, RateLimiter};
use actix_web::{web, HttpRequest, HttpResponse};
use serde_json::json;
use sqlx::PgPool;
use std::net::{IpAddr, Ipv4Addr};

/// Count an attempt against the per-IP limit for login / register.
fn rate_limit(req: &HttpRequest, limiter: &RateLimiter) -> AppResult<()> {
    let ip = req
        .peer_addr()
        .map(|a| a.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    if limiter.check(ip) {
        Ok(())
    } else {
        tracing::warn!("Auth rate limit exceeded for {}", ip);
        Err(AppError::TooManyRequests(
            "Too many attempts; try again in a minute".to_string(),
        ))
    }
}

pub async fn register(
    http: HttpRequest,
    pool: web::Data<PgPool>,
    settings: web::Data<Settings>,
    limiter: web::Data<RateLimiter>,
    req: web::Json<CreateUserRequest>,
) -> AppResult<HttpResponse> {
    rate_limit(&http, &limiter)?;
    let response = AuthService::register(&pool, &settings, req.into_inner()).await?;
    Ok(HttpResponse::Created().json(response))
}

pub async fn login(
    http: HttpRequest,
    pool: web::Data<PgPool>,
    settings: web::Data<Settings>,
    limiter: web::Data<RateLimiter>,
    req: web::Json<LoginRequest>,
) -> AppResult<HttpResponse> {
    rate_limit(&http, &limiter)?;
    let response = AuthService::login(&pool, &settings, req.into_inner()).await?;
    Ok(HttpResponse::Ok().json(response))
}

/// `GET /api/me`: the authenticated user.
pub async fn me(claims: web::ReqData<Claims>) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "id": claims.sub, "username": claims.username }))
}

/// `POST /api/media-token`: short-lived, read-only token for `?token=` on the
/// stream and cover URLs (used by `<audio>` / `<img>`, which cannot send headers).
pub async fn media_token(
    claims: web::ReqData<Claims>,
    settings: web::Data<Settings>,
) -> AppResult<HttpResponse> {
    let media = AuthService::media_claims(&claims);
    let token = AuthService::encode_claims(&media, &settings)?;
    Ok(HttpResponse::Ok().json(json!({ "token": token, "expires_at": media.exp })))
}

/// Public endpoints (no token).
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/auth")
            .route("/register", web::post().to(register))
            .route("/login", web::post().to(login)),
    );
}

/// Endpoints that require an access token.
pub fn configure_protected(cfg: &mut web::ServiceConfig) {
    cfg.route("/me", web::get().to(me))
        .route("/media-token", web::post().to(media_token));
}
