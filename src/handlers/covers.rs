use crate::config::Settings;
use crate::error::{AppError, AppResult};
use crate::services::covers::{resolve_cover_path, PLACEHOLDER_SVG};
use actix_files::NamedFile;
use actix_web::http::header::{HeaderValue, CACHE_CONTROL, CONTENT_TYPE};
use actix_web::{web, HttpRequest, HttpResponse};
use sqlx::PgPool;
use uuid::Uuid;

const COVER_CACHE: &str = "private, max-age=86400";
const PLACEHOLDER_CACHE: &str = "private, max-age=3600";

/// `GET /api/albums/{id}/cover`: the album's cover image, or an SVG
/// placeholder if it has none. Accepts an access token (header) or a media
/// token (`?token=`). Supports ETag / Last-Modified conditional requests.
pub async fn album_cover(
    req: HttpRequest,
    pool: web::Data<PgPool>,
    settings: web::Data<Settings>,
    album_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let album_id = album_id.into_inner();
    let stored: Option<Option<String>> =
        sqlx::query_scalar("SELECT album_art_path FROM albums WHERE id = $1")
            .bind(album_id)
            .fetch_optional(pool.get_ref())
            .await?;
    let Some(stored) = stored else {
        return Err(AppError::NotFound("Album not found".to_string()));
    };

    if let Some(stored) = stored {
        let folder = settings.library.cover_art_folder.clone();
        let stored_for_log = stored.clone();
        let resolved = web::block(move || resolve_cover_path(&folder, &stored))
            .await
            .map_err(|e| AppError::InternalError(format!("Cover lookup failed: {}", e)))?;

        match resolved {
            Some(path) => match NamedFile::open_async(&path).await {
                Ok(file) => {
                    let mut resp = file.into_response(&req);
                    resp.headers_mut()
                        .insert(CACHE_CONTROL, HeaderValue::from_static(COVER_CACHE));
                    return Ok(resp);
                }
                Err(e) => tracing::warn!("Cannot open cover {}: {}", path.display(), e),
            },
            None => tracing::warn!(
                "Cover for album {} is missing or outside the cover folder: {}",
                album_id,
                stored_for_log
            ),
        }
    }

    Ok(HttpResponse::Ok()
        .insert_header((CONTENT_TYPE, "image/svg+xml"))
        .insert_header((CACHE_CONTROL, PLACEHOLDER_CACHE))
        .body(PLACEHOLDER_SVG))
}
