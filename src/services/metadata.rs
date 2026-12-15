use crate::error::{AppError, AppResult};
use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::TaggedFile;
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
    /// File extensions (lowercase) the scanner imports.
    pub const SUPPORTED_EXTENSIONS: &'static [&'static str] =
        &["mp3", "flac", "aac", "ogg", "m4a", "opus", "wav"];

    pub fn is_supported_format(format: &str) -> bool {
        Self::SUPPORTED_EXTENSIONS.contains(&format.to_lowercase().as_str())
    }

    /// Blocking. Read tags, audio properties and the first embedded picture in
    /// one pass. Files whose tags are malformed are still imported: tag parsing
    /// is relaxed, and if it still fails only the audio properties are read
    /// (the title then falls back to the file name).
    pub fn read<P: AsRef<Path>>(file_path: P) -> AppResult<(TrackMetadata, Option<AlbumArt>)> {
        let path = file_path.as_ref();

        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("unknown")
            .to_lowercase();
        if !Self::is_supported_format(&format) {
            return Err(AppError::MetadataError(format!(
                "Unsupported format: {}",
                format
            )));
        }

        let tagged_file =
            match Self::probe(path, ParseOptions::new().parsing_mode(ParsingMode::Relaxed)) {
                Ok(file) => file,
                Err(tag_err) => {
                    let file =
                        Self::probe(path, ParseOptions::new().read_tags(false)).map_err(|e| {
                            AppError::MetadataError(format!("Failed to read audio file: {}", e))
                        })?;
                    tracing::warn!(
                        "Ignoring unreadable tags in {}: {}",
                        path.display(),
                        tag_err
                    );
                    file
                }
            };

        let mut metadata = TrackMetadata {
            title: None,
            artist: None,
            album: None,
            track_number: None,
            year: None,
            duration: Some(tagged_file.properties().duration().as_secs() as u32),
            format,
        };
        let mut album_art = None;

        if let Some(tag) = tagged_file
            .primary_tag()
            .or_else(|| tagged_file.first_tag())
        {
            let non_empty = |s: Option<std::borrow::Cow<'_, str>>| {
                s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
            };
            metadata.title = non_empty(tag.title());
            metadata.artist = non_empty(tag.artist());
            metadata.album = non_empty(tag.album());
            metadata.track_number = tag.track();
            metadata.year = tag.year().map(|y| y as i32);

            album_art = tag.pictures().first().map(|picture| AlbumArt {
                data: picture.data().to_vec(),
                mime_type: picture
                    .mime_type()
                    .map(|m| m.to_string())
                    .unwrap_or_else(|| "image/jpeg".to_string()),
            });
        }

        if metadata.title.is_none() {
            metadata.title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string());
        }

        Ok((metadata, album_art))
    }

    fn probe(path: &Path, options: ParseOptions) -> lofty::error::Result<TaggedFile> {
        Probe::open(path)?.options(options).read()
    }
}
