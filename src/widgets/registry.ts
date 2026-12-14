import type { WidgetDefinition } from './types';
export const ACTIVE_SLOTS = ['sidebar.bottom', 'right.panel'] as const;
export const READ_CAPABILITIES = ['player.read', 'queue.read', 'library.read'] as const;
export const WIDGET_ID_PATTERN = /^[a-z][a-z0-9-]*\.[a-z][a-z0-9-]*$/;
export type WidgetRegistry = Readonly<{
  definitions: readonly WidgetDefinition[];
  errors: readonly string[];
  get(id: string): WidgetDefinition | undefined;
}>;
/** Invalid trusted build input fails the widget layer closed, never the core app. */
export function createWidgetRegistry(input: unknown): WidgetRegistry {
  const errors: string[] = [], seen = new Set<string>();
  if (!Array.isArray(input) || input.length > 64) errors.push('Registry must contain at most 64 definitions.');
  else input.forEach((value: unknown, i) => {
    const prefix = `Widget definition ${i + 1}`;
    if (!value || typeof value !== 'object') { errors.push(`${prefix}: invalid definition.`); return; }
    const d = value as Record<string, unknown>;
    if (typeof d.id !== 'string' || !WIDGET_ID_PATTERN.test(d.id)) errors.push(`${prefix}: invalid ID.`);
    else { if (seen.has(d.id)) errors.push(`${prefix}: duplicate ID.`); seen.add(d.id); }
    if (d.apiVersion !== 1) errors.push(`${prefix}: unsupported API version.`);
    if (typeof d.name !== 'string' || !d.name.trim() || typeof d.description !== 'string') errors.push(`${prefix}: invalid labels.`);
    if (typeof d.defaultEnabled !== 'boolean') errors.push(`${prefix}: invalid defaultEnabled.`);
    if (!Array.isArray(d.supportedSlots) || !d.supportedSlots.length || d.supportedSlots.some(s => !ACTIVE_SLOTS.includes(s)) || new Set(d.supportedSlots).size !== d.supportedSlots.length) errors.push(`${prefix}: unsupported slots.`);
    if (!Array.isArray(d.supportedSlots) || !d.supportedSlots.includes(d.defaultSlot) || !ACTIVE_SLOTS.includes(d.defaultSlot as typeof ACTIVE_SLOTS[number])) errors.push(`${prefix}: unsupported default slot.`);
    if (!Array.isArray(d.capabilities) || d.capabilities.some(c => !READ_CAPABILITIES.includes(c)) || new Set(d.capabilities).size !== d.capabilities.length) errors.push(`${prefix}: unknown, reserved or duplicate capability.`);
    if (typeof d.Component !== 'function') errors.push(`${prefix}: expected function/class Component.`);
  });
  const definitions: readonly WidgetDefinition[] = Object.freeze(errors.length ? [] : (input as WidgetDefinition[]).map(d => Object.freeze({ ...d, supportedSlots: Object.freeze([...d.supportedSlots]) as WidgetDefinition['supportedSlots'], capabilities: Object.freeze([...d.capabilities]) })));
  const byId = new Map(definitions.map(d => [d.id, d]));
  return Object.freeze({ definitions, errors: Object.freeze(errors), get: (id: string) => byId.get(id as WidgetDefinition['id']) });
}
