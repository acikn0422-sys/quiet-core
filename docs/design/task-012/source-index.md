# Source evidence index

2026-10-15 snapshot. 行号供本轮审计定位；后续修改以symbol为准。

## [src/App.tsx](../../../src/App.tsx)
SHA-256 `0cdb74a955b39bdcda639c420e413767a71dcb7967c30bd8fd4d81d59c761d72`

- L14: `export default function App() {`
- L16: `const player = usePlayback(audioPath, setAudioPath);`
- L19: `const [view, setView] = useState<LibraryView | "Sources" | "Diagnostics">("Songs");`
- L25: `{views.map(item => <button key={item} aria-current={view === item ? "page" : undefined} onClick={() => setView(item)}>{item}</button>)}`
- L26: `<div className="nav-sources"><button aria-current={view === "Sources" ? "page" : undefined} onClick={() => setView("Sources")}>Sources</button>`
- L30: `<button className="diagnostics-nav" aria-current={view === "Diagnostics" ? "page" : undefined} onClick={() => setView("Diagnostics")}>Diagnostics / Advanced</button>`

## [src/LibraryShell.css](../../../src/LibraryShell.css)
SHA-256 `733e308b68746028fb2e187488d3041f7042fb91e1affa526d6ef00e89eacc45`

- L25: `.sidebar nav button[aria-current="page"] { background: #29282A; color: var(--accent); border-left-color: var(--accent); }`
- L45: `.song-table tr[aria-current="true"] { background: #302D25; }`
- L46: `.song-table tr[aria-current="true"] .title-button { color: var(--accent); }`
- L83: `.queue-drawer.overlay { position: fixed; margin: 0 0 0 auto; top: 0; right: 0; height: 100dvh; max-height: 100dvh; width: 310px; max-width: 90vw; }`
- L88: `@media (max-width: 1080px) { .library-shell.queue-visible { grid-template-columns: 210px minmax(0,1fr); }.persistent-player { gap: 14px; padding: 10px 14px; grid-template-columns: `
- L89: `@media (max-width: 820px) { .library-shell,.library-shell.queue-visible { grid-template-columns: 164px minmax(0,1fr); grid-template-rows: minmax(0,1fr) 110px; }.sidebar { padding: `

## [src/App.css](../../../src/App.css)
SHA-256 `05e57bc992f4bcc4537b5904eb92d1247d2caba710d0b3a70df4c5297df5e405`

- L25: `@media (max-width: 450px) { dl { grid-template-columns: 115px 1fr; gap: 10px; } }`
- L56: `.queue-entries li[aria-current="true"] .queue-name { color: #d8bf84; }`

## [src/FilePlaybackPanel.tsx](../../../src/FilePlaybackPanel.tsx)
SHA-256 `fbc147fad55a4802327fba16535f97c6f0963f2264c86c0f60c553d3ec6e5657`

- L7: `import { AUDIO_EXTENSIONS, bindNativeDrop, FileOpener, fileOpenMessage } from "./fileOpen";`
- L11: `export type PlaybackStatus = {`
- L23: `export type QueueStatus = QueueView & { player: PlaybackStatus };`
- L31: `export function usePlayback(path: string, setPath: (value: string) => void) {`
- L83: `const stopDrop = isTauri() ? bindNativeDrop<Event<DragDropEvent>>(`
- L109: `frame = requestAnimationFrame(draw);`
- L111: `frame = requestAnimationFrame(draw);`
- L120: `let timer: ReturnType<typeof setTimeout>;`
- L129: `if (live) timer = setTimeout(() => void poll(), 200);`
- L278: `export type PlaybackController = ReturnType<typeof usePlayback>;`

## [src/PersistentPlayer.tsx](../../../src/PersistentPlayer.tsx)
SHA-256 `155a43c0a46e8c8cba58bc8524d0c79b6c8e11d5994c8c04ace4a7d2a7ac993e`

- L8: `export function useCurrentTrack(player: PlaybackController, revision: number) {`
- L20: `export default function PersistentPlayer({ player, track, revision, queueOpen, toggleQueue }: { player: PlaybackController; track: TrackSummary | null; revision: number; queueOpen:`

## [src/VolumeControls.tsx](../../../src/VolumeControls.tsx)
SHA-256 `18efb11da9ede218e7a4f170dc5676738a9114ff49821a6e16f19475f6bb6a26`

