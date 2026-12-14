import { memo, useState } from "react";
import "../styles/index.css";
import AudioPanel from "../AudioPanel";
import DecodeTestPanel from "../DecodeTestPanel";
import CoreDiagnostics from "../CoreDiagnostics";
import type { PlaybackController } from "../FilePlaybackPanel";
import LibraryBrowser, { type LibraryView } from "../features/library/LibraryBrowser";
import LibraryPanel from "../features/library/LibraryPanel";
import { Sources, type SourcesController } from "../features/library/useSources";
import PlayerIcon, { type PlayerIconName } from "../playback/PlayerIcon";
import PersistentPlayer from "../PersistentPlayer";
import type { TrackSummary } from "../features/library/queryApi";
import UtilityPanel from "./UtilityPanel";
import { WidgetHost } from "../widgets/WidgetHost";
import { WidgetDiagnostics, useWidgetRuntime } from "../widgets/WidgetRuntime";
import { queueToggleOpens } from "../playback/presentation";
import IslandSettings from "../island/IslandSettings";
const views: LibraryView[] = ["Songs", "Albums", "Artists", "Recently Added"];
const navIcons: Record<LibraryView, PlayerIconName> = { Songs: "songs", Albums: "albums", Artists: "artists", "Recently Added": "recent" };
const StableLibraryBrowser = memo(LibraryBrowser, (a, b) => a.view === b.view && a.revision === b.revision && a.currentTrack === b.currentTrack && a.player.busy === b.player.busy && a.player.control === b.player.control && a.player.playback?.state === b.player.playback?.state && a.player.queue?.currentEntry === b.player.queue?.currentEntry);
export default function AppShell({ player, sources, currentTrack, audioPath, setAudioPath }: {
  player: PlaybackController; sources: SourcesController; currentTrack: TrackSummary | null; audioPath: string; setAudioPath: (value: string) => void;
}) {
  const [view, setView] = useState<LibraryView | "Sources" | "Diagnostics">("Songs");
  const [queueOpen, setQueueOpen] = useState(false);
  const { preferences, update } = useWidgetRuntime();
  function toggleQueue() {
    const open = queueToggleOpens(queueOpen, preferences.activeTab);
    if (open && preferences.activeTab !== 'queue') update(p => ({ ...p, activeTab: 'queue' }));
    setQueueOpen(open);
  }
  const closeQueue = () => setQueueOpen(false);
  const { overview } = sources;
  const scanProblem = sources.error || overview?.scan.state === "failed";
  const statusKind = scanProblem ? "error" : sources.scanning ? "scanning" : overview?.missing ? "missing" : overview ? "ready" : "offline";
  const failure = player.error ?? player.queue?.lastError ?? player.playback?.lastError ?? player.playback?.error;
  return <div className={`library-shell ${queueOpen ? "queue-visible" : ""}`}>
    <aside className="sidebar">
      <div className="brand">QUIET CORE<small>LOCAL MUSIC PLAYER</small></div>
      <nav aria-label="Library navigation"><p className="eyebrow">LIBRARY</p>
        {views.map(item => <button key={item} aria-current={view === item ? "page" : undefined} onClick={() => setView(item)}>
          <PlayerIcon name={navIcons[item]} />{item}
        </button>)}
      </nav>
      <nav className="library-tools" aria-label="Library tools"><p className="eyebrow">LIBRARY TOOLS</p>
        <button aria-current={view === "Sources" ? "page" : undefined} onClick={() => setView("Sources")}><PlayerIcon name="sources" />Sources</button>
        <button disabled={sources.scanning || sources.operation} onClick={() => void sources.action("folder")}><PlayerIcon name="folder-add" />Add music folder</button>
        <button disabled={sources.scanning || sources.operation || !overview?.folders.length} onClick={() => void sources.action("rescan")}><PlayerIcon name="rescan" />Rescan library</button>
        <button disabled={player.busy} onClick={() => player.pickFiles("replace")}><PlayerIcon name="file-open" />Open local files…</button>
        <button aria-current={view === "Diagnostics" ? "page" : undefined} onClick={() => setView("Diagnostics")}><PlayerIcon name="diagnostics" />Diagnostics / Advanced</button>
      </nav>
      <IslandSettings />
      <div className="library-count" role="status" data-status={statusKind}>
        <span className="status-dot" aria-hidden="true" /><span>
          {scanProblem ? "Needs attention · " : sources.scanning ? "Scanning · " : ""}
          {overview ? `${overview.tracks} indexed · ${overview.missing} missing` : "Offline library"}
        </span>
      </div>
      <WidgetHost slot="sidebar.bottom" />
    </aside>
    <main className="library-main" id="library-main"><div className="global-status" aria-live="polite">
      {(sources.scanning || sources.overview?.scan.state === "failed") && <div className="scan-banner">Scan {sources.overview?.scan.state}: {sources.overview?.scan.processed} / {sources.overview?.scan.discovered} processed · {sources.overview?.scan.failed} failed
        {sources.scanning && <button disabled={sources.operation || sources.overview?.scan.state === "cancelling"} onClick={() => void sources.action("cancel")}>Cancel scan</button>}<button onClick={() => setView("Sources")}>Details</button></div>}
      {sources.error && <p className="error" role="alert">{sources.error} <button onClick={() => setView("Sources")}>Open Sources</button></p>}
      {player.busy && <p role="status">{player.opening === "selecting" ? "Choosing files…" : "Applying playback action…"}</p>}
      {failure && <p className="error" role="alert">{failure} <span>Check the source or output device, then retry.</span><button onClick={() => setView('Diagnostics')}>Open Diagnostics</button></p>}
      {!!player.queue?.warnings.length && <details className="warnings"><summary>Playback warnings ({player.queue.warnings.length})</summary><ul>{player.queue.warnings.map((w, i) => <li key={i}>{w}</li>)}</ul></details>}
    </div>
      {view === "Sources" ? <Sources sources={sources} /> : view === "Diagnostics" ? <div className="advanced-view"><h1>Diagnostics / Advanced</h1><WidgetDiagnostics /><CoreDiagnostics /><AudioPanel />{player.diagnostics}
        <LibraryPanel sources={sources} busy={player.busy} play={(trackIds, append) => void player.control("library_queue", undefined, { selection: { kind: "tracks", trackIds }, mode: append ? "append" : "replace", startTrackId: null })} />
        <DecodeTestPanel path={audioPath} setPath={setAudioPath} /></div> : <StableLibraryBrowser key={view} view={view} revision={sources.revision} player={player} currentTrack={currentTrack} />}
    </main>
    <UtilityPanel open={queueOpen} close={closeQueue} player={player} />
    <PersistentPlayer player={player} track={currentTrack} revision={sources.revision} queueOpen={queueOpen && preferences.activeTab === 'queue'} toggleQueue={toggleQueue} openDiagnostics={() => setView("Diagnostics")} />
    {player.dragging && <div className="file-drop-overlay" role="status"><div><strong>Drop {player.dragCount} audio files to replace and play</strong><p>Folders can be added through Sources.</p></div></div>}
  </div>;
}
