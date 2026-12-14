import { useEffect, useSyncExternalStore } from 'react';
import type { WidgetDefinition, WidgetProps } from '../types';
export function LibraryStatsWidget({ context }: WidgetProps<'library.read'>) {
  const api = context.api['library.read'];
  const state = useSyncExternalStore(api.stats.subscribe, api.stats.getSnapshot);
  useEffect(() => { const controller = new AbortController(); void api.refreshStats({ signal: controller.signal }); return () => controller.abort(); }, [api]);
  return <div className="library-stats-widget" aria-busy={state.status === 'loading'}>
    {(state.status === 'idle' || state.status === 'loading') && <p role="status">Loading library counts…</p>}
    {state.error && <p role="alert">{state.error.message} {state.error.retryable && <button onClick={() => void api.refreshStats()}>Retry</button>}</p>}
    {state.data && <><dl>
      <dt>Songs</dt><dd>{state.data.tracks}</dd><dt>Albums</dt><dd>{state.data.albums}</dd>
      <dt>Artists</dt><dd>{state.data.artists}</dd><dt>Available</dt><dd>{state.data.available}</dd>
      <dt>Missing</dt><dd>{state.data.missing}</dd><dt>Needs attention</dt><dd>{state.data.errors}</dd>
    </dl>{state.stale && <p role="status">Counts may be out of date.</p>}
      {state.data.tracks === 0 && <p>Add a music folder using Sources in the sidebar.</p>}</>}
  </div>;
}
export const libraryStats: WidgetDefinition<'library.read'> = {
  id: 'core.library-stats', apiVersion: 1, name: 'Library Stats', description: 'Indexed songs, albums, artists and availability.',
  supportedSlots: ['sidebar.bottom', 'right.panel'], defaultSlot: 'sidebar.bottom', defaultEnabled: false,
  capabilities: ['library.read'], Component: LibraryStatsWidget,
};
