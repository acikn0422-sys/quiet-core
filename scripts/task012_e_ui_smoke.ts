// Real WKWebView and Rust IPC, using only the existing private silent C fixture.
import {invoke} from '@tauri-apps/api/core';
import type {QueueStatus} from '../src/FilePlaybackPanel';
import type {VolumeStatus} from '../src/volumeWriter';
import {runPlayerRuntimeTests} from './task012_e_runtime_tests';
const pause=(ms=80)=>new Promise(r=>setTimeout(r,ms));
const checks:string[]=[],warnings:string[]=[];
const assert=(value:unknown,name:string)=>{if(!value)throw new Error(name);checks.push(name);void invoke('ui_smoke_step',{name});};
async function until<T>(read:()=>T|Promise<T>,name:string,ms=10000):Promise<NonNullable<T>>{const end=performance.now()+ms;while(performance.now()<end){const value=await read();if(value)return value as NonNullable<T>;await pause(40);}throw new Error(`Timed out: ${name}`);}
const status=()=>invoke<QueueStatus>('queue_status');
const volume=()=>invoke<VolumeStatus>('player_volume_status');
const footer=()=>document.querySelector('.persistent-player')!;
async function click(selector:string,scope:ParentNode=document){const b=await until(()=>{const b=scope.querySelector<HTMLButtonElement>(selector);return b&&!b.disabled?b:null;},selector);b.click();await pause();}
function inputValue(input:HTMLInputElement,value:number|string){Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(input,String(value));input.dispatchEvent(new Event('input',{bubbles:true}));}
function key(input:HTMLElement,type:string,key:string){input.dispatchEvent(new KeyboardEvent(type,{key,bubbles:true}));}
function select(select:HTMLSelectElement,value:string){select.value=value;select.dispatchEvent(new Event('change',{bubbles:true}));}
const position=()=>document.getElementById('playback-position') as HTMLInputElement;
async function commit(target:number){await until(()=>!position().disabled,'timeline enabled');inputValue(position(),target);await pause(20);key(position(),'keyup','ArrowRight');await until(async()=>{const s=(await status()).player;return s.lastSeekTargetMs===target&&!s.seeking;},`seek ${target}`);await until(()=>!position().disabled,'seek settled');}
export async function run(){
 const oldError=console.error,oldWarn=console.warn;console.error=(...a)=>{warnings.push(a.map(String).join(' '));oldError(...a);};console.warn=(...a)=>{warnings.push(a.map(String).join(' '));oldWarn(...a);};
 try{
  await until(()=>document.querySelectorAll('.song-table tbody tr').length===100,'initial library');
  assert(document.querySelector('.page-footer')?.textContent?.includes('252'),'native: library loads 252 private fixture rows');
  const availability=[...document.querySelectorAll('select')].find(s=>[...s.options].some(o=>o.value==='available'))!;select(availability,'available');await pause(350);
  document.querySelector('.song-table tbody tr')!.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}));
  let q=await until(async()=>{const q=await status();return q.player.state==='playing'?q:null;},'play Songs');
  const initialSession=q.player.sessionId;assert(q.entries.length===250,'native: Songs retains full query queue');
  await click('[aria-label="Pause"]',footer());await until(async()=>(await status()).player.state==='paused','pause');
  const frozen=(await status()).player.positionMs;await pause(250);assert((await status()).player.positionMs===frozen,'native: paused clock frozen');
  await until(()=>footer().textContent?.includes('Song 000'),'metadata');assert(footer().querySelector('[aria-label="Artwork unavailable"]'),'native: no-cover fallback');
  await runPlayerRuntimeTests(assert);
  const counts=()=>({...((window as any).__QC_TEST_IPC_COUNTS__??{})});
  const before=counts().player_seek??0;inputValue(position(),3000);inputValue(position(),4000);await pause();
  assert((counts().player_seek??0)===before&&position().value==='4000','native: preview sends no seek IPC');
  key(position(),'keyup','ArrowRight');await until(async()=>{const s=(await status()).player;return s.lastSeekTargetMs===4000&&!s.seeking;},'paused seek');
  assert((counts().player_seek??0)===before+1&&(await status()).player.state==='paused','native: release commits once and preserves pause');
  await click('[aria-label="Resume"]',footer());await until(async()=>(await status()).player.state==='playing','resume');
  assert((await status()).player.sessionId===initialSession,'native: Pause Seek Resume retain session');
  await commit(2000);assert((await status()).player.state==='playing','native: playing seek');
  await click('[aria-label="Pause"]',footer());await until(async()=>(await status()).player.state==='paused','pause navigation');
  for(const view of ['Albums','Artists','Songs']){const nav=[...document.querySelectorAll<HTMLButtonElement>('.sidebar nav button')].find(b=>b.textContent===view)!;nav.click();await until(()=>view==='Songs'?document.querySelector('.song-table'):view==='Albums'?document.querySelector('.album-card'):document.querySelector('.artist-list button'),view);assert((await status()).player.sessionId===initialSession,`native: ${view} retains session`);}
  await click('#queue-toggle');assert(document.getElementById('utility-queue-tab')?.getAttribute('aria-selected')==='true','native: Queue opens Queue tab');
  await click('#utility-widgets-tab');await click('#queue-toggle');assert(document.getElementById('utility-queue-tab')?.getAttribute('aria-selected')==='true'&&!(document.querySelector('.utility-panel') as HTMLElement).hidden,'native: Queue switches Widgets to Queue');
  await click('#queue-toggle');assert((document.querySelector('.utility-panel') as HTMLElement).hidden,'native: active Queue toggle closes');
  await click('#queue-toggle');await click('#utility-widgets-tab');
  document.querySelectorAll<HTMLInputElement>('.widget-settings input[type="checkbox"]').forEach(i=>i.click());
  await until(()=>document.querySelector('[data-widget-id="core.codec-info"]')?.textContent?.includes('Source audio'),'Codec');
  await until(()=>document.querySelector('[data-widget-id="core.library-stats"]')?.textContent?.includes('252'),'Stats');
  await click('[aria-label="Resume"]',footer());await commit(0);await pause(300);
  const renders=()=>({...((window as any).__QC_TEST_RENDER_COUNTS__??{})});const r0=renders(),c0=counts();await pause(1000);const r1=renders(),c1=counts();
  assert(r0.SongTable===r1.SongTable&&r0.CodecInfo===r1.CodecInfo&&r0.AppShell===r1.AppShell,'native: clock ticks do not rerender Songs Codec AppShell');
  assert((c1.queue_status??0)-(c0.queue_status??0)<=7&&(c1.library_stats??0)===(c0.library_stats??0),'native: widgets add no polling');
  await click('[aria-label="Pause"]',footer());await until(async()=>(await status()).player.state==='paused','pause sizes');
  for(const [width,height] of [[1440,900],[1280,800],[1024,680],[900,600],[720,580]]){
   await invoke('fixture_resize',{width,height});await pause(140);
   const f=footer().getBoundingClientRect(),left=footer().querySelector('.now-playing')!.getBoundingClientRect(),center=footer().querySelector('.player-center')!.getBoundingClientRect(),right=footer().querySelector('.player-right')!.getBoundingClientRect();
   assert(left.right<=center.left&&center.right<=right.left&&f.bottom<=innerHeight+1,`native: ${width} columns do not overlap`);
   assert(Math.abs((center.left+center.right)/2-innerWidth/2)<1,`native: ${width} transport centered`);
   const controls=[...footer().querySelectorAll<HTMLButtonElement|HTMLInputElement>('button,input[type="range"]')];
   assert(controls.every(b=>{const r=b.getBoundingClientRect();const hit=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return r.left>=f.left&&r.right<=f.right&&r.top>=f.top&&r.bottom<=f.bottom&&!!hit&&b.contains(hit);}),`native: ${width} control hit centers unobscured`);
   assert(position().getBoundingClientRect().height>=28,`native: ${width} timeline hit area 28px`);
  }
  await invoke('fixture_resize',{width:1240,height:800});await pause();
  document.querySelectorAll<HTMLInputElement>('.widget-settings input[type="checkbox"]').forEach(i=>{if(i.checked)i.click();});
  await click('[aria-label="Close utility panel"]');assert(document.activeElement?.id==='queue-toggle','native: Utility close restores focus');
  assert((await status()).player.sessionId===initialSession,'native: widget lifecycle preserves session');
  await click('[aria-label="Shuffle"]',footer());await until(async()=>(await status()).shuffle,'shuffle');assert(footer().querySelector('[aria-label="Shuffle"]')?.getAttribute('aria-pressed')==='true','native: confirmed shuffle');
  for(const [from,to,mark] of [['off','one','1'],['one','all','All'],['all','off','Off']]){await click(`[aria-label="Repeat: ${from}"]`,footer());await until(async()=>(await status()).repeat===to,`repeat ${to}`);await until(()=>footer().querySelector(`[aria-label="Repeat: ${to}"]`),'repeat label');assert(footer().querySelector(`[aria-label="Repeat: ${to}"] .mode-mark`)?.textContent===mark,`native: Repeat ${to} noncolor marker`);}
  await click('[aria-label="Shuffle"]',footer());await until(async()=>!(await status()).shuffle,'shuffle off');
  const slider=document.getElementById('playback-volume') as HTMLInputElement;await until(()=>!slider.disabled,'volume');inputValue(slider,37);key(slider,'keyup','ArrowRight');
  await until(async()=>Math.abs((await volume()).volume-.37)<.001,'volume37');await until(()=>!!footer().querySelector('[aria-label="Mute"]'),'mute action');
  await click('[aria-label="Mute"]',footer());let v=await until(async()=>{const v=await volume();return v.muted?v:null;},'muted');assert(Math.abs(v.volume-.37)<.001&&v.effectiveGain===0,'native: mute retains 37 percent');
  await click('[aria-label="Unmute"]',footer());v=await until(async()=>{const v=await volume();return !v.muted?v:null;},'unmuted');assert(Math.abs(v.volume-.37)<.001&&Math.abs(v.effectiveGain-.1369)<.001,'native: unmute retains gain mapping');await invoke('player_set_muted',{muted:true});
  await commit(4500);const oldEntry=(await status()).currentEntry;await click('[aria-label="Previous track"]',footer());await until(async()=>{const s=(await status()).player;return s.lastSeekTargetMs===0&&!s.seeking;},'previous restart');assert((await status()).currentEntry===oldEntry,'native: Previous above3s restarts');
  await click('[aria-label="Next track"]',footer());q=await until(async()=>{const q=await status();return q.currentEntry!==oldEntry?q:null;},'next');const nextSession=q.player.sessionId;
  await click('[aria-label="Previous track"]',footer());await until(async()=>(await status()).currentEntry===oldEntry,'history previous');assert((await status()).player.sessionId!==nextSession,'native: Previous uses history');
  await until(()=>!position().disabled,'seek ready');(window as any).__QC_E_DELAY_SEEK_REPLY__=true;const seekSession=(await status()).player.sessionId;
  inputValue(position(),5000);key(position(),'keyup','ArrowRight');await until(async()=>(await status()).player.lastSeekTargetMs===5000,'delayed seek');
  await invoke('player_next');q=await status();assert(q.player.sessionId!==seekSession,'native: Next while seek acknowledgement pending');await pause(850);(window as any).__QC_E_DELAY_SEEK_REPLY__=false;
  assert(!footer().querySelector('[data-scrubbing]')&&Number(position().value)<4000,'native: stale acknowledgement cannot restore preview');
  await click('[aria-label="Pause"]',footer());await until(()=>!position().disabled,'failure test ready');
  (window as any).__QC_E_FAIL_SEEK_REPLY__='synthetic seek reply failure';
  inputValue(position(),2400);key(position(),'keyup','ArrowRight');
  await until(()=>document.querySelector('.global-status .error')?.textContent?.includes('synthetic seek reply failure'),'visible injected seek failure');
  await until(()=>!position().disabled,'failure preview released');
  assert(Number(position().value)===2400&&(await status()).player.state==='paused','fault injection: seek reply failure is visible and returns to confirmed clock');
  (window as any).__QC_E_FAIL_SEEK_REPLY__=null;
  await click('[aria-label="Resume"]',footer());await until(()=>!position().disabled,'stale failure test ready');
  const failedSession=(await status()).player.sessionId;
  (window as any).__QC_E_FAIL_SEEK_REPLY__='synthetic stale seek failure';(window as any).__QC_E_DELAY_SEEK_REPLY__=true;
  inputValue(position(),3000);key(position(),'keyup','ArrowRight');await until(async()=>(await status()).player.lastSeekTargetMs===3000,'failure request sent');
  await invoke('player_next');await pause(850);
  (window as any).__QC_E_FAIL_SEEK_REPLY__=null;(window as any).__QC_E_DELAY_SEEK_REPLY__=false;
  q=await status();
  assert(q.player.sessionId!==failedSession&&!document.querySelector('.global-status .error')?.textContent?.includes('synthetic stale seek failure'),'fault injection: stale seek error does not attach to replacement track');
  const s=q.player.sessionId;await invoke('player_seek',{positionMs:9000,expectedSessionId:seekSession});assert((await status()).player.sessionId===s&&(await status()).player.lastSeekTargetMs!==9000,'native: Rust suppresses stale session seek');
  await invoke('player_pause');await until(()=>!!footer().querySelector('[aria-label="Resume"]'),'paused before EOF setup');
  await until(()=>!position().disabled,'post race');await commit(11800);await invoke('player_resume');
  inputValue(position(),4000);await until(async()=>(await status()).player.sessionId!==s,'EOF advance');
  // Observe the same frontend projection that a user sees. Before it arrives, the FIFO guard above is the protection.
  await until(()=>Number(position().value)<3500&&!footer().querySelector('[data-scrubbing]'),'frontend observes EOF');
  const seekCount=counts().player_seek;key(position(),'keyup','ArrowRight');await pause(150);
  assert(counts().player_seek===seekCount,'native: EOF during scrub cancels release');
  await click('[aria-label="Stop playback"]',footer());await until(async()=>(await status()).player.state==='stopped','stop');assert((await status()).entries.length===250,'native: Stop retains queue');
  await click('[aria-label="Play"]',footer());await until(async()=>(await status()).player.state==='playing','replay');
  const nextButton=footer().querySelector<HTMLButtonElement>('[aria-label="Next track"]')!;const beforeRapid=await status();for(let i=0;i<10;i++)nextButton.click();await pause(350);q=await status();
  assert(q.entries.length===250&&q.history.length===beforeRapid.history.length+1,'native: rapid Next serializes to one frontend intent');
  const direct=await invoke<string>('fixture_info');const external=direct.replace(/media\/00000.wav$/,'silence.wav');await invoke('queue_replace_and_play',{paths:[external]});
  await until(()=>footer().textContent?.includes('silence.wav')&&footer().textContent?.includes('Local file'),'unindexed direct file');assert(footer().querySelector('[aria-label="Artwork unavailable"]'),'native: unindexed filename and artwork fallback');
  const stable=(await status()).player.sessionId;
  // Exercise the real controller's error channel. A test-owned raw invoke rejection is not a UI error.
  inputValue(document.querySelector('input[type="search"]') as HTMLInputElement,'Song 149');
  await until(()=>document.querySelectorAll('.song-table tbody tr').length===1&&document.querySelector('.song-table tbody tr')?.textContent?.includes('Song 149'),'error target search');
  await invoke('fixture_action',{action:'delete'});
  await click('[aria-label^="Play now:"]',document.querySelector('.song-table tbody tr')!);
  await until(()=>document.querySelector('.global-status .error'),'source error');assert((await status()).player.sessionId===stable,'native: invalid replacement preserves session');assert(document.querySelector('.global-status button')?.textContent==='Open Diagnostics','native: error offers Diagnostics');
  await invoke('fixture_action',{action:'restore'});
  await click('[aria-label="Stop playback"]',footer());
  assert(!warnings.some(w=>/key|state update|unmounted|hook|uncaught/i.test(w)),'native: no React lifecycle warnings');
  await invoke('ui_smoke_report',{report:{passed:true,checks,warnings,physicalListening:false,finderPickerAndDrop:false,syntheticAudio:true,componentTestsUseSyntheticFeed:true}});
 }catch(error){await invoke('ui_smoke_report',{report:{passed:false,error:String(error),checks,warnings,physicalListening:false}});}finally{console.error=oldError;console.warn=oldWarn;}
}
