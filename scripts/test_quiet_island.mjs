import assert from 'node:assert/strict';
import { test } from 'node:test';
import { registerHooks } from 'node:module';
import { readFileSync, existsSync } from 'node:fs';
import ts from 'typescript';
registerHooks({ resolve(specifier, context, next) {
  if (specifier.startsWith('.')) { const u = new URL(specifier, context.parentURL); for (const suffix of ['', '.ts', '.tsx']) if (existsSync(new URL(u.href + suffix)) && /\.tsx?$/.test(u.pathname + suffix)) return { url: u.href + suffix, shortCircuit: true }; }
  return next(specifier, context);
}, load(url, context, next) {
  if (/\.tsx?$/.test(url)) return { format: 'module', shortCircuit: true, source: ts.transpileModule(readFileSync(new URL(url), 'utf8'), { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX } }).outputText };
  return next(url, context);
} });
const { IslandWindowController, islandMotionMs } = await import('../src/island/windowController.ts');
const { connectIslandHover } = await import('../src/island/hover.ts');
const { OrderedSnapshots, subscribeSnapshots } = await import('../src/island/snapshots.ts');
const { createIslandPlayback } = await import('../src/island/playback.ts');
const { mapPlayerView } = await import('../src/playback/playerView.ts');
const { createPlayerCommands } = await import('../src/playback/playerCommands.ts');
const flush = async () => { for (let i=0;i<12;i++) await Promise.resolve(); };
const deferred = () => { let resolve, reject; const promise = new Promise((a,b)=>{resolve=a;reject=b;}); return { promise, resolve, reject }; };
function windowFixture() {
  let now = 0; const sleeps = []; const operations = []; const timeline = []; let inside = false; let gate = null; let pointerGate = null;
  const record = operation => { operations.push(operation); timeline.push({ at: now, operation }); };
  const clock = async ms => { now += ms; for (let i=0;i<10;i++) { const ready=sleeps.filter(s=>s.at<=now); for(const s of ready){sleeps.splice(sleeps.indexOf(s),1);s.resolve();} await flush(); } };
  const controller = new IslandWindowController({ resize: async (expanded, request) => { record(['native',expanded,request]); if (gate) await gate.promise; }, pointerInside: async()=>pointerGate ? pointerGate.promise : inside, present: phase=>record(['css',phase]), failed: e=>record(['error',String(e)]), schedule: (ms,resolve)=>{const timer={at:now+ms,resolve};sleeps.push(timer);return()=>{const i=sleeps.indexOf(timer);if(i>=0)sleeps.splice(i,1);};}, motionMs:()=>180 });
  return { controller, clock, operations, timeline, timers:()=>sleeps.length, setPointerGate: v=>pointerGate=v, setInside: v=>inside=v, setGate: v=>gate=v };
}
test('expand grows native hitbox first; collapse keeps hitbox until CSS finishes and remains centered by Rust',async()=>{
 const f=windowFixture(); f.controller.enter(); await flush();
 assert.deepEqual(f.operations.slice(0,2),[['native',true,1],['css','EXPANDED']]);
 await f.clock(180); f.controller.leavePointer(); await f.clock(150);
 assert.deepEqual(f.operations.at(-1),['css','COLLAPSED']);
 assert.equal(f.operations.filter(x=>x[0]==='native').length,1);
 await f.clock(180); assert.deepEqual(f.operations.at(-1),['native',false,2]);f.controller.dispose();
});
test('resize generated leave is ignored while cursor remains in native bounds',async()=>{
 const f=windowFixture();f.controller.enter();await flush();await f.clock(180);f.setInside(true);f.controller.leavePointer();await f.clock(150);
 assert.equal(f.operations.some(x=>x[1]===false),false);
 f.setInside(false);f.controller.leavePointer();await f.clock(150);await f.clock(180);assert.deepEqual(f.operations.at(-1),['native',false,2]);f.controller.dispose();
});
test('seek capture and keyboard focus independently keep island expanded',async()=>{
 for(const hold of ['seek','keyboardFocus']){
  const f=windowFixture();f.controller.enter();await flush();await f.clock(180);f.controller[hold](true);f.controller.leavePointer();await f.clock(1000);
  assert.equal(f.operations.some(x=>x[1]===false),false);
  f.controller[hold](false);await f.clock(150);await f.clock(180);await f.clock(180);
  assert.equal(f.operations.some(x=>x[0]==='native'&&x[1]===false),true);f.controller.dispose();
 }
});
test('rapid enter/leave reuses one geometry writer and latest intent wins',async()=>{
 const f=windowFixture(), gate=deferred();f.setGate(gate);f.controller.enter();f.controller.leavePointer();await f.clock(150);f.controller.enter();
 assert.equal(f.operations.length,1);f.setGate(null);gate.resolve();await flush();await f.clock(180);
 assert.equal(f.operations.filter(x=>x[0]==='native').length,1);assert.deepEqual(f.operations.at(-1),['css','EXPANDED']);f.controller.dispose();
});
test('reenter during CSS collapse cancels native shrink; Escape cannot interrupt seek',async()=>{
 const f=windowFixture();f.controller.enter();await flush();await f.clock(180);f.controller.leavePointer();await f.clock(150);f.controller.enter();await f.clock(180);await f.clock(180);
 assert.equal(f.operations.some(x=>x[1]===false),false);
 f.controller.seek(true);f.controller.escape();await f.clock(500);assert.equal(f.operations.some(x=>x[1]===false),false);
 f.controller.seek(false);f.controller.escape();await f.clock(180);assert.deepEqual(f.operations.at(-1),['native',false,2]);f.controller.dispose();
});
test('dispose suppresses delayed resize and render after unmount/StrictMode',async()=>{
 const f=windowFixture(), gate=deferred();f.setGate(gate);f.controller.enter();f.controller.dispose();gate.resolve();await flush();await f.clock(1000);
 assert.deepEqual(f.operations,[['native',true,1]]);
});
test('native resize error is visible and a subsequent entry can retry',async()=>{
 const f=windowFixture(), gate=deferred();f.setGate(gate);f.controller.enter();gate.reject(new Error('resize failed'));await flush();
 assert.ok(f.operations.some(x=>x[0]==='error'));f.setGate(null);f.controller.enter();await flush();assert.deepEqual(f.operations.at(-1),['css','EXPANDED']);f.controller.dispose();
});

