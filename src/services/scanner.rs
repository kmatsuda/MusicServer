use crate::error::{AppError, AppResult};
use crate::models::{Album, Artist};
use crate::services::metadata::{AlbumArt, MetadataExtractor};
use sqlx::PgPool;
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

impl LibraryScanner {
    pub async fn scan_directory<P: AsRef<Path>>(
        pool: &PgPool,
        directory: P,
        cover_art_folder: &str,
    ) -> AppResult<ScanResult> {
        let dir_path = directory.as_ref().to_path_buf();

        tracing::info!("Starting library scan: {}", dir_path.display());

        // Walking the tree is blocking filesystem I/O: keep it off the async threads.
        let files = tokio::task::spawn_blocking(move || Self::collect_audio_files(&dir_path))
            .await
            .map_err(join_error)??;

        let mut result = ScanResult::default();

        for path in files {
            match Self::process_audio_file(pool, &path, cover_art_folder, ImportMode::SkipExisting)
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

        tracing::info!(
            "Scan completed: {} tracks added, {} errors",
            result.tracks_added,
            result.errors
        );

        Ok(result)
    }

    /// Blocking: recursively list supported audio files under `dir_path`.
    fn collect_audio_files(dir_path: &Path) -> AppResult<Vec<PathBuf>> {
        if !dir_path.exists() {
            // Server misconfiguration, not a client error: InternalError keeps the
            // path out of the HTTP response (it is logged instead).
            return Err(AppError::InternalError(format!(
                "Directory does not exist: {}",
                dir_path.display()
            )));
        }

        if !dir_path.is_dir() {
            return Err(AppError::InternalError(format!(
                "Path is not a directory: {}",
                dir_path.display()
            )));
        }

        Ok(WalkDir::new(dir_path)
            .follow_links(true)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| entry.into_path())
            .filter(|path| {
                path.extension()
                    .and_then(|s| s.to_str())
                    .map(MetadataExtractor::is_supported_format)
                    .unwrap_or(false)
            })
            .collect())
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
        let (metadata, album_art) = tokio::task::spawn_blocking(move || {
            let metadata = MetadataExtractor::extract_metadata(&owned_path)?;
            let album_art = MetadataExtractor::extract_album_art(&owned_path)
                .ok()
                .flatten();
            Ok::<_, AppError>((metadata, album_art))
        })
        .await
        .map_err(join_error)??;

        let artist_name = metadata
            .artist
            .clone()
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let artist = Self::get_or_create_artist(pool, &artist_name).await?;

        let album_art_path = match album_art {
            Some(art) => Self::save_album_art(
                &art,
                cover_art_folder,
                &artist_name,
                metadata.album.as_deref(),
            )
            .await
            .map_err(|e| tracing::warn!("Failed to save album art for {}: {}", path_str, e))
            .ok(),
            None => None,
        };

        let album_title = metadata
            .album
            .clone()
            .unwrap_or_else(|| "Unknown Album".to_string());
        let album = Self::get_or_create_album(
            pool,
            &artist.id,
            &album_title,
            metadata.year,
            album_art_path.as_deref(),
        )
        .await?;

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
        album_art_path: Option<&str>,
    ) -> AppResult<Album> {
        // Atomic get-or-create; fills in year / art if the existing row lacks them.
        let album = sqlx::query_as::<_, Album>(
            "INSERT INTO albums (artist_id, title, year, album_art_path)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (artist_id, title) DO UPDATE SET
                 year = COALESCE(albums.year, EXCLUDED.year),
                 album_art_path = COALESCE(albums.album_art_path, EXCLUDED.album_art_path)
             RETURNING *",
        )
        .bind(artist_id)
        .bind(title)
        .bind(year)
        .bind(album_art_path)
        .fetch_one(pool)
        .await?;

        Ok(album)
    }

    async fn save_album_art(
        art: &AlbumArt,
        cover_art_folder: &str,
        artist_name: &str,
        album_name: Option<&str>,
    ) -> AppResult<String> {
        tokio::fs::create_dir_all(cover_art_folder).await?;

        let sanitized_artist = artist_name.replace(['/', '\\'], "_");
        let sanitized_album = album_name.unwrap_or("Unknown").replace(['/', '\\'], "_");

        let extension = if art.mime_type.contains("png") {
            "png"
        } else {
            "jpg"
        };

        let filename = format!("{}_{}.{}", sanitized_artist, sanitized_album, extension);
        let cover_path = PathBuf::from(cover_art_folder).join(&filename);

        tokio::fs::write(&cover_path, &art.data).await?;

        tracing::debug!("Saved album art: {}", cover_path.display());

        Ok(cover_path.to_string_lossy().to_string())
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
        let mut prefix = dir_path.to_string_lossy().to_string();
        if !prefix.ends_with(std::path::MAIN_SEPARATOR) {
            prefix.push(std::path::MAIN_SEPARATOR);
        }

        let removed = sqlx::query("DELETE FROM tracks WHERE left(file_path, length($1)) = $1")
            .bind(&prefix)
            .execute(pool)
            .await?
            .rows_affected();

        if removed > 0 {
            tracing::info!("Removed {} tracks under: {}", removed, dir_path.display());
        }

        Ok(removed)
    }
}

#[derive(Debug, Default)]
pub struct ScanResult {
    pub tracks_added: usize,
    pub errors: usize,
}
