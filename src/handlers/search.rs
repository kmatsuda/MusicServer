use crate::error::AppResult;
use crate::models::{Album, Artist, Track};
use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
}

#[derive(Serialize)]
pub struct SearchResults {
    artists: Vec<Artist>,
    albums: Vec<Album>,
    tracks: Vec<Track>,
}

pub async fn search(
    pool: web::Data<PgPool>,
    query: web::Query<SearchQuery>,
) -> AppResult<HttpResponse> {
    let search_term = format!("%{}%", query.q);

    // Search artists
    let artists = sqlx::query_as::<_, Artist>(
        "SELECT * FROM artists WHERE name ILIKE $1 ORDER BY name LIMIT 20",
    )
    .bind(&search_term)
    .fetch_all(pool.get_ref())
    .await?;

    // Search albums
    let albums = sqlx::query_as::<_, Album>(
        "SELECT * FROM albums WHERE title ILIKE $1 ORDER BY title LIMIT 20",
    )
    .bind(&search_term)
    .fetch_all(pool.get_ref())
    .await?;

    // Search tracks
    let tracks = sqlx::query_as::<_, Track>(
        "SELECT * FROM tracks WHERE title ILIKE $1 ORDER BY title LIMIT 20",
    )
    .bind(&search_term)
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
