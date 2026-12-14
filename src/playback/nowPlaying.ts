import type { ArtworkReference } from '../features/library/queryApi';
import type { DeepReadonly } from '../widgets/types';

/** Shared display-only contract. Rust owns identity, revision and Library resolution. */
export type NowPlaying = DeepReadonly<{
  revision: number;
  entryId: string | null;
  sessionId: string | null;
  trackId: string | null;
  libraryRevision: number | null;
  title: string;
  artist: string;
  album: string | null;
  artwork: ArtworkReference | null;
  metadataStatus: 'idle' | 'library' | 'external' | 'unavailable';
}>;

/** Remount the existing cancellable Cover for every new identity or Library revision.
 * This also clears failed image state when the same cache hash is repaired. */
export function nowPlayingArtworkKey(value: NowPlaying | null): string {
  return JSON.stringify(value && [value.entryId, value.sessionId, value.trackId, value.revision,
    value.artwork?.id, value.artwork?.thumbnailVersion]);
}