test('leave starts CSS at 150ms during expansion; native shrink waits the full 180ms transition',async()=>{
 const f=windowFixture();f.controller.enter();await flush();
 assert.deepEqual(f.timeline.slice(0,2),[{at:0,operation:['native',true,1]},{at:0,operation:['css','EXPANDED']}]);
 f.controller.leavePointer();await f.clock(149);assert.equal(f.operations.some(x=>x[1]==='COLLAPSED'),false);
 await f.clock(1);assert.deepEqual(f.timeline.at(-1),{at:150,operation:['css','COLLAPSED']});
 await f.clock(179);assert.equal(f.operations.filter(x=>x[0]==='native').length,1);
 await f.clock(1);assert.deepEqual(f.timeline.at(-1),{at:330,operation:['native',false,2]});f.controller.dispose();
});
test('reentry before debounce or during pending cursor lookup cancels collapse',async()=>{
 const f=windowFixture();f.controller.enter();await flush();f.controller.leavePointer();await f.clock(149);f.controller.enter();await f.clock(1);
 assert.equal(f.operations.some(x=>x[1]==='COLLAPSED'),false);
 const gate=deferred();f.setPointerGate(gate);f.controller.leavePointer();await f.clock(150);f.controller.enter();gate.resolve(false);await flush();await f.clock(500);
 assert.equal(f.operations.some(x=>x[1]==='COLLAPSED'),false);f.controller.dispose();
});
test('reentry reverses CSS immediately and a later exit cannot reuse the old shrink deadline',async()=>{
 const f=windowFixture();f.controller.enter();await flush();f.controller.leavePointer();await f.clock(150);
 await f.clock(20);f.controller.enter();assert.deepEqual(f.timeline.at(-1),{at:170,operation:['css','EXPANDED']});
 f.controller.leavePointer();await f.clock(150);assert.deepEqual(f.timeline.at(-1),{at:320,operation:['css','COLLAPSED']});
 await f.clock(179);assert.equal(f.operations.filter(x=>x[0]==='native').length,1);
 await f.clock(1);assert.deepEqual(f.timeline.at(-1),{at:500,operation:['native',false,2]});f.controller.dispose();
});
test('reentry during native shrink serializes regrowth before exposing expanded content',async()=>{
 const f=windowFixture();f.controller.enter();await flush();f.controller.leavePointer();await f.clock(150);
 const gate=deferred();f.setGate(gate);await f.clock(180);f.controller.enter();
 assert.equal(f.operations.filter(x=>x[0]==='css'&&x[1]==='EXPANDED').length,1);
 f.setGate(null);gate.resolve();await flush();
 assert.deepEqual(f.operations.slice(-2),[['native',true,3],['css','EXPANDED']]);f.controller.dispose();
});
test('seek or keyboard focus acquired during debounce cancels pending collapse',async()=>{
 for(const hold of ['seek','keyboardFocus']){
  const f=windowFixture();f.controller.enter();await flush();f.controller.leavePointer();await f.clock(149);f.controller[hold](true);await f.clock(500);
  assert.equal(f.operations.some(x=>x[1]==='COLLAPSED'),false);
  f.controller[hold](false);await f.clock(149);assert.equal(f.operations.some(x=>x[1]==='COLLAPSED'),false);
  await f.clock(1);assert.equal(f.operations.at(-1)[1],'COLLAPSED');f.controller.dispose();
 }
});
test('redundant leave and inactive hold notifications do not restart the 150ms debounce',async()=>{
 const f=windowFixture();f.controller.enter();await flush();f.controller.leavePointer();await f.clock(60);
 f.controller.leavePointer();f.controller.seek(false);f.controller.keyboardFocus(false);
 await f.clock(90);assert.deepEqual(f.timeline.at(-1),{at:150,operation:['css','COLLAPSED']});f.controller.dispose();
});

