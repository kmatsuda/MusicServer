use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Database row (internal).
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Artist {
    pub id: Uuid,
    pub name: String,
    pub album_art_path: Option<String>,
}

/// API representation of an artist.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ArtistResponse {
    pub id: Uuid,
    pub name: String,
    pub album_count: i64,
}

pub const ARTIST_SELECT: &str = "SELECT ar.id, ar.name, \
     (SELECT COUNT(*) FROM albums al WHERE al.artist_id = ar.id) AS album_count \
     FROM artists ar";
