import { useEffect, useState } from "react";
import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";

export type Artwork = { trackId: string; artworkId: string | null; status: string; error: string | null; path: string | null; width: number | null; height: number | null; thumbnailVersion: number };

export function ArtworkImage({ url, label = "Album artwork", large = false, loading = false }: { url: string | null; label?: string; large?: boolean; loading?: boolean }) {
  const [failed, setFailed] = useState<string | null>(null);
  const [loaded, setLoaded] = useState<string | null>(null);
  const className = large ? "artwork-preview-image" : "library-cover";
  return url && failed !== url
    ? <img className={className} src={url} alt={label} aria-busy={loaded !== url} onLoad={() => setLoaded(url)} onError={() => setFailed(url)} />
    : <span className={`${className} library-placeholder`} role="img" aria-label={loading ? "Loading artwork" : "Artwork unavailable"} aria-busy={loading}>{loading ? "…" : "♫"}</span>;
}

export function Cover({ hash, revision }: { hash: string | null; revision: number }) {
  const [url, setUrl] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    let live = true;
    setUrl(null); setLoading(!!hash && isTauri());
    if (hash && isTauri()) void invoke<string>("library_cover", { hash })
      .then((path) => { if (live) { setUrl(`${convertFileSrc(path)}?revision=${revision}`); setLoading(false); } }).catch(() => { if (live) setLoading(false); });
    return () => { live = false; };
  }, [hash, revision]);
  return <ArtworkImage key={`${hash}/${revision}`} url={url} loading={loading} />;
}

export function ArtworkPreview({ trackId, revision }: { trackId: string; revision: number }) {
  const [artwork, setArtwork] = useState<Artwork | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    setArtwork(null); setFailure(null);
    const read = async () => {
      try {
        const value = await invoke<Artwork>("library_get_track_artwork", { trackId });
        if (!live) return;
        setArtwork(value);
        if (value.status === "repairing" || value.status === "cache_missing") timer = setTimeout(() => void read(), 1000);
      } catch { if (live) setFailure("Artwork unavailable. You can retry with Repair artwork cache."); }
    };
    if (isTauri()) void read();
    return () => { live = false; clearTimeout(timer); };
  }, [trackId, revision]);
  const url = artwork?.path ? `${convertFileSrc(artwork.path)}?revision=${revision}` : null;
  return <div className="artwork-preview" aria-label="Selected track artwork">
    <ArtworkImage key={`${trackId}/${revision}`} url={url} large />
    <div><p>Artwork: {artwork?.status ?? "loading"}{artwork?.width ? ` · ${artwork.width} × ${artwork.height}` : ""}</p>
      {(failure || artwork?.error) && <small role="status">{failure || artwork?.error}</small>}
      {artwork?.status === "none" && <small>No embedded front cover.</small>}
    </div>
  </div>;
}
