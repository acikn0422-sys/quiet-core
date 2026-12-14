import { createContext, useContext, useMemo, useRef, useState, type ReactNode } from 'react';
import type { ActiveWidgetSlot, CapabilityMap, WidgetId } from './types';
import type { WidgetRegistry } from './registry';
import { loadWidgetPreferences, normalizeWidgetPreferences, saveWidgetPreferences, type PreferenceStorage, type WidgetPreferences } from './preferences';
const browserStorage = () => window.localStorage;
function usePreferences(registry: WidgetRegistry, storage: () => PreferenceStorage) {
  const [initial] = useState(() => loadWidgetPreferences(registry, storage));
  const [preferences, setPreferences] = useState(initial.value);
  const preferencesRef = useRef(preferences);
  const [notice, setNotice] = useState<string | null>(initial.diagnostics.join(' ') || null);
  function update(change: (current: WidgetPreferences) => WidgetPreferences) {
    // State updater must remain pure under StrictMode. Persistence is event-owned.
    const normalized = normalizeWidgetPreferences(change(preferencesRef.current), registry);
    preferencesRef.current = normalized.value;
    setPreferences(normalized.value);
    const failure = saveWidgetPreferences(normalized.value, storage, initial.preserveStoredValue);
    setNotice([failure, ...normalized.diagnostics].filter(Boolean).join(' ') || null);
  }
  return { preferences, notice, update };
}
type Runtime = ReturnType<typeof usePreferences> & { registry: WidgetRegistry; api: CapabilityMap };
const RuntimeContext = createContext<Runtime | null>(null);
export function WidgetProvider({ children, registry, api, storage = browserStorage }: { children: ReactNode; registry: WidgetRegistry; api: CapabilityMap; storage?: () => PreferenceStorage }) {
  const prefs = usePreferences(registry, storage);
  return <RuntimeContext.Provider value={{ registry, api, ...prefs }}>{children}</RuntimeContext.Provider>;
}
export function useWidgetRuntime() {
  const context = useContext(RuntimeContext);
  if (!context) throw new Error('Widget runtime provider is missing.');
  return context;
}
export function useWidgetContext(capabilities: readonly (keyof CapabilityMap)[]) {
  const { api } = useWidgetRuntime();
  return useMemo(() => Object.freeze({ apiVersion: 1 as const, api: Object.freeze(Object.fromEntries(capabilities.map(c => [c, api[c]]))) as CapabilityMap }), [api, capabilities]);
}
export function WidgetSettings() {
  const { registry, preferences, notice, update } = useWidgetRuntime();
  function configure(id: WidgetId, patch: { enabled?: boolean; slot?: ActiveWidgetSlot }) {
    const old = preferences.widgets.find(w => w.id === id)!;
    const next = { ...old, ...patch };
    update(p => ({ ...p, widgets: p.widgets.map(w => w.id === id ? next : next.enabled && next.slot === 'sidebar.bottom' && w.slot === 'sidebar.bottom' ? { ...w, enabled: false } : w) }));
  }
  function move(id: WidgetId, direction: number) {
    const rows = [...preferences.widgets];
    const index = rows.findIndex(w => w.id === id), target = index + direction;
    if (target < 0 || target >= rows.length) return;
    [rows[index], rows[target]] = [rows[target], rows[index]];
    update(p => ({ ...p, widgets: rows.map((w, order) => ({ ...w, order })) }));
  }
  return <div className="widget-settings">
    {!!registry.errors.length && <p role="alert">Widgets are unavailable because a registered definition is invalid. Details are in Diagnostics.</p>}
    {notice && <p role="status">{notice}</p>}
    <ul aria-label="Registered widgets">{preferences.widgets.map((row, index) => {
      const definition = registry.get(row.id)!;
      return <li key={row.id}>
        <label><input type="checkbox" checked={row.enabled} onChange={event => configure(row.id, { enabled: event.target.checked })} /> {definition.name}</label>
        <p>{definition.description}</p>
        <label>Location for {definition.name}<select value={row.slot} onChange={e => configure(row.id, { slot: e.target.value as ActiveWidgetSlot })}>
          {definition.supportedSlots.map(slot => <option key={slot} value={slot}>{slot === 'sidebar.bottom' ? 'Sidebar' : 'Right panel'}</option>)}
        </select></label>
        <div className="widget-order"><button aria-label={`Move ${definition.name} up`} disabled={index === 0} onClick={() => move(row.id, -1)}>↑</button><button aria-label={`Move ${definition.name} down`} disabled={index === preferences.widgets.length - 1} onClick={() => move(row.id, 1)}>↓</button></div>
      </li>;
    })}</ul>
  </div>;
}
export function WidgetDiagnostics() {
  const { registry, notice } = useWidgetRuntime();
  return <section aria-label="Widget diagnostics"><h2>Widgets</h2><p>{registry.definitions.length} trusted definitions · API v1</p>
    {registry.errors.map((message, index) => <p role="alert" key={index}>{message}</p>)}{notice && <p role="status">{notice}</p>}
    <p>Capabilities are an SDK contract for trusted compiled code, not a security sandbox.</p></section>;
}
