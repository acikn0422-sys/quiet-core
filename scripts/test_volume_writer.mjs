import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import ts from 'typescript';
const source = readFileSync(new URL('../src/volumeWriter.ts', import.meta.url), 'utf8');
const js = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText;
const { VolumeWriter } = await import(`data:text/javascript;base64,${Buffer.from(js).toString('base64')}`);
const flush = async () => { for (let i = 0; i < 5; ++i) await Promise.resolve(); };
function setup() {
  let now = 0, next = 0;
  const timers = new Map(), sent = [], accepted = [], errors = [];
  const clock = {
    now: () => now,
    later: (fn, ms) => { const id = ++next; timers.set(id, { fn, at: now + ms }); return id; },
    cancel: (id) => timers.delete(id),
  };
  const writer = new VolumeWriter((write) => new Promise((resolve, reject) => sent.push({ write, resolve, reject, at: now })),
    (status) => accepted.push(status), (error) => errors.push(error), () => {}, clock);
  return { writer, sent, accepted, errors, advance(ms) {
    now += ms;
    for (const [id, timer] of [...timers]) if (timer.at <= now) { timers.delete(id); timer.fn(); }
  }, timers };
}
test('drag targets are coalesced to 25 Hz with one in-flight write', async () => {
  const s = setup();
  s.writer.request({ volume: 0.8 });
  for (let n = 1; n <= 20; n++) s.writer.request({ volume: n / 100 });
  assert.equal(s.sent.length, 1);
  s.sent[0].resolve({ revision: 1 }); await flush();
  assert.equal(s.accepted.length, 0);
  s.advance(39); assert.equal(s.sent.length, 1);
  s.advance(1); assert.equal(s.sent.length, 2);
  assert.deepEqual(s.sent[1].write, { volume: 0.2 });
  s.sent[1].resolve({ revision: 2 }); await flush();
  assert.deepEqual(s.accepted, [{ revision: 2 }]);
  assert.equal(s.writer.pending, false);
});
test('release submits the final value after an in-flight request, before throttle delay', async () => {
  const s = setup();
  s.writer.request({ volume: 0.8 });
  s.writer.request({ volume: 0.5 });
  s.writer.request({ volume: 0.72 }, true);
  assert.equal(s.sent.length, 1);
  s.sent[0].resolve({ revision: 1 }); await flush();
  assert.deepEqual(s.sent.map((x) => x.write), [{ volume: 0.8 }, { volume: 0.72 }]);
  assert.equal(s.sent[1].at, 0);
  s.sent[1].resolve({ revision: 2 }); await flush();
  assert.equal(s.writer.pending, false);
});
test('final value cancels a scheduled intermediate drag write', async () => {
  const s = setup();
  s.writer.request({ volume: 1 });
  s.sent[0].resolve({ revision: 1 }); await flush();
  s.writer.request({ volume: 0.4 }); assert.equal(s.timers.size, 1);
  s.writer.request({ volume: 0 }, true); assert.equal(s.timers.size, 0);
  assert.deepEqual(s.sent[1].write, { volume: 0 });
  s.advance(100); assert.equal(s.sent.length, 2);
});
test('older errors cannot overwrite a newer target; latest failure clears pending', async () => {
  const s = setup();
  s.writer.request({ volume: 0.1 }); s.writer.request({ volume: 0.9 }, true);
  s.sent[0].reject('old'); await flush(); assert.deepEqual(s.errors, []);
  s.sent[1].reject('latest'); await flush(); assert.deepEqual(s.errors, ['latest']);
  assert.equal(s.writer.pending, false);
});
test('mute commands use the same ordered writer', async () => {
  const s = setup();
  s.writer.request({ volume: 0.72 }, true);
  s.writer.request({ muted: true }, true);
  s.sent[0].resolve({ revision: 1 }); await flush();
  assert.deepEqual(s.sent[1].write, { muted: true });
  s.sent[1].resolve({ revision: 2 }); await flush();
  s.writer.request({ muted: false }, true);
  assert.deepEqual(s.sent[2].write, { muted: false });
});
test('unmount cancels queued sends and ignores late responses', async () => {
  const s = setup();
  s.writer.request({ volume: 0.5 }); s.writer.request({ volume: 1 }); s.writer.dispose();
  s.sent[0].resolve({ revision: 1 }); await flush(); s.advance(100);
  assert.equal(s.sent.length, 1); assert.deepEqual(s.accepted, []);
  s.writer.request({ volume: 0 }); assert.equal(s.sent.length, 1);
});
