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
const {formatPlaybackTime, durationOf, keyboardSeek, SeekPreview, nextRepeat, queueToggleOpens}=await import('../src/playback/presentation.ts');
const {createElement}=await import('react');
const {renderToStaticMarkup}=await import('react-dom/server');
const {default:PersistentPlayer}=await import('../src/PersistentPlayer.tsx');
const {mapPlayerView}=await import('../src/playback/playerView.ts');
const {createPlayerCommands}=await import('../src/playback/playerCommands.ts');
const status=(patch={})=>({sessionId:'s1',state:'playing',durationMs:120000,seekGeneration:0,seeking:false,...patch});
test('playback time is stable musical time; unknown, invalid, negative and hours are explicit',()=>{
 for(const [value,result] of [[0,'0:00'],[999,'0:00'],[61001,'1:01'],[3601000,'1:00:01'],[-20,'0:00'],[null,'—:—'],[NaN,'—:—'],[Infinity,'—:—']]) assert.equal(formatPlaybackTime(value),result);
 for(const value of [undefined,0,-1,NaN,Infinity]) assert.equal(durationOf(value),0);
});
test('keyboard seek has 5s arrows, 10s pages and clamped boundaries',()=>{
 assert.equal(keyboardSeek('ArrowRight',1200,120000),6200);assert.equal(keyboardSeek('ArrowDown',1200,120000),0);
 assert.equal(keyboardSeek('PageUp',118000,120000),120000);assert.equal(keyboardSeek('PageDown',20000,120000),10000);
 assert.equal(keyboardSeek('Home',25000,120000),0);assert.equal(keyboardSeek('End',0,123456),123456);assert.equal(keyboardSeek(' ',0,120000),null);
});
test('drag is preview only; release consumes the latest target once, blur cannot double commit',()=>{
 const g=new SeekPreview();g.begin(status(),1000);
 for(let p=2000;p<=60000;p+=1000)g.change(p,status());
 assert.equal(g.shown(status()),60000);assert.equal(g.take(status()).position,60000);assert.equal(g.take(status()),null);
});
test('backend position updates do not replace a scrub; playing and paused use same session',()=>{
 const g=new SeekPreview();g.change(4200,status());assert.equal(g.shown(status({positionMs:9000})),4200);
 assert.equal(g.take(status({state:'paused'})).position,4200);
});
test('EOF, next, stop, loading and a newer seek generation invalidate an old gesture',()=>{
 for(const patch of [{sessionId:'s2'},{state:'stopped'},{state:'loading'},{seekGeneration:1},{seeking:true},{durationMs:0}]){
  const g=new SeekPreview();g.begin(status(),0);g.change(4200,status());const next=status(patch);
  assert.equal(g.shown(next),null);g.change(6000,next);assert.equal(g.take(next),null);
 }
});
test('duration unavailable and null session cannot create a seek; cancel and no-change do not commit',()=>{
 for(const s of [null,status({durationMs:0}),status({durationMs:NaN}),status({sessionId:null})]){const g=new SeekPreview();g.change(4200,s);assert.equal(g.take(s),null);}
 const g=new SeekPreview();g.begin(status(),2000);assert.equal(g.take(status()),null);g.change(4200,status());g.cancel();assert.equal(g.take(status()),null);
});
test('repeat cycles Rust modes and Queue intent distinguishes open Widgets from open Queue',()=>{
 assert.deepEqual(['off','one','all'].map(nextRepeat),['one','all','off']);
 assert.equal(queueToggleOpens(false,'queue'),true);assert.equal(queueToggleOpens(false,'widgets'),true);
 assert.equal(queueToggleOpens(true,'widgets'),true);assert.equal(queueToggleOpens(true,'queue'),false);
});
function render(track,state='playing',error=null){
 const player={queue:{entries:[{id:'e1',displayName:'temporary.wav'}],currentEntry:'e1',repeat:'off',shuffle:false},playback:{...status(),state},busy:false,error,control:async()=>{},progress:null};
 return renderToStaticMarkup(createElement(PersistentPlayer,{player,track,revision:1,queueOpen:false,toggleQueue(){}}));
}
test('actual player markup retains CJK full titles, artist, album, missing source and artwork fallback',()=>{
 for(const title of ['妄想感傷代償連盟','アンノウン・マザーグース','グリーンライツ・セレナーデ']){
  const markup=render({title,artist:'Fixture Artist',album:'Fixture Album',available:false,artwork:null});
  assert.ok(markup.includes(`title="${title}"`));assert.ok(markup.includes('Fixture Artist'));assert.ok(markup.includes('Fixture Album'));
  assert.ok(markup.includes('Source unavailable'));assert.ok(markup.includes('Artwork unavailable'));
 }
});
test('unindexed direct file does not invent metadata and authoritative transport states stay accessible',()=>{
 for(const [state,label] of [['stopped','Play'],['playing','Pause'],['paused','Resume'],['loading','Play']]){
  const markup=render(null,state);assert.ok(markup.includes('temporary.wav'));assert.ok(markup.includes('Local file'));
  assert.ok(markup.includes(`aria-label="${label}"`));assert.ok(markup.includes('aria-label="Stop playback"'));
 }
 assert.ok(render(null,'stopped','no_compatible_output').includes('Playback error'));
});

