use crate::error::{AppError, AppResult};
use crate::services::{LibraryScanner, MetadataExtractor};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sqlx::PgPool;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc;

pub struct FileWatcherService {
    pool: PgPool,
    music_folder: String,
    cover_art_folder: String,
}

impl FileWatcherService {
    pub fn new(pool: PgPool, music_folder: String, cover_art_folder: String) -> Self {
        Self {
            pool,
            music_folder,
            cover_art_folder,
        }
    }

    pub async fn start(self) -> AppResult<()> {
        tracing::info!("Starting file watcher service for: {}", self.music_folder);

        // notify calls the handler on its own thread; forward events to the async
        // side through a tokio channel so the runtime thread is never blocked.
        let (tx, mut rx) = mpsc::unbounded_channel::<Event>();

        let mut watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| match res {
                Ok(event) => {
                    let _ = tx.send(event);
                }
                Err(e) => tracing::warn!("File watch error: {}", e),
            },
            Config::default().with_poll_interval(Duration::from_secs(2)),
        )
        .map_err(|e| AppError::InternalError(format!("Watcher error: {}", e)))?;

        watcher
            .watch(Path::new(&self.music_folder), RecursiveMode::Recursive)
            .map_err(|e| AppError::InternalError(format!("Failed to watch directory: {}", e)))?;

        tracing::info!("File watcher is now monitoring: {}", self.music_folder);

        // `watcher` must stay alive for as long as we receive events.
        while let Some(event) = rx.recv().await {
            if let Err(e) = self.handle_event(event).await {
                tracing::error!("Error handling file event: {}", e);
            }
        }

        tracing::warn!("File watcher channel closed; watcher stopped");
        drop(watcher);
        Ok(())
    }

    async fn handle_event(&self, event: Event) -> AppResult<()> {
        match event.kind {
            EventKind::Create(_) | EventKind::Modify(_) => {
                for path in event.paths {
                    self.handle_file_added_or_modified(&path).await?;
                }
            }
            EventKind::Remove(_) => {
                for path in event.paths {
                    self.handle_file_removed(&path).await?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    async fn handle_file_added_or_modified(&self, path: &Path) -> AppResult<()> {
        let is_file = tokio::fs::metadata(path)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false);
        if !is_file {
            return Ok(());
        }

        let extension = match path.extension().and_then(|s| s.to_str()) {
            Some(ext) => ext.to_lowercase(),
            None => return Ok(()),
        };

        if !MetadataExtractor::is_supported_format(&extension) {
            return Ok(());
        }

        tracing::info!("Processing new/modified file: {}", path.display());

        // Remove existing track if present (in case of modification), then
        // re-import just this file instead of rescanning the whole directory.
        let path_str = path.to_string_lossy().to_string();
        let _ = LibraryScanner::remove_track_by_path(&self.pool, &path_str).await;

        match LibraryScanner::process_audio_file(&self.pool, path, &self.cover_art_folder).await {
            Ok(_) => tracing::info!("Successfully processed: {}", path.display()),
            Err(e) => tracing::warn!("Failed to process {}: {}", path.display(), e),
        }

        Ok(())
    }

    async fn handle_file_removed(&self, path: &Path) -> AppResult<()> {
        let path_str = path.to_string_lossy().to_string();

        tracing::info!("Processing removed file: {}", path_str);

        LibraryScanner::remove_track_by_path(&self.pool, &path_str).await?;

        Ok(())
    }
}
