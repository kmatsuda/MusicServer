use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Database row (internal; `album_art_path` is a server-side path).
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Album {
    pub id: Uuid,
    pub artist_id: Uuid,
    pub title: String,
    pub year: Option<i32>,
    pub album_art_path: Option<String>,
}

/// API representation of an album. The cover is served by
/// `GET /api/albums/{id}/cover`; `has_cover` says whether one was extracted.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AlbumResponse {
    pub id: Uuid,
    pub artist_id: Uuid,
    pub artist_name: String,
    pub title: String,
    pub year: Option<i32>,
    pub has_cover: bool,
    pub track_count: i64,
}

pub const ALBUM_SELECT: &str = "SELECT al.id, al.artist_id, ar.name AS artist_name, al.title, \
     al.year, (al.album_art_path IS NOT NULL) AS has_cover, \
     (SELECT COUNT(*) FROM tracks t WHERE t.album_id = al.id) AS track_count \
     FROM albums al JOIN artists ar ON ar.id = al.artist_id";