- L5: `export default function VolumeControls() {`
- L18: `let timer: ReturnType<typeof setTimeout>;`
- L49: `if (live) timer = setTimeout(() => void poll(), 200);`

## [src/fileOpen.ts](../../../src/fileOpen.ts)
SHA-256 `dba8c54555f08b514deb07040e88824aed47b34802602cd9e06a4bd7441fdad9`

- L2: `export const AUDIO_EXTENSIONS = [`
- L6: `export function fileOpenMessage(cause: unknown): string {`
- L83: `export function bindNativeDrop<E>(register: (handler: (event: E) => void) => Promise<() => void>, handle: (event: E) => void, fail: (error: unknown) => void): () => void {`

## [src/features/library/LibraryBrowser.tsx](../../../src/features/library/LibraryBrowser.tsx)
SHA-256 `52ca51cfcdc754ab3d8a498d898a627c9065fb7b75d86256395f9170a73e917d`

- L7: `export type LibraryView = "Songs" | "Albums" | "Artists" | "Recently Added";`
- L10: `export function PageFooter({ data }: { data: PageState }) {`
- L19: `function QueryState({ data }: { data: PageState }) {`
- L24: `export function SongTable({ tracks, player, query, currentTrack, revision, recent = false }: { tracks: TrackSummary[]; player: PlaybackController; query: TrackQuery; currentTrack: `
- L30: `aria-current={currentTrack?.id === track.id ? "true" : undefined} onClick={() => setSelected(track.id)} onDoubleClick={e => { if (!(e.target as Element).closest("button")) play(tra`
- L32: `<button className="title-button" title={track.title} disabled={!track.available || player.busy} onClick={() => setSelected(track.id)} onDoubleClick={() => play(track)} onKeyDown={e`
- L40: `function AlbumCards({ items, revision, choose }: { items: AlbumSummary[]; revision: number; choose: (album: AlbumSummary) => void }) {`
- L46: `export default function LibraryBrowser({ view, revision, player, currentTrack }: Props) {`
- L55: `useEffect(() => { const timer = setTimeout(() => setSearch(input), 200); return () => clearTimeout(timer); }, [input]);`
- L63: `{(album || artist) && <button onClick={() => { if (album) setAlbum(null); else setArtist(null); setInput(""); setSearch(""); }}>Back to {album && artist ? artist.name : view}</butt`
- L80: `function Tracks({ query, revision, player, currentTrack, view }: { query: TrackQuery; revision: number; player: PlaybackController; currentTrack: TrackSummary | null; view: Library`
- L87: `function Albums({ query, revision, choose }: { query: GroupQuery; revision: number; choose: (a: AlbumSummary) => void }) {`
- L91: `function Artists({ query, revision, choose }: { query: GroupQuery; revision: number; choose: (a: ArtistSummary) => void }) {`

## [src/features/library/useSources.tsx](../../../src/features/library/useSources.tsx)
SHA-256 `04eadb8b2c75acea22706b4a14b896968d7e24f6c197bbb1a681915156a3a044`

- L7: `export type Scan = { jobId: string; state: string; discovered: number; processed: number; added: number; updated: number; unchanged: number; failed: number; traversalErrors: number`
- L8: `export type Overview = { tracks: number; available: number; missing: number; failed: number; scan: Scan; folders: { id: number; path: string; scanStatus: string; lastError: string `
- L9: `export function useSources() {`
- L19: `let active = true, timer: ReturnType<typeof setTimeout>;`
- L32: `finally { if (active) timer = setTimeout(() => void poll(), 1000); }`
- L57: `export type SourcesController = ReturnType<typeof useSources>;`
- L58: `export function Sources({ sources }: { sources: SourcesController }) {`

## [src/features/library/useLibraryPage.ts](../../../src/features/library/useLibraryPage.ts)
SHA-256 `eb1df308172bf122b4907881f68000680989b2a3e1261f32c2a25ecf8ff6f010`

- L6: `export function useLibraryPage<T>(queryKey: string, revision: number, read: (offset: number) => Promise<Page<T>>) {`

