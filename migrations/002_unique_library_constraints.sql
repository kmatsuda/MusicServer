-- Make artist / album identity unique so concurrent scans (manual scan + file
-- watcher) cannot create duplicates, and so get-or-create can use ON CONFLICT.

-- 1. Merge duplicate artists (same name) into the first row by id.
WITH ranked AS (
    SELECT id, first_value(id) OVER (PARTITION BY name ORDER BY id) AS keep_id
    FROM artists
)
UPDATE albums a
SET artist_id = r.keep_id
FROM ranked r
WHERE a.artist_id = r.id AND r.id <> r.keep_id;

DELETE FROM artists a
USING artists b
WHERE a.name = b.name AND a.id > b.id;

-- 2. Merge duplicate albums (same artist + title), keeping year / art if any.
WITH ranked AS (
    SELECT id, first_value(id) OVER (PARTITION BY artist_id, title ORDER BY id) AS keep_id
    FROM albums
)
UPDATE tracks t
SET album_id = r.keep_id
FROM ranked r
WHERE t.album_id = r.id AND r.id <> r.keep_id;

UPDATE albums k
SET year = COALESCE(k.year, d.year),
    album_art_path = COALESCE(k.album_art_path, d.album_art_path)
FROM (
    SELECT artist_id, title, max(year) AS year, max(album_art_path) AS album_art_path
    FROM albums
    GROUP BY artist_id, title
    HAVING count(*) > 1
) d
WHERE k.artist_id = d.artist_id AND k.title = d.title;

DELETE FROM albums a
USING albums b
WHERE a.artist_id = b.artist_id AND a.title = b.title AND a.id > b.id;

-- 3. Unique constraints.
ALTER TABLE artists ADD CONSTRAINT artists_name_key UNIQUE (name);
ALTER TABLE albums ADD CONSTRAINT albums_artist_id_title_key UNIQUE (artist_id, title);

-- 4. Redundant: tracks.file_path UNIQUE already creates an index; the new
--    unique constraints cover these lookups as well.
DROP INDEX IF EXISTS idx_tracks_file_path;
DROP INDEX IF EXISTS idx_artists_name;
DROP INDEX IF EXISTS idx_albums_artist_id;
