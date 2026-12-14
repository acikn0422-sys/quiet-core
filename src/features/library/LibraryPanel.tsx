import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { ArtworkPreview, Cover } from "./ArtworkPreview";
import QueryDiagnostics from "./QueryDiagnostics";
import type { SourcesController } from "./useSources";
import { fileOpenMessage } from "../../fileOpen";

type Track = {
  id: string; path: string; fileName: string; title: string | null; artist: string | null;
  album: string | null; coverHash: string | null; missing: boolean; lastError: string | null;
  albumArtist: string | null; genre: string | null; year: number | null;
  trackNumber: number | null; trackTotal: number | null; discNumber: number | null; discTotal: number | null;
  format: string | null; channels: number | null; bitsPerSample: number | null; bitrate: number | null; bitrateSource: string | null;
  metadataVersion: number; metadataStatus: string; metadataIndexedAt: number | null; metadataError: string | null;
  durationMs: number | null; codec: string | null; sampleRate: number | null;
};
type Page = { tracks: Track[]; total: number };
type Group = { key: string; name: string; artistKey: string; artist: string; count: number; coverHash: string | null };
type View = "Songs" | "Albums" | "Artists" | "Search" | "Recently Added";
type Filter = { album?: string; albumArtist?: string; artist?: string; label: string };

