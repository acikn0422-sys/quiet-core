/** Task 012-A contract only. No Host/store is mounted by this module. */
import type { ComponentType } from 'react';
import type { PlaybackStatus } from '../../../../src/FilePlaybackPanel';
import type { QueueView } from '../../../../src/features/queue/QueuePanel';
import type { LibraryStats, RawTrack, TrackSummary } from '../../../../src/features/library/queryApi';
export type DeepReadonly<T> = T extends object ? { readonly [K in keyof T]: DeepReadonly<T[K]> } : T;
export type WidgetSlot = 'sidebar.bottom' | 'right.panel' | 'nowPlaying.side' | 'nowPlaying.bottom';
export type ActiveWidgetSlot = Extract<WidgetSlot, 'sidebar.bottom' | 'right.panel'>;
export type WidgetCapability = 'player.read' | 'queue.read' | 'library.read';
/** Reserved names deliberately excluded from WidgetCapability. */
export type ReservedCapability = 'player.control' | 'queue.modify';
export type WidgetId = `${string}.${string}`; // Runtime grammar also required.
export type WidgetError = Readonly<{ code: 'unavailable' | 'busy' | 'incompatible' | 'aborted' | 'internal'; message: string; retryable: boolean }>;
export type Result<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: WidgetError };
export type Resource<T> = Readonly<{ status: 'idle' | 'loading' | 'ready' | 'error'; data: DeepReadonly<T> | null; stale: boolean; error: WidgetError | null }>;
export interface ReadStore<T> {
  /** Stable object identity until a semantic change; never performs IPC. */
  getSnapshot(): Resource<T>;
  subscribe(listener: () => void): () => void;
}
export type PlayerSnapshot = DeepReadonly<{
  state: PlaybackStatus['state']; sessionId: PlaybackStatus['sessionId'];
  currentEntryId: QueueView['currentEntry'];
  track: Pick<TrackSummary, 'id' | 'title' | 'artist' | 'album' | 'artwork'> | null;
  displayName: string | null;
  source: (Pick<NonNullable<PlaybackStatus['source']>, 'codec' | 'sampleRate' | 'channels'> & {
    bitsPerSample: RawTrack['bitsPerSample']; bitsOrigin: 'library' | 'unknown';
  }) | null;
  output: PlaybackStatus['output'];
  lastError: PlaybackStatus['lastError']; // Error is orthogonal to backend playback state.
}>;
export type PositionSnapshot = DeepReadonly<Pick<PlaybackStatus,
  'sessionId' | 'positionMs' | 'durationMs' | 'positionSource' | 'seeking' | 'seekGeneration'>>;
export type QueueSnapshot = DeepReadonly<Pick<QueueView, 'currentEntry' | 'shuffle' | 'repeat' | 'revision' | 'playbackOrder'> & {
  entries: Array<{ id: string; displayName: string; trackId: string | null }>;
}>;
export interface PlayerReadAPI { readonly metadata: ReadStore<PlayerSnapshot>; readonly position: ReadStore<PositionSnapshot> }
export interface LibraryReadAPI {
  readonly stats: ReadStore<LibraryStats>;
  /** Shared, coalesced read; abort cancels this consumer, not other consumers. */
  refreshStats(options?: { readonly signal?: AbortSignal }): Promise<Result<DeepReadonly<LibraryStats>>>;
}
export type CapabilityMap = { 'player.read': PlayerReadAPI; 'queue.read': ReadStore<QueueSnapshot>; 'library.read': LibraryReadAPI };
export type WidgetContext<C extends WidgetCapability> = Readonly<{
  apiVersion: 1; api: Readonly<Pick<CapabilityMap, C>>;
}>;
export type WidgetProps<C extends WidgetCapability = WidgetCapability> = Readonly<{
  context: WidgetContext<C>; slot: ActiveWidgetSlot; instanceId: WidgetId;
}>;
export type WidgetDefinition<C extends WidgetCapability = WidgetCapability> = Readonly<{
  id: WidgetId; apiVersion: 1; name: string; description: string;
  supportedSlots: readonly [ActiveWidgetSlot, ...ActiveWidgetSlot[]];
  defaultSlot: ActiveWidgetSlot; defaultEnabled: boolean;
  capabilities: readonly C[]; Component: ComponentType<WidgetProps<C>>;
}>;
export type WidgetLayoutV1 = Readonly<{ version: 1; widgets: readonly Readonly<{
  id: WidgetId; enabled: boolean; slot: ActiveWidgetSlot; order: number;
}>[] }>;