## [src/features/library/ArtworkPreview.tsx](../../../src/features/library/ArtworkPreview.tsx)
SHA-256 `ce3ddb51f2af12491ed517fa1ade69d7deb0e6af2a9b2818987893eb4b9722c1`

- L4: `export type Artwork = { trackId: string; artworkId: string | null; status: string; error: string | null; path: string | null; width: number | null; height: number | null; thumbnail`
- L6: `export function ArtworkImage({ url, label = "Album artwork", large = false }: { url: string | null; label?: string; large?: boolean }) {`
- L14: `export function Cover({ hash, revision }: { hash: string | null; revision: number }) {`
- L26: `export function ArtworkPreview({ trackId, revision }: { trackId: string; revision: number }) {`
- L31: `let timer: ReturnType<typeof setTimeout>;`
- L38: `if (value.status === "repairing" || value.status === "cache_missing") timer = setTimeout(() => void read(), 1000);`

## [src/features/library/queryApi.ts](../../../src/features/library/queryApi.ts)
SHA-256 `dfd47ee2621a2f69d34a3021d9d6fdf17a878d616542785c82aabb2eebbd9d1d`

- L4: `export const LIBRARY_API_VERSION = 1;`
- L5: `export type AvailabilityFilter = "available" | "present" | "missing" | "error" | "all";`
- L6: `export type TrackSort = "title" | "artist" | "album" | "duration" | "dateAdded" | "albumOrder";`
- L7: `export type SortDirection = "asc" | "desc";`
- L8: `export type GroupSort = "name" | "trackCount" | "duration";`
- L9: `export type TrackQuery = {`
- L14: `export type GroupQuery = {`
- L18: `export type ArtworkReference = {`
- L21: `export type TrackSummary = {`
- L27: `export type RawTrack = {`
- L38: `export type TrackDetail = { apiVersion: number; libraryRevision: number; summary: TrackSummary; raw: RawTrack };`
- L39: `export type AlbumSummary = {`
- L43: `export type ArtistSummary = {`
- L47: `export type Page<T> = { apiVersion: number; libraryRevision: number; items: T[]; total: number; limit: number; offset: number };`
- L48: `export type LibraryStats = {`
- L55: `export const libraryApi = {`

## [src/features/library/LibraryPanel.tsx](../../../src/features/library/LibraryPanel.tsx)
SHA-256 `7e205a4c8733d1ea06fcdaf878397fe9f3d87ac7319e731e404449babd30a4db`

- L27: `export default function LibraryPanel({ busy, play }: { busy: boolean; play: (ids: string[], append: boolean) => void }) {`
- L29: `const [view, setView] = useState<View>("Songs");`
- L50: `let timer: ReturnType<typeof setTimeout>;`
- L63: `finally { if (active) timer = setTimeout(() => void poll(), 700); }`
- L73: `const timer = setTimeout(() => {`
- L131: `{filter && <p><button onClick={() => { setFilter(null); setOffset(0); }}>Back to {view}</button> {filter.label}</p>}`
- L139: `<ul className="library-list">{page.tracks.map((track) => <li key={track.id} title={track.path} onDoubleClick={(e) => {`
- L145: `<details onDoubleClick={(e) => e.stopPropagation()}><summary>Metadata {track.metadataStatus === "ready" && track.metadataVersion !== overview?.metadataVersion ? "pending" : track.m`

## [src/features/queue/QueueDrawer.tsx](../../../src/features/queue/QueueDrawer.tsx)
SHA-256 `000221462ae4456ad37f67592d5e9753553860f69e93ec1a8cad81700026c059`

- L4: `export default function QueueDrawer({ open, close, player }: { open: boolean; close: () => void; player: PlaybackController }) {`
- L17: `if (open) { if (narrow) element.showModal(); else element.show(); }`

## [src/features/queue/QueuePanel.tsx](../../../src/features/queue/QueuePanel.tsx)
SHA-256 `0b5d6fb0f07c9c11cb7337310fa3c4f38af534b21de172fcb1b629c9136cf39b`

- L2: `export type QueueEntry = { id: string; path: string; displayName: string; library: TrackSummary | null };`
- L3: `export type QueueView = {`
- L14: `export default function QueuePanel({ queue, busy, action, addFiles }: Props) {`
- L29: `aria-current={queue.currentEntry === entry.id ? "true" : undefined}`
- L30: `onDoubleClick={(event) => {`

