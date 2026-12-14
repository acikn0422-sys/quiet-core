//! Real WKWebView invokes the actual Library command implementations on a private fixture DB.
pub use quiet_core_lib::{audio, library, models};
#[allow(dead_code)]
#[path = "../src/commands/library.rs"]
mod library_commands;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::Manager;
struct Report {
    path: PathBuf,
    done: Arc<AtomicBool>,
}
#[tauri::command]
fn query_smoke_report(
    report: serde_json::Value,
    app: tauri::AppHandle,
    state: tauri::State<'_, Report>,
) {
    std::fs::write(
        state.path.join("ipc-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("query IPC WebView report: {report}");
    state.done.store(true, Ordering::SeqCst);
    app.exit(if report["passed"] == true { 0 } else { 1 });
}
fn main() {
    let path = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("new private evidence directory"),
    );
    assert!(!path.exists());
    let library = library::LibraryService::open(&path).unwrap();
    let c = rusqlite::Connection::open(path.join("library.db")).unwrap();
    for i in 0..3 {
        c.execute("INSERT INTO tracks(id,canonical_path,file_name,file_size,mtime_ns,added_at,updated_at,title,artist,album) VALUES(?1,?2,'fixture.flac',0,1234567890123456789,1,2,?3,'DECO*27','テスト')",rusqlite::params![format!("{i}"),format!("/offline/{i}.flac"),if i==0 {"日本語 %_\\"}else{"Song"}]).unwrap();
    }
    drop(c);
    let done = Arc::new(AtomicBool::new(false));
    let mut context = tauri::generate_context!();
    context.config_mut().build.dev_url = Some("http://127.0.0.1:1420".parse().unwrap());
    tauri::Builder::default().manage(library_commands::LibraryState(Ok(Arc::new(library)))).manage(Report{path,done:done.clone()})
      .invoke_handler(tauri::generate_handler![library_commands::library_query_tracks,library_commands::library_get_track,library_commands::library_query_albums,library_commands::library_query_album_tracks,library_commands::library_query_artists,library_commands::library_query_artist_tracks,library_commands::library_recently_added,library_commands::library_stats,library_commands::library_revision,query_smoke_report])
      .setup(move|app| {
          let window=app.get_webview_window("main").unwrap();window.set_title("Quiet Core · Query IPC smoke")?;
          let script=r#"(async()=>{
            const api=await import('/src/features/library/queryApi.ts');
            const q=api.libraryApi; const tracks=await q.tracks({limit:2});const albums=await q.albums();const artists=await q.artists();
            const album=await q.albumTracks(albums.items[0].key);const artist=await q.artistTracks(artists.items[0].key);
            const detail=await q.track('0');const recent=await q.recentlyAdded();const search=await q.tracks({search:'%_\\'});const stats=await q.stats();const revision=await q.revision();
            let rejected=false;try{await q.tracks({offset:-1});}catch{rejected=true;}
            const button=[...document.querySelectorAll('button')].find(b=>b.textContent==='Run query diagnostics');
            if(!button) throw new Error('Diagnostics button missing');button.closest('details').open=true;button.click();
            let diagnostic=null;for(let i=0;i<60;i++){await new Promise(r=>setTimeout(r,50));const text=button.closest('details').querySelector('pre')?.textContent;if(text){diagnostic=JSON.parse(text);break;}}
            const diagnosticsPassed=diagnostic?.stats?.tracks===3&&diagnostic?.tracks?.returned===3&&diagnostic?.albums?.total===1;
            const passed=diagnosticsPassed&&tracks.total===3&&tracks.items.length===2&&albums.total===1&&artists.total===1&&album.total===3&&artist.total===3&&detail.raw.mtimeNs==='1234567890123456789'&&recent.items[0].id==='2'&&search.total===1&&stats.tracks===3&&revision===tracks.libraryRevision&&rejected&&tracks.apiVersion===1;
            const results={passed,diagnosticsPassed,diagnostic,tracks,albums,artists,detail,recent,search,stats,revision,rejected};
            const root=document.getElementById('root');root.innerHTML='<h1>Library Query IPC '+(passed?'PASS':'FAIL')+'</h1><pre></pre>';root.querySelector('pre').textContent=JSON.stringify(results,null,2);
            await window.__TAURI_INTERNALS__.invoke('query_smoke_report',{report:results});
          })().catch(async e=>{await window.__TAURI_INTERNALS__.invoke('query_smoke_report',{report:{passed:false,error:String(e)}});});"#;
          let handle=app.handle().clone();std::thread::spawn(move||{std::thread::sleep(std::time::Duration::from_secs(2));if let Some(w)=handle.get_webview_window("main"){let _=w.eval(script);}std::thread::sleep(std::time::Duration::from_secs(18));if !done.load(Ordering::SeqCst){eprintln!("Query IPC WebView smoke timed out");handle.exit(2);}});
          Ok(())
      }).run(context).expect("query IPC smoke startup");
}
