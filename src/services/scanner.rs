use crate::error::{AppError, AppResult};
use crate::models::{Album, Artist};
use crate::services::covers;
use crate::services::metadata::{AlbumArt, MetadataExtractor};
use sqlx::PgPool;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

pub struct LibraryScanner;

/// How `process_audio_file` treats a file that is already in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// Leave known files untouched (full library scans).
    SkipExisting,
    /// Re-read tags and update the existing row in place, keeping its id
    /// (file watcher: the file was modified).
    Refresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOutcome {
    Added,
    Updated,
    Skipped,
}

fn join_error(e: tokio::task::JoinError) -> AppError {
    AppError::InternalError(format!("Background task failed: {}", e))
}

struct CollectedFiles {
    /// Canonical path of the scanned directory.
    root: PathBuf,
    files: Vec<PathBuf>,
    /// Some entries could not be read; the file list may be incomplete.
    had_errors: bool,
}

/// `dir` as a string ending in a path separator, for prefix matching.
fn dir_prefix(dir: &Path) -> String {
    let mut prefix = dir.to_string_lossy().to_string();
    if !prefix.ends_with(std::path::MAIN_SEPARATOR) {
        prefix.push(std::path::MAIN_SEPARATOR);
    }
    prefix
}

impl LibraryScanner {
    /// Import new audio files under `directory`, remove tracks whose files no
    /// longer exist there, and drop albums / artists left without tracks.
    pub async fn scan_directory<P: AsRef<Path>>(
        pool: &PgPool,
        directory: P,
        cover_art_folder: &str,
    ) -> AppResult<ScanResult> {
        let dir_path = directory.as_ref().to_path_buf();

        tracing::info!("Starting library scan: {}", dir_path.display());

        // Walking the tree is blocking filesystem I/O: keep it off the async threads.
        let collected = tokio::task::spawn_blocking(move || Self::collect_audio_files(&dir_path))
            .await
            .map_err(join_error)??;

        let mut result = ScanResult::default();

        for path in &collected.files {
            match Self::process_audio_file(pool, path, cover_art_folder, ImportMode::SkipExisting)
                .await
            {
                Ok(ImportOutcome::Added) => {
                    result.tracks_added += 1;
                    tracing::debug!("Added: {}", path.display());
                }
                Ok(_) => {}
                Err(e) => {
                    result.errors += 1;
                    tracing::warn!("Failed to process {}: {}", path.display(), e);
                }
            }
        }

        if collected.had_errors {
            // An unreadable subdirectory would look like deleted files: don't prune.
            tracing::warn!(
                "Some entries under {} could not be read; not removing missing tracks",
                collected.root.display()
            );
        } else {
            let found: HashSet<String> = collected
                .files
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            result.tracks_removed =
                Self::remove_missing_tracks(pool, &collected.root, &found).await?;
        }

        Self::cleanup_orphans(pool, cover_art_folder).await?;

        tracing::info!(
            "Scan completed: {} tracks added, {} removed, {} errors",
            result.tracks_added,
            result.tracks_removed,
            result.errors
        );

        Ok(result)
    }

    /// Blocking: recursively list supported audio files under `dir_path`.
    fn collect_audio_files(dir_path: &Path) -> AppResult<CollectedFiles> {
        // Server misconfiguration, not a client error: InternalError keeps the
        // path out of the HTTP response (it is logged instead).
        let root = std::fs::canonicalize(dir_path).map_err(|e| {
            AppError::InternalError(format!("Cannot open {}: {}", dir_path.display(), e))
        })?;
        if !root.is_dir() {
            return Err(AppError::InternalError(format!(
                "Path is not a directory: {}",
                root.display()
            )));
        }

        let mut files = Vec::new();
        let mut had_errors = false;
        // Skip hidden entries: macOS AppleDouble files ("._song.mp3" on exFAT/FAT
        // volumes), .Trashes, .Spotlight-V100, ... (never descends into them).
        let walker = WalkDir::new(&root)
            .follow_links(true)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !is_hidden(e.path()));
        for entry in walker {
            match entry {
                Ok(entry) => {
                    if entry.file_type().is_file() && is_audio_file(entry.path()) {
                        files.push(entry.into_path());
                    }
                }
                Err(e) => {
                    had_errors = true;
                    tracing::warn!("Cannot read library entry: {}", e);
                }
            }
        }

