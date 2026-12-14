use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreInfo {
    crate_version: &'static str,
    app_version: String,
    platform: &'static str,
}

#[tauri::command]
pub fn core_status() -> &'static str {
    "Online"
}

#[tauri::command]
pub fn core_info(app: tauri::AppHandle) -> CoreInfo {
    CoreInfo {
        crate_version: env!("CARGO_PKG_VERSION"),
        app_version: app.package_info().version.to_string(),
        platform: std::env::consts::OS,
    }
}
