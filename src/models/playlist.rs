// Playlist API is not implemented yet (PROGRESS.md Task 10); these types
// match the playlists / playlist_tracks tables and are kept for that work.
#![allow(dead_code)]

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Playlist {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PlaylistTrack {
    pub playlist_id: Uuid,
    pub track_id: Uuid,
    pub position: i32,
}

#[derive(Debug, Deserialize)]
pub struct CreatePlaylistRequest {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct AddTrackRequest {
    pub track_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct ReorderTracksRequest {
    pub track_positions: Vec<TrackPosition>,
}

#[derive(Debug, Deserialize)]
pub struct TrackPosition {
    pub track_id: Uuid,
    pub position: i32,
}
