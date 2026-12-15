use crate::error::{AppError, AppResult};
use crate::services::scanner::{is_audio_file, ImportMode, ImportOutcome};
use crate::services::LibraryScanner;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sqlx::PgPool;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// A path is processed once no new event has arrived for it for this long.
/// Copying a file emits a burst of create/modify events; this collapses the
/// burst into one import and avoids reading a half-written file.
const DEBOUNCE: Duration = Duration::from_secs(2);
const FLUSH_INTERVAL: Duration = Duration::from_millis(500);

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

        // Watch the canonical path so event paths match what the scanner stores.
        let root = std::fs::canonicalize(&self.music_folder).map_err(|e| {
            AppError::InternalError(format!("Cannot open {}: {}", self.music_folder, e))
        })?;
        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|e| AppError::InternalError(format!("Failed to watch directory: {}", e)))?;

        tracing::info!("File watcher is now monitoring: {}", self.music_folder);

        // path -> time of the most recent event for it
        let mut pending: HashMap<PathBuf, Instant> = HashMap::new();
        let mut ticker = tokio::time::interval(FLUSH_INTERVAL);

        // `watcher` must stay alive for as long as we receive events.
        loop {
            tokio::select! {
                maybe_event = rx.recv() => {
                    let Some(event) = maybe_event else { break };
                    if matches!(
                        event.kind,
                        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                    ) {
                        let now = Instant::now();
                        for path in event.paths {
                            pending.insert(path, now);
                        }
                    }
                }
                _ = ticker.tick() => {
                    let now = Instant::now();
                    let ready: Vec<PathBuf> = pending
                        .iter()
                        .filter(|(_, last)| now.duration_since(**last) >= DEBOUNCE)
                        .map(|(path, _)| path.clone())
                        .collect();
                    if ready.is_empty() {
                        continue;
                    }
                    for path in ready {
                        pending.remove(&path);
                        if let Err(e) = self.sync_path(&path).await {
                            tracing::error!("Error handling change to {}: {}", path.display(), e);
                        }
                    }
                    // Removals and re-tagging can leave albums / artists empty.
                    if let Err(e) =
                        LibraryScanner::cleanup_orphans(&self.pool, &self.cover_art_folder).await
                    {
                        tracing::error!("Error cleaning up empty albums/artists: {}", e);
                    }
                }
            }
        }

        tracing::warn!("File watcher channel closed; watcher stopped");
        drop(watcher);
        Ok(())
    }

    /// Bring the library in line with the current state of `path` on disk.
    /// Deciding from the filesystem (rather than the event kind) handles renames,
    /// atomic saves and create-then-delete sequences uniformly.
    async fn sync_path(&self, path: &Path) -> AppResult<()> {
        match tokio::fs::metadata(path).await {
            Ok(meta) if meta.is_file() => self.sync_file(path).await,
            Ok(meta) if meta.is_dir() => {
                // A directory appeared (e.g. an album folder was copied or moved in).
                // Import anything not yet known; already-known files are skipped.
                let result =
                    LibraryScanner::scan_directory(&self.pool, path, &self.cover_art_folder)
                        .await?;
                tracing::info!(
                    "Scanned directory {}: {} tracks added, {} removed, {} errors",
                    path.display(),
                    result.tracks_added,
                    result.tracks_removed,
                    result.errors
                );
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if is_audio_file(path) {
                    LibraryScanner::remove_track_by_path(&self.pool, &path.to_string_lossy()).await
                } else {
                    // Could have been a directory: drop anything that lived under it.
                    LibraryScanner::remove_tracks_under_dir(&self.pool, path)
                        .await
                        .map(|_| ())
                }
            }
            Err(e) => Err(e.into()),
        }
    }

    async fn sync_file(&self, path: &Path) -> AppResult<()> {
        if !is_audio_file(path) {
            return Ok(());
        }

        // Refresh updates the existing row in place, so the track id is stable.
        match LibraryScanner::process_audio_file(
            &self.pool,
            path,
            &self.cover_art_folder,
            ImportMode::Refresh,
        )
        .await
        {
            Ok(ImportOutcome::Added) => tracing::info!("Added: {}", path.display()),
            Ok(ImportOutcome::Updated) => tracing::info!("Updated: {}", path.display()),
            Ok(ImportOutcome::Skipped) => {}
            Err(e) => tracing::warn!("Failed to process {}: {}", path.display(), e),
        }

        Ok(())
    }
}
