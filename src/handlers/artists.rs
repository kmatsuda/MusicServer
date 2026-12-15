use crate::error::{AppError, AppResult};
use crate::handlers::pagination::PaginationParams;
use crate::models::album::{AlbumResponse, ALBUM_SELECT};
use crate::models::artist::{ArtistResponse, ARTIST_SELECT};
use actix_web::{web, HttpResponse};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn list_artists(
    pool: web::Data<PgPool>,
    params: web::Query<PaginationParams>,
) -> AppResult<HttpResponse> {
    let (limit, offset) = params.limit_offset()?;
    let sql = format!("{ARTIST_SELECT} ORDER BY lower(ar.name), ar.id LIMIT $1 OFFSET $2");
    let artists = sqlx::query_as::<_, ArtistResponse>(&sql)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool.get_ref())
        .await?;

    Ok(HttpResponse::Ok().json(artists))
}

async fn fetch_artist(pool: &PgPool, artist_id: Uuid) -> AppResult<ArtistResponse> {
    let sql = format!("{ARTIST_SELECT} WHERE ar.id = $1");
    sqlx::query_as::<_, ArtistResponse>(&sql)
        .bind(artist_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Artist not found".to_string()))
}

pub async fn get_artist(
    pool: web::Data<PgPool>,
    artist_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let artist = fetch_artist(&pool, artist_id.into_inner()).await?;
    Ok(HttpResponse::Ok().json(artist))
}

pub async fn get_artist_albums(
    pool: web::Data<PgPool>,
    artist_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let artist_id = artist_id.into_inner();
    fetch_artist(&pool, artist_id).await?;

    let sql = format!(
        "{ALBUM_SELECT} WHERE al.artist_id = $1 ORDER BY al.year DESC NULLS LAST, lower(al.title)"
    );
    let albums = sqlx::query_as::<_, AlbumResponse>(&sql)
        .bind(artist_id)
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
