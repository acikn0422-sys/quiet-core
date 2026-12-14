# Task 011 — Persistent Music Library architecture

Implemented in the existing Tauri 2 + React/TypeScript + Rust player.

```
Native folder dialog → library commands → spawn_blocking
                                         │
                     LibraryService: independent SQLite WAL connections
                          │                              │
                library scan worker                paged queries
                recursive enumeration              overview/groups
                size + mtime fingerprint           bounded thumbnails
                Symphonia first-PCM probe                │
                tags + technical data               React LibraryPanel
                SHA-256 cover thumbnail                  │
                          │                   library IDs → canonical paths
                 SQLite per-file transactions             │
                                              Task 010 coordinator FIFO
                                              Queue → existing Player
                                              decoder/rtrb/CPAL
```

There is one playback engine. Database connections, recursive traversal, image
decoding and metadata probing run outside the realtime callback and outside the
playback coordinator. The callback and queue policy were not changed.

## Storage and identity

`app.path().app_data_dir()/library/` holds `library.sqlite3`, its SQLite WAL/SHM,
and `covers/<sha256>.png`. On macOS the normal identifier-derived directory is
`~/Library/Application Support/dev.quietcore.desktop/library`.

Opening the app migrates/opens SQLite and loads indexed data. It does not scan
folders or probe indexed music automatically. A failed database initialization
is exposed in the library panel while the existing player remains usable.
Future schema versions are rejected without overwriting the database.

Schema v1 is the executable migration
`src-tauri/src/library/migrations/001_initial.sql`:

| Table | Keys and stored data |
| --- | --- |
| tracks | 128-bit random opaque TEXT primary key; UNIQUE canonical_path; filename, file size, nanosecond mtime; title/artist/album/album-artist/genre/track/disc/year and tags JSON; format/codec/rate/channels/source bit depth/duration; estimated whole-file bitrate; cover hash; normalized artist/album/search fields; missing, last_error, added/updated timestamps |
| source_folders | Integer ID, UNIQUE canonical folder path, added/last scan timestamp, last folder error |
| source_tracks | Source/track composite PK, foreign keys, last seen scan ID, present bit; one track can belong to overlapping sources |

`PRAGMA user_version=1` is set transactionally with migration. Foreign keys are
enabled on each connection; WAL permits reads during a scan. Migration uses a
transaction. Changed-file index, source membership and missing reset commit in
one transaction. Final successful source reconciliation also commits atomically.

Indexes cover artists, album/album-artist/track ordering, recently added ordering,
availability, and source membership by track. SQL values are bound parameters,
including paths, IDs, source folders, tags, filters, search and pagination.
Only fixed internal statement fragments choose sort/group modes.

Library track IDs survive restart, tag/file changes and missing/reappearing files
at the same canonical path. A library ID is distinct from a QueueEntryId; adding
the same library song twice creates two independent queue entries. A moved file
at a different canonical path receives a new library ID, with the old record kept
missing after a complete scan. Rename/move identity matching is not implemented.

## Scan rules and failure boundaries

Add Folder canonicalizes and checks an absolute readable directory, registers it,
and starts a background job. Rescan visits all saved folders. One scan can run at
a time; queries use separate connections. Progress includes job ID, state,
visited/probed/unchanged/updated/errors/missing/symlink counts and bounded warnings.
Cancel uses the exact job ID; stale cancellation cannot cancel a new scan.

The worker recursively enumerates regular supported-extension files. It skips
all file/directory symlinks; an explicitly selected root is canonicalized. It also
deduplicates canonical directories and paths. Non-UTF-8 paths and path/permission
errors are reported instead of using lossy identity strings. A complete successful
enumeration marks unseen memberships absent. Inaccessible directories, traversal
errors, cancellation or database failure preserve unseen records; overlapping
source memberships prevent false global missing status.

Unchanged file size + nanosecond mtime with a healthy record and present cache
skips Symphonia completely. New/changed/previously failed files are probed once
per scan. The scanner reuses the existing Symphonia decoder and validates one
actual PCM packet without opening an output device or decoding the whole song.
It checks fingerprint again after probing to detect concurrent writes. Errors
quarantine that file and continue. SQLite failures abort the job instead of
pretending all files succeeded. Scans do not replace or stop current playback.

The fingerprint is an incremental heuristic: same size and mtime cannot detect
an externally replaced file preserving both values. Full-file integrity and
filesystem watching are not implemented. OS-blocked reads cannot be forcibly
interrupted; cancellation is checked between operations and after probe.

## Metadata and cover cache

Symphonia standardized tags populate the existing metadata model, including the
new optional album artist. Technical fields come from its format/decoder info;
duration is metadata-derived, and whole-file bitrate is an estimate that includes
metadata bytes. No audio bytes cross IPC and no source song is copied to app-data.

The scanner extracts the first eligible embedded visual/attachment. PNG/JPEG
decoding is enabled, with 16 MiB encoded, 8192×8192 dimension and 64 MiB allocation
limits. SHA-256 of the original encoded cover names the deduplicated cache; a
maximum 256×256 PNG thumbnail is written via temporary file and rename. Thumbnail
failure leaves the audio indexed with a scan warning. Full original covers are
not saved. Unreferenced cache garbage collection and sidecar artwork are deferred.

The cover command accepts only 64 lowercase hex characters, reads only that
app-data thumbnail, and bounds size to 1 MiB. React requests covers only for the
current page and deduplicates up to 200 cached promises.

## Minimal UI and queue integration

Songs, Albums, Artists, Search and Recently Added are available in LibraryPanel,
with Add Folder, Rescan, Cancel scan, source/warning details, and Play/Add actions.
Songs are paged at 50 rows; the Rust limit is capped at 200. Search uses a Rust
Unicode-lowercased text field and literal substring `instr`, so SQL metacharacters
do not become patterns or SQL. Query responses reject stale generations; search
is debounced 150 ms. Albums group by normalized album + album artist; Artists by
normalized artist. Group results cap at 200 and the UI states this limit.

Play/double-click replaces the queue with that song and plays it. Add appends
without restarting current audio; Add this page adds available songs on that page.
Library commands resolve IDs to indexed available canonical paths and delegate
to the existing Task 010 coordinator. Runtime preflight remains authoritative if
a file disappears after the last scan. Parent player action guards and fresh
queue snapshots keep current track, player state and queue consistent.

## Scope and deferred work

This is a persisted local-library vertical slice, with automatic/backend and
500-file acceptance evidence in TASK-011-VALIDATION.md. Physical listening and
unexercised native UI interactions remain explicitly pending.

Deferred: source-folder removal, move/rename identity recovery, album/artist group
pagination beyond 200, FTS/accent-normalized search for very large catalogs,
filesystem watchers, cache garbage collection/repair of corrupted thumbnails,
sidecar covers and other image codecs, persisted queue/playlists, crash/power-loss
fault injection, and Windows/Linux acceptance.

No cloud sync, gapless, EQ, Night Mode, Companion or full UI redesign was added.
No copyright music or cover is staged, committed or bundled. Test audio uses
only existing original synthesized tones and original generated artwork.

API choices were checked against the official
[rusqlite documentation](https://docs.rs/rusqlite/0.40.2/rusqlite/struct.Connection.html),
[image reader](https://docs.rs/image/0.25.10/image/struct.ImageReader.html) and
[image limits](https://docs.rs/image/0.25.10/image/struct.Limits.html), alongside the
installed Tauri/Symphonia source declarations.
