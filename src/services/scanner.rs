use crate::error::{AppError, AppResult};
use crate::models::{Album, Artist, Track};
use crate::services::metadata::{AlbumArt, MetadataExtractor};
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

pub struct LibraryScanner;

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
            match Self::process_audio_file(pool, &path, cover_art_folder).await {
                Ok(true) => {
                    result.tracks_added += 1;
                    tracing::debug!("Processed: {}", path.display());
                }
                Ok(false) => {}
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
            return Err(AppError::BadRequest(format!(
                "Directory does not exist: {}",
                dir_path.display()
            )));
        }

        if !dir_path.is_dir() {
            return Err(AppError::BadRequest(format!(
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

    /// Import a single audio file. Returns `Ok(true)` if a track was added and
    /// `Ok(false)` if it was already in the library.
    pub async fn process_audio_file(
        pool: &PgPool,
        file_path: &Path,
        cover_art_folder: &str,
    ) -> AppResult<bool> {
        let path_str = file_path.to_string_lossy().to_string();

        // Check if track already exists
        let existing: Option<Track> = sqlx::query_as("SELECT * FROM tracks WHERE file_path = $1")
            .bind(&path_str)
            .fetch_optional(pool)
            .await?;

        if existing.is_some() {
            tracing::debug!("Track already exists, skipping: {}", path_str);
            return Ok(false);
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

        // Get or create artist
        let artist_name = metadata
            .artist
            .clone()
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let artist = Self::get_or_create_artist(pool, &artist_name).await?;

        // Save album art if available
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

        // Get or create album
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

        // Create track
        let track_title = metadata
            .title
            .unwrap_or_else(|| "Unknown Track".to_string());

        sqlx::query(
            "INSERT INTO tracks (album_id, title, track_number, duration, file_path, file_format) 
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(album.id)
        .bind(&track_title)
        .bind(metadata.track_number.map(|n| n as i32))
        .bind(metadata.duration.map(|d| d as i32))
        .bind(&path_str)
        .bind(&metadata.format)
        .execute(pool)
        .await?;

        Ok(true)
    }

    async fn get_or_create_artist(pool: &PgPool, name: &str) -> AppResult<Artist> {
        // Try to find existing artist
        if let Some(artist) = sqlx::query_as::<_, Artist>("SELECT * FROM artists WHERE name = $1")
            .bind(name)
            .fetch_optional(pool)
            .await?
        {
            return Ok(artist);
        }

        // Create new artist
        let artist = sqlx::query_as::<_, Artist>(
            "INSERT INTO artists (name) VALUES ($1) RETURNING *",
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
        // Try to find existing album
        if let Some(album) = sqlx::query_as::<_, Album>(
            "SELECT * FROM albums WHERE artist_id = $1 AND title = $2",
        )
        .bind(artist_id)
        .bind(title)
        .fetch_optional(pool)
        .await?
        {
            return Ok(album);
        }

        // Create new album
        let album = sqlx::query_as::<_, Album>(
            "INSERT INTO albums (artist_id, title, year, album_art_path) 
             VALUES ($1, $2, $3, $4) RETURNING *",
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
}

#[derive(Debug, Default)]
pub struct ScanResult {
    pub tracks_added: usize,
    pub errors: usize,
}
