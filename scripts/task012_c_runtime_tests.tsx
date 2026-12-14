// Real React/DOM lifecycle tests using synthetic SDK data; no audio claims from this suite.
import { StrictMode, useEffect, useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { WidgetProvider, WidgetSettings } from '../src/widgets/WidgetRuntime';
import { WidgetHost } from '../src/widgets/WidgetHost';
import { createWidgetRegistry } from '../src/widgets/registry';
import { createWidgetAdapter } from '../src/widgets/adapter';
import { WIDGET_STORAGE_KEY } from '../src/widgets/preferences';
import type { WidgetDefinition, WidgetProps } from '../src/widgets/types';
import type { LibraryStats } from '../src/features/library/queryApi';
const pause = () => new Promise(resolve => setTimeout(resolve, 25));
export async function runRuntimeTests(assert: (ok: unknown, name: string) => void) {
  const container = document.createElement('div'); container.id = 'widget-test-fixture'; document.body.append(container);
  let root = createRoot(container);
  let live = 0, timers = 0, listeners = 0, shouldThrow = false, reads = 0, revision = 1;
  const values = new Map<string, string>();
  const storage = () => ({ getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => { values.set(key, value); } });
  const adapter = createWidgetAdapter({ stats: async () => { reads++; return { apiVersion: 1, libraryRevision: revision, tracks: revision } as LibraryStats; }, track: async () => { throw new Error('unused'); } });
  function TestWidget({ context }: WidgetProps<'library.read'>) {
    const state = useSyncExternalStore(context.api['library.read'].stats.subscribe, context.api['library.read'].stats.getSnapshot);
    useEffect(() => {
      live++; timers++; listeners++;
      const timer = setInterval(() => {}, 1000), listener = () => {};
      window.addEventListener('qc-fixture', listener);
      const abort = new AbortController(); void context.api['library.read'].refreshStats({ signal: abort.signal });
      return () => { live--; timers--; listeners--; clearInterval(timer); window.removeEventListener('qc-fixture', listener); abort.abort(); };
    }, [context]);
    if (shouldThrow) throw new Error('Intentional widget render fixture');
    return <p data-fixture-widget>Fixture count {state.data?.tracks ?? 'loading'}</p>;
  }
  const test: WidgetDefinition<'library.read'> = { id: 'test.lifecycle', apiVersion: 1, name: 'Lifecycle Fixture', description: 'Static registration test only', supportedSlots: ['right.panel'], defaultSlot: 'right.panel', defaultEnabled: false, capabilities: ['library.read'], Component: TestWidget };
  const other = { ...test, id: 'test.other' as const, name: 'Other Fixture' };
  const registry = createWidgetRegistry([test, other]);
  values.set(WIDGET_STORAGE_KEY, JSON.stringify({ version: 1, widgets: [test, other].map((d, order) => ({ id: d.id, slot: 'right.panel', enabled: true, order })), activeWidgetId: test.id }));
  function render(shown = true, id = test.id, slot: 'right.panel' | 'sidebar.bottom' = 'right.panel') {
    flushSync(() => root.render(<StrictMode><WidgetProvider registry={registry} api={adapter.api} storage={storage}><WidgetSettings />{shown && <WidgetHost slot={slot} widgetId={id} />}</WidgetProvider></StrictMode>));
  }
  try {
    render(); await pause();
    assert(container.querySelector('[data-fixture-widget]') && live === 1, 'runtime: static fixture registration mounts without AppShell edits');
    assert(reads === 1, 'runtime: StrictMode stats consumers share one read');
    assert(adapter.debugCounts().stats === 1, 'runtime: one live stats subscriber');
    revision = 2; adapter.setLibraryRevision(2); await pause();
    assert(reads === 2 && container.textContent?.includes('Fixture count 2'), 'runtime: revision refresh updates mounted widget once');
    render(true, 'test.other'); await pause(); assert(live === 1 && timers === 1 && listeners === 1, 'runtime: selection unmounts previous instance');
    render(true, test.id, 'sidebar.bottom'); await pause(); assert(live === 0, 'runtime: unsupported slot never mounts');
    for (let i = 0; i < 20; i++) { render(true); render(false); }
    assert(live === 0 && timers === 0 && listeners === 0 && adapter.debugCounts().stats === 0, 'runtime: 20 StrictMode open/close cycles return timers/listeners/subscriptions to zero');
    render(); await pause();
    const checkbox = container.querySelector('input[type="checkbox"]') as HTMLInputElement; checkbox.click(); await pause();
    assert(live === 0 && !container.querySelector('[data-fixture-widget]'), 'runtime: disabling widget destroys UI and effects');
    assert(JSON.parse(values.get(WIDGET_STORAGE_KEY)!).widgets[0].enabled === false, 'runtime: disabled preference saved');
    root.unmount(); root = createRoot(container); render(); await pause(); assert(live === 0, 'runtime: persisted disabled state survives runtime restart');
    (container.querySelector('input[type="checkbox"]') as HTMLInputElement).click(); await pause(); assert(live === 1, 'runtime: enable remounts widget');
    render(false); shouldThrow = true; render(); await pause();
    assert(container.textContent?.includes('This widget could not render.') && live === 0, 'runtime: render error isolated behind host fallback');
    shouldThrow = false;
    [...container.querySelectorAll('button')].find(b => b.textContent === 'Retry widget')!.click(); await pause();
    assert(live === 1 && container.querySelector('[data-fixture-widget]'), 'runtime: explicit retry recovers widget');
  } finally { root.unmount(); container.remove(); adapter.dispose(); }
  assert(live === 0 && timers === 0 && listeners === 0, 'runtime: final cleanup releases all local effects');
}
