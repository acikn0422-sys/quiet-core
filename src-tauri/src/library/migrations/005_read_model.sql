-- Read-model v1. No permanent album/artist tables; preserve all identities and added_at.
CREATE TABLE library_state(id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL CHECK(revision>=0));
INSERT INTO library_state VALUES(1,0);
CREATE INDEX tracks_recent_v1 ON tracks(added_at DESC,id DESC);
CREATE TRIGGER tracks_revision_insert AFTER INSERT ON tracks
BEGIN UPDATE library_state SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER tracks_revision_delete AFTER DELETE ON tracks
BEGIN UPDATE library_state SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER tracks_revision_update AFTER UPDATE ON tracks
WHEN OLD.artwork_generation IS NOT NEW.artwork_generation OR OLD.metadata_generation IS NOT NEW.metadata_generation OR OLD.canonical_path IS NOT NEW.canonical_path OR OLD.file_name IS NOT NEW.file_name OR OLD.file_size IS NOT NEW.file_size OR OLD.mtime_ns IS NOT NEW.mtime_ns OR OLD.title IS NOT NEW.title OR OLD.artist IS NOT NEW.artist OR OLD.album IS NOT NEW.album OR OLD.album_artist IS NOT NEW.album_artist OR OLD.genre IS NOT NEW.genre OR OLD.track_number IS NOT NEW.track_number OR OLD.disc_number IS NOT NEW.disc_number OR OLD.year IS NOT NEW.year OR OLD.format IS NOT NEW.format OR OLD.codec IS NOT NEW.codec OR OLD.sample_rate IS NOT NEW.sample_rate OR OLD.channels IS NOT NEW.channels OR OLD.bits_per_sample IS NOT NEW.bits_per_sample OR OLD.duration_ms IS NOT NEW.duration_ms OR OLD.bitrate IS NOT NEW.bitrate OR OLD.missing IS NOT NEW.missing OR OLD.last_error IS NOT NEW.last_error OR OLD.added_at IS NOT NEW.added_at OR OLD.updated_at IS NOT NEW.updated_at OR OLD.track_total IS NOT NEW.track_total OR OLD.disc_total IS NOT NEW.disc_total OR OLD.bitrate_source IS NOT NEW.bitrate_source OR OLD.metadata_version IS NOT NEW.metadata_version OR OLD.metadata_status IS NOT NEW.metadata_status OR OLD.metadata_indexed_at IS NOT NEW.metadata_indexed_at OR OLD.metadata_error IS NOT NEW.metadata_error OR OLD.artwork_id IS NOT NEW.artwork_id OR OLD.artwork_version IS NOT NEW.artwork_version OR OLD.artwork_status IS NOT NEW.artwork_status OR OLD.artwork_error IS NOT NEW.artwork_error
BEGIN UPDATE library_state SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER artworks_revision_insert AFTER INSERT ON artworks
BEGIN UPDATE library_state SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER artworks_revision_delete AFTER DELETE ON artworks
BEGIN UPDATE library_state SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER artworks_revision_update AFTER UPDATE ON artworks
WHEN OLD.content_hash IS NOT NEW.content_hash OR OLD.source_mime IS NOT NEW.source_mime OR OLD.width IS NOT NEW.width OR OLD.height IS NOT NEW.height OR OLD.thumbnail_path IS NOT NEW.thumbnail_path OR OLD.thumbnail_status IS NOT NEW.thumbnail_status OR OLD.thumbnail_version IS NOT NEW.thumbnail_version
BEGIN UPDATE library_state SET revision=revision+1 WHERE id=1; END;
PRAGMA user_version = 5;
