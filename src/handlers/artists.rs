use crate::error::AppResult;
use crate::handlers::pagination::PaginationParams;
use crate::models::{Album, Artist};
use actix_web::{web, HttpResponse};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn list_artists(
    pool: web::Data<PgPool>,
    params: web::Query<PaginationParams>,
) -> AppResult<HttpResponse> {
    let (limit, offset) = params.limit_offset()?;

    let artists = sqlx::query_as::<_, Artist>(
        "SELECT * FROM artists ORDER BY name LIMIT $1 OFFSET $2",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool.get_ref())
    .await?;

    Ok(HttpResponse::Ok().json(artists))
}

pub async fn get_artist(
    pool: web::Data<PgPool>,
    artist_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let artist = sqlx::query_as::<_, Artist>("SELECT * FROM artists WHERE id = $1")
        .bind(artist_id.into_inner())
        .fetch_optional(pool.get_ref())
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound("Artist not found".to_string()))?;

    Ok(HttpResponse::Ok().json(artist))
}

pub async fn get_artist_albums(
    pool: web::Data<PgPool>,
    artist_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let albums = sqlx::query_as::<_, Album>(
        "SELECT * FROM albums WHERE artist_id = $1 ORDER BY year DESC, title",
    )
    .bind(artist_id.into_inner())
    .fetch_all(pool.get_ref())
    .await?;

    Ok(HttpResponse::Ok().json(albums))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/artists")
            .route("", web::get().to(list_artists))
            .route("/{id}", web::get().to(get_artist))
            .route("/{id}/albums", web::get().to(get_artist_albums)),
    );
}
