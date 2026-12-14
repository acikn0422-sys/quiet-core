import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Cover } from '../features/library/ArtworkPreview';
import { nowPlayingArtworkKey } from '../playback/nowPlaying';
import { mapPlayerView } from '../playback/playerView';
import { createPlayerCommands } from '../playback/playerCommands';
import PlaybackProgress from '../playback/PlaybackProgress';
import PlayerIcon from '../playback/PlayerIcon';
import { fileOpenMessage } from '../fileOpen';
import { createIslandPlayback, type IslandProjection } from './playback';
import type { Snapshot } from './snapshots';
import { IslandWindowController, islandMotionMs, type IslandPhase } from './windowController';
import { connectIslandHover, type IslandReady } from './hover';
import { islandDrag } from './drag';
import './island.css';
const empty: IslandProjection = { queue: null, playback: null, nowPlaying: null, busy: false, error: null };
export default function QuietIsland() {
  const [projection, setProjection] = useState(empty);
  const [phase, setPhase] = useState<IslandPhase>('COLLAPSED');
  const [occluded, setOccluded] = useState(document.visibilityState !== 'visible');
  const [failure, setFailure] = useState<string | null>(null);
  const [player, setPlayer] = useState<ReturnType<typeof createIslandPlayback> | null>(null);
  const controller = useRef<IslandWindowController | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const drag = useRef<ReturnType<typeof islandDrag> | null>(null);
  const dragPointer = useRef<number | null>(null);
  const keyboard = useRef(false);
  const nativeHover = useRef(false);
  useEffect(() => {
    const update = () => setOccluded(document.visibilityState !== 'visible');
    document.addEventListener('visibilitychange', update); update();
    return () => document.removeEventListener('visibilitychange', update);
  }, []);
  const entry = projection.queue?.entries.find(e => e.id === projection.queue?.currentEntry);
  useEffect(() => {
    let active = true;
    const p = createIslandPlayback({ invoke,
      read: () => invoke<Snapshot>('quiet_island_snapshot'),
      listen: async (receive, failed) => {
        const stopError = await listen<string>('quiet-island://error', e => failed(e.payload));
        try { const stop = await listen<Snapshot>('quiet-island://snapshot', e => receive(e.payload)); return () => { stop(); stopError(); }; }
        catch (error) { stopError(); throw error; }
      },
    }, view => { if (active) setProjection(view); });
    setPlayer(p);
    // A low-frequency recovery read only when native events have stalled (e.g. sleep/wake).
    const recovery = setInterval(() => { if (document.visibilityState === 'visible' && p.stale()) void p.refresh(); }, 2000);
    const onFocus = () => { void p.refresh(); };
    window.addEventListener('focus', onFocus);
    return () => { active = false; clearInterval(recovery); window.removeEventListener('focus', onFocus); p.dispose(); };
  }, []);
  useEffect(() => {
    let active = true;
    let c: IslandWindowController | undefined;
    setPhase('COLLAPSED');
    const disconnect = connectIslandHover({
      listen: async receive => listen<boolean>('quiet-island://hover', e => receive(e.payload)),
      listenLifecycle: async receive => listen<IslandReady>('quiet-island://lifecycle', e => receive(e.payload)),
      ready: () => invoke('quiet_island_ready'),
      connect: ({ epoch, nativeHover: native }) => {
        drag.current?.dispose();
        dragPointer.current = null;
        drag.current = native ? islandDrag(
          point => invoke('quiet_island_move', { epoch, ...point }),
          cause => setFailure(fileOpenMessage(cause)),
        ) : null;
        setPhase('COLLAPSED'); keyboard.current = false;
        nativeHover.current = native;
        c = new IslandWindowController({
          resize: async (expanded, request) => { await invoke('quiet_island_geometry', { epoch, request, expanded }); if (active) setFailure(null); },
          pointerInside: () => invoke<boolean>('quiet_island_pointer_inside'),
          present: setPhase, failed: cause => setFailure(fileOpenMessage(cause)),
          schedule: (ms, run) => { const timer = setTimeout(run, ms); return () => clearTimeout(timer); },
          motionMs: () => islandMotionMs(document.visibilityState === 'visible', window.matchMedia('(prefers-reduced-motion: reduce)').matches),
        });
        controller.current = c;
        if (!native && root.current?.matches(':hover')) c.enter();
        return c;
      },
      failed: cause => setFailure(fileOpenMessage(cause)),
    });
    // Keyboard focus is an optional hold; losing it does not mean the pointer left.
    const blur = () => { keyboard.current = false; c?.keyboardFocus(false); };
    window.addEventListener('blur', blur);
    return () => { active = false; drag.current?.dispose(); disconnect(); controller.current = null; nativeHover.current = false; window.removeEventListener('blur', blur); };
  }, []);
  const nowPlaying = projection.nowPlaying;
  const view = { ...mapPlayerView({ ...projection, track: null }),
    title: nowPlaying?.title ?? 'Choose something to play',
    artist: nowPlaying?.artist ?? 'Unknown Artist',
    album: nowPlaying?.album ?? null,
  };
  const commands = player && createPlayerCommands(player.read, player.control);
  const expanded = phase === 'EXPANDED';
  const error = failure ?? view.error;
  const showMain = () => { void invoke('quiet_island_show_main').catch(cause => setFailure(fileOpenMessage(cause))); };
  return <div ref={root} className="quiet-island" data-expanded={expanded} data-occluded={occluded} aria-label="Quiet Island" data-state={view.state}
    onPointerEnter={() => { if (!nativeHover.current) controller.current?.enter(); }} onPointerLeave={() => { if (!nativeHover.current) controller.current?.leavePointer(); }}
    onPointerDownCapture={event => { keyboard.current = false; controller.current?.keyboardFocus(false); if ((event.target as HTMLElement).matches('input[type=range]')) controller.current?.seek(true); }}
    onPointerUpCapture={() => controller.current?.seek(false)} onPointerCancelCapture={() => controller.current?.seek(false)} onLostPointerCaptureCapture={() => controller.current?.seek(false)}
    onFocusCapture={() => { if (keyboard.current) controller.current?.keyboardFocus(true); }}
    onBlurCapture={event => { if (!event.currentTarget.contains(event.relatedTarget)) controller.current?.keyboardFocus(false); }}
    onKeyDown={event => {
      keyboard.current = true;
      if (event.key === 'Escape') { event.stopPropagation(); (document.activeElement as HTMLElement)?.blur(); controller.current?.escape(); }
      else controller.current?.keyboardFocus(true);
    }}>
    <div className="island-summary">
      <div className="island-grip" title="Drag Quiet Island" onPointerDown={event => {
        if (!drag.current || !event.isPrimary || event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        dragPointer.current = event.pointerId;
        controller.current?.drag(true);
        drag.current.begin({ x: event.screenX, y: event.screenY }, { x: event.clientX - innerWidth / 2, y: event.clientY });
      }} onPointerMove={event => {
        if (dragPointer.current === event.pointerId) drag.current?.update({ x: event.screenX, y: event.screenY });
      }} onPointerUp={event => {
        if (dragPointer.current === event.pointerId) drag.current?.update({ x: event.screenX, y: event.screenY });
      }} onLostPointerCapture={event => {
        if (dragPointer.current !== event.pointerId) return;
        dragPointer.current = null;
        drag.current?.end();
        controller.current?.drag(false);
      }}>
        <span className="island-wave" aria-hidden="true"><i /><i /><i /><i /></span>
        <strong title={entry ? view.title : 'Quiet Core'}>{entry ? view.title : 'Quiet Core'}</strong>
      </div>
      <button className="island-state" aria-label={`Expand Quiet Island: ${entry ? view.title : 'Quiet Core'}`} aria-expanded={expanded} aria-controls="island-details" onClick={() => controller.current?.enter()}>
        {error ? 'Needs attention' : entry ? view.stateLabel : 'At rest'}
      </button>
    </div>
    <section id="island-details" className="island-details" inert={!expanded} aria-hidden={!expanded}>
      <div className="island-identity"><Cover key={nowPlayingArtworkKey(nowPlaying)} hash={nowPlaying?.artwork?.id ?? null} revision={nowPlaying?.revision ?? 0} />
        <div><strong title={view.title}>{entry ? view.title : 'Your music, quietly.'}</strong><span title={view.artist}>{entry ? view.artist : 'Choose music in Quiet Core'}</span>
          {entry && view.album && <span className="island-album" title={view.album}>{view.album}</span>}</div>
        <button className="island-open" aria-label="Show Quiet Core" title="Show Quiet Core" onClick={showMain}>↗</button>
      </div>
      <div className="island-transport" role="group" aria-label="Playback controls">
        <button aria-label="Previous track" disabled={!view.controls.canNavigate} onClick={() => void commands?.previous()}><PlayerIcon name="previous" /></button>
        <button className="island-play" aria-label={view.controls.mainLabel} aria-busy={view.controls.mainBusy} disabled={!view.controls.canTogglePlayback} onClick={() => void commands?.togglePlayback()}><PlayerIcon name={view.controls.mainIcon} /></button>
        <button aria-label="Next track" disabled={!view.controls.canNavigate} onClick={() => void commands?.next()}><PlayerIcon name="next" /></button>
      </div>
      {player && <PlaybackProgress feed={player.feed} busy={projection.busy || !projection.playback} seek={player.control} />}
      <div className="island-note" role="status" title={error ?? 'Quiet by default. Present when needed.'}>{error ?? 'Quiet by default. Present when needed.'}</div>
    </section>
  </div>;
}
