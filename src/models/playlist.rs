use crate::models::track::TrackResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PlaylistSummary {
    pub id: Uuid,
    pub name: String,
    pub track_count: i64,
    /// Sum of track durations in seconds.
    pub total_duration: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PlaylistTrackResponse {
    pub position: i32,
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub track: TrackResponse,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistDetail {
    #[serde(flatten)]
    pub playlist: PlaylistSummary,
    pub tracks: Vec<PlaylistTrackResponse>,
}

#[derive(Debug, Deserialize)]
pub struct PlaylistNameRequest {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct AddTrackRequest {
    pub track_id: Uuid,
}

/// New order of the playlist: every track currently in it, each exactly once.
#[derive(Debug, Deserialize)]
pub struct ReorderTracksRequest {
    pub track_ids: Vec<Uuid>,
}
