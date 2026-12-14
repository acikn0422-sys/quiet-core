use serde::Serialize;

/// Owned IPC data: no CPAL objects cross the command boundary.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub channels: Option<u16>,
    pub sample_rate: Option<u32>,
    pub sample_format: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceList {
    pub host: String,
    /// Distinguishes no default device from a failed default ID query.
    pub has_default_device: bool,
    pub default_device_id: Option<String>,
    pub devices: Vec<AudioDeviceInfo>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestToneOutput {
    pub device_id: String,
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestToneStatus {
    pub playing: bool,
    pub output: Option<TestToneOutput>,
    pub frequency_hz: f64,
    pub amplitude: f64,
    /// Confirms data callbacks actually ran, without logging from those callbacks.
    pub rendered_frames: u64,
    pub error: Option<String>,
}