const state=(patch={})=>({
 playback:status({output:{deviceName:'Fixture output',sampleRate:48000,channels:2,sampleFormat:'f32'}}),
 queue:{entries:[{id:'e1',displayName:'temporary.wav',library:null}],currentEntry:'e1',repeat:'off',shuffle:false,automaticRevision:12,lastError:null},
 busy:false,error:null,track:null,...patch,
});
test('shared view contains serializable data, copies output and leaves confirmed input untouched',()=>{
 const input=state({track:{title:'長い曲名'.repeat(30),artist:'初音ミク',album:'作品集',artwork:{id:'cover-1'},available:false}});
 const before=JSON.stringify(input);
 Object.freeze(input.playback.output);Object.freeze(input.playback);Object.freeze(input.queue.entries);Object.freeze(input.queue);Object.freeze(input);
 const view=mapPlayerView(input);
 assert.equal(view.title,input.track.title);assert.equal(view.artworkId,'cover-1');assert.equal(view.sourceUnavailable,true);
 assert.equal(view.controls.mainLabel,'Pause');assert.equal(view.controls.canTogglePlayback,true);
 assert.deepEqual(JSON.parse(JSON.stringify(view)),view);assert.notEqual(view.output,input.playback.output);
 assert.equal(JSON.stringify(input),before);
});
test('shared view separates error from Rust state, clears orphan metadata and disables unavailable actions',()=>{
 const paused=mapPlayerView(state({playback:status({state:'paused',error:'device unavailable'}),error:null}));
 assert.equal(paused.state,'paused');assert.equal(paused.stateLabel,'Playback error');assert.equal(paused.controls.mainLabel,'Resume');
 const unavailable=mapPlayerView(state({playback:null,queue:null,track:{title:'stale',artwork:{id:'stale'}}}));
 assert.equal(unavailable.state,'unavailable');assert.equal(unavailable.title,'Choose something to play');assert.equal(unavailable.artworkId,null);
 for(const key of ['canTogglePlayback','canNavigate','canChangeMode','canStop'])assert.equal(unavailable.controls[key],false);
 assert.equal(mapPlayerView(state({playback:status({state:'loading'})})).controls.canTogglePlayback,false);
 assert.equal(mapPlayerView(state({busy:true})).controls.canStop,true);
});
test('commands read the latest snapshot and forward existing navigation/session arguments without changing state',async()=>{
 let current=state();const calls=[];const commands=createPlayerCommands(()=>current,async(...args)=>{calls.push(args);});
 await commands.togglePlayback();current=state({playback:status({state:'paused'})});await commands.togglePlayback();
 current=state({playback:status({state:'stopped'})});await commands.togglePlayback();
 current.queue.automaticRevision=99;await commands.next();await commands.previous();
 assert.deepEqual(calls,[['pause'],['resume'],['queue_play_entry',undefined,{entryId:'e1'}],['player_next',undefined,{automaticRevision:99}],['player_previous']]);
 assert.equal(current.playback.state,'stopped');assert.equal(current.queue.currentEntry,'e1');
});
test('commands preserve confirmed shuffle/repeat and do not invent optimistic mode state',async()=>{
 const current=state();const calls=[];const commands=createPlayerCommands(()=>current,async(...args)=>{calls.push(args);});
 await commands.toggleShuffle();await commands.toggleShuffle();
 for(const repeat of ['off','one','all']){current.queue.repeat=repeat;await commands.cycleRepeat();}
 assert.deepEqual(calls.map(c=>c[2]),[{enabled:true},{enabled:true},{mode:'one'},{mode:'all'},{mode:'off'}]);
 assert.equal(current.queue.shuffle,false);assert.equal(current.queue.repeat,'all');
});
test('unavailable and busy commands are no-ops while Stop remains an operation escape',async()=>{
 let current=state({playback:null,queue:null});const calls=[];const commands=createPlayerCommands(()=>current,async(...args)=>{calls.push(args);});
 for(const name of ['togglePlayback','previous','next','toggleShuffle','cycleRepeat','stop'])await commands[name]();
 assert.deepEqual(calls,[]);
 current=state({busy:true});
 for(const name of ['togglePlayback','previous','next','toggleShuffle','cycleRepeat'])await commands[name]();
 await commands.seek(1000,'s1');assert.deepEqual(calls,[]);await commands.stop();assert.deepEqual(calls,[['stop']]);
});
test('shared seek validates and bounds intent but always forwards the observed session to the controller',async()=>{
 let current=state();const calls=[];const commands=createPlayerCommands(()=>current,async(...args)=>{calls.push(args);});
 await commands.seek(200000,'s1');await commands.seek(-20,'s1');await commands.seek(1234.6,'s1');
 for(const position of [NaN,Infinity,-Infinity])await commands.seek(position,'s1');
 current=state({playback:status({sessionId:'s2'})});await commands.seek(5000,'s1');
 for(const patch of [{state:'stopped'},{state:'loading'},{durationMs:0},{seeking:true},{sessionId:null}]){
  current=state({playback:status(patch)});await commands.seek(5000,'s1');
 }
 assert.deepEqual(calls,[['seek',120000,{expectedSessionId:'s1'}],['seek',0,{expectedSessionId:'s1'}],['seek',1235,{expectedSessionId:'s1'}]]);
});
test('command adapter does not hide transport failures or perform a confirmation poll of its own',async()=>{
 let count=0;const error=new Error('transport unavailable');
 const commands=createPlayerCommands(()=>state(),async()=>{count++;throw error;});
 await assert.rejects(commands.togglePlayback(),cause=>cause===error);assert.equal(count,1);
});
