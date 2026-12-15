-- Trigram indexes so the search endpoint's `ILIKE '%term%'` can use an index
-- instead of scanning every row. pg_trgm is a trusted extension (PostgreSQL 13+),
-- so the database owner / a user with CREATE on the database can install it.
CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE INDEX IF NOT EXISTS idx_artists_name_trgm ON artists USING gin (name gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_albums_title_trgm ON albums USING gin (title gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_tracks_title_trgm ON tracks USING gin (title gin_trgm_ops);

-- Playlist order lookups, and cascading deletes from tracks.
CREATE INDEX IF NOT EXISTS idx_playlist_tracks_position ON playlist_tracks (playlist_id, position);
CREATE INDEX IF NOT EXISTS idx_playlist_tracks_track_id ON playlist_tracks (track_id);
-- Covered by the primary key (playlist_id, track_id) and the index above.
DROP INDEX IF EXISTS idx_playlist_tracks_playlist_id;
