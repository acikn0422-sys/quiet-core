import { useEffect, useRef } from 'react';
import type { PlaybackController } from '../FilePlaybackPanel';
import QueuePanel from '../features/queue/QueuePanel';
import { WidgetHost } from '../widgets/WidgetHost';
import { useWidgetRuntime, WidgetSettings } from '../widgets/WidgetRuntime';
import type { WidgetId } from '../widgets/types';
export default function UtilityPanel({ open, close, player }: { open: boolean; close: () => void; player: PlaybackController }) {
  const { preferences, registry, update } = useWidgetRuntime();
  const tab = preferences.activeTab;
  const firstTab = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);
  useEffect(() => {
    if (open && !wasOpen.current) (document.getElementById(`utility-${preferences.activeTab}-tab`) ?? firstTab.current)?.focus();
    if (!open && wasOpen.current) document.getElementById('queue-toggle')?.focus();
    wasOpen.current = open;
  }, [open, preferences.activeTab]);
  const panelWidgets = preferences.widgets.filter(w => w.slot === 'right.panel');
  const selectTab = (activeTab: 'queue' | 'widgets') => update(p => ({ ...p, activeTab }));
  // Core Queue remains independent of widget registry/configuration, with no conditional ownership of playback.
  return <aside className="utility-panel" hidden={!open} aria-label="Queue and widgets" onKeyDown={event => { if (event.key === 'Escape') { event.stopPropagation(); close(); } }}>
    <div className="utility-heading"><div role="tablist" aria-label="Utility panel" onKeyDown={event => {
      if (['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) {
        event.preventDefault(); const next = event.key === 'Home' ? 'queue' : event.key === 'End' ? 'widgets' : tab === 'queue' ? 'widgets' : 'queue';
        selectTab(next); document.getElementById(`utility-${next}-tab`)?.focus();
      }
    }}>
      <button ref={firstTab} id="utility-queue-tab" role="tab" aria-selected={tab === 'queue'} aria-controls="utility-queue" tabIndex={tab === 'queue' ? 0 : -1} onClick={() => selectTab('queue')}>Queue</button>
      <button id="utility-widgets-tab" role="tab" aria-selected={tab === 'widgets'} aria-controls="utility-widgets" tabIndex={tab === 'widgets' ? 0 : -1} onClick={() => selectTab('widgets')}>Widgets</button>
    </div><button aria-label="Close utility panel" onClick={close}>×</button></div>
    <div id="utility-queue" role="tabpanel" aria-labelledby="utility-queue-tab" hidden={tab !== 'queue'} className="utility-content">
      <QueuePanel queue={player.queue} busy={player.busy} action={(command, args) => void player.control(command, undefined, args)} addFiles={() => player.pickFiles('append')} />
    </div>
    {open && tab === 'widgets' && <div id="utility-widgets" role="tabpanel" aria-labelledby="utility-widgets-tab" className="utility-content">
      <WidgetSettings />
      <label className="widget-select">Show widget<select value={panelWidgets.some(w => w.id === preferences.activeWidgetId) ? preferences.activeWidgetId! : ''} onChange={event => update(p => ({ ...p, activeWidgetId: event.target.value as WidgetId || null }))}>
        <option value="">Choose a widget</option>{panelWidgets.map(w => <option key={w.id} value={w.id}>{registry.get(w.id)?.name}{w.enabled ? '' : ' (disabled)'}</option>)}
      </select></label>
      <WidgetHost slot="right.panel" widgetId={preferences.activeWidgetId} />
    </div>}
  </aside>;
}
