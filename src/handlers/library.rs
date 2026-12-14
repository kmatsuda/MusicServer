use crate::config::Settings;
use crate::error::AppResult;
use crate::services::LibraryScanner;
use actix_web::{web, HttpResponse};
use serde::Serialize;
use sqlx::PgPool;

#[derive(Serialize)]
struct ScanResponse {
    message: String,
    tracks_added: usize,
    errors: usize,
}

pub async fn scan_library(
    pool: web::Data<PgPool>,
    settings: web::Data<Settings>,
) -> AppResult<HttpResponse> {
    let music_folder = &settings.library.music_folder;
    let cover_art_folder = &settings.library.cover_art_folder;

    tracing::info!("Manual scan requested for: {}", music_folder);

    let result = LibraryScanner::scan_directory(&pool, music_folder, cover_art_folder).await?;

    Ok(HttpResponse::Ok().json(ScanResponse {
        message: "Scan completed".to_string(),
        tracks_added: result.tracks_added,
        errors: result.errors,
    }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(web::scope("/library").route("/scan", web::post().to(scan_library)));
}
