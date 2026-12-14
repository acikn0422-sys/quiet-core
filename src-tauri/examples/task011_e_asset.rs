//! Real WKWebView + asset protocol scope smoke; no audio engine or user database.
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::Manager;
#[tauri::command]
fn artwork_smoke_report(
    report: serde_json::Value,
    app: tauri::AppHandle,
    state: tauri::State<'_, Report>,
) {
    fs::write(
        state.path.join("asset-webview.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    let passed = report["allowedImage"].as_bool() == Some(true)
        && report["outsideImageDenied"].as_bool() == Some(true)
        && report["cacheSiblingDenied"].as_bool() == Some(true);
    state.done.store(true, Ordering::SeqCst);
    println!("asset WebView report: {report}");
    app.exit(if passed { 0 } else { 1 });
}
struct Report {
    path: PathBuf,
    done: Arc<AtomicBool>,
}
fn main() {
    let path = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("new private evidence directory"),
    );
    assert!(!path.exists());
    fs::create_dir_all(&path).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let mut context = tauri::generate_context!();
    context.config_mut().build.dev_url = Some("http://127.0.0.1:1420".parse().unwrap());
    let test_path = path.clone();
    tauri::Builder::default().manage(Report{path,done:done.clone()})
        .invoke_handler(tauri::generate_handler![artwork_smoke_report])
        .setup(move |app| {
            let cache=app.path().app_cache_dir()?;
            let hash="eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
            let image_path=cache.join(format!("artwork/v1/{hash}.webp"));
            fs::create_dir_all(image_path.parent().unwrap())?;
            let mut bytes=std::io::Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(16,8).write_to(&mut bytes,image::ImageFormat::WebP)?;
            fs::write(&image_path,bytes.get_ref())?;
            let outside=test_path.join("outside.webp");fs::write(&outside,bytes.get_ref())?;
            let sibling=cache.join("artwork/011e-denied.webp");fs::write(&sibling,bytes.get_ref())?;
            let scope=app.asset_protocol_scope();
            assert!(scope.is_allowed(&image_path));assert!(!scope.is_allowed(&outside));assert!(!scope.is_allowed(&sibling));
            fs::write(test_path.join("scope.json"),serde_json::to_vec_pretty(&serde_json::json!({"appCache":cache,"allowed":image_path,"outsideDenied":true,"cacheSiblingDenied":true,"scope":"$APPCACHE/artwork/v1/*.webp"}))?)?;
            let paths=serde_json::to_string(&[image_path.to_string_lossy(),outside.to_string_lossy(),sibling.to_string_lossy()])?;
            let script=format!(r#"(async()=>{{
              const paths={paths};
              const image=p=>new Promise(resolve=>{{const i=new Image();i.onload=()=>resolve(i.naturalWidth===16&&i.naturalHeight===8);i.onerror=()=>resolve(false);i.src=window.__TAURI_INTERNALS__.convertFileSrc(p,'asset');}});
              const result=await Promise.all(paths.map(image));
              await window.__TAURI_INTERNALS__.invoke('artwork_smoke_report',{{report:{{allowedImage:result[0],outsideImageDenied:!result[1],cacheSiblingDenied:!result[2],userAgent:navigator.userAgent}}}});
            }})().catch(console.error);"#);
            let window=app.get_webview_window("main").unwrap();window.set_title("Quiet Core · Artwork asset smoke")?;
            // Run only once the document and Tauri bridge are ready.
            let handle=app.handle().clone();let finished=done.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(2));
                if let Some(window)=handle.get_webview_window("main") {let _=window.eval(&script);}
                std::thread::sleep(std::time::Duration::from_secs(13));
                if !finished.load(Ordering::SeqCst) {eprintln!("Asset WebView smoke timed out");handle.exit(2);}
            });
            Ok(())
        }).run(context).expect("asset smoke startup");
}
