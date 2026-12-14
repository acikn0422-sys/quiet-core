import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import ts from 'typescript';
const source = readFileSync(new URL('../src/fileOpen.ts', import.meta.url), 'utf8');
const js = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText;
const { FileOpener, bindNativeDrop, AUDIO_EXTENSIONS, fileOpenMessage } = await import(`data:text/javascript;base64,${Buffer.from(js).toString('base64')}`);
const deferred = () => { let resolve, reject; const promise = new Promise((a, b) => { resolve = a; reject = b; }); return { promise, resolve, reject }; };
const flush = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };
function setup() {
  const sent = [], statuses = [], errors = [], phases = [], polls = [];
  const opener = new FileOpener((paths, mode) => { const d = deferred(); sent.push({ path: paths[0], paths, mode, ...d }); return d.promise; },
    () => { const d = deferred(); polls.push(d); return d.promise; },
    { status: (s) => statuses.push(s), error: (e) => errors.push(e), busy: (p) => phases.push(p) });
  return { opener, sent, statuses, errors, phases, polls };
}
test('Picker and Drop use one single flight through authoritative status refresh', async () => {
  const s = setup(), selection = deferred();
  const work = s.opener.pickFile(() => selection.promise);
  await s.opener.dropFiles(['/music/B.wav']);
  assert.equal(s.sent.length, 0); assert.match(s.errors.at(-1), /already being opened/);
  const path = '/music/中文 日本語 folder/ song .WAV';
  selection.resolve(path); await flush();
  assert.deepEqual(s.sent.map(x => x.path), [path]);
  await s.opener.openLocalFile(path); assert.equal(s.sent.length, 1);
  s.sent[0].resolve({ currentFile: 'non-authoritative response' }); await flush();
  assert.equal(s.opener.busy, true); assert.deepEqual(s.statuses, []);
  await s.opener.dropFiles([path]); assert.equal(s.sent.length, 1);
  s.polls[0].resolve({ currentFile: path, positionMs: 0 }); await work;
  assert.deepEqual(s.statuses, [{ currentFile: path, positionMs: 0 }]); assert.equal(s.opener.busy, false); assert.equal(s.errors.at(-1), null);
});
test('cancelled native picker leaves playback and status untouched', async () => {
  const s = setup(); await s.opener.pickFile(async () => null);
  assert.equal(s.sent.length, 0); assert.equal(s.polls.length, 0); assert.deepEqual(s.statuses, []);
  assert.equal(s.opener.busy, false); assert.equal(s.phases.at(-1), null);
});
test('multi-file drops and picker send one ordered replace batch with duplicate paths', async () => {
  const s = setup(); const paths = ['/A.wav', '/B.flac', '/A.wav'];
  const work = s.opener.dropFiles(paths);
  assert.equal(s.sent.length, 1); assert.deepEqual(s.sent[0].paths, paths); assert.equal(s.sent[0].mode, 'replace');
  s.sent[0].resolve({}); await flush(); s.polls[0].resolve({ entries: paths }); await work;
  const picked = s.opener.pickFile(async () => paths); await flush();
  assert.deepEqual(s.sent[1].paths, paths); s.sent[1].resolve({}); await flush(); s.polls[1].resolve({}); await picked;
});
test('empty batch and NUL path fail before IPC', async () => {
  const s = setup(); await s.opener.dropFiles([]);
  await s.opener.dropFiles(['/bad' + String.fromCharCode(0) + '.wav']);
  assert.equal(s.sent.length, 0); assert.match(s.errors.at(-1), /valid local audio/);
});
test('Add to Queue sends append without a second play call', async () => {
  const s = setup(); const paths = ['/B.mp3', '/C.flac'];
  const work = s.opener.pickFile(async () => paths, 'append'); await flush();
  assert.equal(s.sent.length, 1); assert.equal(s.sent[0].mode, 'append'); assert.deepEqual(s.sent[0].paths, paths);
  s.sent[0].resolve({}); await flush(); s.polls[0].resolve({ currentFile: '/A.wav' }); await work;
  assert.equal(s.statuses[0].currentFile, '/A.wav');
});
test('bad B preserves authoritative A status and structured rejection', async () => {
  const s = setup(); const work = s.opener.openLocalFile('/missing/B.wav');
  s.sent[0].reject({ code: 'file_not_found', message: 'File does not exist.' }); await flush();
  assert.match(s.errors.at(-1), /file_not_found: File does not exist/);
  s.polls[0].resolve({ currentFile: '/A.wav', state: 'playing', positionMs: 12000 }); await work;
  assert.equal(s.statuses[0].currentFile, '/A.wav'); assert.equal(s.statuses[0].positionMs, 12000);
});
test('Stop invalidates late selection or acknowledgements while preserving reservation', async () => {
  const s = setup(), selection = deferred();
  const work = s.opener.pickFile(() => selection.promise); s.opener.invalidate();
  selection.resolve('/A.wav'); await work; assert.equal(s.sent.length, 0);
  const playing = s.opener.openLocalFile('/B.wav'); s.opener.invalidate();
  s.sent[0].resolve({}); await playing; assert.equal(s.polls.length, 0); assert.deepEqual(s.statuses, []);
});
test('many rapid opens/drop rounds each dispatch once, without stale responses', async () => {
  const s = setup();
  for (let n = 0; n < 20; n++) {
    const path = `/music/${n}.wav`; const work = s.opener.dropFiles([path]);
    for (let i = 0; i < 5; i++) void s.opener.dropFiles([path]);
    assert.equal(s.sent.length, n + 1);
    s.sent[n].resolve({}); await flush(); s.polls[n].resolve({ currentFile: path }); await work;
  }
  assert.equal(s.statuses.length, 20); assert.equal(s.opener.busy, false);
});
test('unmount discards pending picker/player/status results', async () => {
  const s = setup(); const work = s.opener.openLocalFile('/A.wav'); s.opener.dispose();
  s.sent[0].reject('late error'); await work;
  assert.deepEqual(s.statuses, []); assert.equal(s.polls.length, 0); assert.deepEqual(s.errors, [null]);
});
test('native listener unmount before async registration ignores events and then unlistens', async () => {
  const registration = deferred(), received = []; let handler, stopped = 0;
  const cleanup = bindNativeDrop((fn) => { handler = fn; return registration.promise; }, e => received.push(e), assert.fail);
  handler('enter'); cleanup(); handler('drop'); registration.resolve(() => stopped++); await flush();
  assert.deepEqual(received, ['enter']); assert.equal(stopped, 1); cleanup(); assert.equal(stopped, 1);
});
test('StrictMode remount delivers a single drop and handles enter/over/leave', async () => {
  const handlers = [], registrations = [], received = [], stops = [];
  const register = (handler) => { const d = deferred(); handlers.push(handler); registrations.push(d); return d.promise; };
  const old = bindNativeDrop(register, e => received.push(e), assert.fail); old();
  const current = bindNativeDrop(register, e => received.push(e), assert.fail);
  registrations[0].resolve(() => stops.push(0)); registrations[1].resolve(() => stops.push(1)); await flush();
  for (const type of ['enter', 'over', 'leave', 'drop']) for (const handler of handlers) handler(type);
  assert.deepEqual(received, ['enter', 'over', 'leave', 'drop']); current();
  assert.deepEqual(stops, [0, 1]);
});
test('registration rejection is reported only while mounted', async () => {
  const errors = [], a = deferred(); const stop = bindNativeDrop(() => a.promise, assert.fail, e => errors.push(e));
  stop(); a.reject('obsolete'); await flush(); assert.deepEqual(errors, []);
  bindNativeDrop(() => Promise.reject('native failed'), assert.fail, e => errors.push(e)); await flush();
  assert.deepEqual(errors, ['native failed']);
});
test('picker filter and Rust extension boundary remain aligned and exclude Opus', () => {
  const rust = readFileSync(new URL('../src-tauri/src/audio/local_file.rs', import.meta.url), 'utf8');
  const section = rust.match(/AUDIO_EXTENSIONS:[\s\S]*?=\s*&\[([\s\S]*?)\];/)[1];
  assert.deepEqual([...section.matchAll(/"([a-z0-9]+)"/g)].map(m => m[1]), AUDIO_EXTENSIONS);
  assert.equal(AUDIO_EXTENSIONS.includes('opus'), false);
  assert.equal(fileOpenMessage(new Error('readable')), 'readable');
});
