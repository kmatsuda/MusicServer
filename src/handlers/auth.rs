use crate::config::Settings;
use crate::error::AppResult;
use crate::models::user::{AuthResponse, CreateUserRequest, LoginRequest};
use crate::services::AuthService;
use actix_web::{web, HttpResponse};
use sqlx::PgPool;

pub async fn register(
    pool: web::Data<PgPool>,
    settings: web::Data<Settings>,
    req: web::Json<CreateUserRequest>,
) -> AppResult<HttpResponse> {
    let response = AuthService::register(&pool, &settings, req.into_inner()).await?;
    Ok(HttpResponse::Created().json(response))
}

pub async fn login(
    pool: web::Data<PgPool>,
    settings: web::Data<Settings>,
    req: web::Json<LoginRequest>,
) -> AppResult<HttpResponse> {
    let response = AuthService::login(&pool, &settings, req.into_inner()).await?;
    Ok(HttpResponse::Ok().json(response))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/auth")
            .route("/register", web::post().to(register))
            .route("/login", web::post().to(login)),
    );
}