## [src-tauri/src/commands/library.rs](../../../src-tauri/src/commands/library.rs)
SHA-256 `671419dac32dafa2f8dc3fc6dab1630565b2d665da10e83f069eece440d063fa`

- L21: `pub async fn library_query(query: LibraryQuery, state: State<'_>) -> Result<LibraryPage> {`
- L25: `pub async fn library_groups(`
- L33: `pub async fn library_overview(state: State<'_>) -> Result<LibraryOverview> {`
- L37: `pub async fn library_add_folder(path: String, state: State<'_>) -> Result<ScanStatus> {`
- L41: `pub async fn library_rescan(folder_id: Option<i64>, state: State<'_>) -> Result<ScanStatus> {`
- L45: `pub async fn library_reindex_metadata(`
- L52: `pub async fn library_cancel_scan(job_id: String, state: State<'_>) -> Result<ScanStatus> {`
- L56: `pub async fn library_cover(hash: String, state: State<'_>) -> Result<String> {`
- L60: `pub async fn library_play(`
- L79: `pub async fn library_get_track_artwork(track_id: String, state: State<'_>) -> Result<TrackArtwork> {`
- L83: `pub async fn library_artwork_status(state: State<'_>) -> Result<ArtworkStatus> {`
- L87: `pub async fn library_reindex_artwork(`
- L94: `pub async fn library_repair_artwork_cache(state: State<'_>) -> Result<ScanStatus> {`
- L101: `pub async fn library_query_tracks(`
- L108: `pub async fn library_query_albums(`
- L115: `pub async fn library_query_artists(`
- L122: `pub async fn library_query_album_tracks(`
- L130: `pub async fn library_query_artist_tracks(`
- L138: `pub async fn library_get_track(track_id: String, state: State<'_>) -> Result<TrackDetail> {`
- L142: `pub async fn library_recently_added(`
- L149: `pub async fn library_stats(state: State<'_>) -> Result<LibraryStats> {`
- L153: `pub async fn library_revision(state: State<'_>) -> Result<u64> {`
- L159: `pub async fn library_queue(`
- L205: `pub async fn library_query_artist_albums(`
- L213: `pub async fn library_queue_track(`

## [src-tauri/src/commands/queue.rs](../../../src-tauri/src/commands/queue.rs)
SHA-256 `2377e0b9baefe3e483525a8bd2362bad099bcf3c042ff8b718a667a421b4db4b`

- L15: `pub async fn $name(`
- L28: `pub async fn $name(`
- L40: `pub async fn queue_move(`
- L48: `pub async fn queue_clear(coordinator: Coordinator<'_>) -> Result<QueueStatus, DecodeError> {`
- L52: `pub async fn queue_status(coordinator: Coordinator<'_>) -> Result<QueueStatus, DecodeError> {`
- L56: `pub async fn player_next(`
- L63: `pub async fn player_previous(coordinator: Coordinator<'_>) -> Result<QueueStatus, DecodeError> {`
- L67: `pub async fn player_set_shuffle(`
- L74: `pub async fn player_set_repeat(`

## [src-tauri/src/commands/audio.rs](../../../src-tauri/src/commands/audio.rs)
SHA-256 `e9873ed2c72487bc477b4ede39bbedd47c81c39b961ab085ecf492f0d52fb0ae`

- L13: `pub async fn audio_output_devices() -> Result<AudioDeviceList, String> {`
- L42: `pub async fn $name(coordinator: Coordinator<'_>) -> Result<TestToneStatus, String> {`
- L52: `pub async fn player_play(`
- L64: `pub async fn $name(coordinator: Coordinator<'_>) -> Result<PlaybackStatus, String> {`
- L80: `pub async fn player_seek(`
- L90: `pub async fn player_set_volume(`
- L97: `pub async fn player_set_muted(`
- L104: `pub async fn player_volume_status(coordinator: Coordinator<'_>) -> Result<VolumeStatus, String> {`
- L108: `pub async fn start_file_playback(`

## [src-tauri/tauri.conf.json](../../../src-tauri/tauri.conf.json)
SHA-256 `b8ae90dbcefc9a307184840553de18c36b4da91838e573961d41a8464a8c0abc`

- L19: `"minWidth": 720,`
- L20: `"minHeight": 580`
