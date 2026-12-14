use crate::error::{AppError, AppResult};
use lofty::prelude::*;
use lofty::probe::Probe;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct TrackMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track_number: Option<u32>,
    pub year: Option<i32>,
    pub duration: Option<u32>, // Duration in seconds
    pub format: String,
}

#[derive(Debug)]
pub struct AlbumArt {
    pub data: Vec<u8>,
    pub mime_type: String,
}

pub struct MetadataExtractor;

impl MetadataExtractor {
    pub fn extract_metadata<P: AsRef<Path>>(file_path: P) -> AppResult<TrackMetadata> {
        let path = file_path.as_ref();

        // Determine format from extension
        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("unknown")
            .to_lowercase();

        // Check if format is supported
        if !Self::is_supported_format(&format) {
            return Err(AppError::MetadataError(format!(
                "Unsupported format: {}",
                format
            )));
        }

        // Read the tagged file
        let tagged_file = Probe::open(path)
            .map_err(|e| AppError::MetadataError(format!("Failed to open file: {}", e)))?
            .read()
            .map_err(|e| AppError::MetadataError(format!("Failed to read metadata: {}", e)))?;

        // Get the primary tag
        let tag = tagged_file.primary_tag().or_else(|| tagged_file.first_tag());

        let mut metadata = TrackMetadata {
            title: None,
            artist: None,
            album: None,
            track_number: None,
            year: None,
            duration: None,
            format: format.clone(),
        };

        if let Some(tag) = tag {
            metadata.title = tag.title().map(|s| s.to_string());
            metadata.artist = tag.artist().map(|s| s.to_string());
            metadata.album = tag.album().map(|s| s.to_string());
            metadata.track_number = tag.track().map(|n| n as u32);
            metadata.year = tag.year().map(|y| y as i32);
        }

        // Get duration from audio properties
        let properties = tagged_file.properties();
        metadata.duration = Some(properties.duration().as_secs() as u32);

        // If no metadata found, use filename as title
        if metadata.title.is_none() {
            metadata.title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string());
        }

        Ok(metadata)
    }

    pub fn extract_album_art<P: AsRef<Path>>(file_path: P) -> AppResult<Option<AlbumArt>> {
        let tagged_file = Probe::open(file_path.as_ref())
            .map_err(|e| AppError::MetadataError(format!("Failed to open file: {}", e)))?
            .read()
            .map_err(|e| AppError::MetadataError(format!("Failed to read metadata: {}", e)))?;

        let tag = match tagged_file.primary_tag().or_else(|| tagged_file.first_tag()) {
            Some(t) => t,
            None => return Ok(None),
        };

        // Get the first picture
        let pictures = tag.pictures();
        if let Some(picture) = pictures.first() {
            Ok(Some(AlbumArt {
                data: picture.data().to_vec(),
                mime_type: picture.mime_type().map(|m| m.to_string()).unwrap_or_else(|| "image/jpeg".to_string()),
            }))
        } else {
            Ok(None)
        }
    }

    pub fn is_supported_format(format: &str) -> bool {
        matches!(
            format.to_lowercase().as_str(),
            "mp3" | "flac" | "aac" | "ogg" | "m4a" | "opus" | "wav"
        )
    }

    pub fn get_supported_extensions() -> Vec<&'static str> {
        vec!["mp3", "flac", "aac", "ogg", "m4a", "opus", "wav"]
    }
}
