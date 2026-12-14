CREATE TABLE source_folders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  canonical_path TEXT NOT NULL UNIQUE,
  added_at INTEGER NOT NULL,
  last_scan_at INTEGER,
  last_error TEXT
);
CREATE TABLE tracks (
  id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
  canonical_path TEXT NOT NULL UNIQUE,
  file_name TEXT NOT NULL,
  file_size INTEGER NOT NULL,
  mtime_ns INTEGER NOT NULL,
  title TEXT, artist TEXT, album TEXT, album_artist TEXT, genre TEXT,
  track_number INTEGER, disc_number INTEGER, year INTEGER,
  tags_json TEXT NOT NULL DEFAULT '{}',
  format TEXT, codec TEXT, sample_rate INTEGER, channels INTEGER,
  bits_per_sample INTEGER, duration_ms INTEGER, bitrate INTEGER,
  cover_hash TEXT,
  artist_key TEXT NOT NULL DEFAULT '',
  album_key TEXT NOT NULL DEFAULT '',
  album_artist_key TEXT NOT NULL DEFAULT '',
  search_text TEXT NOT NULL DEFAULT '',
  missing INTEGER NOT NULL DEFAULT 0 CHECK(missing IN (0,1)),
  last_error TEXT,
  added_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE source_tracks (
  source_id INTEGER NOT NULL REFERENCES source_folders(id) ON DELETE CASCADE,
  track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
  seen_scan TEXT NOT NULL,
  present INTEGER NOT NULL DEFAULT 1 CHECK(present IN (0,1)),
  PRIMARY KEY(source_id, track_id)
);
CREATE INDEX tracks_artist ON tracks(artist_key, title);
CREATE INDEX tracks_album ON tracks(album_key, album_artist_key, disc_number, track_number);
CREATE INDEX tracks_recent ON tracks(added_at DESC, id);
CREATE INDEX tracks_available ON tracks(missing, last_error);
CREATE INDEX source_tracks_track ON source_tracks(track_id, present);
PRAGMA user_version = 1;
