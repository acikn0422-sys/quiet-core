//! Header-only metadata acceptance. JSON output, private generated fixtures only.
use quiet_core_lib::{library::LibraryService, models::library::LibraryQuery};
use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().collect::<Vec<_>>();
    let mode = args
        .get(1)
        .ok_or("Pass scan/reindex/snapshot, music directory and data directory")?;
    let music = PathBuf::from(args.get(2).ok_or("music")?);
    let data = PathBuf::from(args.get(3).ok_or("data")?);
    if mode != "snapshot" {
        assert!(
            music.join(".quiet-core-original-fixtures").is_file(),
            "Only generated marked fixtures"
        );
    }
    let l = LibraryService::open(&data)?;
    match mode.as_str() {
        "scan" => {
            l.start_scan(Some(&music))?;
        }
        "reindex" => {
            l.reindex_metadata(None)?;
        }
        "snapshot" => (),
        _ => panic!("unknown mode"),
    }
    let start = Instant::now();
    loop {
        let s = l.scan_status()?;
        if !["scanning", "cancelling"].contains(&s.state.as_str()) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(2));
    }
    let mut tracks = vec![];
    let mut offset = 0;
    loop {
        let page = l.query(LibraryQuery {
            offset,
            limit: 200,
            ..Default::default()
        })?;
        tracks.extend(page.tracks);
        if tracks.len() as u64 >= page.total {
            break;
        }
        offset += 200;
    }
    println!(
        "{}",
        serde_json::json!({"overview":l.overview()?,"tracks":tracks})
    );
    Ok(())
}
