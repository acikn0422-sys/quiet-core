import type { PlaybackStatus } from '../FilePlaybackPanel';
import type { QueueView } from '../features/queue/QueuePanel';
import type { LibraryStats, TrackDetail, TrackSummary } from '../features/library/queryApi';
import type { CapabilityMap, DeepReadonly, PlayerSnapshot, PositionSnapshot, QueueSnapshot, Result, WidgetError } from './types';
import { createReadStore, freezeCopy } from './store';
const aborted: Result<never> = { ok: false, error: { code: 'aborted', message: 'Read cancelled.', retryable: false } };
export function widgetError(cause: unknown): WidgetError {
  const code = (cause as { code?: string })?.code;
  // Do not expose raw IPC messages, file paths or exceptions in the SDK.
  if (code === 'library_query_busy') return { code: 'busy', message: 'Library is busy. Try again.', retryable: true };
  if (code === 'incompatible') return { code: 'incompatible', message: 'Unsupported Library API version.', retryable: false };
  if (code === 'unavailable') return { code: 'unavailable', message: 'Open the desktop app to read the library.', retryable: true };
  return { code: 'internal', message: 'Could not read library data. Try again.', retryable: true };
}
function forConsumer<T>(task: Promise<Result<T>>, signal?: AbortSignal): Promise<Result<T>> {
  if (!signal) return task;
  if (signal.aborted) return Promise.resolve(aborted);
  return new Promise(resolve => {
    const abort = () => { signal.removeEventListener('abort', abort); resolve(aborted); };
    signal.addEventListener('abort', abort, { once: true });
    void task.then(result => { signal.removeEventListener('abort', abort); resolve(signal.aborted ? aborted : result); });
  });
}
export function createWidgetAdapter(read: { stats: () => Promise<LibraryStats>; track: (id: string) => Promise<TrackDetail> }) {
  let active = true, epoch = 0, libraryRevision = 0;
  let playback: PlaybackStatus | null = null, queue: QueueView | null = null;
  let currentTrack: TrackSummary | null = null;
  let trackKey = '', detailKey = '', detail: TrackDetail | null = null;
  let detailRequest: Promise<void> | null = null;
  const metadata = createReadStore<PlayerSnapshot>(() => { void readDetail(); });
  const position = createReadStore<PositionSnapshot>();
  const queueStore = createReadStore<QueueSnapshot>();
  const stats = createReadStore<LibraryStats>(() => {
    const state = stats.store.getSnapshot();
    if (state.status === 'idle' || (state.status !== 'error' && state.stale)) void refreshStats();
  });
  let statsRequest: Promise<Result<DeepReadonly<LibraryStats>>> | null = null;
  function publishMetadata(notify = true) {
    if (!playback || !active) return false;
    const entry = queue?.entries.find(e => e.id === queue?.currentEntry);
    const matched = !!entry && entry.path === playback.currentFile && playback.state !== 'loading';
    const track = matched ? currentTrack ?? entry.library : null;
    const raw = detailKey === trackKey && detail?.libraryRevision === libraryRevision && detail.summary.id === track?.id && detail.raw.id === track?.id && detail.raw.path === playback.currentFile && detail.raw.metadataStatus === 'ready' && !detail.raw.metadataError ? detail.raw : null;
    const bits = raw?.bitsPerSample != null && raw.bitsPerSample > 0 ? raw.bitsPerSample : null;
    const source = playback.state === 'loading' ? null : playback.source;
    const data: PlayerSnapshot = {
      state: playback.state, sessionId: playback.sessionId, currentEntryId: queue?.currentEntry ?? null,
      track: track ? { id: track.id, title: track.title, artist: track.artist, album: track.album, artwork: track.artwork } : null,
      displayName: matched ? entry.displayName : source?.fileName ?? null,
      source: source ? { codec: source.codec, sampleRate: source.sampleRate, channels: source.channels, bitsPerSample: bits, bitsOrigin: bits === null ? 'unknown' : 'library' } : null,
      output: playback.state === 'loading' ? null : playback.output,
      lastError: playback.lastError ? 'Playback needs attention. Open Diagnostics for details.' : null,
    };
    return metadata.publish({ status: 'ready', data, stale: false, error: null }, notify);
  }
  function updateTrackKey() {
    const entry = queue?.entries.find(e => e.id === queue?.currentEntry);
    const track = currentTrack ?? entry?.library;
    const key = entry?.path === playback?.currentFile && playback?.state !== 'loading' && track ? `${track.id}/${libraryRevision}` : '';
    if (key !== trackKey) { trackKey = key; detail = null; detailKey = ''; detailRequest = null; }
  }
  async function readDetail() {
    if (!active || !trackKey || !metadata.listenerCount() || detailKey === trackKey || detailRequest) return;
    const key = trackKey, life = epoch;
    const track = currentTrack ?? queue?.entries.find(e => e.id === queue?.currentEntry)?.library;
    if (!track) return;
    const request = (async () => {
      try {
        const result = await read.track(track.id);
        if (!active || epoch !== life || key !== trackKey) return;
        detailKey = key;
        if (result.apiVersion === 1 && result.libraryRevision === libraryRevision) detail = result;
        publishMetadata();
      } catch { if (active && life === epoch && key === trackKey) detailKey = key; /* Unknown bits, no speculative probe or retry loop. */ }
    })();
    detailRequest = request;
    await request;
    if (detailRequest === request) detailRequest = null;
  }
  function refreshStats(options?: { readonly signal?: AbortSignal }): Promise<Result<DeepReadonly<LibraryStats>>> {
    if (options?.signal?.aborted || !active) return Promise.resolve(aborted);
    const cached = stats.store.getSnapshot();
    if (cached.status === 'ready' && cached.data && cached.data.libraryRevision >= libraryRevision) return forConsumer(Promise.resolve({ ok: true, value: cached.data }), options?.signal);
    if (!statsRequest) {
      const life = epoch;
      stats.publish({ status: 'loading', data: cached.data, error: null, stale: cached.data !== null });
      const request = (async (): Promise<Result<DeepReadonly<LibraryStats>>> => {
        try {
          // At most two reads if a revision changes during IPC. Never an unbounded loop.
          for (let attempt = 0; attempt < 2; attempt++) {
            const value = await read.stats();
            if (!active || life !== epoch) return aborted;
            if (value.apiVersion !== 1) throw { code: 'incompatible' };
            if (value.libraryRevision < libraryRevision) { if (!attempt) continue; throw { code: 'library_query_busy' }; }
            const frozen = freezeCopy(value);
            stats.ready(frozen); return { ok: true, value: frozen };
          }
          return aborted;
        } catch (cause) {
          if (!active || life !== epoch) return aborted;
          const error = widgetError(cause);
          stats.publish({ status: 'error', data: cached.data, stale: cached.data !== null, error });
          return { ok: false, error };
        }
      })();
      statsRequest = request;
      void request.then(() => { if (statsRequest === request) statsRequest = null; });
    }
    return forConsumer(statsRequest, options?.signal);
  }
  const api: CapabilityMap = Object.freeze({
    'player.read': Object.freeze({ metadata: metadata.store, position: position.store }),
    'queue.read': queueStore.store,
    'library.read': Object.freeze({ stats: stats.store, refreshStats }),
  });
  return {
    api,
    acceptPlayback(next: PlaybackStatus, nextQueue: QueueView) {
      if (!active) return;
      if (queue?.currentEntry !== nextQueue.currentEntry || playback?.sessionId !== next.sessionId) currentTrack = null;
      playback = next; queue = nextQueue; updateTrackKey();
      const m = publishMetadata(false);
      const p = position.publish({ status: 'ready', stale: false, error: null, data: { sessionId: next.sessionId, positionMs: next.positionMs, durationMs: next.durationMs, positionSource: next.positionSource, seeking: next.seeking, seekGeneration: next.seekGeneration } }, false);
      const q = queueStore.publish({ status: 'ready', stale: false, error: null, data: {
        currentEntry: nextQueue.currentEntry, shuffle: nextQueue.shuffle, repeat: nextQueue.repeat, revision: nextQueue.revision, playbackOrder: nextQueue.playbackOrder,
        entries: nextQueue.entries.map(e => ({ id: e.id, displayName: e.displayName, trackId: e.library?.id ?? null })),
      } }, false);
      // All snapshots become visible before any domain notifies its consumers.
      if (m) metadata.notify(); if (p) position.notify(); if (q) queueStore.notify();
      void readDetail();
    },
    setCurrentTrack(track: TrackSummary | null, entryId: string | null) {
      if (entryId !== queue?.currentEntry) return;
      currentTrack = track; updateTrackKey(); publishMetadata(); void readDetail();
    },
    setLibraryRevision(revision: number) {
      if (!active || revision <= libraryRevision) return;
      libraryRevision = revision; updateTrackKey(); publishMetadata(); void readDetail();
      const previous = stats.store.getSnapshot();
      if (previous.data && previous.data.libraryRevision >= revision) return;
      stats.publish({ ...previous, stale: previous.data !== null });
      if (stats.listenerCount()) void refreshStats();
    },
    activate() {
      active = true;
      if (stats.listenerCount() && stats.store.getSnapshot().status !== 'ready') void refreshStats();
      void readDetail();
    },
    dispose() { active = false; epoch++; statsRequest = null; detailRequest = null; },
    debugCounts: () => ({ metadata: metadata.listenerCount(), position: position.listenerCount(), queue: queueStore.listenerCount(), stats: stats.listenerCount() }),
  };
}
export type WidgetAdapter = ReturnType<typeof createWidgetAdapter>;
