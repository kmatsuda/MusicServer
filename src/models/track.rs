use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Track {
    pub id: Uuid,
    pub album_id: Uuid,
    pub title: String,
    pub track_number: Option<i32>,
    pub duration: Option<i32>, // duration in seconds
    pub file_path: String,
    pub file_format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackWithDetails {
    #[serde(flatten)]
    pub track: Track,
    pub album_title: String,
    pub artist_name: String,
    pub album_art_path: Option<String>,
}
