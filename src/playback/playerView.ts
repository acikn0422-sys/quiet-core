import type { PlaybackStatus } from '../FilePlaybackPanel';
import type { QueueView } from '../features/queue/QueuePanel';
import type { TrackSummary } from '../features/library/queryApi';
import type { DeepReadonly } from '../widgets/types';

/** Confirmed Rust state plus an operation flag; never an independent player. */
export type PlayerControlState = Readonly<{
  playback: DeepReadonly<PlaybackStatus> | null;
  queue: DeepReadonly<QueueView> | null;
  busy: boolean;
}>;
export type PlayerViewInput = PlayerControlState & Readonly<{
  track: DeepReadonly<TrackSummary> | null;
  error: string | null;
}>;

export function playerControls({ playback, queue, busy }: PlayerControlState) {
  const available = playback !== null && queue !== null;
  const entry = queue?.entries.find(item => item.id === queue.currentEntry);
  return {
    mainLabel: playback?.state === 'playing' ? 'Pause' : playback?.state === 'paused' ? 'Resume' : 'Play',
    mainIcon: busy || playback?.state === 'loading' ? 'loading' : playback?.state === 'playing' ? 'pause' : 'play',
    mainBusy: busy || playback?.state === 'loading',
    canTogglePlayback: available && !busy && !!entry && playback.state !== 'loading',
    canNavigate: available && !busy && !!queue.entries.length,
    canChangeMode: available && !busy,
    // Stop must remain reachable while opening/applying an operation.
    canStop: busy || (available && !!entry),
  } as const;
}

/** JSON-compatible view data. No React, IPC, timers, artwork URLs or subscriptions. */
export function mapPlayerView(input: PlayerViewInput) {
  const { playback, queue } = input;
  const entry = queue?.entries.find(item => item.id === queue.currentEntry);
  const track = entry ? input.track : null;
  const error = input.error ?? queue?.lastError ?? playback?.lastError ?? playback?.error ?? null;
  const stateLabel = error ? 'Playback error' : !playback ? 'Unavailable'
    : playback.state === 'loading' ? 'Loading…' : playback.state === 'playing' ? 'Playing'
    : playback.state === 'paused' ? 'Paused' : 'Stopped';
  return {
    sessionId: playback?.sessionId ?? null,
    entryId: entry?.id ?? null,
    state: playback?.state ?? 'unavailable',
    title: track?.title || entry?.displayName || playback?.source?.fileName || 'Choose something to play',
    artist: track?.artist || (entry ? 'Local file' : 'Your music, quietly.'),
    album: track?.album || null,
    artworkId: track?.artwork?.id ?? null,
    sourceUnavailable: !!track && !track.available,
    error,
    stateLabel,
    // Copy data rather than exporting a reference to the authoritative snapshot.
    output: playback?.output ? { ...playback.output } : null,
    queueCount: queue?.entries.length ?? 0,
    shuffle: queue?.shuffle ?? false,
    repeat: queue?.repeat ?? 'off',
    controls: playerControls(input),
  } as const;
}
export type PlayerView = ReturnType<typeof mapPlayerView>;
