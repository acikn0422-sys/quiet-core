import { invoke } from "@tauri-apps/api/core";

// Task 011-F read contract v1. Opaque IDs/keys; timestamps are Unix milliseconds.
export const LIBRARY_API_VERSION = 1;
export type AvailabilityFilter = "available" | "present" | "missing" | "error" | "all";
export type TrackSort = "title" | "artist" | "album" | "duration" | "dateAdded" | "albumOrder";
export type SortDirection = "asc" | "desc";
export type GroupSort = "name" | "trackCount" | "duration";
export type TrackQuery = {
  limit?: number; offset?: number; availability?: AvailabilityFilter;
  sort?: TrackSort; direction?: SortDirection; search?: string;
  albumKey?: string | null; artistKey?: string | null;
};
export type GroupQuery = {
  limit?: number; offset?: number; availability?: AvailabilityFilter;
  sort?: GroupSort; direction?: SortDirection;
};
export type ArtworkReference = {
  id: string; trackId: string; thumbnailVersion: number; thumbnailStatus: string;
};
export type TrackSummary = {
  id: string; title: string; artist: string; album: string; albumArtist: string;
  albumKey: string; artistKey: string; durationMs: number | null;
  discNumber: number | null; trackNumber: number | null;
  artwork: ArtworkReference | null; available: boolean; availability: string; dateAdded: number;
};
export type RawTrack = {
  id: string; path: string; fileName: string; title: string | null; artist: string | null;
  album: string | null; albumArtist: string | null; genre: string | null; year: number | null;
  trackNumber: number | null; discNumber: number | null; trackTotal: number | null; discTotal: number | null;
  format: string | null; codec: string | null; sampleRate: number | null; channels: number | null;
  bitsPerSample: number | null; durationMs: number | null; bitrate: number | null; bitrateSource: string | null;
  metadataVersion: number; metadataStatus: string; metadataIndexedAt: number | null; metadataError: string | null;
  artworkId: string | null; artworkVersion: number; artworkStatus: string; artworkError: string | null;
  fileSize: number; mtimeNs: string; coverHash: string | null; missing: boolean; lastError: string | null;
  addedAt: number; updatedAt: number;
};
export type TrackDetail = { apiVersion: number; libraryRevision: number; summary: TrackSummary; raw: RawTrack };
export type AlbumSummary = {
  key: string; name: string; albumArtist: string; trackCount: number;
  durationMs: number; unknownDurationCount: number; artwork: ArtworkReference | null;
};
export type ArtistSummary = {
  key: string; name: string; trackCount: number; albumCount: number;
  durationMs: number; unknownDurationCount: number;
};
export type Page<T> = { apiVersion: number; libraryRevision: number; items: T[]; total: number; limit: number; offset: number };
export type LibraryStats = {
  apiVersion: number; libraryRevision: number; tracks: number; available: number; missing: number; errors: number;
  albums: number; artists: number; referencedArtworks: number;
  availableAlbums: number; availableArtists: number; availableArtworks: number;
  artworkRecords: number; readyArtworkRecords: number; durationMs: number; unknownDurationCount: number;
};

export const libraryApi = {
  tracks: (query: TrackQuery = {}) => invoke<Page<TrackSummary>>("library_query_tracks", { query }),
  track: (trackId: string) => invoke<TrackDetail>("library_get_track", { trackId }),
  albums: (query: GroupQuery = {}) => invoke<Page<AlbumSummary>>("library_query_albums", { query }),
  albumTracks: (albumKey: string, query: TrackQuery = {}) => invoke<Page<TrackSummary>>("library_query_album_tracks", { albumKey, query }),
  artistAlbums: (artistKey: string, query: GroupQuery = {}) => invoke<Page<AlbumSummary>>("library_query_artist_albums", { artistKey, query }),
  artists: (query: GroupQuery = {}) => invoke<Page<ArtistSummary>>("library_query_artists", { query }),
  artistTracks: (artistKey: string, query: TrackQuery = {}) => invoke<Page<TrackSummary>>("library_query_artist_tracks", { artistKey, query }),
  recentlyAdded: (query: TrackQuery = {}) => invoke<Page<TrackSummary>>("library_recently_added", { query }),
  stats: () => invoke<LibraryStats>("library_stats"),
  revision: () => invoke<number>("library_revision"),
};
