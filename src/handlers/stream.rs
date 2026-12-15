use crate::error::{AppError, AppResult};
use actix_files::NamedFile;
use actix_web::web;
use sqlx::PgPool;
use uuid::Uuid;

/// `GET /api/stream/{id}`: the audio file, with Range support (seeking).
/// Accepts an access token (header) or a media token (`?token=`).
pub async fn stream_track(
    pool: web::Data<PgPool>,
    track_id: web::Path<Uuid>,
) -> AppResult<NamedFile> {
    let track_id = track_id.into_inner();
    let file_path: String = sqlx::query_scalar("SELECT file_path FROM tracks WHERE id = $1")
        .bind(track_id)
        .fetch_optional(pool.get_ref())
        .await?
        .ok_or_else(|| AppError::NotFound("Track not found".to_string()))?;

    // Open without blocking the worker thread; NamedFile handles Range requests.
    match NamedFile::open_async(&file_path).await {
        Ok(named_file) => Ok(named_file.use_last_modified(true)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::warn!("Audio file missing for track {}: {}", track_id, file_path);
            Err(AppError::NotFound("Audio file not found".to_string()))
        }
        Err(e) => Err(e.into()),
    }
}
