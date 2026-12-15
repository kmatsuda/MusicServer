use serde::Serialize;
use uuid::Uuid;

/// API representation of a track. The audio is served by
/// `GET /api/stream/{id}`; the server-side file path is never exposed.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TrackResponse {
    pub id: Uuid,
    pub album_id: Uuid,
    pub album_title: String,
    pub artist_id: Uuid,
    pub artist_name: String,
    pub title: String,
    pub track_number: Option<i32>,
    /// Duration in seconds.
    pub duration: Option<i32>,
    pub file_format: String,
    pub has_cover: bool,
}

/// Columns for [`TrackResponse`]; use with [`TRACK_JOINS`] and alias `t` for tracks.
pub const TRACK_COLUMNS: &str = "t.id, t.album_id, al.title AS album_title, al.artist_id, \
     ar.name AS artist_name, t.title, t.track_number, t.duration, t.file_format, \
     (al.album_art_path IS NOT NULL) AS has_cover";

pub const TRACK_JOINS: &str =
    "JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = al.artist_id";
