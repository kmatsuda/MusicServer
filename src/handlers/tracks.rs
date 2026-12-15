use crate::error::AppResult;
use crate::handlers::pagination::PaginationParams;
use crate::models::Track;
use actix_web::{web, HttpResponse};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn list_tracks(
    pool: web::Data<PgPool>,
    params: web::Query<PaginationParams>,
) -> AppResult<HttpResponse> {
    let (limit, offset) = params.limit_offset()?;

    let tracks = sqlx::query_as::<_, Track>(
        "SELECT * FROM tracks ORDER BY title LIMIT $1 OFFSET $2",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool.get_ref())
    .await?;

    Ok(HttpResponse::Ok().json(tracks))
}

pub async fn get_track(
    pool: web::Data<PgPool>,
    track_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let track = sqlx::query_as::<_, Track>("SELECT * FROM tracks WHERE id = $1")
        .bind(track_id.into_inner())
        .fetch_optional(pool.get_ref())
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound("Track not found".to_string()))?;

    Ok(HttpResponse::Ok().json(track))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/tracks")
            .route("", web::get().to(list_tracks))
            .route("/{id}", web::get().to(get_track)),
    );
}
