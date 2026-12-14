use crate::error::AppResult;
use crate::services::{LibraryScanner, MetadataExtractor};
use notify::{watcher, DebouncedEvent, RecursiveMode, Watcher};
use sqlx::PgPool;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;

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

        let (tx, rx) = channel();

        // Create a watcher with 2 second debounce
        let mut watcher = watcher(tx, Duration::from_secs(2))
            .map_err(|e| crate::error::AppError::InternalError(format!("Watcher error: {}", e)))?;

        // Watch the music folder recursively
        watcher
            .watch(&self.music_folder, RecursiveMode::Recursive)
            .map_err(|e| {
                crate::error::AppError::InternalError(format!("Failed to watch directory: {}", e))
            })?;

        tracing::info!("File watcher is now monitoring: {}", self.music_folder);

        // Process events
        loop {
            match rx.recv() {
                Ok(event) => {
                    if let Err(e) = self.handle_event(event).await {
                        tracing::error!("Error handling file event: {}", e);
                    }
                }
                Err(e) => {
                    tracing::error!("Watch error: {}", e);
                    break;
                }
            }
        }

        Ok(())
    }

    async fn handle_event(&self, event: DebouncedEvent) -> AppResult<()> {
        match event {
            DebouncedEvent::Create(path) | DebouncedEvent::Write(path) => {
                self.handle_file_added_or_modified(&path).await?;
            }
            DebouncedEvent::Remove(path) => {
                self.handle_file_removed(&path).await?;
            }
            DebouncedEvent::Rename(old_path, new_path) => {
                self.handle_file_removed(&old_path).await?;
                self.handle_file_added_or_modified(&new_path).await?;
            }
            _ => {
                // Ignore other events
            }
        }

        Ok(())
    }

    async fn handle_file_added_or_modified(&self, path: &Path) -> AppResult<()> {
        // Check if it's a supported audio file
        if !path.is_file() {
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

        // Remove existing track if present (in case of modification)
        let path_str = path.to_string_lossy().to_string();
        let _ = LibraryScanner::remove_track_by_path(&self.pool, &path_str).await;

        // Re-scan the single file
        match LibraryScanner::scan_directory(&self.pool, path.parent().unwrap(), &self.cover_art_folder).await {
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
