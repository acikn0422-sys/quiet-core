//! A silent CLI smoke check using exactly the decoder/statistics used by IPC.
use quiet_core_lib::audio::decoder::decode_test;

fn main() {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("Usage: cargo run --example decode_test -- /absolute/path/to/audio");
        std::process::exit(2);
    };
    let path = std::path::PathBuf::from(path);
    let path = if path.is_absolute() {
        path
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(error) => {
                eprintln!("Could not resolve path: {error}");
                std::process::exit(2);
            }
        }
    };
    match decode_test(&path) {
        Ok(result) => match serde_json::to_string_pretty(&result) {
            Ok(json) => println!("{json}"),
            Err(error) => {
                eprintln!("Could not serialize result: {error}");
                std::process::exit(1);
            }
        },
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
