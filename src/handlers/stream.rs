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

    // Check if file exists
    let file_path = PathBuf::from(&track.file_path);
    if !file_path.exists() {
        return Err(AppError::NotFound(format!(
            "Audio file not found: {}",
            track.file_path
        )));
    }

    // NamedFile automatically handles Range requests
    let named_file = NamedFile::open(&file_path)?;

    Ok(named_file)
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/stream/{id}", web::get().to(stream_track));
}
