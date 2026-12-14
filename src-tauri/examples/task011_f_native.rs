//! Opt-in CoreAudio acceptance with private generated silence and synthetic SQLite only.
use quiet_core_lib::{
    audio::coordinator::{Action, PlaybackCoordinator},
    library::LibraryService,
    models::{library_query::*, playback::PlaybackState},
};
use std::{path::PathBuf, time::Instant};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("new private data directory")?,
    );
    assert!(!root.exists());
    std::fs::create_dir_all(&root)?;
    let library = LibraryService::open(&root)?;
    let mut db = rusqlite::Connection::open(root.join("library.db"))?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    let tx = db.transaction()?;
    for i in 0..5000 {
        tx.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,title,artist,album,duration_ms) VALUES(?1,?2,'fixture.flac',0,0,?3,?3,'Fixture',?4,?5,1000)",rusqlite::params![format!("{i:06}"),format!("/not-mounted/{i}.flac"),i,format!("Artist {}",i%10),format!("Album {}",i/10)])?;
    }
    tx.commit()?;
    let song = root.join("silence.wav");
    let bytes = 48000u32 * 2 * 2 * 20;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((bytes + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(48000u32.to_le_bytes());
    wav.extend((48000u32 * 4).to_le_bytes());
    wav.extend(4u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.resize(bytes as usize + 44, 0);
    std::fs::write(&song, wav)?;
    let coordinator = PlaybackCoordinator::new()?;
    coordinator.volume(Action::Muted(true))?;
    coordinator.queue(Action::Replace(vec![song.to_string_lossy().into_owned()]))?;
    let writer_path = root.join("library.db");
    let writer = std::thread::spawn(move || {
        let c = rusqlite::Connection::open(writer_path).unwrap();
        c.busy_timeout(std::time::Duration::from_secs(2)).unwrap();
        for i in 0..60 {
            c.execute(
                "UPDATE tracks SET title=?1 WHERE id<'000100'",
                [format!("Changed {i}")],
            )
            .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });
    let start = Instant::now();
    let mut max_frames = 0;
    for i in 0..8 {
        assert_eq!(library.query_tracks(TrackQuery::default())?.total, 5000);
        library.query_albums(GroupQuery::default())?;
        library.query_artists(GroupQuery::default())?;
        library.library_stats()?;
        assert!(library
            .query_tracks(TrackQuery {
                offset: -1,
                ..Default::default()
            })
            .is_err());
        let state = coordinator.queue(Action::Status)?;
        assert_eq!(state.player.state, PlaybackState::Playing);
        assert!(state.last_error.is_none());
        assert_eq!(
            (
                state.player.underruns,
                state.player.missing_frames,
                state.player.backend_xruns
            ),
            (0, 0, 0)
        );
        max_frames = max_frames.max(state.player.rendered_frames);
        if i == 2 {
            let paused = coordinator.queue(Action::Pause)?;
            library.query_albums(GroupQuery::default())?;
            assert_eq!(
                coordinator.queue(Action::Status)?.player.position_ms,
                paused.player.position_ms
            );
            coordinator.queue(Action::Seek(1000))?;
            coordinator.volume(Action::Volume(0.3))?;
            coordinator.volume(Action::Muted(true))?;
            coordinator.queue(Action::Resume)?;
        }
    }
    writer.join().unwrap();
    let revision = library.library_revision()?;
    db.execute_batch("ALTER TABLE artworks RENAME TO intentionally_unavailable_artworks;")?;
    assert!(library.query_tracks(TrackQuery::default()).is_err());
    assert_eq!(library.library_revision()?, revision);
    let state = coordinator.queue(Action::Status)?;
    assert_eq!(state.player.state, PlaybackState::Playing);
    assert!(state.last_error.is_none());
    assert!(max_frames > 0);
    assert!(coordinator.volume(Action::VolumeStatus)?.muted);
    coordinator.queue(Action::Clear)?;
    println!("PASS muted native output; 5000-row queries + WAL writer; invalid query + failed SELECT preserve playback and revision; pause/seek/resume/volume. elapsed_ms={} max_rendered_frames={max_frames} sampled_underruns=0 sampled_xruns=0",start.elapsed().as_millis());
    Ok(())
}
