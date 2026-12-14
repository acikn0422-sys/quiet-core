use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use crate::models::media::{DecodeError, DecodeTestResult};

/// One decode test at a time, including calls made outside the React button.
#[derive(Default)]
pub struct DecodeTestState(Arc<AtomicBool>);

struct DecodePermit(Arc<AtomicBool>);
impl Drop for DecodePermit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[tauri::command]
pub async fn decode_test(
    path: String,
    state: tauri::State<'_, DecodeTestState>,
) -> Result<DecodeTestResult, DecodeError> {
    state
        .0
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| {
            DecodeError::new(
                "decode_busy",
                "A decode test is already running. Wait for it to finish.",
            )
        })?;
    let permit = DecodePermit(Arc::clone(&state.0));
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        crate::audio::decoder::decode_test(Path::new(&path))
    })
    .await
    .map_err(|error| DecodeError::new("worker_failed", format!("Decode worker failed: {error}")))?
}
