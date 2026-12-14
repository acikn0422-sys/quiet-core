import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { libraryApi, LIBRARY_API_VERSION } from "./queryApi";
import { fileOpenMessage } from "../../fileOpen";

// Deliberately a manual read-only harness. No library pages, playback or queue operations.
export default function QueryDiagnostics() {
  const [result, setResult] = useState<string>("");
  const [busy, setBusy] = useState(false);
  const live = useRef(true);
  const inFlight = useRef(false);
  useEffect(() => { live.current = true; return () => { live.current = false; }; }, []);
  async function run() {
    if (inFlight.current) return;
    inFlight.current = true; setBusy(true);
    try {
      const start = performance.now();
      // Sequential requests respect the bounded query worker. Each response has its own revision.
      const stats = await libraryApi.stats();
      const tracks = await libraryApi.tracks();
      const albums = await libraryApi.albums();
      const artists = await libraryApi.artists();
      const recent = await libraryApi.recentlyAdded({ limit: 1 });
      if ([stats, tracks, albums, artists, recent].some((v) => v.apiVersion !== LIBRARY_API_VERSION)) throw new Error("Unsupported Library API version");
      if (live.current) setResult(JSON.stringify({ elapsedMs: Math.round(performance.now() - start), stats,
        tracks: { total: tracks.total, returned: tracks.items.length, revision: tracks.libraryRevision, firstId: tracks.items[0]?.id ?? null },
        albums: { total: albums.total, returned: albums.items.length, revision: albums.libraryRevision },
        artists: { total: artists.total, returned: artists.items.length, revision: artists.libraryRevision },
        recent: { total: recent.total, revision: recent.libraryRevision, firstId: recent.items[0]?.id ?? null },
      }, null, 2));
    } catch (error) { if (live.current) setResult(fileOpenMessage(error)); }
    finally { inFlight.current = false; if (live.current) setBusy(false); }
  }
  return <details><summary>Library Query API v1 diagnostics</summary>
    <p className="test-note">Read counts and sample IDs from the stored library.</p>
    <button disabled={busy || !isTauri()} onClick={() => void run()}>{busy ? "Querying…" : "Run query diagnostics"}</button>
    {result && <pre aria-live="polite">{result}</pre>}
  </details>;
}
