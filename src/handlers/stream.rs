use crate::error::{AppError, AppResult};
use crate::models::Track;
use actix_files::NamedFile;
use actix_web::{web, HttpRequest, HttpResponse};
use sqlx::PgPool;
use std::path::PathBuf;
use uuid::Uuid;

pub async fn stream_track(
    pool: web::Data<PgPool>,
    track_id: web::Path<Uuid>,
    req: HttpRequest,
) -> AppResult<NamedFile> {
    // Get track from database
    let track = sqlx::query_as::<_, Track>("SELECT * FROM tracks WHERE id = $1")
        .bind(track_id.into_inner())
        .fetch_optional(pool.get_ref())
        .await?
        .ok_or_else(|| AppError::NotFound("Track not found".to_string()))?;

    // Open without blocking the worker thread; NamedFile handles Range requests.
    let file_path = PathBuf::from(&track.file_path);
    match NamedFile::open_async(&file_path).await {
        Ok(named_file) => Ok(named_file),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::warn!("Audio file missing for track {}: {}", track.id, track.file_path);
            Err(AppError::NotFound("Audio file not found".to_string()))
        }
        Err(e) => Err(e.into()),
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/stream/{id}", web::get().to(stream_track));
}
