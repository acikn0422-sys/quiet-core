import type { WidgetRegistry } from './registry';
import type { WidgetId, WidgetLayoutV1 } from './types';
export const WIDGET_STORAGE_KEY = 'quiet-core.widget-layout.v1';
export type WidgetPreferences = WidgetLayoutV1 & Readonly<{ activeWidgetId: WidgetId | null; activeTab: 'queue' | 'widgets' }>;
export type NormalizedPreferences = { value: WidgetPreferences; diagnostics: string[]; preserveStoredValue: boolean };
export function normalizeWidgetPreferences(input: unknown, registry: WidgetRegistry): NormalizedPreferences {
  const diagnostics: string[] = [];
  const defaults = registry.definitions.map((d, order) => ({ id: d.id, enabled: d.defaultEnabled, slot: d.defaultSlot, order }));
  const empty = (): WidgetPreferences => ({ version: 1, widgets: defaults.map(d => ({ ...d, enabled: false })), activeWidgetId: null, activeTab: 'queue' });
  if (input === null || input === undefined) input = { version: 1, widgets: defaults };
  if (typeof input === 'string') {
    try { input = JSON.parse(input); } catch { return { value: empty(), diagnostics: ['Invalid widget preferences; using disabled defaults.'], preserveStoredValue: false }; }
  }
  if (!input || typeof input !== 'object') return { value: empty(), diagnostics: ['Invalid widget preferences.'], preserveStoredValue: false };
  const raw = input as Record<string, unknown>;
  if (raw.version !== 1 || !Array.isArray(raw.widgets)) return { value: empty(), diagnostics: ['Unsupported widget preferences; stored value preserved.'], preserveStoredValue: true };
  const seen = new Set<string>();
  const rows = new Map(defaults.map(d => [d.id, { ...d, enabled: false }]));
  if (raw.widgets.length > 64) diagnostics.push('Only the first 64 widget records were read.');
  for (const item of raw.widgets.slice(0, 64)) {
    if (!item || typeof item !== 'object') { diagnostics.push('Ignored invalid widget record.'); continue; }
    const { id, enabled, slot, order } = item;
    const definition = typeof id === 'string' ? registry.get(id) : undefined;
    if (!definition) { diagnostics.push('Ignored unknown widget.'); continue; }
    if (seen.has(id)) { diagnostics.push('Ignored duplicate widget record.'); continue; }
    seen.add(id);
    if (typeof enabled !== 'boolean' || !definition.supportedSlots.includes(slot) || !Number.isInteger(order) || order < 0 || order > 10000) {
      diagnostics.push('Invalid widget settings; this widget is disabled.'); continue;
    }
    rows.set(definition.id, { id: definition.id, enabled, slot, order });
  }
  const widgets = [...rows.values()].sort((a, b) => a.order - b.order || a.id.localeCompare(b.id));
  let sidebarOccupied = false;
  for (const item of widgets) if (item.enabled && item.slot === 'sidebar.bottom') {
    if (sidebarOccupied) { item.enabled = false; diagnostics.push('Sidebar supports one widget; later widget disabled.'); }
    sidebarOccupied = true;
  }
  const activeWidgetId = typeof raw.activeWidgetId === 'string' && registry.get(raw.activeWidgetId) ? raw.activeWidgetId as WidgetId : widgets.find(w => w.slot === 'right.panel')?.id ?? null;
  return { value: { version: 1, widgets, activeWidgetId, activeTab: raw.activeTab === 'widgets' ? 'widgets' : 'queue' }, diagnostics, preserveStoredValue: false };
}
export type PreferenceStorage = Pick<Storage, 'getItem' | 'setItem'>;
export function loadWidgetPreferences(registry: WidgetRegistry, storage: () => PreferenceStorage): NormalizedPreferences {
  try { return normalizeWidgetPreferences(storage().getItem(WIDGET_STORAGE_KEY), registry); }
  catch { return { ...normalizeWidgetPreferences(null, registry), diagnostics: ['Widget preferences unavailable; changes are session only.'] }; }
}
export function saveWidgetPreferences(value: WidgetPreferences, storage: () => PreferenceStorage, preserveStoredValue: boolean): string | null {
  if (preserveStoredValue) return 'Stored preferences use another version. Changes are session only; the original is preserved.';
  try { storage().setItem(WIDGET_STORAGE_KEY, JSON.stringify(value)); return null; }
  catch { return 'Widget preferences could not be saved. Changes remain active for this session.'; }
}