const snapshot=(sequence,state='playing')=>({sequence,queue:{revision:1,entries:[{id:'e1',displayName:'長い曲名'.repeat(20),library:null}],currentEntry:'e1',playbackOrder:['e1'],history:[],historyCursor:null,shuffle:false,repeat:'off',automaticRevision:3,warnings:[],lastError:null,player:{sessionId:'s1',state,durationMs:120000,positionMs:1000,seekGeneration:0,seeking:false,lastError:null,error:null}}});
test('event arriving during initial read wins even if queue revision is unchanged',async()=>{
 const old=deferred(), accepted=[];let listener;let reads=0;let cleaned=0;
 const connection=subscribeSnapshots({listen:async receive=>{listener=receive;return()=>cleaned++;},read:()=>{reads++;return old.promise;}},s=>accepted.push(s),assert.fail);
 await flush();assert.equal(reads,1);listener(snapshot(5,'paused'));old.resolve(snapshot(4));await flush();
 assert.deepEqual(accepted.map(x=>x.queue.player.state),['paused']);connection.dispose();assert.equal(cleaned,1);
});
test('out of order, duplicated and invalid sequence values never overwrite a newer playback state',()=>{
 const order=new OrderedSnapshots();for(const n of [1,2,7])assert.equal(order.accept(snapshot(n)),true);
 for(const n of [7,3,NaN,Infinity,Number.MAX_SAFE_INTEGER+1])assert.equal(order.accept(snapshot(n)),false);
});
test('late listener registration is cleaned exactly once; no initial read after dispose',async()=>{
 const registration=deferred();let stopped=0,reads=0;
 const connection=subscribeSnapshots({listen:()=>registration.promise,read:async()=>{reads++;return snapshot(1);}},assert.fail,assert.fail);
 connection.dispose();registration.resolve(()=>stopped++);await flush();assert.equal(stopped,1);assert.equal(reads,0);
});
test('late initial read and late callbacks cannot publish after dispose',async()=>{
 const read=deferred();let listener;const connection=subscribeSnapshots({listen:async r=>{listener=r;return()=>{};},read:()=>read.promise},assert.fail,assert.fail);
 await flush();connection.dispose();read.resolve(snapshot(1));listener(snapshot(2));await flush();
});
test('island maps confirmed snapshot and sends existing commands without optimistic state or repeat click',async()=>{
 let receive;let current=snapshot(1);const gate=deferred(),calls=[];
 const p=createIslandPlayback({listen:async r=>{receive=r;return()=>{};},read:async()=>current,invoke:async(...a)=>{calls.push(a);await gate.promise;}},()=>{});
 await flush();const commands=createPlayerCommands(p.read,p.control);const first=commands.togglePlayback();await commands.togglePlayback();
 assert.equal(calls.length,1);assert.equal(p.read().playback.state,'playing');assert.equal(mapPlayerView({...p.read(),track:null}).controls.canTogglePlayback,false);
 current=snapshot(3,'paused');receive(current);gate.resolve();await first;assert.equal(p.read().playback.state,'paused');assert.equal(p.read().busy,false);p.dispose();
});
test('seek uses existing session guard and stale failure cannot attach to a replacement track',async()=>{
 let current=snapshot(1);let receive;const gate=deferred(),calls=[];
 const p=createIslandPlayback({listen:async r=>{receive=r;return()=>{};},read:async()=>current,invoke:async(...a)=>{calls.push(a);await gate.promise;}},()=>{});await flush();
 const c=createPlayerCommands(p.read,p.control), seeking=c.seek(4200,'s1');
 current=snapshot(2);current.queue.player.sessionId='s2';receive(current);gate.reject(Error('old seek failed'));await seeking;
 assert.equal(p.read().error,null);assert.deepEqual(calls[0],['player_seek',{positionMs:4200,expectedSessionId:'s1'}]);p.dispose();
});
test('failed navigation re-reads authority and retains current identity',async()=>{
 let current=snapshot(1);const p=createIslandPlayback({listen:async()=>()=>{},read:async()=>current,invoke:async()=>{current=snapshot(2);throw Error('output unavailable');}},()=>{});await flush();
 await createPlayerCommands(p.read,p.control).next();assert.equal(p.read().queue.currentEntry,'e1');assert.match(p.read().error,/output unavailable/);assert.equal(p.read().busy,false);p.dispose();
});
test('window ACL scopes preserve all existing main commands and keep mutations/creation out of island',()=>{
 const read=p=>readFileSync(new URL('../'+p,import.meta.url),'utf8');const lib=read('src-tauri/src/lib.rs'),perms=read('src-tauri/permissions/windows.toml');
 const [main,island]=[...perms.matchAll(/commands.allow = (\[[\s\S]*?\])/g)].map(m=>JSON.parse(m[1]));
 for(const m of lib.matchAll(/commands::\w+::(\w+),/g))assert.ok(main.includes(m[1]),m[1]);
 for(const disallowed of ['queue_clear','queue_replace_and_play','library_add_folder','player_set_volume','quiet_island_set_mode'])assert.ok(!island.includes(disallowed));
 const cap=JSON.parse(read('src-tauri/capabilities/quiet-island.json'));assert.deepEqual(cap.windows,['quiet-island']);
 assert.deepEqual(cap.permissions,['core:event:allow-listen','core:event:allow-unlisten','island-commands']);
});

