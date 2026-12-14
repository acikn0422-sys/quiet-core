-- Preserve v1 data, tags, artwork references, memberships and stable track IDs.
ALTER TABLE source_folders RENAME TO library_folders;
ALTER TABLE library_folders ADD COLUMN scan_status TEXT NOT NULL DEFAULT 'idle';
ALTER TABLE tracks ADD COLUMN folder_id INTEGER REFERENCES library_folders(id);
ALTER TABLE tracks ADD COLUMN last_seen_scan_id TEXT;
ALTER TABLE tracks ADD COLUMN availability TEXT GENERATED ALWAYS AS (
  CASE WHEN missing=1 THEN 'missing' WHEN last_error IS NOT NULL THEN 'error' ELSE 'available' END
) VIRTUAL;
UPDATE tracks SET folder_id=(SELECT min(source_id) FROM source_tracks WHERE track_id=tracks.id);
UPDATE tracks SET last_seen_scan_id=(SELECT seen_scan FROM source_tracks WHERE track_id=tracks.id AND source_id=tracks.folder_id);
CREATE INDEX tracks_folder_scan ON tracks(folder_id, last_seen_scan_id);
CREATE INDEX source_tracks_scan ON source_tracks(source_id, seen_scan);
-- Read compatibility for existing local diagnostics; all application writes use library_folders.
CREATE VIEW source_folders AS SELECT * FROM library_folders;
PRAGMA user_version = 2;
