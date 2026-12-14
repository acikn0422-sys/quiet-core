import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { fileOpenMessage } from "../../fileOpen";
import { libraryApi } from "./queryApi";
import { retryRead } from "./pageState";
export type Scan = { jobId: string; state: string; visited: number; probed: number; unchanged: number; updated: number; discovered: number; processed: number; added: number; failed: number; traversalErrors: number; elapsedMs: number; folderId: number | null;
  errors: number; missing: number; skippedSymlinks: number; warnings: string[]; currentPath: string | null };
export type Overview = { artwork: { ready: number; none: number; pending: number; errors: number; images: number; missingCache: number; extractionVersion: number; thumbnailVersion: number }; metadataReady: number; metadataPending: number; metadataErrors: number; metadataVersion: number; tracks: number; available: number; missing: number; failed: number; scan: Scan;
  folders: { id: number; path: string; lastError: string | null; scanStatus: string }[] };
export function useSources() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [operation, setOperation] = useState(false);
  const working = useRef(false);
  const actionError = useRef(false);
  const lifetime = useRef(0);
  useEffect(() => {
    const life = ++lifetime.current;
    let active = true, timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const next = await invoke<Overview>("library_overview");
        if (!active) return;
        setOverview(previous => JSON.stringify(previous) === JSON.stringify(next) ? previous : next);
        // Invalidate after the job settles. Page revision guards cover intervening manual reads.
        if (!["scanning", "cancelling"].includes(next.scan.state)) {
          const rev = await retryRead(libraryApi.revision, () => active);
          if (active) setRevision(rev);
        }
        if (active && !working.current && !actionError.current) setError(null);
      } catch (cause) { if (active) setError(fileOpenMessage(cause)); }
      finally { if (active) timer = setTimeout(() => void poll(), 1000); }
    };
    if (isTauri()) void poll();
    return () => { active = false; clearTimeout(timer); if (lifetime.current === life) ++lifetime.current; };
  }, []);
  const scanning = ["scanning", "cancelling"].includes(overview?.scan.state ?? "");
  async function action(command: "folder" | "rescan" | "cancel", folderId?: number) {
    if (working.current) return;
    working.current = true; actionError.current = false; setOperation(true); setError(null);
    const life = lifetime.current;
    try {
      if (!isTauri()) throw new Error("Open the desktop app to manage your music sources.");
      if (command === "folder") {
        const path = await open({ title: "Add Music Folder", directory: true, multiple: false });
        if (life !== lifetime.current || typeof path !== "string") return;
        await invoke("library_add_folder", { path });
      } else if (command === "cancel") await invoke("library_cancel_scan", { jobId: overview?.scan.jobId });
      else await invoke("library_rescan", { folderId: folderId ?? null });
      const next = await invoke<Overview>("library_overview");
      if (life === lifetime.current) setOverview(previous => JSON.stringify(previous) === JSON.stringify(next) ? previous : next);
    } catch (cause) { actionError.current = true; if (life === lifetime.current) setError(fileOpenMessage(cause)); }
    finally { working.current = false; if (life === lifetime.current) setOperation(false); }
  }
  return { overview, revision, error, scanning, operation, action };
}
export type SourcesController = ReturnType<typeof useSources>;
export function Sources({ sources }: { sources: SourcesController }) {
  return <div className="sources-view"><h1>Sources</h1><p>Add a music folder to index files locally. Reconnect an offline drive, then rescan its folder.</p>
    <div className="toolbar"><button disabled={sources.scanning || sources.operation} onClick={() => void sources.action("folder")}>Add Music Folder</button>
      <button disabled={sources.scanning || sources.operation || !sources.overview?.folders.length} onClick={() => void sources.action("rescan")}>Rescan all</button></div>
    {sources.error && <p className="error" role="alert">{sources.error}</p>}
    <ul className="source-list">{sources.overview?.folders.map(f => <li key={f.id}><strong>{f.path}</strong><span>{f.scanStatus}</span>
      <button disabled={sources.scanning || sources.operation} onClick={() => void sources.action("rescan", f.id)}>Rescan folder</button>{f.lastError && <p className="error">{f.lastError}</p>}</li>)}</ul>
    {!sources.overview?.folders.length && <p>No source folders yet.</p>}
    {!!sources.overview?.scan.warnings.length && <ul className="warnings">{sources.overview.scan.warnings.map((w, i) => <li key={i}>{w}</li>)}</ul>}
  </div>;
}
