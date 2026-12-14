-- Additive only. Legacy cover_hash and every metadata value/ID are preserved.
CREATE TABLE artworks (
  id TEXT PRIMARY KEY NOT NULL,
  content_hash TEXT NOT NULL UNIQUE CHECK(length(content_hash)=64),
  source_mime TEXT NOT NULL,
  width INTEGER NOT NULL CHECK(width>0),
  height INTEGER NOT NULL CHECK(height>0),
  thumbnail_path TEXT NOT NULL,
  thumbnail_status TEXT NOT NULL CHECK(thumbnail_status IN ('ready','missing')),
  thumbnail_version INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
ALTER TABLE tracks ADD COLUMN artwork_id TEXT REFERENCES artworks(id);
ALTER TABLE tracks ADD COLUMN artwork_version INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tracks ADD COLUMN artwork_status TEXT NOT NULL DEFAULT 'pending' CHECK(artwork_status IN ('pending','ready','none','error'));
ALTER TABLE tracks ADD COLUMN artwork_error TEXT;
ALTER TABLE tracks ADD COLUMN artwork_generation INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tracks ADD COLUMN artwork_file_size INTEGER;
ALTER TABLE tracks ADD COLUMN artwork_mtime_ns INTEGER;
CREATE INDEX tracks_artwork ON tracks(artwork_id);
CREATE INDEX tracks_artwork_version ON tracks(artwork_version,artwork_status);
PRAGMA user_version = 4;
