# Music Server API Documentation

## Base URL
```
http://127.0.0.1:8080/api
```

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

**Response:**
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

**Response:** Same as register

## Library Management

### Scan library
```http
POST /api/library/scan
Authorization: Bearer <token>
```

**Response:**
```json
{
  "message": "Scan completed",
  "tracks_added": 150,
  "errors": 2
}
```

## Artists

### List all artists
```http
GET /api/artists?page=1&limit=50
```

**Response:**
```json
[
  {
    "id": "uuid",
    "name": "The Beatles",
    "album_art_path": null
  }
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

## Albums

### List all albums
```http
GET /api/albums?page=1&limit=50
```

**Response:**
```json
[
  {
    "id": "uuid",
    "artist_id": "uuid",
    "title": "Abbey Road",
    "year": 1969,
    "album_art_path": "./data/covers/The_Beatles_Abbey_Road.jpg"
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
    "title": "Come Together",
    "track_number": 1,
    "duration": 259,
    "file_path": "/path/to/music/Beatles/Abbey Road/01 - Come Together.mp3",
    "file_format": "mp3"
  }
]
```

### Get track by ID
```http
GET /api/tracks/{id}
```

## Search

### Search across artists, albums, and tracks
```http
GET /api/search?q=beatles
```

**Response:**
```json
{
  "artists": [...],
  "albums": [...],
  "tracks": [...]
}
```

## Streaming

### Stream a track
```http
GET /api/stream/{track_id}
```

Supports HTTP Range requests for seeking.

**Response:** Audio file stream with appropriate Content-Type header.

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
