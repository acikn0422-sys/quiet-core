import { useEffect, useLayoutEffect, useState } from 'react';
import { isTauri } from '@tauri-apps/api/core';
import { usePlayback } from './FilePlaybackPanel';
import { useSources } from './features/library/useSources';
import { libraryApi } from './features/library/queryApi';
import { retryRead } from './features/library/pageState';
import { useCurrentTrack } from './PersistentPlayer';
import { createWidgetAdapter } from './widgets/adapter';
import { WidgetProvider } from './widgets/WidgetRuntime';
import { widgetRegistry } from './widgets/builtins';
import AppShell from './shell/AppShell';
/** Sole app owner of native projections; AppShell itself owns presentation state only. */
export default function App() {
  const [audioPath, setAudioPath] = useState('');
  const [adapter] = useState(() => createWidgetAdapter({
    stats: () => isTauri() ? retryRead(libraryApi.stats) : Promise.reject({ code: 'unavailable' }),
    track: id => isTauri() ? retryRead(() => libraryApi.track(id)) : Promise.reject({ code: 'unavailable' }),
  }));
  useEffect(() => { adapter.activate(); return () => adapter.dispose(); }, [adapter]);
  const player = usePlayback(audioPath, setAudioPath, adapter);
  const sources = useSources();
  const currentTrack = useCurrentTrack(player, sources.revision);
  useLayoutEffect(() => { adapter.setLibraryRevision(sources.revision); }, [adapter, sources.revision]);
  useLayoutEffect(() => { adapter.setCurrentTrack(currentTrack, player.queue?.currentEntry ?? null); }, [adapter, currentTrack, player.queue?.currentEntry]);
  return <WidgetProvider registry={widgetRegistry} api={adapter.api}>
    <AppShell {...{ player, sources, currentTrack, audioPath, setAudioPath }} />
  </WidgetProvider>;
}
