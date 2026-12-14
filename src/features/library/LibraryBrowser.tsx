import { Fragment, useEffect, useRef, useState } from "react";
import PlayerIcon from "../../playback/PlayerIcon";
import { formatPlaybackTime } from "../../playback/presentation";
import type { PlaybackController } from "../../FilePlaybackPanel";
import { ArtworkImage, Cover } from "./ArtworkPreview";
import { libraryApi, type AlbumSummary, type ArtistSummary, type TrackSummary, type TrackQuery, type GroupQuery, type TrackSort, type AvailabilityFilter, type GroupSort } from "./queryApi";
import { useLibraryPage } from "./useLibraryPage";
import { dateAddedLabel, recentMonth, validAddedDate } from "./pageState";
export type LibraryView = "Songs" | "Albums" | "Artists" | "Recently Added";
type Props = { view: LibraryView; revision: number; player: PlaybackController; currentTrack: TrackSummary | null };
type PageState = ReturnType<typeof useLibraryPage<unknown>>;
export function PageFooter({ data }: { data: PageState }) {
  return <div className="page-footer">
    <span>{data.page ? `${data.page.total ? data.offset + 1 : 0}–${data.offset + data.page.items.length} of ${data.page.total}` : ""}</span>
    <button disabled={data.loading || data.offset === 0} onClick={() => data.setOffset(Math.max(0, data.offset - 100))}>Previous page</button>
    <button disabled={data.loading || !data.page || data.offset + 100 >= data.page.total} onClick={() => data.setOffset(data.offset + 100)}>Next page</button>
    <button disabled={data.loading} onClick={data.retry}>Refresh</button>
    {data.notice && <small role="status">{data.notice}</small>}
  </div>;
}
function QueryState({ data, filtered = false, clear }: { data: PageState; filtered?: boolean; clear?: () => void }) {
  return <>{data.loading && <p className="library-state" role="status">Loading library…</p>}
    {data.error && <div className="library-state error" role="alert">{data.error} <button onClick={data.retry}>Retry</button></div>}
    {data.page?.total === 0 && <div className="library-state" role="status"><h2>{filtered ? "No matching items" : "Nothing here yet"}</h2><p>{filtered ? "Try another search or availability filter." : "Add a music folder in Sources to build your library."}</p>{filtered && clear && <button onClick={clear}>Clear search and filters</button>}</div>}</>;
}
function TrackRow({ track, selected, current, player, query, revision, recent, select }: {
  track: TrackSummary; selected: boolean; current: boolean; player: PlaybackController;
  query: TrackQuery; revision: number; recent: boolean; select: () => void;
}) {
  const state = player.playback?.state;
  const disabled = !track.available || player.busy || state === "loading";
  function play() {
    if (!disabled) void player.control("library_queue", undefined, {
      selection: { kind: "query", query }, mode: "replace", startTrackId: track.id,
    });
  }
  function enqueue(mode: "next" | "append") {
    if (!disabled) void player.control("library_queue", undefined, {
      selection: { kind: "tracks", trackIds: [track.id] }, mode, startTrackId: null,
    });
  }
  return <tr className={`${selected ? "selected " : ""}${track.available ? "" : "unavailable"}`}
    aria-current={current || undefined} onFocus={select} onClick={select} onDoubleClick={play}>
    <td><div className="song-title">
      <button className="artwork-play" title="Play now" aria-label={`Play now: ${track.title}`} disabled={disabled}
        onClick={e => { e.stopPropagation(); if (e.detail < 2) play(); }} onDoubleClick={e => e.stopPropagation()}>
        <Cover hash={track.artwork?.id ?? null} revision={revision} />
        <span className="artwork-overlay"><PlayerIcon name="play" /></span>
      </button>
      <div className="text-stack"><div className="title-line">
        {current && <span className="track-status" data-state={state}>
          <span className="sr-only">{state === "playing" ? "Playing" : state === "paused" ? "Paused" : "Current track"}</span>
          <i /><i /><i />
        </span>}
        <button className="title-button" title={track.title} aria-pressed={selected}
          onKeyDown={e => { if (e.key === "Enter") { e.preventDefault(); if (!e.repeat) play(); } }}>
          {query.albumKey && <span className="track-number">{track.discNumber ?? "—"}.{track.trackNumber ?? "—"} </span>}{track.title}
        </button>
      </div><span title={track.artist}>{track.artist}</span>
        {!track.available && <small>Unavailable ({track.availability}) · reconnect / rescan source</small>}
        {recent && <time dateTime={validAddedDate(track.dateAdded)?.toISOString()} title={dateAddedLabel(track.dateAdded)}>Added {validAddedDate(track.dateAdded)?.toLocaleDateString() ?? "Unknown date"}</time>}
      </div>
    </div></td>
    <td className="album-cell" title={track.album}>{track.album}</td>
    <td className="duration">{formatPlaybackTime(track.durationMs)}</td>
    <td><div className="row-actions" onClick={e => e.stopPropagation()} onDoubleClick={e => e.stopPropagation()}>
      <button disabled={disabled} title="Play next" aria-label={`Play next: ${track.title}`} onClick={() => enqueue("next")}><PlayerIcon name="play-next" /></button>
      <button disabled={disabled} title="Add to queue" aria-label={`Add to queue: ${track.title}`} onClick={() => enqueue("append")}><PlayerIcon name="queue-add" /></button>
    </div></td>
  </tr>;
}
export function SongTable({ tracks, player, query, currentTrack, revision, recent = false }: { tracks: TrackSummary[]; player: PlaybackController; query: TrackQuery; currentTrack: TrackSummary | null; revision: number; recent?: boolean }) {
  const [selected, setSelected] = useState<string | null>(null);
  return <div className="song-table-scroll"><table className="song-table" aria-label="Songs">
    <thead><tr><th scope="col">Title / Artist</th><th scope="col">Album</th><th scope="col">Time</th><th scope="col"><span className="sr-only">Actions</span></th></tr></thead>
    <tbody>{tracks.map((track, index) => <Fragment key={track.id}>
      {recent && (index === 0 || recentMonth(tracks[index - 1].dateAdded).key !== recentMonth(track.dateAdded).key) &&
        <tr className="recent-month"><th scope="rowgroup" colSpan={4}>{recentMonth(track.dateAdded).label}</th></tr>}
      <TrackRow {...{ track, player, query, revision, recent }} selected={selected === track.id}
        current={currentTrack?.id === track.id} select={() => setSelected(track.id)} />
    </Fragment>)}</tbody>
  </table></div>;
}
function AlbumCards({ items, revision, choose }: { items: AlbumSummary[]; revision: number; choose: (album: AlbumSummary) => void }) {
  return <div className="album-grid">{items.map(album => <button className="album-card" key={album.key} onClick={() => choose(album)} title={`${album.name} · ${album.albumArtist}`}>
    {album.artwork ? <Cover hash={album.artwork.id} revision={revision} /> : <ArtworkImage url={null} />}
    <strong>{album.name}</strong><span>{album.albumArtist}</span><small>{album.trackCount} songs</small>
  </button>)}</div>;
}
export default function LibraryBrowser({ view, revision, player, currentTrack }: Props) {
  const [album, setAlbum] = useState<AlbumSummary | null>(null);
  const [artist, setArtist] = useState<ArtistSummary | null>(null);
  const [input, setInput] = useState("");
  const [search, setSearch] = useState("");
  const [availability, setAvailability] = useState<AvailabilityFilter>("all");
  const [sort, setSort] = useState<TrackSort>("title");
  const [groupSort, setGroupSort] = useState<GroupSort>("name");
  const [direction, setDirection] = useState<"asc" | "desc">("asc");
  useEffect(() => { const timer = setTimeout(() => setSearch(input), 200); return () => clearTimeout(timer); }, [input]);
  const trackMode = view === "Songs" || view === "Recently Added" || !!album || !!artist;
  const query: TrackQuery = { availability, sort: album ? "albumOrder" : view === "Recently Added" ? "dateAdded" : sort, direction: album ? "asc" : view === "Recently Added" ? "desc" : direction, search, albumKey: album?.key ?? null, artistKey: album ? null : artist?.key ?? null };
  const groupQuery: GroupQuery = { availability, sort: groupSort, direction };
  const directionLabel = direction === "asc" ? "Sorted ascending. Switch to descending" : "Sorted descending. Switch to ascending";
  const name = album?.name ?? artist?.name ?? view;
  const parentInput = useRef("");
  const parentFilters = useRef({ availability, sort, groupSort, direction });
  const rootGroups = useRef(groupQuery);
  const artistGroups = useRef(groupQuery);
  const artistTracks = useRef(query);
  const artistScroll = useRef(0);
  const scrollPosition = useRef(0);
  const selectAlbum = (value: AlbumSummary) => { parentInput.current = input; parentFilters.current = { availability, sort, groupSort, direction }; artistTracks.current = query; artistGroups.current = groupQuery; if (!artist) rootGroups.current = groupQuery; scrollPosition.current = document.getElementById("library-main")?.scrollTop ?? 0; setAlbum(value); setInput(""); setSearch(""); document.getElementById("library-main")?.scrollTo(0, 0); };
  const clear = () => { setInput(""); setSearch(""); setAvailability("all"); };
  const back = () => { if (album) { setAlbum(null); setInput(parentInput.current); setSearch(parentInput.current); setAvailability(parentFilters.current.availability); setSort(parentFilters.current.sort); setGroupSort(parentFilters.current.groupSort); setDirection(parentFilters.current.direction); } else { setArtist(null); setInput(""); setSearch(""); setAvailability(rootGroups.current.availability ?? "all"); setGroupSort(rootGroups.current.sort ?? "name"); setDirection(rootGroups.current.direction ?? "asc"); scrollPosition.current = artistScroll.current; } requestAnimationFrame(() => document.getElementById("library-main")?.scrollTo(0, scrollPosition.current)); };
  return <div className="library-browser"><div className="page-heading"><div><p className="eyebrow">LOCAL LIBRARY</p><h1 title={name}>{name}</h1>
      {album && <p>{album.albumArtist} · {album.trackCount} songs</p>}{artist && !album && <p>{artist.trackCount} songs · {artist.albumCount} albums</p>}</div>
      {(album || artist) && <button onClick={back}>Back to {album && artist ? artist.name : view}</button>}</div>
    {album && <div className="album-heading"><Cover hash={album.artwork?.id ?? null} revision={revision} /><div className="toolbar">
      <button disabled={player.busy} onClick={() => void player.control("library_queue", undefined, { selection: { kind: "query", query: { albumKey: album.key, sort: "albumOrder", availability } }, mode: "replace", startTrackId: null })}>Play Album</button>
      <button disabled={player.busy} onClick={() => void player.control("library_queue", undefined, { selection: { kind: "query", query: { albumKey: album.key, sort: "albumOrder", availability } }, mode: "append", startTrackId: null })}>Add Album to Queue</button>
    </div></div>}
    <div className="filters">{trackMode && <label className="search-label">Search songs
      <span className="filter-input"><PlayerIcon name="search" />
        <input type="search" value={input} maxLength={512} placeholder="Title, artist, album…" onChange={e => setInput(e.target.value)} />
      </span></label>}
      <label>Show<span className="filter-select">
        <select value={availability} onChange={e => setAvailability(e.target.value as AvailabilityFilter)}>
          <option value="all">All indexed</option><option value="available">Available</option>
          <option value="missing">Missing</option><option value="error">Needs attention</option>
        </select><PlayerIcon name="chevron" />
      </span></label>
      {!album && view !== "Recently Added" && <><label>Sort<span className="filter-select">
        <select value={trackMode ? sort : groupSort} onChange={e => trackMode ? setSort(e.target.value as TrackSort) : setGroupSort(e.target.value as GroupSort)}>
          {(trackMode ? ["title", "artist", "album", "duration", "dateAdded"] : ["name", "trackCount", "duration"]).map(s => <option key={s} value={s}>{({ title: "Title", artist: "Artist", album: "Album", duration: "Duration", dateAdded: "Date added", name: "Name", trackCount: "Song count" } as Record<string, string>)[s]}</option>)}
        </select><PlayerIcon name="chevron" />
      </span></label><button className="sort-direction" aria-label={directionLabel} title={directionLabel} onClick={() => setDirection(d => d === "asc" ? "desc" : "asc")}>
        <PlayerIcon name={direction === "asc" ? "sort-asc" : "sort-desc"} />
      </button></>}
    </div>
    {input !== search && <p role="status">Waiting for search…</p>}
    {artist && <div hidden={!!album}><ArtistAlbums artist={artist} query={album ? artistGroups.current : groupQuery} revision={revision} choose={selectAlbum} /></div>}
    {trackMode && !artist && <Tracks key={`${view}/${album?.key}`} {...{ player, currentTrack, query, revision, clear }} view={view} />}
    {artist && <div hidden={!!album}><Tracks key={artist.key} player={player} currentTrack={currentTrack} query={album ? artistTracks.current : query} revision={revision} clear={clear} view={view} /></div>}
    {artist && album && <Tracks key={album.key} {...{ player, currentTrack, query, revision, clear, view }} />}
    {view === "Albums" && <div hidden={!!album}><Albums query={album ? rootGroups.current : groupQuery} revision={revision} choose={selectAlbum} clear={clear} /></div>}
    {view === "Artists" && <div hidden={!!artist}><Artists query={artist ? rootGroups.current : groupQuery} revision={revision} choose={value => { rootGroups.current = groupQuery; artistScroll.current = document.getElementById("library-main")?.scrollTop ?? 0; scrollPosition.current = document.getElementById("library-main")?.scrollTop ?? 0; setArtist(value); document.getElementById("library-main")?.scrollTo(0, 0); }} clear={clear} /></div>}
    {trackMode && <p className="test-note">Double-click a song or press Enter on its title to play the full filtered list from that song. “Play Next” inserts one song after the current entry. Unavailable files stay indexed.</p>}
  </div>;
}
function Tracks({ query, revision, player, currentTrack, view, clear }: { query: TrackQuery; revision: number; player: PlaybackController; currentTrack: TrackSummary | null; view: LibraryView; clear: () => void }) {
  const data = useLibraryPage(JSON.stringify(query), revision, offset => {
    const q = { ...query, limit: 100, offset };
    return query.albumKey ? libraryApi.albumTracks(query.albumKey, q) : query.artistKey ? libraryApi.artistTracks(query.artistKey, q) : view === "Recently Added" ? libraryApi.recentlyAdded(q) : libraryApi.tracks(q);
  });
  return <><QueryState data={data} filtered={!!query.search || query.availability !== "all"} clear={clear} />{data.page && <SongTable tracks={data.page.items} {...{ query, player, currentTrack, revision }} recent={view === "Recently Added"} />}<PageFooter data={data} /></>;
}
function Albums({ query, revision, choose, clear }: { query: GroupQuery; revision: number; choose: (a: AlbumSummary) => void; clear: () => void }) {
  const data = useLibraryPage(JSON.stringify(query), revision, offset => libraryApi.albums({ ...query, offset, limit: 100 }));
  return <><QueryState data={data} filtered={query.availability !== "all"} clear={clear} /><AlbumCards items={data.page?.items ?? []} {...{ revision, choose }} /><PageFooter data={data} /></>;
}
function Artists({ query, revision, choose, clear }: { query: GroupQuery; revision: number; choose: (a: ArtistSummary) => void; clear: () => void }) {
  const data = useLibraryPage(JSON.stringify(query), revision, offset => libraryApi.artists({ ...query, offset, limit: 100 }));
  return <><QueryState data={data} filtered={query.availability !== "all"} clear={clear} /><ul className="artist-list">{data.page?.items.map(artist => <li key={artist.key}><button onClick={() => choose(artist)}><span className="artist-initial" aria-hidden="true">{Array.from(artist.name)[0]}</span><span title={artist.name}>{artist.name}</span><small>{artist.trackCount} songs · {artist.albumCount} albums</small><span aria-hidden="true">›</span></button></li>)}</ul><PageFooter data={data} /></>;
}
function ArtistAlbums({ artist, query, revision, choose }: { artist: ArtistSummary; query: GroupQuery; revision: number; choose: (a: AlbumSummary) => void }) {
  const data = useLibraryPage(`${artist.key}/${JSON.stringify(query)}`, revision, offset => libraryApi.artistAlbums(artist.key, { ...query, offset, limit: 100 }));
  return <section className="artist-albums"><h2>Albums</h2><p className="test-note">Counts reflect this artist’s songs. Opening an album shows the full album.</p><QueryState data={data} /><AlbumCards items={data.page?.items ?? []} {...{ revision, choose }} /><PageFooter data={data} /><h2>Songs</h2></section>;
}