export default function LibraryPanel({ busy, play, sources }: { sources: SourcesController; busy: boolean; play: (ids: string[], append: boolean) => void }) {
  const [selectedArtwork, setSelectedArtwork] = useState<string | null>(null);
  const [view, setView] = useState<View>("Songs");
  const [filter, setFilter] = useState<Filter | null>(null);
  const [search, setSearch] = useState("");
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<Page>({ tracks: [], total: 0 });
  const [groups, setGroups] = useState<Group[]>([]);
  const overview = sources.overview;
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [operation, setOperation] = useState<string | null>(null);
  const [localRevision, setRevision] = useState(0);
  const revision = sources.revision + localRevision;
  const operationRef = useRef(false);
  const queryGeneration = useRef(0);
  const live = useRef(false);
  const scanning = ["scanning", "cancelling"].includes(overview?.scan.state ?? "");
  const grouped = (view === "Albums" || view === "Artists") && !filter;

  useEffect(() => {
    live.current = true;
    if (!isTauri()) { setError("Open the desktop app to use your local music library."); return () => { live.current = false; }; }
    return () => { live.current = false; ++queryGeneration.current; };
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    const generation = ++queryGeneration.current;
    setLoading(true);
    const timer = setTimeout(() => {
      void (async () => {
        try {
          if (grouped) {
            const next = await invoke<Group[]>("library_groups", { albums: view === "Albums", search });
            if (generation === queryGeneration.current) setGroups(next);
          } else {
            const next = await invoke<Page>("library_query", { query: { search, ...filter, recent: view === "Recently Added", offset, limit: 50 } });
            if (generation === queryGeneration.current) setPage(next);
          }
        } catch (cause) { if (generation === queryGeneration.current) setError(fileOpenMessage(cause)); }
        finally { if (generation === queryGeneration.current) setLoading(false); }
      })();
    }, 150);
    return () => { clearTimeout(timer); ++queryGeneration.current; };
  }, [view, filter, search, offset, revision, grouped]);

  async function action(command: "folder" | "rescan" | "reindex" | "artwork" | "repair" | "cancel", folderId?: number) {
    if (operationRef.current) return;
    operationRef.current = true;
    setOperation(command); setError(null);
    try {
      if (!isTauri()) throw new Error("Open the desktop app to manage your music library.");
      if (command === "folder") {
        const path = await open({ title: "Add Music Folder", directory: true, multiple: false });
        if (!live.current || typeof path !== "string") return;
        await invoke("library_add_folder", { path });
      } else if (command === "cancel") {
        await invoke("library_cancel_scan", { jobId: overview?.scan.jobId });
      } else await invoke(command === "reindex" ? "library_reindex_metadata" : command === "artwork" ? "library_reindex_artwork" : command === "repair" ? "library_repair_artwork_cache" : "library_rescan", { folderId: folderId ?? null });
      if (live.current) setRevision((v) => v + 1);
    } catch (cause) { if (live.current) setError(fileOpenMessage(cause)); }
    finally { operationRef.current = false; if (live.current) setOperation(null); }
  }
  function choose(next: View) { setView(next); setFilter(null); setOffset(0); setSearch(""); }
  const available = page.tracks.filter((t) => !t.missing && !t.lastError);
  return <section className="library-panel" aria-label="Music library">
    <h2>MUSIC LIBRARY</h2>
    <QueryDiagnostics />
    <p className="test-note">{overview ? `${overview.available} available · ${overview.missing} missing · ${overview.failed} need attention` : "Loading your library…"}</p>
    {overview && <p className="test-note">Metadata: {overview.metadataReady} ready · {overview.metadataPending} pending · {overview.metadataErrors} error · parser v{overview.metadataVersion}</p>}
    {overview && <p className="test-note">Artwork: {overview.artwork.ready} ready · {overview.artwork.none} none · {overview.artwork.pending} pending · {overview.artwork.errors} error · {overview.artwork.images} images · {overview.artwork.missingCache} cache missing</p>}
    <div className="test-actions">
      <button disabled={scanning || operation !== null} onClick={() => void action("folder")}>Add Music Folder</button>
      <button disabled={scanning || operation !== null || !overview?.folders.length} onClick={() => void action("rescan")}>Rescan</button>
      <button disabled={scanning || operation !== null || !overview?.folders.length} onClick={() => void action("reindex")}>Reindex metadata</button>
      <button disabled={scanning || operation !== null || !overview?.folders.length} onClick={() => void action("artwork")}>Reindex artwork</button>
      <button disabled={scanning || operation !== null || !overview?.tracks} onClick={() => void action("repair")}>Repair artwork cache</button>
      {scanning && <button disabled={operation !== null || overview?.scan.state === "cancelling"} onClick={() => void action("cancel")}>Cancel scan</button>}
    </div>
    {overview?.scan.jobId && <p role="status" className="test-note">Scan {overview.scan.state}: {overview.scan.discovered} discovered · {overview.scan.processed} processed · {overview.scan.added} added · {overview.scan.updated} updated · {overview.scan.unchanged} unchanged · {overview.scan.failed} failed · {overview.scan.traversalErrors} traversal errors · {overview.scan.missing} missing · {overview.scan.elapsedMs} ms{overview.scan.skippedSymlinks ? ` · ${overview.scan.skippedSymlinks} links skipped` : ""}</p>}
    {selectedArtwork && <ArtworkPreview trackId={selectedArtwork} revision={revision} />}
    <nav className="library-nav" aria-label="Library views">
      {(["Songs", "Albums", "Artists", "Search", "Recently Added"] as View[]).map((item) => <button key={item} aria-pressed={view === item} onClick={() => choose(item)}>{item}</button>)}
    </nav>
    <label htmlFor="library-search">Search your library</label>
    <input id="library-search" type="search" value={search} onChange={(e) => { setSearch(e.target.value); setOffset(0); }} placeholder="Title, artist, album or file name" />
    {filter && <p><button onClick={() => { setFilter(null); setOffset(0); }}>Back to {view}</button> {filter.label}</p>}
    {loading && <p role="status">Loading…</p>}
    {grouped ? <><ul className="library-list">{groups.map((g) => <li key={`${g.key}/${g.artistKey}`}>
      <Cover hash={g.coverHash} revision={revision} />
      <button className="library-group" onClick={() => { setFilter(view === "Albums" ? { album: g.key, albumArtist: g.artistKey, label: `${g.name || "Unknown album"} · ${g.artist || "Unknown artist"}` } : { artist: g.key, label: g.name || "Unknown artist" }); setOffset(0); }}>
        {g.name || (view === "Albums" ? "Unknown album" : "Unknown artist")}{view === "Albums" ? ` · ${g.artist || "Unknown artist"}` : ""} <small>{g.count} songs</small>
      </button>
    </li>)}</ul>{groups.length === 200 && <p>Showing the first 200 groups. Search to narrow the list.</p>}</> : <>
      <ul className="library-list">{page.tracks.map((track) => <li key={track.id} title={track.path} onDoubleClick={(e) => {
        if (!busy && !track.missing && !track.lastError && !(e.target as Element).closest("button")) play([track.id], false);
      }}>
        <button className="artwork-select" aria-label={`Preview artwork for ${track.title || track.fileName}`} onClick={() => setSelectedArtwork(track.id)}><Cover hash={track.coverHash} revision={revision} /></button>
        <div className="library-track"><strong>{track.title || track.fileName}</strong><span>{track.artist || "Unknown artist"} · {track.album || "Unknown album"}</span>
          {track.missing ? <small>Missing — rescan after reconnecting the folder</small> : track.lastError ? <small className="error">{track.lastError}</small> : <small>{track.codec ?? "Audio"} · {track.sampleRate ? `${track.sampleRate.toLocaleString()} Hz` : ""}</small>}
          <details onDoubleClick={(e) => e.stopPropagation()}><summary>Metadata {track.metadataStatus === "ready" && track.metadataVersion !== overview?.metadataVersion ? "pending" : track.metadataStatus}</summary>
            <small>{track.format ?? "Unknown container"} · {track.codec ?? "Unknown codec"} · {track.sampleRate ?? "?"} Hz · {track.channels ?? "?"} channels · {track.bitsPerSample == null ? "Unknown source bit depth" : `${track.bitsPerSample} bit`} · {track.durationMs == null ? "Unknown duration" : `${(track.durationMs / 1000).toFixed(3)} s`}</small>
            <small>{track.bitrate == null ? "Unknown bitrate" : `${Math.round(track.bitrate / 1000)} kbps${track.bitrateSource === "file_average" ? " (file average, includes tags)" : ""}`}</small>
            <small>Album artist: {track.albumArtist ?? "—"} · Track {track.trackNumber ?? "—"}/{track.trackTotal ?? "—"} · Disc {track.discNumber ?? "—"}/{track.discTotal ?? "—"} · {track.year ?? "—"} · {track.genre ?? "—"}</small>
            <small>Metadata v{track.metadataVersion} · {track.metadataIndexedAt == null ? "Not indexed" : `Last success ${new Date(track.metadataIndexedAt).toLocaleString()}`}</small>
            {track.metadataError && <small className="error">{track.metadataError} · Previous successful values are retained.</small>}
          </details>
        </div>
        <div className="library-actions">
          <button disabled={busy || track.missing || !!track.lastError} onClick={() => play([track.id], false)}>Play</button>
          <button disabled={busy || track.missing || !!track.lastError} onClick={() => play([track.id], true)}>Add</button>
        </div>
      </li>)}</ul>
      {!loading && !page.total && <p>{overview?.folders.length ? "No matching songs." : "Add a folder to build your local music library."}</p>}
      <div className="test-actions">
        <button disabled={busy || !available.length} onClick={() => play(available.map((t) => t.id), true)}>Add this page to Queue</button>
        <button disabled={offset === 0 || loading} onClick={() => setOffset(Math.max(0, offset - 50))}>Previous page</button>
        <button disabled={offset + 50 >= page.total || loading} onClick={() => setOffset(offset + 50)}>Next page</button>
      </div><p className="test-note">{page.total ? `${offset + 1}–${Math.min(offset + 50, page.total)} of ${page.total}` : "0 songs"} · Double-click a song to play.</p>
    </>}
    <details><summary>Source folders and scan warnings</summary>
      <ul>{overview?.folders.map((f) => <li key={f.id}>{f.path} · {scanning && overview.scan.folderId === f.id ? overview.scan.state : f.scanStatus} <button disabled={scanning || operation !== null} onClick={() => void action("rescan", f.id)}>Rescan folder</button>{f.lastError && <p className="error">{f.lastError}</p>}</li>)}</ul>
      {!!overview?.scan.warnings.length && <ul className="warnings">{overview.scan.warnings.map((w, i) => <li key={i}>{w}</li>)}</ul>}
      <p className="test-note">Scans skip symbolic links. Cancel keeps songs already indexed. Incomplete or cancelled jobs preserve unseen records. Nested folders share stable track identities.</p>
    </details>
    {operation === "folder" && <p role="status">Choosing a music folder…</p>}
    {error && <p className="error" role="alert">{error}</p>}
  </section>;
}
