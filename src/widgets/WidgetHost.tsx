import { Component, Suspense, useState, type ReactNode } from 'react';
import type { ActiveWidgetSlot, WidgetDefinition } from './types';
import { useWidgetContext, useWidgetRuntime } from './WidgetRuntime';
export class WidgetErrorBoundary extends Component<{ children: ReactNode; retry: () => void }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() { return { failed: true }; }
  render() { return this.state.failed ? <div role="alert"><p>This widget could not render.</p><button onClick={this.props.retry}>Retry widget</button></div> : this.props.children; }
}
function WidgetFrame({ definition, slot, disable }: { definition: WidgetDefinition; slot: ActiveWidgetSlot; disable: () => void }) {
  const context = useWidgetContext(definition.capabilities);
  const [attempt, setAttempt] = useState(0);
  const Content = definition.Component;
  return <section className="qc-widget widget-host" data-widget-id={definition.id} data-widget-slot={slot} aria-label={definition.name}>
    <div className="widget-heading"><h3>{definition.name}</h3><button aria-label={`Disable ${definition.name}`} onClick={disable}>×</button></div>
    <WidgetErrorBoundary key={attempt} retry={() => setAttempt(n => n + 1)}><Suspense fallback={<p role="status">Loading widget…</p>}>
      <Content context={context} slot={slot} instanceId={definition.id} />
    </Suspense></WidgetErrorBoundary>
  </section>;
}
export function WidgetHost({ slot, widgetId }: { slot: ActiveWidgetSlot; widgetId?: string | null }) {
  const { registry, preferences, update } = useWidgetRuntime();
  const row = preferences.widgets.find(w => w.slot === slot && (widgetId ? w.id === widgetId : slot === 'sidebar.bottom' && w.enabled));
  const definition = row ? registry.get(row.id) : undefined;
  if (!row?.enabled || !definition || definition.apiVersion !== 1 || !definition.supportedSlots.includes(slot)) {
    return slot === 'sidebar.bottom' ? null : <p className="widget-empty" role="status">Select an enabled widget assigned to the right panel.</p>;
  }
  return <WidgetFrame key={`${definition.id}/${slot}`} definition={definition} slot={slot} disable={() => update(p => ({ ...p, widgets: p.widgets.map(w => w.id === row.id ? { ...w, enabled: false } : w) }))} />;
}
