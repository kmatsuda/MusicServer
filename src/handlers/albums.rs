use crate::error::AppResult;
use crate::models::{Album, Track};
use actix_web::{web, HttpResponse};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct PaginationParams {
    #[serde(default = "default_page")]
    page: i64,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_page() -> i64 {
    1
}

fn default_limit() -> i64 {
    50
}

pub async fn list_albums(
    pool: web::Data<PgPool>,
    params: web::Query<PaginationParams>,
) -> AppResult<HttpResponse> {
    let offset = (params.page - 1) * params.limit;

    let albums = sqlx::query_as::<_, Album>(
        "SELECT * FROM albums ORDER BY title LIMIT $1 OFFSET $2",
    )
    .bind(params.limit)
    .bind(offset)
    .fetch_all(pool.get_ref())
    .await?;

    Ok(HttpResponse::Ok().json(albums))
}

pub async fn get_album(
    pool: web::Data<PgPool>,
    album_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let album = sqlx::query_as::<_, Album>("SELECT * FROM albums WHERE id = $1")
        .bind(album_id.into_inner())
        .fetch_optional(pool.get_ref())
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound("Album not found".to_string()))?;

    Ok(HttpResponse::Ok().json(album))
}

pub async fn get_album_tracks(
    pool: web::Data<PgPool>,
    album_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let tracks = sqlx::query_as::<_, Track>(
        "SELECT * FROM tracks WHERE album_id = $1 ORDER BY track_number, title",
    )
    .bind(album_id.into_inner())
    .fetch_all(pool.get_ref())
    .await?;

    Ok(HttpResponse::Ok().json(tracks))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/albums")
            .route("", web::get().to(list_albums))
            .route("/{id}", web::get().to(get_album))
            .route("/{id}/tracks", web::get().to(get_album_tracks)),
    );
}
