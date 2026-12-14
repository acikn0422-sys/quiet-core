import assert from 'node:assert/strict';
import { test } from 'node:test';
import { registerHooks } from 'node:module';
import { readFileSync, existsSync } from 'node:fs';
import ts from 'typescript';
registerHooks({
 resolve(specifier, context, next) {
  if (specifier.startsWith('.')) { const url = new URL(specifier, context.parentURL); for (const suffix of ['', '.ts', '.tsx']) if (existsSync(new URL(url.href + suffix)) && /\.tsx?$/.test(url.pathname + suffix)) return { url: url.href + suffix, shortCircuit: true }; }
  return next(specifier, context);
 },
 load(url, context, next) {
  if (/\.tsx?$/.test(url)) return { format: 'module', shortCircuit: true, source: ts.transpileModule(readFileSync(new URL(url), 'utf8'), { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX } }).outputText };
  return next(url, context);
 }
});
const { createWidgetRegistry } = await import('../src/widgets/registry.ts');
const { normalizeWidgetPreferences, loadWidgetPreferences, saveWidgetPreferences, WIDGET_STORAGE_KEY } = await import('../src/widgets/preferences.ts');
const { createWidgetAdapter } = await import('../src/widgets/adapter.ts');
const { createReadStore } = await import('../src/widgets/store.ts');
const { builtinWidgets } = await import('../src/widgets/builtins/index.ts');
const definition = (id = 'test.example') => ({ id, apiVersion: 1, name: 'Test', description: 'Fixture', supportedSlots: ['sidebar.bottom', 'right.panel'], defaultSlot: 'right.panel', defaultEnabled: false, capabilities: ['player.read'], Component: () => null });
const registry = createWidgetRegistry([definition('test.first'), definition('test.second')]);
const config = widgets => ({ version: 1, widgets, activeWidgetId: 'test.second', activeTab: 'widgets' });
const row = (id, patch = {}) => ({ id, enabled: true, slot: 'right.panel', order: 0, ...patch });
const tick = () => new Promise(resolve => setTimeout(resolve, 0));
const stats = revision => ({ apiVersion: 1, libraryRevision: revision, tracks: 5, available: 3, missing: 1, errors: 1, albums: 2, artists: 1, referencedArtworks: 0, availableAlbums: 2, availableArtists: 1, availableArtworks: 0, artworkRecords: 0, readyArtworkRecords: 0, durationMs: 100, unknownDurationCount: 1 });
const track = { id: 't1', title: '日本語', artist: 'Artist', album: 'Album', artwork: null };
const status = (patch = {}) => ({ state: 'playing', sessionId: 's1', currentFile: '/fixture/a.wav', source: { path: '/fixture/a.wav', fileName: 'a.wav', codec: 'PCM', sampleRate: 44100, channels: 2 }, output: { deviceName: 'Fixture', sampleRate: 44100, sampleFormat: 'f32', channels: 2 }, lastError: null, positionMs: 10, durationMs: 1000, positionSource: 'rendered', seeking: false, seekGeneration: 0, ...patch });
const queue = (library = track) => ({ entries: [{ id: 'e1', displayName: '日本語', path: '/fixture/a.wav', library }], currentEntry: 'e1', shuffle: false, repeat: 'off', revision: 1, playbackOrder: ['e1'] });
const detail = (patch = {}) => ({ apiVersion: 1, libraryRevision: 1, summary: track, raw: { id: 't1', path: '/fixture/a.wav', bitsPerSample: 16, metadataStatus: 'ready', metadataError: null }, ...patch });
function adapter(read = {}) { return createWidgetAdapter({ stats: async () => stats(1), track: async () => detail(), ...read }); }
test('production definitions validate, are frozen, and default disabled', () => {
 const r = createWidgetRegistry(builtinWidgets); assert.deepEqual(r.errors, []); assert.equal(r.definitions.length, 2);
 assert.ok(r.definitions.every(d => !d.defaultEnabled)); assert.ok(Object.isFrozen(r.definitions[0].capabilities)); assert.equal(r.get('unknown'), undefined);
});
test('invalid registry input fails only the widget layer closed', () => {
 for (const bad of [null, {}, Array(65).fill(definition()), [null], [definition(), definition()], [definition('Invalid')], [{ ...definition(), apiVersion: 2 }], [{ ...definition(), Component: {} }], [{ ...definition(), name: '' }], [{ ...definition(), supportedSlots: [] }], [{ ...definition(), supportedSlots: ['nowPlaying.side'] }], [{ ...definition(), defaultSlot: 'nowPlaying.bottom' }], [{ ...definition(), capabilities: ['player.control'] }], [{ ...definition(), capabilities: ['queue.modify'] }], [{ ...definition(), capabilities: ['unknown'] }]]) {
  const r = createWidgetRegistry(bad); assert.ok(r.errors.length); assert.equal(r.definitions.length, 0);
 }
});
test('preferences normalize malformed JSON, old/future versions, bad fields, unknown and duplicate IDs', () => {
 assert.ok(normalizeWidgetPreferences('{', registry).value.widgets.every(w => !w.enabled));
 for (const version of [0, 2, undefined]) { const n = normalizeWidgetPreferences({ version, widgets: [] }, registry); assert.ok(n.preserveStoredValue); assert.ok(n.value.widgets.every(w => !w.enabled)); }
 const n = normalizeWidgetPreferences(config([row('test.first'), row('test.first', { enabled: false }), row('unknown.widget'), row('test.second', { slot: 'nowPlaying.side' })]), registry);
 assert.equal(n.value.widgets.find(w => w.id === 'test.first').enabled, true); assert.equal(n.value.widgets.find(w => w.id === 'test.second').enabled, false); assert.equal(n.diagnostics.length, 3);
 for (const patch of [{ order: -1 }, { order: 10001 }, { order: 1.2 }, { enabled: 'yes' }, { slot: 'invalid' }]) assert.equal(normalizeWidgetPreferences(config([row('test.first', patch)]), registry).value.widgets[0].enabled, false);
});
test('sidebar capacity has deterministic order/id resolution; selection and disabled state survive reload', () => {
 const n = normalizeWidgetPreferences(config([row('test.second', { slot: 'sidebar.bottom', order: 2 }), row('test.first', { slot: 'sidebar.bottom', order: 1 })]), registry);
 assert.deepEqual(n.value.widgets.map(w => w.enabled), [true, false]); assert.equal(n.value.activeWidgetId, 'test.second'); assert.equal(n.value.activeTab, 'widgets');
 const data = new Map(); const storage = () => ({ getItem: k => data.get(k) ?? null, setItem: (k, v) => data.set(k, v) });
 assert.equal(saveWidgetPreferences(n.value, storage, false), null); assert.deepEqual(loadWidgetPreferences(registry, storage).value, n.value);
 const original = '{"version":9,"widgets":[]}'; data.set(WIDGET_STORAGE_KEY, original);
 const future = loadWidgetPreferences(registry, storage); assert.ok(saveWidgetPreferences(n.value, storage, future.preserveStoredValue)); assert.equal(data.get(WIDGET_STORAGE_KEY), original);
});
test('storage getter/quota failure is contained and reports session-only behavior', () => {
 const fail = () => { throw new Error('denied'); }; assert.ok(loadWidgetPreferences(registry, fail).diagnostics.length); assert.match(saveWidgetPreferences(normalizeWidgetPreferences(null, registry).value, fail, false), /session/);
});
test('stable deeply frozen store snapshots and idempotent unsubscribe', () => {
 const s = createReadStore(); let calls = 0; const off = s.store.subscribe(() => calls++); s.ready({ a: [1] }); const snapshot = s.store.getSnapshot(); s.ready({ a: [1] }); assert.equal(snapshot, s.store.getSnapshot()); assert.equal(calls, 1); assert.throws(() => snapshot.data.a.push(2)); off(); off(); assert.equal(s.listenerCount(), 0);
});
test('100 position ticks do not notify metadata or queue consumers; same batch is consistent and path-free', async () => {
 const a = adapter(); a.acceptPlayback(status(), queue(null)); let m = 0, p = 0, q = 0;
 const off = [a.api['player.read'].metadata.subscribe(() => m++), a.api['player.read'].position.subscribe(() => p++), a.api['queue.read'].subscribe(() => q++)];
 for (let i = 0; i < 100; i++) a.acceptPlayback(status({ positionMs: i }), queue(null));
 assert.equal(m, 0); assert.equal(q, 0); assert.equal(p, 100); assert.ok(!JSON.stringify(a.api['player.read'].metadata.getSnapshot()).includes('/fixture/')); assert.ok(!JSON.stringify(a.api['queue.read'].getSnapshot()).includes('/fixture/'));
 a.acceptPlayback(status({ state: 'paused' }), queue(null)); assert.equal(m, 1); off.forEach(fn => fn()); assert.deepEqual(a.debugCounts(), { metadata: 0, position: 0, queue: 0, stats: 0 });
});
test('source bit depth uses only matching ready library detail; f32 output never supplies source bits', async () => {
 const a = adapter(); a.setLibraryRevision(1); a.acceptPlayback(status(), queue()); const off = a.api['player.read'].metadata.subscribe(() => {}); await tick();
 assert.equal(a.api['player.read'].metadata.getSnapshot().data.source.bitsPerSample, 16);
 a.acceptPlayback(status({ currentFile: '/fixture/external.mp3', sessionId: 's2', source: { codec: 'MP3', sampleRate: 48000, channels: 2, fileName: 'external.mp3' } }), { ...queue(null), entries: [{ id: 'e2', path: '/fixture/external.mp3', displayName: 'external.mp3', library: null }], currentEntry: 'e2' });
 assert.equal(a.api['player.read'].metadata.getSnapshot().data.source.bitsPerSample, null); assert.equal(a.api['player.read'].metadata.getSnapshot().data.track, null);
 a.acceptPlayback(status({ state: 'loading', sessionId: 's3' }), queue()); assert.equal(a.api['player.read'].metadata.getSnapshot().data.source, null); off();
 for (const bad of [detail({ libraryRevision: 0 }), detail({ apiVersion: 2 }), detail({ raw: { ...detail().raw, path: '/wrong' } }), detail({ raw: { ...detail().raw, metadataStatus: 'error' } })]) {
  const b = adapter({ track: async () => bad }); b.setLibraryRevision(1); b.acceptPlayback(status(), queue()); const cleanup = b.api['player.read'].metadata.subscribe(() => {}); await tick(); assert.equal(b.api['player.read'].metadata.getSnapshot().data.source.bitsPerSample, null); cleanup();
 }
});
test('late track metadata cannot attach to a replacement session', async () => {
 let finish; const a = adapter({ track: () => new Promise(r => { finish = r; }) }); a.setLibraryRevision(1); a.acceptPlayback(status(), queue()); const off = a.api['player.read'].metadata.subscribe(() => {});
 a.acceptPlayback(status({ sessionId: 's2', currentFile: '/other' }), queue(null)); finish(detail()); await tick(); assert.equal(a.api['player.read'].metadata.getSnapshot().data.source.bitsPerSample, null); off();
});
test('stats coalesces concurrent reads, abort affects one consumer, equal revision is cached', async () => {
 let calls = 0, finish; const a = adapter({ stats: () => { calls++; return new Promise(r => { finish = r; }); } }); a.setLibraryRevision(1);
 const abort = new AbortController(); const one = a.api['library.read'].refreshStats({ signal: abort.signal }); const two = a.api['library.read'].refreshStats(); abort.abort(); assert.equal((await one).error.code, 'aborted');
 finish(stats(1)); assert.ok((await two).ok); assert.equal(calls, 1); await a.api['library.read'].refreshStats(); assert.equal(calls, 1);
 const already = new AbortController(); already.abort(); assert.equal((await a.api['library.read'].refreshStats({ signal: already.signal })).error.code, 'aborted');
});
test('stats refreshes once per observed revision only while subscribed; no clocks or per-widget polling', async () => {
 let revision = 1, calls = 0; const a = adapter({ stats: async () => { calls++; return stats(revision); } }); a.setLibraryRevision(1); assert.equal(calls, 0);
 const off = a.api['library.read'].stats.subscribe(() => {}); await tick(); assert.equal(calls, 1);
 for (let i = 0; i < 50; i++) a.setLibraryRevision(1); await tick(); assert.equal(calls, 1);
 revision = 2; a.setLibraryRevision(2); await tick(); assert.equal(calls, 2); off(); revision = 3; a.setLibraryRevision(3); await tick(); assert.equal(calls, 2);
 const off2 = a.api['library.read'].stats.subscribe(() => {}); await tick(); assert.equal(calls, 3); off2();
});
test('stale stats retry is bounded; API errors sanitize raw messages; disposed results cannot publish', async () => {
 let calls = 0; const a = adapter({ stats: async () => { calls++; return stats(1); } }); a.setLibraryRevision(2); assert.equal((await a.api['library.read'].refreshStats()).error.code, 'busy'); assert.equal(calls, 2);
 const b = adapter({ stats: async () => stats(1) }); b.setLibraryRevision(1); b.dispose(); assert.equal((await b.api['library.read'].refreshStats()).error.code, 'aborted');
 const c = adapter({ stats: async () => { throw new Error('/private/user/song'); } }); assert.ok(!(await c.api['library.read'].refreshStats()).error.message.includes('/private'));
 const d = adapter({ stats: async () => ({ ...stats(1), apiVersion: 2 }) }); assert.equal((await d.api['library.read'].refreshStats()).error.code, 'incompatible');
 let finish; const e = adapter({ stats: () => new Promise(r => { finish = r; }) }); const read = e.api['library.read'].refreshStats(); e.dispose(); finish(stats(1)); assert.equal((await read).error.code, 'aborted'); assert.notEqual(e.api['library.read'].stats.getSnapshot().status, 'ready');
});
test('20 lifecycle cycles release every read subscription and do not create timers', async () => {
 const a = adapter();
 for (let i = 0; i < 20; i++) {
  const off = [a.api['player.read'].metadata.subscribe(() => {}), a.api['queue.read'].subscribe(() => {}), a.api['library.read'].stats.subscribe(() => {})];
  await tick(); off.forEach(fn => fn()); assert.deepEqual(a.debugCounts(), { metadata: 0, position: 0, queue: 0, stats: 0 });
 }
 for (const file of ['adapter.ts', 'builtins/CodecInfo.tsx', 'builtins/LibraryStats.tsx']) assert.doesNotMatch(readFileSync(new URL('../src/widgets/' + file, import.meta.url), 'utf8'), /setInterval|setTimeout|requestAnimationFrame|from ['"]@tauri/);
});

test('app StrictMode disposal/reactivation resumes an enabled subscriber without a second owner', async () => {
 const pending = []; const a = adapter({ stats: () => new Promise(resolve => pending.push(resolve)) });
 const off = a.api['library.read'].stats.subscribe(() => {}); assert.equal(pending.length, 1);
 a.dispose(); a.activate(); assert.equal(pending.length, 2);
 pending[0](stats(0)); pending[1](stats(1)); await tick();
 assert.equal(a.api['library.read'].stats.getSnapshot().data.libraryRevision, 1); off();
});
