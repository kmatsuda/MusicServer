//! Playlist API. Every playlist belongs to one user; other users' playlists
//! are reported as 404 so their existence is not revealed.

use crate::error::{AppError, AppResult};
use crate::models::playlist::{
    AddTrackRequest, PlaylistDetail, PlaylistNameRequest, PlaylistSummary, PlaylistTrackResponse,
    ReorderTracksRequest,
};
use crate::models::track::{TRACK_COLUMNS, TRACK_JOINS};
use actix_web::{web, HttpResponse};
use sqlx::{PgConnection, PgPool};
use std::collections::HashSet;
use uuid::Uuid;

pub const NAME_MAX_LEN: usize = 100;

const SUMMARY_SELECT: &str = "SELECT p.id, p.name, p.created_at, p.updated_at, \
     COUNT(pt.track_id) AS track_count, \
     COALESCE(SUM(t.duration), 0)::bigint AS total_duration \
     FROM playlists p \
     LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id \
     LEFT JOIN tracks t ON t.id = pt.track_id";

fn validate_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    let len = name.chars().count();
    if len == 0 || len > NAME_MAX_LEN {
        return Err(AppError::BadRequest(format!(
            "name must be 1-{} characters",
            NAME_MAX_LEN
        )));
    }
    Ok(name.to_string())
}

fn not_found() -> AppError {
    AppError::NotFound("Playlist not found".to_string())
}

async fn fetch_summary(
    pool: &PgPool,
    user_id: Uuid,
    playlist_id: Uuid,
) -> AppResult<PlaylistSummary> {
    let sql = format!("{SUMMARY_SELECT} WHERE p.user_id = $1 AND p.id = $2 GROUP BY p.id");
    sqlx::query_as::<_, PlaylistSummary>(&sql)
        .bind(user_id)
        .bind(playlist_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(not_found)
}

async fn fetch_detail(
    pool: &PgPool,
    user_id: Uuid,
    playlist_id: Uuid,
) -> AppResult<PlaylistDetail> {
    let playlist = fetch_summary(pool, user_id, playlist_id).await?;
    let sql = format!(
        "SELECT pt.position, {TRACK_COLUMNS} FROM playlist_tracks pt \
         JOIN tracks t ON t.id = pt.track_id {TRACK_JOINS} \
         WHERE pt.playlist_id = $1 ORDER BY pt.position, t.id"
    );
    let tracks = sqlx::query_as::<_, PlaylistTrackResponse>(&sql)
        .bind(playlist_id)
        .fetch_all(pool)
        .await?;
    Ok(PlaylistDetail { playlist, tracks })
}

/// Lock the playlist row for the rest of the transaction (serialises concurrent
/// edits of the same playlist) and check ownership.
async fn lock_owned(conn: &mut PgConnection, user_id: Uuid, playlist_id: Uuid) -> AppResult<()> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM playlists WHERE id = $1 AND user_id = $2 FOR UPDATE")
            .bind(playlist_id)
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await?;
    found.map(|_| ()).ok_or_else(not_found)
}

