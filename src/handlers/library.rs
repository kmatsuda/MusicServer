use crate::config::Settings;
use crate::error::{AppError, AppResult};
use crate::services::LibraryScanner;
use actix_web::{web, HttpResponse};
use serde::Serialize;
use sqlx::PgPool;
use std::sync::atomic::{AtomicBool, Ordering};

/// Ensures only one manual scan runs at a time (per server process).
#[derive(Default)]
pub struct ScanLock(AtomicBool);

pub struct ScanGuard<'a>(&'a ScanLock);

impl ScanLock {
    pub fn try_acquire(&self) -> Option<ScanGuard<'_>> {
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| ScanGuard(self))
    }
}

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        (self.0).0.store(false, Ordering::Release);
    }
}

#[derive(Serialize)]
struct ScanResponse {
    message: String,
    tracks_added: usize,
    tracks_removed: usize,
    errors: usize,
}

pub async fn scan_library(
    pool: web::Data<PgPool>,
    settings: web::Data<Settings>,
    lock: web::Data<ScanLock>,
) -> AppResult<HttpResponse> {
    let Some(_guard) = lock.try_acquire() else {
        return Err(AppError::Conflict(
            "A library scan is already running".to_string(),
        ));
    };

    let music_folder = &settings.library.music_folder;
    let cover_art_folder = &settings.library.cover_art_folder;

    tracing::info!("Manual scan requested for: {}", music_folder);

    let result = LibraryScanner::scan_directory(&pool, music_folder, cover_art_folder).await?;

    Ok(HttpResponse::Ok().json(ScanResponse {
        message: "Scan completed".to_string(),
        tracks_added: result.tracks_added,
        tracks_removed: result.tracks_removed,
        errors: result.errors,
    }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(web::scope("/library").route("/scan", web::post().to(scan_library)));
}

#[cfg(test)]
mod tests {
    use super::ScanLock;

    #[test]
    fn scan_lock_is_exclusive_and_released_on_drop() {
        let lock = ScanLock::default();
        let guard = lock.try_acquire();
        assert!(guard.is_some());
        assert!(lock.try_acquire().is_none());
        drop(guard);
        assert!(lock.try_acquire().is_some());
    }
}
