-- Additive migration: retain IDs, file fingerprints, successful values and memberships.
ALTER TABLE tracks ADD COLUMN metadata_version INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tracks ADD COLUMN metadata_status TEXT NOT NULL DEFAULT 'pending' CHECK(metadata_status IN ('pending','ready','error'));
ALTER TABLE tracks ADD COLUMN metadata_indexed_at INTEGER;
ALTER TABLE tracks ADD COLUMN metadata_error TEXT;
ALTER TABLE tracks ADD COLUMN metadata_generation INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tracks ADD COLUMN track_total INTEGER;
ALTER TABLE tracks ADD COLUMN disc_total INTEGER;
ALTER TABLE tracks ADD COLUMN bitrate_source TEXT;
CREATE INDEX tracks_metadata ON tracks(metadata_status, metadata_version);
PRAGMA user_version = 3;
