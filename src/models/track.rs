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