        Ok(CollectedFiles {
            root,
            files,
            had_errors,
        })
    }

    async fn remove_missing_tracks(
        pool: &PgPool,
        root: &Path,
        found: &HashSet<String>,
    ) -> AppResult<usize> {
        let known: Vec<String> = sqlx::query_scalar(
            "SELECT file_path FROM tracks WHERE left(file_path, length($1)) = $1",
        )
        .bind(dir_prefix(root))
        .fetch_all(pool)
        .await?;

        let missing: Vec<String> = known.into_iter().filter(|p| !found.contains(p)).collect();
        if missing.is_empty() {
            return Ok(0);
        }

        let removed = sqlx::query("DELETE FROM tracks WHERE file_path = ANY($1)")
            .bind(&missing)
            .execute(pool)
            .await?
            .rows_affected();
        tracing::info!("Removed {} tracks whose files no longer exist", removed);
        Ok(removed as usize)
    }

    /// Import a single audio file. Existing tracks are matched by `file_path`
    /// and updated in place, so a track keeps its id across modifications.
    pub async fn process_audio_file(
        pool: &PgPool,
        file_path: &Path,
        cover_art_folder: &str,
        mode: ImportMode,
    ) -> AppResult<ImportOutcome> {
        let path_str = file_path.to_string_lossy().to_string();

        if mode == ImportMode::SkipExisting {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tracks WHERE file_path = $1)")
                    .bind(&path_str)
                    .fetch_one(pool)
                    .await?;
            if exists {
                tracing::debug!("Track already exists, skipping: {}", path_str);
                return Ok(ImportOutcome::Skipped);
            }
        }

        // Tag parsing reads the file synchronously: run it on the blocking pool.
        let owned_path = file_path.to_path_buf();
        let (metadata, album_art) =
            tokio::task::spawn_blocking(move || MetadataExtractor::read(&owned_path))
                .await
                .map_err(join_error)??;

        let artist_name = metadata
            .artist
            .clone()
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let artist = Self::get_or_create_artist(pool, &artist_name).await?;

        let album_title = metadata
            .album
            .clone()
            .unwrap_or_else(|| "Unknown Album".to_string());
        let album =
            Self::get_or_create_album(pool, &artist.id, &album_title, metadata.year).await?;

        // Save the cover once per album, named by album id (no name collisions).
        if album.album_art_path.is_none() {
            if let Some(art) = album_art {
                match Self::save_album_art(&art, cover_art_folder, album.id).await {
                    Ok(cover_path) => {
                        sqlx::query(
                            "UPDATE albums SET album_art_path = $2 \
                             WHERE id = $1 AND album_art_path IS NULL",
                        )
                        .bind(album.id)
                        .bind(&cover_path)
                        .execute(pool)
                        .await?;
                    }
                    Err(e) => tracing::warn!("Failed to save album art for {}: {}", path_str, e),
                }
            }
        }

        let track_title = metadata
            .title
            .unwrap_or_else(|| "Unknown Track".to_string());

        // Upsert keyed on file_path. `xmax = 0` is true only for a freshly inserted row.
        let inserted: bool = sqlx::query_scalar(
            "INSERT INTO tracks (album_id, title, track_number, duration, file_path, file_format)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (file_path) DO UPDATE SET
                 album_id = EXCLUDED.album_id,
                 title = EXCLUDED.title,
                 track_number = EXCLUDED.track_number,
                 duration = EXCLUDED.duration,
                 file_format = EXCLUDED.file_format
             RETURNING (xmax = 0)",
        )
        .bind(album.id)
        .bind(&track_title)
        .bind(metadata.track_number.map(|n| n as i32))
        .bind(metadata.duration.map(|d| d as i32))
        .bind(&path_str)
        .bind(&metadata.format)
        .fetch_one(pool)
        .await?;

        Ok(if inserted {
            ImportOutcome::Added
        } else {
            ImportOutcome::Updated
        })
    }

    async fn get_or_create_artist(pool: &PgPool, name: &str) -> AppResult<Artist> {
        // Atomic get-or-create; the no-op update makes RETURNING yield the existing row.
        let artist = sqlx::query_as::<_, Artist>(
            "INSERT INTO artists (name) VALUES ($1)
             ON CONFLICT (name) DO UPDATE SET name = EXCLUDED.name
             RETURNING *",
        )
        .bind(name)
        .fetch_one(pool)
        .await?;

        Ok(artist)
    }

    async fn get_or_create_album(
        pool: &PgPool,
        artist_id: &Uuid,
        title: &str,
        year: Option<i32>,
    ) -> AppResult<Album> {
        // Atomic get-or-create; fills in the year if the existing row lacks it.
        let album = sqlx::query_as::<_, Album>(
            "INSERT INTO albums (artist_id, title, year)
             VALUES ($1, $2, $3)
             ON CONFLICT (artist_id, title) DO UPDATE SET
                 year = COALESCE(albums.year, EXCLUDED.year)
             RETURNING *",
        )
        .bind(artist_id)
        .bind(title)
        .bind(year)
        .fetch_one(pool)
        .await?;

        Ok(album)
    }

    async fn save_album_art(
        art: &AlbumArt,
        cover_art_folder: &str,
        album_id: Uuid,
    ) -> AppResult<String> {
        tokio::fs::create_dir_all(cover_art_folder).await?;

        let extension = if art.mime_type.contains("png") {
            "png"
        } else if art.mime_type.contains("webp") {
            "webp"
        } else {
            "jpg"
        };

        let cover_path =
            PathBuf::from(cover_art_folder).join(format!("{}.{}", album_id, extension));
        tokio::fs::write(&cover_path, &art.data).await?;

        tracing::debug!("Saved album art: {}", cover_path.display());

        Ok(cover_path.to_string_lossy().to_string())
    }

    /// Delete albums that no longer have tracks (and their cover files), then
    /// artists that no longer have albums.
    pub async fn cleanup_orphans(pool: &PgPool, cover_art_folder: &str) -> AppResult<()> {
        let art_paths: Vec<Option<String>> = sqlx::query_scalar(
            "DELETE FROM albums al
             WHERE NOT EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = al.id)
             RETURNING al.album_art_path",
        )
        .fetch_all(pool)
        .await?;
        let removed_albums = art_paths.len();

        for stored in art_paths.into_iter().flatten() {
            // Older covers were named by artist/album and could be shared.
            let still_used: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM albums WHERE album_art_path = $1)")
                    .bind(&stored)
                    .fetch_one(pool)
                    .await?;
            if still_used {
                continue;
            }
            let folder = cover_art_folder.to_string();
            let resolved =
                tokio::task::spawn_blocking(move || covers::resolve_cover_path(&folder, &stored))
                    .await
                    .map_err(join_error)?;
            if let Some(path) = resolved {
                if let Err(e) = tokio::fs::remove_file(&path).await {
                    tracing::debug!("Could not remove cover {}: {}", path.display(), e);
                }
            }
        }

        let removed_artists = sqlx::query(
            "DELETE FROM artists ar
             WHERE NOT EXISTS (SELECT 1 FROM albums al WHERE al.artist_id = ar.id)",
        )
        .execute(pool)
        .await?
        .rows_affected();

        if removed_albums > 0 || removed_artists > 0 {
            tracing::info!(
                "Removed {} empty albums and {} empty artists",
                removed_albums,
                removed_artists
            );
        }
        Ok(())
    }

    pub async fn remove_track_by_path(pool: &PgPool, file_path: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM tracks WHERE file_path = $1")
            .bind(file_path)
            .execute(pool)
            .await?;

        tracing::info!("Removed track: {}", file_path);

        Ok(())
    }

    /// Remove every track whose file lives under `dir_path` (a deleted directory).
    pub async fn remove_tracks_under_dir(pool: &PgPool, dir_path: &Path) -> AppResult<u64> {
        let removed = sqlx::query("DELETE FROM tracks WHERE left(file_path, length($1)) = $1")
            .bind(dir_prefix(dir_path))
            .execute(pool)
            .await?
            .rows_affected();

        if removed > 0 {
            tracing::info!("Removed {} tracks under: {}", removed, dir_path.display());
        }

        Ok(removed)
    }
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.starts_with('.'))
        .unwrap_or(false)
}

/// A supported, non-hidden audio file name (the watcher uses this too).
pub fn is_audio_file(path: &Path) -> bool {
    !is_hidden(path)
        && path
            .extension()
            .and_then(|s| s.to_str())
            .map(MetadataExtractor::is_supported_format)
            .unwrap_or(false)
}

#[derive(Debug, Default)]
pub struct ScanResult {
    pub tracks_added: usize,
    pub tracks_removed: usize,
    pub errors: usize,
}

#[cfg(test)]
mod tests {
    use super::is_audio_file;
    use std::path::Path;

    #[test]
    fn audio_file_filter() {
        assert!(is_audio_file(Path::new("/m/a/song.MP3")));
        assert!(is_audio_file(Path::new("/m/a/song.flac")));
        assert!(!is_audio_file(Path::new("/m/a/._song.mp3")), "AppleDouble");
        assert!(!is_audio_file(Path::new("/m/a/.hidden.wav")));
        assert!(!is_audio_file(Path::new("/m/a/notes.txt")));
        assert!(!is_audio_file(Path::new("/m/a/noext")));
    }
}
