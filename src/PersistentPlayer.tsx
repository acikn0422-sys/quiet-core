import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { PlaybackController } from "./FilePlaybackPanel";
import type { TrackSummary } from "./features/library/queryApi";
import { Cover } from "./features/library/ArtworkPreview";
import { retryRead } from "./features/library/pageState";
import VolumeControls from "./VolumeControls";
import PlayerIcon from "./playback/PlayerIcon";
import { mapPlayerView } from "./playback/playerView";
import { createPlayerCommands } from "./playback/playerCommands";
export function useCurrentTrack(player: PlaybackController, revision: number) {
  const entry = player.queue?.entries.find(e => e.id === player.queue?.currentEntry);
  const entryId = entry?.id;
  const [result, setResult] = useState<{ entryId: string; revision: number; track: TrackSummary | null } | null>(null);
  useEffect(() => {
    let active = true;
    if (entryId && isTauri()) void retryRead(() => invoke<TrackSummary | null>("library_queue_track", { entryId }), () => active)
      .then(track => { if (active) setResult({ entryId, revision, track }); }).catch(() => {});
    return () => { active = false; };
  }, [entryId, revision]);
  return result?.entryId === entryId && result?.revision === revision ? result.track : entry?.library ?? null;
}
export default function PersistentPlayer({ player, track, revision, queueOpen, toggleQueue, openDiagnostics }: { player: PlaybackController; track: TrackSummary | null; revision: number; queueOpen: boolean; toggleQueue: () => void; openDiagnostics?: () => void }) {
  const view = mapPlayerView({ ...player, track });
  const commands = createPlayerCommands(() => player, player.control);
  const stateLabel = `${view.stateLabel}${view.error ? ' · see message above' : ''}${view.sourceUnavailable ? ' · Source unavailable' : ''}`;
  return <footer className="persistent-player" aria-label="Persistent player">
    <div className="now-playing">
      {/* Remount the URL owner with the identity: a previous cover can never accompany a new title. */}
      <Cover key={`${view.entryId ?? 'empty'}/${view.artworkId ?? 'none'}/${revision}`} hash={view.artworkId} revision={revision} />
      <div className="text-stack"><strong title={view.title}>{view.title}</strong><span title={view.artist}>{view.artist}</span>
        {view.album && <span className="player-album" title={view.album}>{view.album}</span>}
        <span className={`player-state ${view.error ? 'player-failed' : ''}`} role="status" title={stateLabel}>{stateLabel}</span>
      </div>
    </div>
    <div className="player-center"><div className="transport" role="group" aria-label="Playback controls">
      <button aria-label="Shuffle" title={`Shuffle: ${view.shuffle ? 'on' : 'off'}`} aria-pressed={view.shuffle}
        disabled={!view.controls.canChangeMode} onClick={() => void commands.toggleShuffle()}><PlayerIcon name="shuffle" /></button>
      <button aria-label="Previous track" title="Previous track" disabled={!view.controls.canNavigate} onClick={() => void commands.previous()}><PlayerIcon name="previous" /></button>
      <button className="primary-play" aria-label={view.controls.mainLabel} title={view.controls.mainLabel} aria-busy={view.controls.mainBusy} disabled={!view.controls.canTogglePlayback}
        onClick={() => void commands.togglePlayback()}><PlayerIcon name={view.controls.mainIcon} /><span className="sr-only">{view.controls.mainLabel}</span></button>
      <button aria-label="Next track" title="Next track" disabled={!view.controls.canNavigate} onClick={() => void commands.next()}><PlayerIcon name="next" /></button>
      <button aria-label={`Repeat: ${view.repeat}`} title={`Repeat: ${view.repeat}`} aria-pressed={view.repeat !== 'off'}
        disabled={!view.controls.canChangeMode} onClick={() => void commands.cycleRepeat()}>
        <PlayerIcon name="repeat" />
        <span className={view.repeat === 'one' ? 'mode-mark repeat-one' : 'mode-mark sr-only'} aria-hidden="true">{view.repeat === 'one' ? '1' : view.repeat === 'all' ? 'All' : 'Off'}</span>
      </button>
    </div>{player.progress}</div>
    <div className="player-right">
      <VolumeControls />
      <div className="player-utilities" role="group" aria-label="Playback options">
        <button id="queue-toggle" aria-label="Toggle queue" title={`Queue · ${view.queueCount} tracks`} aria-controls="utility-queue" aria-expanded={queueOpen} onClick={toggleQueue}><PlayerIcon name="queue" /><span className="sr-only">Queue {view.queueCount}</span></button>
        <button className="player-stop" aria-label="Stop playback" title="Stop playback" disabled={!view.controls.canStop} onClick={() => void commands.stop()}><PlayerIcon name="stop" /></button>
        {openDiagnostics && <button aria-label="Output device details" title={view.output?.deviceName ?? "Output device details"}
          onClick={openDiagnostics}><PlayerIcon name="output" /></button>}
      </div>
    </div>
  </footer>;
}