test('occluded WebKit and reduced-motion never wait on a suspended CSS timeline',()=>{
 assert.equal(islandMotionMs(true,false),180);
 for(const [visible,reduced] of [[false,false],[false,true],[true,true]]) assert.equal(islandMotionMs(visible,reduced),0);
});


test('native hover survives focus loss while the pointer is inside; duplicate enters do not resize',async()=>{
 const f=windowFixture();f.controller.enter();await flush();f.controller.enter();f.controller.keyboardFocus(true);f.controller.keyboardFocus(false);await f.clock(1000);
 assert.deepEqual(f.operations,[['native',true,1],['css','EXPANDED']]);assert.equal(f.timers(),0);f.controller.dispose();
});
test('dispose cancels grace and motion timers; rejected synthetic exits do not start polling',async()=>{
 for(const motion of [false,true]){const f=windowFixture();f.controller.enter();await flush();f.controller.leavePointer();if(motion)await f.clock(150);assert.equal(f.timers(),1);f.controller.dispose();await flush();assert.equal(f.timers(),0);}
 const f=windowFixture();f.controller.enter();await flush();f.setInside(true);f.controller.leavePointer();await f.clock(150);assert.equal(f.timers(),0);await f.clock(10000);assert.equal(f.operations.length,2);f.controller.dispose();
});
test('native hover listeners register before ready and dispatch independently of focus and DOM',async()=>{
 let receive,stopped=0;const f=windowFixture(),order=[];
 const disconnect=connectIslandHover({listen:async r=>{order.push('listen');receive=r;return()=>stopped++;},ready:async()=>{order.push('ready');return {epoch:2,nativeHover:true,inside:false};},connect:()=>f.controller,failed:assert.fail});
 await flush();assert.deepEqual(order,['listen','ready']);receive(true);await flush();assert.equal(f.operations.at(-1)[1],'EXPANDED');receive(false);await f.clock(149);assert.equal(f.operations.at(-1)[1],'EXPANDED');receive(true);await f.clock(1000);assert.equal(f.operations.length,2);disconnect();disconnect();assert.equal(stopped,1);assert.equal(f.timers(),0);
});
test('late hover registration is released and does not ready a disposed window',async()=>{
 const registration=deferred();let stopped=0,ready=0;
 const disconnect=connectIslandHover({listen:()=>registration.promise,ready:async()=>{ready++;},connect:assert.fail,failed:assert.fail});
 disconnect();registration.resolve(()=>stopped++);await flush();assert.equal(stopped,1);assert.equal(ready,0);
});
test('latest native hover during ready wins; late ready never creates a controller',async()=>{
 for(const disposed of [false,true]){let receive,stopped=0;const ready=deferred(),f=windowFixture();
 const disconnect=connectIslandHover({listen:async r=>{receive=r;return()=>stopped++;},ready:()=>ready.promise,connect:()=>{assert.equal(disposed,false);return f.controller;},failed:assert.fail});
 await flush();receive(true);if(disposed)disconnect();ready.resolve({epoch:1,nativeHover:true,inside:false});await flush();assert.equal(f.operations.some(x=>x[1]==='EXPANDED'),!disposed);disconnect();assert.equal(stopped,1);}
});
test('hover listener failure is visible and acquired resources are cleaned',async()=>{
 let stopped=0,failed=0;const disconnect=connectIslandHover({listen:async()=>()=>stopped++,ready:async()=>{throw Error('tracking unavailable');},connect:assert.fail,failed:()=>failed++});await flush();assert.equal(failed,1);assert.equal(stopped,1);disconnect();assert.equal(stopped,1);
});

