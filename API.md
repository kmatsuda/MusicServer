# Music Server API Documentation

## Base URL
```
http://127.0.0.1:8080/api
```

The web UI is served from `http://127.0.0.1:8080/` and uses this same API.

## Conventions

- **Authentication:** every endpoint except `/api/auth/register`, `/api/auth/login`
  and `/health` requires `Authorization: Bearer <token>` (an *access token* from
  register/login). Missing or invalid tokens return `401` with `WWW-Authenticate: Bearer`.
- **Media token:** `<audio>` and `<img>` cannot send headers, so the two media
  endpoints (`GET /api/stream/{id}`, `GET /api/albums/{id}/cover`) also accept
  `?token=<media token>`. A media token comes from `POST /api/media-token`, is
  valid for at most 12 hours (never longer than the access token it came from) and
  is accepted **only** by those two endpoints. Access tokens are never accepted in
  the query string.
- **Pagination:** list endpoints accept `page` (>= 1, default `1`) and `limit`
  (1-200, default `50`). Out-of-range values return `400`.
- **IDs** are UUIDs. A malformed ID returns `400`; an unknown one returns `404`.
- **No server paths:** responses never contain file-system paths. Albums and
  tracks have `has_cover` instead; fetch the image from the cover endpoint.
- **Errors:** error responses have the form
  `{"error": "bad_request", "message": "limit must be between 1 and 200"}`.

  | `error` | Status | When |
  |---|---|---|
  | `bad_request` | 400 | validation errors, malformed JSON / IDs, duplicates |
  | `unauthorized` | 401 | missing / invalid / expired token, wrong password |
  | `not_found` | 404 | unknown resource or route, another user's playlist |
  | `conflict` | 409 | a library scan is already running |
  | `too_many_requests` | 429 | too many register/login attempts |
  | `internal_error` | 500 | always `"Internal server error"`; details are logged only |

- **Security headers** on every response: `Content-Security-Policy`
  (same-origin only), `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
  `Referrer-Policy: no-referrer`. JSON and UI responses are compressed when the
  client sends `Accept-Encoding`; audio and images are not.

## Authentication

### Register a new user
```http
POST /api/auth/register
Content-Type: application/json

{
  "username": "user1",
  "password": "password123"
}
```

**Validation** (violations return `400`):
- `username`: 3-32 characters; ASCII letters, digits, `_`, `-`, `.`
- `password`: 8-128 characters
- An existing username returns `400` with `"Username already exists"`.

**Response** (`201 Created`):
```json
{
  "token": "eyJ0eXAiOiJKV1QiLCJhbGc...",
  "user": {
    "id": "uuid",
    "username": "user1",
    "created_at": "2024-01-01T00:00:00Z"
  }
}
```

### Login
```http
POST /api/auth/login
Content-Type: application/json

