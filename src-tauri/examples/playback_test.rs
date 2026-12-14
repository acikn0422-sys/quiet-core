//! Explicitly audible smoke check using the same persistent Player as native IPC.
use quiet_core_lib::audio::playback::Player;
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args
        .first()
        .ok_or("Usage: playback_test /absolute/audio [--stop-after-ms N] [--repeat N]")?;
    let option = |name: &str| {
        args.windows(2)
            .find(|pair| pair[0] == name)
            .and_then(|pair| pair[1].parse::<u64>().ok())
    };
    let stop_after = option("--stop-after-ms");
    let repeats = option("--repeat").unwrap_or(1);
    let player = Player::default();
    for _ in 0..repeats {
        let start = Instant::now();
        let started = player.start(Path::new(path))?;
        println!(
            "{}",
            serde_json::to_string(&started).map_err(|e| e.to_string())?
        );
        let timeout = started
            .source
            .as_ref()
            .and_then(|s| s.duration_seconds)
            .unwrap_or(600.0)
            + 10.0;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let status = player.status().map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string(&status).map_err(|e| e.to_string())?
            );
            if let Some(error) = status.error {
                return Err(error);
            }
            if status.finished
                || stop_after.is_some_and(|ms| start.elapsed() >= Duration::from_millis(ms))
            {
                break;
            }
            if start.elapsed().as_secs_f64() > timeout {
                return Err("Playback timed out without EOF/drain.".to_owned());
            }
        }
        let stop_start = Instant::now();
        let stopped = player.stop().map_err(|e| e.to_string())?;
        println!(
            "stop_ms={} {}",
            stop_start.elapsed().as_millis(),
            serde_json::to_string(&stopped).map_err(|e| e.to_string())?
        );
        if let Some(error) = stopped.error {
            return Err(error);
        }
    }
    Ok(())
}
