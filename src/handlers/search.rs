use crate::error::{AppError, AppResult};
use crate::models::album::{AlbumResponse, ALBUM_SELECT};
use crate::models::artist::{ArtistResponse, ARTIST_SELECT};
use crate::models::track::{TrackResponse, TRACK_COLUMNS, TRACK_JOINS};
use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

pub const MAX_QUERY_LEN: usize = 100;
pub const DEFAULT_LIMIT: i64 = 20;
pub const MAX_LIMIT: i64 = 50;

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
    limit: Option<i64>,
}

#[derive(Serialize)]
pub struct SearchResults {
    artists: Vec<ArtistResponse>,
    albums: Vec<AlbumResponse>,
    tracks: Vec<TrackResponse>,
}

/// `%term%` for ILIKE with the LIKE wildcards in `term` escaped, so a search
/// for "100%" or "a_b" matches literally.
pub fn like_pattern(term: &str) -> String {
    let escaped = term
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{}%", escaped)
}

pub async fn search(
    pool: web::Data<PgPool>,
    query: web::Query<SearchQuery>,
) -> AppResult<HttpResponse> {
    let term = query.q.trim();
    if term.is_empty() || term.chars().count() > MAX_QUERY_LEN {
        return Err(AppError::BadRequest(format!(
            "q must be 1-{} characters",
            MAX_QUERY_LEN
        )));
    }
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(AppError::BadRequest(format!(
            "limit must be between 1 and {}",
            MAX_LIMIT
        )));
    }
    let pattern = like_pattern(term);

    let sql = format!("{ARTIST_SELECT} WHERE ar.name ILIKE $1 ORDER BY lower(ar.name) LIMIT $2");
    let artists = sqlx::query_as::<_, ArtistResponse>(&sql)
        .bind(&pattern)
        .bind(limit)
        .fetch_all(pool.get_ref())
        .await?;

    let sql = format!("{ALBUM_SELECT} WHERE al.title ILIKE $1 ORDER BY lower(al.title) LIMIT $2");
    let albums = sqlx::query_as::<_, AlbumResponse>(&sql)
        .bind(&pattern)
        .bind(limit)
        .fetch_all(pool.get_ref())
        .await?;

    let sql = format!(
        "SELECT {TRACK_COLUMNS} FROM tracks t {TRACK_JOINS} \
         WHERE t.title ILIKE $1 ORDER BY lower(t.title) LIMIT $2"
    );
    let tracks = sqlx::query_as::<_, TrackResponse>(&sql)
        .bind(&pattern)
        .bind(limit)
        .fetch_all(pool.get_ref())
        .await?;

    Ok(HttpResponse::Ok().json(SearchResults {
        artists,
        albums,
        tracks,
    }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/search", web::get().to(search));
}

#[cfg(test)]
mod tests {
    use super::like_pattern;

    #[test]
    fn escapes_like_wildcards() {
        assert_eq!(like_pattern("abc"), "%abc%");
        assert_eq!(like_pattern("100%"), "%100\\%%");
        assert_eq!(like_pattern("a_b"), "%a\\_b%");
        assert_eq!(like_pattern("c:\\x"), "%c:\\\\x%");
    }
}
