import { createReadStore } from '../widgets/store';
import type { PlaybackStatus, QueueStatus } from '../FilePlaybackPanel';
import type { PlayerCommandSink } from '../playback/playerCommands';
import { fileOpenMessage } from '../fileOpen';
import { subscribeSnapshots, type SnapshotPort } from './snapshots';
import type { NowPlaying } from '../playback/nowPlaying';

export type IslandProjection = { queue: QueueStatus | null; playback: PlaybackStatus | null; nowPlaying: NowPlaying | null; busy: boolean; error: string | null };
/** Confirmed snapshots only. Shared commands still execute in the existing Rust coordinator. */
export function createIslandPlayback(port: SnapshotPort & { invoke: (command: string, args: Record<string, unknown>) => Promise<unknown> }, changed: (view: IslandProjection) => void) {
  const feed = createReadStore<PlaybackStatus>();
  let active = true;
  let queue: QueueStatus | null = null;
  let nowPlaying: NowPlaying | null = null;
  let busy = false;
  let error: string | null = null;
  let connected = false;
  let signature = '';
  let received = 0;
  const read = (): IslandProjection => ({ queue: connected ? queue : null, playback: connected ? queue?.player ?? null : null, nowPlaying: connected ? nowPlaying : null, busy, error });
  function publish() {
    const view = read();
    const key = JSON.stringify([view.nowPlaying, view.queue && { ...view.queue, player: undefined }, view.playback && [view.playback.state, view.playback.sessionId, view.playback.source, view.playback.output, view.playback.durationMs, view.playback.seeking, view.playback.lastError, view.playback.error], busy, error]);
    if (key !== signature && active) { signature = key; changed(view); }
  }
  const connection = subscribeSnapshots(port, snapshot => {
    if (!connected) error = null;
    queue = snapshot.queue; connected = true; received = Date.now();
    // A mismatched payload must never attach text/artwork to another confirmed session.
    nowPlaying = snapshot.nowPlaying?.entryId === snapshot.queue.currentEntry
      && snapshot.nowPlaying?.sessionId === snapshot.queue.player.sessionId ? snapshot.nowPlaying : null;
    feed.ready(snapshot.queue.player); publish();
  }, cause => { connected = false; error = fileOpenMessage(cause); publish(); });
  const control: PlayerCommandSink = async (action, positionMs, args = {}) => {
    if (!active || busy || !connected) return;
    const session = action === 'seek' ? args.expectedSessionId : undefined;
    if (session && session !== queue?.player.sessionId) return;
    busy = true; error = null; publish();
    let failure: unknown;
    try {
      await port.invoke(action.startsWith('queue_') || action.startsWith('player_') ? action : `player_${action}`,
        action === 'seek' ? { positionMs: Math.round(positionMs ?? 0), expectedSessionId: session } : args);
    } catch (cause) { failure = cause; }
    // Re-read on both success and failure. Never use command replies as optimistic identity.
    await connection.refresh();
    if (!active) return;
    if (failure && (!session || session === queue?.player.sessionId)) error = fileOpenMessage(failure);
    busy = false; publish();
  };
  return { feed: feed.store, read, control, refresh: connection.refresh, stale: () => Date.now() - received > 2000,
    dispose() { active = false; connection.dispose(); } };
}