async fn touch(conn: &mut PgConnection, playlist_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE playlists SET updated_at = NOW() WHERE id = $1")
        .bind(playlist_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Renumber positions 1..n keeping the current order (closes gaps).
async fn compact_positions(conn: &mut PgConnection, playlist_id: Uuid) -> AppResult<()> {
    sqlx::query(
        "UPDATE playlist_tracks pt SET position = r.rn \
         FROM (SELECT track_id, ROW_NUMBER() OVER (ORDER BY position, track_id)::int AS rn \
               FROM playlist_tracks WHERE playlist_id = $1) r \
         WHERE pt.playlist_id = $1 AND pt.track_id = r.track_id",
    )
    .bind(playlist_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn list_playlists(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
) -> AppResult<HttpResponse> {
    let sql =
        format!("{SUMMARY_SELECT} WHERE p.user_id = $1 GROUP BY p.id ORDER BY lower(p.name), p.id");
    let playlists = sqlx::query_as::<_, PlaylistSummary>(&sql)
        .bind(*user_id)
        .fetch_all(pool.get_ref())
        .await?;
    Ok(HttpResponse::Ok().json(playlists))
}

pub async fn create_playlist(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
    req: web::Json<PlaylistNameRequest>,
) -> AppResult<HttpResponse> {
    let name = validate_name(&req.name)?;
    let id: Uuid =
        sqlx::query_scalar("INSERT INTO playlists (user_id, name) VALUES ($1, $2) RETURNING id")
            .bind(*user_id)
            .bind(&name)
            .fetch_one(pool.get_ref())
            .await?;
    let playlist = fetch_summary(&pool, *user_id, id).await?;
    Ok(HttpResponse::Created().json(playlist))
}

pub async fn get_playlist(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
    playlist_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let detail = fetch_detail(&pool, *user_id, playlist_id.into_inner()).await?;
    Ok(HttpResponse::Ok().json(detail))
}

pub async fn rename_playlist(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
    playlist_id: web::Path<Uuid>,
    req: web::Json<PlaylistNameRequest>,
) -> AppResult<HttpResponse> {
    let playlist_id = playlist_id.into_inner();
    let name = validate_name(&req.name)?;
    let updated = sqlx::query("UPDATE playlists SET name = $3 WHERE id = $1 AND user_id = $2")
        .bind(playlist_id)
        .bind(*user_id)
        .bind(&name)
        .execute(pool.get_ref())
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(not_found());
    }
    let playlist = fetch_summary(&pool, *user_id, playlist_id).await?;
    Ok(HttpResponse::Ok().json(playlist))
}

pub async fn delete_playlist(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
    playlist_id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let deleted = sqlx::query("DELETE FROM playlists WHERE id = $1 AND user_id = $2")
        .bind(playlist_id.into_inner())
        .bind(*user_id)
        .execute(pool.get_ref())
        .await?
        .rows_affected();
    if deleted == 0 {
        return Err(not_found());
    }
    Ok(HttpResponse::NoContent().finish())
}

pub async fn add_track(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
    playlist_id: web::Path<Uuid>,
    req: web::Json<AddTrackRequest>,
) -> AppResult<HttpResponse> {
    let playlist_id = playlist_id.into_inner();
    let mut tx = pool.begin().await?;
    lock_owned(&mut tx, *user_id, playlist_id).await?;

    let track_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tracks WHERE id = $1)")
            .bind(req.track_id)
            .fetch_one(&mut *tx)
            .await?;
    if !track_exists {
        return Err(AppError::NotFound("Track not found".to_string()));
    }

    sqlx::query(
        "INSERT INTO playlist_tracks (playlist_id, track_id, position) \
         SELECT $1, $2, COALESCE(MAX(position), 0) + 1 \
         FROM playlist_tracks WHERE playlist_id = $1",
    )
    .bind(playlist_id)
    .bind(req.track_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::BadRequest("Track is already in the playlist".to_string())
        }
        _ => AppError::from(e),
    })?;

    touch(&mut tx, playlist_id).await?;
    tx.commit().await?;

    let detail = fetch_detail(&pool, *user_id, playlist_id).await?;
    Ok(HttpResponse::Ok().json(detail))
}

pub async fn remove_track(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
    path: web::Path<(Uuid, Uuid)>,
) -> AppResult<HttpResponse> {
    let (playlist_id, track_id) = path.into_inner();
    let mut tx = pool.begin().await?;
    lock_owned(&mut tx, *user_id, playlist_id).await?;

    let removed =
        sqlx::query("DELETE FROM playlist_tracks WHERE playlist_id = $1 AND track_id = $2")
            .bind(playlist_id)
            .bind(track_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if removed == 0 {
        return Err(AppError::NotFound(
            "Track is not in the playlist".to_string(),
        ));
    }

    compact_positions(&mut tx, playlist_id).await?;
    touch(&mut tx, playlist_id).await?;
    tx.commit().await?;

    let detail = fetch_detail(&pool, *user_id, playlist_id).await?;
    Ok(HttpResponse::Ok().json(detail))
}

pub async fn reorder_tracks(
    pool: web::Data<PgPool>,
    user_id: web::ReqData<Uuid>,
    playlist_id: web::Path<Uuid>,
    req: web::Json<ReorderTracksRequest>,
) -> AppResult<HttpResponse> {
    let playlist_id = playlist_id.into_inner();
    let mut tx = pool.begin().await?;
    lock_owned(&mut tx, *user_id, playlist_id).await?;

    let current: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
        "SELECT track_id FROM playlist_tracks WHERE playlist_id = $1",
    )
    .bind(playlist_id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let requested: HashSet<Uuid> = req.track_ids.iter().copied().collect();
    if requested.len() != req.track_ids.len() || requested != current {
        return Err(AppError::BadRequest(
            "track_ids must list every track in the playlist exactly once".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE playlist_tracks pt SET position = o.ord::int \
         FROM unnest($2::uuid[]) WITH ORDINALITY AS o(track_id, ord) \
         WHERE pt.playlist_id = $1 AND pt.track_id = o.track_id",
    )
    .bind(playlist_id)
    .bind(&req.track_ids)
    .execute(&mut *tx)
    .await?;

    touch(&mut tx, playlist_id).await?;
    tx.commit().await?;

    let detail = fetch_detail(&pool, *user_id, playlist_id).await?;
    Ok(HttpResponse::Ok().json(detail))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/playlists")
            .route("", web::get().to(list_playlists))
            .route("", web::post().to(create_playlist))
            .route("/{id}", web::get().to(get_playlist))
            .route("/{id}", web::patch().to(rename_playlist))
            .route("/{id}", web::delete().to(delete_playlist))
            .route("/{id}/tracks", web::post().to(add_track))
            .route("/{id}/tracks", web::put().to(reorder_tracks))
            .route("/{id}/tracks/{track_id}", web::delete().to(remove_track)),
    );
}