{
  "username": "user1",
  "password": "password123"
}
```

**Response** (`200 OK`): same as register. A wrong username or password returns `401`.

**Rate limit:** register and login together allow 10 requests per minute per
client IP address. Further requests return `429` until the minute is over.

### Current user
```http
GET /api/me
```

**Response:** `{"id": "uuid", "username": "user1"}`

### Issue a media token
```http
POST /api/media-token
```

**Response:**
```json
{ "token": "eyJ0eXAiOi...", "expires_at": 1767225600 }
```

`expires_at` is a Unix timestamp (seconds). Use the token as
`/api/stream/{id}?token=...` or `/api/albums/{id}/cover?token=...`.

## Library Management

### Scan library
```http
POST /api/library/scan
```

Imports new and changed files under the music folder, removes tracks whose
files are gone (skipped if part of the folder could not be read), deletes
albums/artists left empty along with their cover images, and extracts embedded
cover art. Hidden files and directories (names starting with `.`, such as macOS
`._*` AppleDouble files) are ignored. Only one scan runs at a time; a second
request while one is running returns `409`.

**Response:**
```json
{
  "message": "Scan completed",
  "tracks_added": 150,
  "tracks_removed": 3,
  "errors": 2
}
```

`errors` counts files that could not be read; see the server log for details.

## Artists

### List all artists
```http
GET /api/artists?page=1&limit=50
```

Sorted by name (case-insensitive).

**Response:**
```json
[
  { "id": "uuid", "name": "The Beatles", "album_count": 12 }
]
```

### Get artist by ID
```http
GET /api/artists/{id}
```

### Get artist's albums
```http
GET /api/artists/{id}/albums
```

Album objects (see below), newest year first. `404` if the artist does not exist.

## Albums

### List all albums
```http
GET /api/albums?page=1&limit=50
```

Sorted by title (case-insensitive).

**Response:**
```json
[
  {
    "id": "uuid",
    "artist_id": "uuid",
    "artist_name": "The Beatles",
    "title": "Abbey Road",
    "year": 1969,
    "has_cover": true,
    "track_count": 17
  }
]
```

### Get album by ID
```http
GET /api/albums/{id}
```

### Get album's tracks
```http
GET /api/albums/{id}/tracks
```

Track objects in track-number order. `404` if the album does not exist.

### Album cover image
```http
GET /api/albums/{id}/cover
GET /api/albums/{id}/cover?token=<media token>
```

Returns the cover image extracted from the album's files (`image/jpeg`,
`image/png` or `image/webp`, `Cache-Control: private, max-age=86400`). If the album
has no cover, returns an SVG placeholder (`image/svg+xml`, `max-age=3600`).
Unknown album: `404`. Only files inside the configured cover folder are served.

## Tracks

### List all tracks
```http
GET /api/tracks?page=1&limit=50
```

**Response:**
```json
[
  {
    "id": "uuid",
    "album_id": "uuid",
    "album_title": "Abbey Road",
    "artist_id": "uuid",
    "artist_name": "The Beatles",
    "title": "Come Together",
    "track_number": 1,
    "duration": 259,
    "file_format": "mp3",
    "has_cover": true
  }
]
```

`duration` is in seconds.

### Get track by ID
```http
GET /api/tracks/{id}
```

## Search

### Search across artists, albums, and tracks
```http
GET /api/search?q=beatles&limit=20
```

- `q`: 1-100 characters after trimming (required). Case-insensitive substring
  match; `%` and `_` are matched literally.
- `limit`: results per category, 1-50 (default `20`).

**Response:**
```json
{
  "artists": [ /* artist objects */ ],
  "albums":  [ /* album objects */ ],
  "tracks":  [ /* track objects */ ]
}
```

## Playlists

Playlists belong to the user who created them. Another user's playlist behaves
as if it did not exist (`404`).

### List my playlists
```http
GET /api/playlists
```

**Response:**
```json
[
  {
    "id": "uuid",
    "name": "Road trip",
    "track_count": 12,
    "total_duration": 2950,
    "created_at": "2024-01-01T00:00:00Z",
    "updated_at": "2024-01-02T00:00:00Z"
  }
]
```

### Create a playlist
```http
POST /api/playlists
Content-Type: application/json

{ "name": "Road trip" }
```

`name` is 1-100 characters after trimming. **Response:** `201 Created` with a
playlist summary as above.

### Get a playlist with its tracks
```http
GET /api/playlists/{id}
```

**Response:** the summary fields plus `tracks`, in playlist order. Each entry is
a track object with its 1-based `position`:
```json
{
  "id": "uuid",
  "name": "Road trip",
  "track_count": 2,
  "total_duration": 518,
  "created_at": "...",
  "updated_at": "...",
  "tracks": [
    { "position": 1, "id": "uuid", "title": "Come Together", "artist_name": "The Beatles", "...": "..." }
  ]
}
```

### Rename a playlist
```http
PATCH /api/playlists/{id}
Content-Type: application/json

{ "name": "New name" }
```

**Response:** the updated summary.

### Delete a playlist
```http
DELETE /api/playlists/{id}
```

**Response:** `204 No Content`.

### Add a track
```http
POST /api/playlists/{id}/tracks
Content-Type: application/json

{ "track_id": "uuid" }
```

Appends the track to the end. A track already in the playlist returns `400`; an
unknown track returns `404`. **Response:** the playlist with its tracks.

### Reorder tracks
```http
PUT /api/playlists/{id}/tracks
Content-Type: application/json

{ "track_ids": ["uuid-3", "uuid-1", "uuid-2"] }
```

`track_ids` must contain exactly the playlist's tracks, each once, in the new
order (otherwise `400`). **Response:** the playlist with its tracks.

### Remove a track
```http
DELETE /api/playlists/{id}/tracks/{track_id}
```

Positions of the remaining tracks are renumbered. **Response:** the playlist with
its tracks.

## Streaming

### Stream a track
```http
GET /api/stream/{track_id}
GET /api/stream/{track_id}?token=<media token>
```

Supports HTTP Range requests for seeking (`206 Partial Content`).
The `Content-Type` is based on the file extension. If the file has been removed
from disk, returns `404`.

## Health Check

```http
GET /health
```

**Response:**
```json
{
  "status": "ok",
  "service": "music-server"
}
```