test('Now Playing updates on same-entry metadata revision and ignores older initial read', async()=>{
 const initial=deferred();let receive;const changes=[];
 const p=createIslandPlayback({listen:async r=>{receive=r;return()=>{};},read:()=>initial.promise,invoke:async()=>{}},v=>changes.push(v));await flush();
 const value=(sequence,title,revision)=>{const s=snapshot(sequence);s.nowPlaying={entryId:s.queue.currentEntry,sessionId:s.queue.player.sessionId,trackId:'stable-A',title,artist:'Artist',album:'Album',artwork:null,revision,libraryRevision:revision,metadataStatus:'library'};return s;};
 receive(value(3,'Metadata title',2)); initial.resolve(value(1,'Old title',1));await flush();
 assert.equal(p.read().nowPlaying.title,'Metadata title');
 receive(value(4,'Edited title',3));assert.equal(p.read().nowPlaying.title,'Edited title');assert.ok(changes.length>=2);
 const mismatch=value(5,'Wrong session',4);mismatch.nowPlaying.sessionId='old-session';receive(mismatch);assert.equal(p.read().nowPlaying,null);p.dispose();
});
test('artwork identity distinguishes fast A B A, repaired same hash, and duplicate queue entries',async()=>{
 const {nowPlayingArtworkKey}=await import('../src/playback/nowPlaying.ts');
 const a={entryId:'a',sessionId:'s1',trackId:'stable-A',revision:1,artwork:{id:'hash',thumbnailVersion:1}};
 for(const change of [{entryId:'b'},{sessionId:'s2'},{trackId:'stable-B'},{revision:2},{artwork:{id:'other',thumbnailVersion:1}}])assert.notEqual(nowPlayingArtworkKey(a),nowPlayingArtworkKey({...a,...change}));
 assert.equal(nowPlayingArtworkKey(a),nowPlayingArtworkKey({...a}));
});


