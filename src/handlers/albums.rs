use crate::error::{AppError, AppResult};
use crate::handlers::pagination::PaginationParams;
use crate::models::album::{AlbumResponse, ALBUM_SELECT};
use crate::models::track::{TrackResponse, TRACK_COLUMNS, TRACK_JOINS};
use actix_web::{web, HttpResponse};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn list_albums(
    pool: web::Data<PgPool>,
    params: web::Query<PaginationParams>,
) -> AppResult<HttpResponse> {
    let (limit, offset) = params.limit_offset()?;
    let sql = format!("{ALBUM_SELECT} ORDER BY lower(al.title), ar.name, al.id LIMIT $1 OFFSET $2");
    let albums = sqlx::query_as::<_, AlbumResponse>(&sql)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool.get_ref())
        .await?;

    Ok(HttpResponse::Ok().json(albums))
}

pub async fn fetch_album(pool: &PgPool, album_id: Uuid) -> AppResult<AlbumResponse> {
    let sql = format!("{ALBUM_SELECT} WHERE al.id = $1");
    sqlx::query_as::<_, AlbumResponse>(&sql)
        .bind(album_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Album not found".to_string()))
}

pub async fn get_album(
    pool: web::Data<PgPool>,
    album_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let album = fetch_album(&pool, album_id.into_inner()).await?;
    Ok(HttpResponse::Ok().json(album))
}

pub async fn get_album_tracks(
    pool: web::Data<PgPool>,
    album_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let album_id = album_id.into_inner();
    fetch_album(&pool, album_id).await?;

    let sql = format!(
        "SELECT {TRACK_COLUMNS} FROM tracks t {TRACK_JOINS} \
         WHERE t.album_id = $1 ORDER BY t.track_number NULLS LAST, lower(t.title), t.id"
    );
    let tracks = sqlx::query_as::<_, TrackResponse>(&sql)
        .bind(album_id)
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
