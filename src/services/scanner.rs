use crate::error::{AppError, AppResult};
use crate::models::{Album, Artist, Track};
use crate::services::metadata::{MetadataExtractor, TrackMetadata};
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

pub struct LibraryScanner;

impl LibraryScanner {
    pub async fn scan_directory<P: AsRef<Path>>(
        pool: &PgPool,
        directory: P,
        cover_art_folder: &str,
    ) -> AppResult<ScanResult> {
        let dir_path = directory.as_ref();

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

        let mut result = ScanResult::default();

        tracing::info!("Starting library scan: {}", dir_path.display());

        // Walk through directory
        for entry in WalkDir::new(dir_path)
            .follow_links(true)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();

            // Check if it's a supported audio file
            if !path.is_file() {
                continue;
            }

            let extension = match path.extension().and_then(|s| s.to_str()) {
                Some(ext) => ext.to_lowercase(),
                None => continue,
            };

            if !MetadataExtractor::is_supported_format(&extension) {
                continue;
            }

            // Process the audio file
            match Self::process_audio_file(pool, path, cover_art_folder).await {
                Ok(_) => {
                    result.tracks_added += 1;
                    tracing::debug!("Processed: {}", path.display());
                }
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

    async fn process_audio_file(
        pool: &PgPool,
        file_path: &Path,
        cover_art_folder: &str,
    ) -> AppResult<()> {
        let path_str = file_path.to_string_lossy().to_string();

        // Check if track already exists
        let existing: Option<Track> = sqlx::query_as("SELECT * FROM tracks WHERE file_path = $1")
            .bind(&path_str)
            .fetch_optional(pool)
            .await?;

        if existing.is_some() {
            tracing::debug!("Track already exists, skipping: {}", path_str);
            return Ok(());
        }

        // Extract metadata
        let metadata = MetadataExtractor::extract_metadata(file_path)?;

        // Get or create artist
        let artist_name = metadata
            .artist
            .clone()
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let artist = Self::get_or_create_artist(pool, &artist_name).await?;

        // Extract and save album art if available
        let album_art_path = Self::extract_and_save_album_art(
            file_path,
            cover_art_folder,
            &artist_name,
            metadata.album.as_deref(),
        )
        .await
        .ok();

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
        .bind(&album.id)
        .bind(&track_title)
        .bind(metadata.track_number.map(|n| n as i32))
        .bind(metadata.duration.map(|d| d as i32))
        .bind(&path_str)
        .bind(&metadata.format)
        .execute(pool)
        .await?;

        Ok(())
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

    async fn extract_and_save_album_art(
        file_path: &Path,
        cover_art_folder: &str,
        artist_name: &str,
        album_name: Option<&str>,
    ) -> AppResult<String> {
        let album_art = MetadataExtractor::extract_album_art(file_path)?;

        if let Some(art) = album_art {
            // Create cover art directory if it doesn't exist
            tokio::fs::create_dir_all(cover_art_folder).await?;

            // Generate filename
            let sanitized_artist = artist_name.replace("/", "_").replace("\\", "_");
            let sanitized_album = album_name
                .unwrap_or("Unknown")
                .replace("/", "_")
                .replace("\\", "_");

            let extension = if art.mime_type.contains("png") {
                "png"
            } else {
                "jpg"
            };

            let filename = format!("{}_{}.{}", sanitized_artist, sanitized_album, extension);
            let cover_path = PathBuf::from(cover_art_folder).join(&filename);

            // Save the image file
            tokio::fs::write(&cover_path, &art.data).await?;

            tracing::debug!("Saved album art: {}", cover_path.display());

            Ok(cover_path.to_string_lossy().to_string())
        } else {
            Err(AppError::MetadataError(
                "No album art found".to_string(),
            ))
        }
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