test('system boundary invalidates in-flight geometry and timers without replacing playback',async()=>{
 const gate=deferred(),first=windowFixture(),second=windowFixture();first.setGate(gate);
 let hover,boundary,stopped=0;const epochs=[];
 const disconnect=connectIslandHover({listen:async r=>{hover=r;return()=>stopped++;},listenLifecycle:async r=>{boundary=r;return()=>stopped++;},ready:async()=>({epoch:1,nativeHover:true,inside:false}),connect:r=>{epochs.push(r.epoch);return r.epoch===1?first.controller:second.controller;},failed:assert.fail});
 await flush();hover(true);await flush();boundary({epoch:2,nativeHover:true,inside:false});gate.resolve();await flush();
 assert.equal(first.operations.some(x=>x[1]==='EXPANDED'),false);assert.equal(first.timers(),0);
 boundary({epoch:1,nativeHover:true,inside:true});boundary({epoch:2,nativeHover:true,inside:true});assert.deepEqual(epochs,[1,2]);
 hover(true);await flush();assert.equal(second.operations.at(-1)[1],'EXPANDED');disconnect();disconnect();assert.equal(stopped,2);
});
test('sleep/space boundary beats delayed ready and lifecycle listener is cleaned on late registration',async()=>{
 for(const disposeEarly of [false,true]){
  let boundary;const registration=deferred(),ready=deferred(),epochs=[];let stopped=0;
  const disconnect=connectIslandHover({listen:async()=>()=>stopped++,listenLifecycle:r=>{boundary=r;return registration.promise;},ready:()=>ready.promise,connect:r=>{epochs.push(r.epoch);return windowFixture().controller;},failed:assert.fail});
  await flush();if(disposeEarly)disconnect();registration.resolve(()=>stopped++);await flush();
  boundary({epoch:4,nativeHover:true,inside:false});ready.resolve({epoch:3,nativeHover:true,inside:true});await flush();
  assert.deepEqual(epochs,disposeEarly?[]:[4]);disconnect();assert.equal(stopped,2);
 }
});

test('drag holds capsule geometry during enter/leave and releases the latest hover intent', async () => {
 const f = windowFixture();
 f.controller.drag(true); f.controller.enter(); await flush();
 assert.deepEqual(f.operations, []);
 f.controller.drag(false); await flush();
 assert.deepEqual(f.operations.slice(0,2), [['native',true,1],['css','EXPANDED']]);
 f.controller.drag(true); f.controller.leavePointer(); await f.clock(500);
 assert.equal(f.operations.length,2);
 f.setInside(false); f.controller.drag(false); await f.clock(150); await f.clock(180);
 assert.deepEqual(f.operations.at(-1),['native',false,2]);
 f.controller.dispose();
});

test('drag preserves grab offset and last release position with one outstanding move', async () => {
 const { islandDrag } = await import('../src/island/drag.ts');
 const gate = deferred(), calls = [];
 const grip = islandDrag(async p => { calls.push(p); await gate.promise; }, assert.fail);
 grip.begin({x:100,y:100},{x:-40,y:20});
 grip.update({x:101,y:101}); assert.equal(calls.length,0);
 grip.update({x:160,y:170}); grip.update({x:170,y:180}); grip.update({x:180,y:190});
 grip.end(); grip.update({x:250,y:250});
 assert.deepEqual(calls,[{x:200,y:150}]);
 gate.resolve(); await flush();
 assert.deepEqual(calls,[{x:200,y:150},{x:220,y:170}]);
 grip.dispose();
});
