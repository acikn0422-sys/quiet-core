import { runWidgetSmoke } from './task012_d_widget_smoke';
// Runs only inside the opt-in private fixture app. Real UI + real Tauri IPC, no player mocks.
import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { ArtworkImage } from '../src/features/library/ArtworkPreview';
import { invoke } from '@tauri-apps/api/core';
import type { QueueStatus } from '../src/FilePlaybackPanel';
import { libraryApi } from '../src/features/library/queryApi';
const pause=(ms:number)=>new Promise(r=>setTimeout(r,ms));
const checks:string[]=[];
const warnings:string[]=[];
const assert=(ok:unknown,name:string)=>{if(!ok)throw new Error(name);checks.push(name);void invoke("ui_smoke_step",{name});};
async function until<T>(get:()=>T|Promise<T>,name:string,timeout=8000):Promise<NonNullable<T>> {
 const end=performance.now()+timeout;
 while(performance.now()<end){const value=await get();if(value)return value as NonNullable<T>;await pause(50);}
 throw new Error(`Timed out: ${name}`);
}
function button(text:string,scope:ParentNode=document) {return [...scope.querySelectorAll('button')].find(b=>b.textContent?.trim()===text && b.getClientRects().length > 0) as HTMLButtonElement|undefined;}
async function click(text:string,scope:ParentNode=document){const b=await until(()=>{const b=button(text,scope);return b&&!b.disabled?b:null;},`button ${text}`);b.click();await pause(120);}
const rows=()=>[...document.querySelectorAll('.song-table tbody tr:not(.recent-month)')].filter(r => !(r as HTMLElement).closest('[hidden]'));
const status=()=>invoke<QueueStatus>('queue_status');
async function settled(){await until(()=>!document.querySelector('.library-browser [role="status"]')?.textContent?.includes('Loading'),'page loaded');await pause(80);}
function inputValue(input:HTMLInputElement,value:string){Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(input,value);input.dispatchEvent(new Event('input',{bubbles:true}));}
function selectValue(select:HTMLSelectElement,value:string){select.value=value;select.dispatchEvent(new Event('change',{bubbles:true}));}
async function filterAvailable(){const s=[...document.querySelectorAll('select')].find(s=>[...s.options].some(o=>o.value==='available'))!;selectValue(s,'available');await pause(200);await settled();}
export async function run(){
 const originalError=console.error;console.error=(...args)=>{warnings.push(args.map(String).join(' '));originalError(...args);};
 const originalWarn=console.warn;console.warn=(...args)=>{warnings.push(args.map(String).join(' '));originalWarn(...args);};
 let sourceRate:number|undefined;
 try{
  const fixtureStats=await libraryApi.stats(); const availableCount=fixtureStats.available; const totalCount=fixtureStats.tracks;
  await until(()=>rows().length===100,'initial page');
  assert(document.querySelector('.persistent-player')&&document.querySelector('.sidebar'),'shell and persistent player mounted');
  const title=rows().find(r=>r.querySelector('.title-button'))!.querySelector<HTMLButtonElement>('.title-button')!;
  const originalTitle=title.textContent;
  title.textContent='アンノウン・マザーグース ／ 妄想感傷代償連盟 ／ グリーンライツ・セレナーデ'.repeat(4);
  assert(document.querySelector('.library-main')!.scrollWidth<=document.querySelector('.library-main')!.clientWidth+1,'long CJK title does not create horizontal overflow');
  title.textContent=originalTitle;
  const next = document.querySelector<HTMLButtonElement>('.row-actions button[title="Play next"]:enabled')!;
  next.focus(); await pause(180);
  assert(document.activeElement === next && getComputedStyle(next.parentElement!).opacity === '1','Keyboard focus reveals queue actions');
  assert(next.nextElementSibling?.getAttribute('title') === 'Add to queue','Append follows Play next in tab order');

  assert(document.querySelector('.page-footer')?.textContent?.includes(String(totalCount)),'all indexed includes offline tracks');
  assert(rows().some(r=>r.textContent?.includes('Unavailable')),'missing rows visibly unavailable');
  await filterAvailable();assert(rows().length===100,'100-row first page');
  await click('Next page');await until(()=>rows()[0]?.textContent?.includes('Song 100'),'second page');
  const middle=rows().find(r=>r.textContent?.includes('Song 150'))!;
  middle.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}));
  let q=await until(async()=>{const q=await status();return q.player.currentFile?.endsWith('00150.wav')?q:null;},'play middle of second page');
  sourceRate=q.player.source?.sampleRate??undefined;
  assert(q.entries.length===availableCount&&q.currentEntry===q.entries[150].id,'full context queue starts at 150, not the page');
  await until(()=>document.querySelector('.now-playing')?.textContent?.includes('Song 150'),'persistent metadata');
  const firstSession=q.player.sessionId;
  await runWidgetSmoke(assert);
  const initialVolume=await invoke<any>('player_volume_status');assert(initialVolume.muted,'initial mute retained after library replacement');
  await click('Pause',document.querySelector('.persistent-player')!);
  await until(async()=>(await status()).player.state==='paused','pause');
  const position=(await status()).player.positionMs;await pause(250);assert((await status()).player.positionMs===position,'pause freezes backend clock');
  assert(document.querySelector('.track-status')?.textContent?.includes('Paused'),'Library reflects paused state');
  const slider=document.getElementById('playback-position') as HTMLInputElement;
  inputValue(slider,'4000');slider.dispatchEvent(new KeyboardEvent('keyup',{key:'ArrowRight',bubbles:true}));
  await until(async()=>{const s=(await status()).player;return s.lastSeekTargetMs===4000&&!s.seeking;},'single seek commit');
  await click('Resume',document.querySelector('.persistent-player')!);await until(async()=>(await status()).player.state==='playing','resume');
  assert((await status()).player.sessionId===firstSession,'pause seek resume reuses session');
  await click('Albums',document.querySelector('.sidebar')!);await until(()=>document.querySelectorAll('.album-card').length>0,'album grid');
  assert((await status()).player.sessionId===firstSession,'navigation preserves playback');
  assert(document.querySelector('.album-card .library-placeholder'),'album artwork fallback');
  const albumCard=[...document.querySelectorAll<HTMLButtonElement>('.album-card')].find(b=>b.textContent?.includes('Album 00'))!;albumCard.click();await until(()=>rows().length===10,'album detail');
  assert(rows()[0].textContent?.includes('Song 000')&&rows()[9].textContent?.includes('Song 009'),'album deterministic disc/track order');
  await click('Play Album');q=await until(async()=>{const q=await status();return q.entries.length===10&&q.player.currentFile?.endsWith('00000.wav')?q:null;},'play album');
  const albumSession=q.player.sessionId;
  await click('Add Album to Queue');await until(async()=>(await status()).entries.length===20,'append album');
  assert((await status()).player.sessionId===albumSession,'album append does not interrupt');
  rows()[5].querySelector<HTMLButtonElement>('[title="Play next"]')!.click();
  await until(async()=>(await status()).entries.length===21,'play-next inserts new entry');
  q=await status();assert(q.player.sessionId===albumSession&&q.playbackOrder[1]===q.entries[20].id,'play-next atomic and current session retained');
  (document.querySelector('[aria-label="Next track"]') as HTMLButtonElement).click();q=await until(async()=>{const q=await status();return q.currentEntry===q.entries[20]?.id?q:null;},'next priority');
  assert(q.entries[20].path===q.entries[5].path&&q.entries[20].id!==q.entries[5].id,'duplicate paths have independent queue identity');
  (document.getElementById('queue-toggle') as HTMLButtonElement).click();await until(()=>document.querySelector('.utility-panel:not([hidden])'),'queue opens');
  assert(document.querySelectorAll('.queue-entries [aria-current="true"]').length===1,'only one current queue entry highlighted');
  await invoke("fixture_resize",{width:780,height:700});await until(()=>document.querySelector('.utility-panel:not([hidden])'),'narrow queue overlay');
  assert(!document.querySelector('dialog:modal'),'narrow panel leaves persistent player interactive');
  (document.querySelector('[aria-label="Close utility panel"]') as HTMLButtonElement).click();await pause(120);assert(document.activeElement?.id==='queue-toggle','closing queue restores focus');
  await invoke("fixture_resize",{width:1240,height:800});
  await click('Artists',document.querySelector('.sidebar')!);await until(()=>document.querySelectorAll('.artist-list li').length>0,'artists');
  const unknown=[...document.querySelectorAll<HTMLButtonElement>('.artist-list button')].find(b=>b.textContent?.includes('Unknown Artist'))!;unknown.click();await until(()=>rows().length===Math.min(100,totalCount-200),'unknown artist detail');
  assert(document.querySelectorAll('.artist-albums .album-card').length===Math.ceil((availableCount-200)/10)+1,'unknown artist albums and songs');
  if (totalCount > 302) {
  const artistFooter=[...document.querySelectorAll<HTMLElement>('.page-footer')].find(el=>el.getClientRects().length>0&&el.textContent?.includes('of 302'))!;
  await click('Next page',artistFooter); await until(()=>artistFooter.textContent?.includes('101–200'),'artist second page'); await settled();
  const artistFirst=rows()[0].textContent;
  (document.querySelector('.artist-albums .album-card') as HTMLButtonElement).click(); await until(()=>rows().length===10,'artist album detail');
  await click('Back to Unknown Artist'); await until(()=>rows().length===100,'artist return');
  assert(rows()[0].textContent===artistFirst,'artist breadcrumb restores parent page and query');
  }

  await click('Recently Added',document.querySelector('.sidebar')!);await until(()=>rows()[0]?.textContent?.includes(`Song ${availableCount-1}`),'recent order');
  assert(rows()[0].querySelector('time')?.getAttribute('datetime')===new Date(1704067200000+availableCount-1).toISOString(),'dateAdded interpreted as original epoch milliseconds');
  assert(document.querySelector('.recent-month')?.textContent?.includes('2024'),'Recent local calendar month heading');
  await click('Songs',document.querySelector('.sidebar')!);await until(()=>rows().length===100,'songs again');await filterAvailable();
  const search=document.querySelector('input[type="search"]') as HTMLInputElement;inputValue(search,'no-such-fixture-title');await until(()=>document.querySelector('.library-state')?.textContent?.includes('No matching'),'no search results');
  await click('Clear search and filters');await until(()=>rows().length===100,'clear search returns rows');
  inputValue(search,'Song 149');await until(()=>rows().length===1&&rows()[0].textContent?.includes('149'),'Unicode-capable search');
  // Delay a real response, then ensure the actual React view keeps the newer search.
  (window as any).__QC_TEST_DELAY_SEARCH__ = 'Song 1';
  inputValue(search,'Song 1');await pause(260);inputValue(search,'Song 249');
  await until(()=>rows().length===1&&rows()[0].textContent?.includes('249'),'new search response');await pause(800);
  assert(rows().length===1&&rows()[0].textContent?.includes('249'),'late real query response cannot replace newer search');(window as any).__QC_TEST_DELAY_SEARCH__ = null;
  inputValue(search,'Song 149');await until(()=>rows().length===1&&rows()[0].textContent?.includes('149'),'restore target search');
  const before=await status();await invoke('fixture_action',{action:'delete'});
  (rows()[0].querySelector('[aria-label^="Play now:"]') as HTMLButtonElement).click();
  await until(()=>document.querySelector('.global-status .error')?.textContent?.includes('Resolving'),'missing source error');
  q=await status();assert(q.currentEntry===before.currentEntry&&q.entries.length===before.entries.length&&q.player.sessionId===before.player.sessionId,'file deletion preserves queue and session');
  await invoke('fixture_action',{action:'restore'});
  // Rapid real IPC submissions: a later intent cancels a slow older library request.
  const requests=[140,141,142].map(i=>invoke('library_queue',{selection:{kind:'query',query:{availability:'available',sort:'title'}},mode:'replace',startTrackId:String(i).padStart(6,'0')}));
  const outcomes=await Promise.allSettled(requests);
  assert(outcomes.some(r=>r.status==='fulfilled'),'rapid requests produce a successful session');
  q=await status();assert(q.player.currentFile?.endsWith('00142.wav')&&q.entries.length===availableCount,'latest rapid request wins without duplicate queue');
  await invoke('player_set_shuffle',{enabled:true});await invoke('player_set_repeat',{mode:'all'});q=await status();assert(q.shuffle&&q.repeat==='all','backend shuffle and repeat');
  await invoke('player_set_shuffle',{enabled:false});await invoke('player_set_repeat',{mode:'off'});
  await invoke('player_set_volume',{volume:0.27});let volume=await invoke<any>('player_volume_status');assert(Math.abs(volume.volume-0.27)<0.0001&&!volume.muted,'volume change preserves existing auto-unmute semantics');
  await invoke('player_set_muted',{muted:true});volume=await invoke<any>('player_volume_status');assert(volume.muted&&Math.abs(volume.volume-0.27)<0.0001,'mute retains percentage');
  await invoke('player_set_muted',{muted:false});volume=await invoke<any>('player_volume_status');assert(!volume.muted&&Math.abs(volume.volume-0.27)<0.0001,'unmute retains volume (silent fixture)');await invoke('player_set_muted',{muted:true});
  await invoke('player_seek',{positionMs:4500});await until(async()=>!(await status()).player.seeking,'seek before previous');
  await invoke('player_previous');assert((await status()).player.currentFile?.endsWith('00142.wav'),'previous >3 seconds restarts same entry');
  await invoke('player_seek',{positionMs:11900});q=await until(async()=>{const q=await status();return q.player.currentFile?.endsWith('00143.wav')?q:null;},'EOF advances');assert(q.history.length===2,'EOF advances once');
  const dates=(await libraryApi.recentlyAdded({availability:'available',limit:1})).items[0].dateAdded;
  await invoke('library_rescan',{folderId:null});
  await click('Albums',document.querySelector('.sidebar')!);await until(()=>document.querySelectorAll('.album-card').length>0,'browse during scan');
  await until(async()=>!['scanning','cancelling'].includes((await invoke<any>('library_overview')).scan.state),'scan settles');
  assert((await libraryApi.recentlyAdded({availability:'available',limit:1})).items[0].dateAdded===dates,'rescan keeps first import date');
  assert((await status()).player.state==='playing','background scan retains playback');
  const directPath=await invoke<string>('fixture_info');q=await invoke<QueueStatus>('queue_replace_and_play',{paths:[directPath,directPath]});assert(q.entries.length===2&&q.entries[0].id!==q.entries[1].id,'direct-file multi-input preserved');
  await until(()=>document.querySelector('.now-playing')?.textContent?.includes('Song 000'),'direct-file library artwork/title lookup');
  const originalSession=(await status()).player.sessionId;
  await invoke('library_reindex_metadata',{folderId:null});
  await click('Artists',document.querySelector('.sidebar')!);
  await until(async()=>!['scanning','cancelling'].includes((await invoke<any>('library_overview')).scan.state),'metadata settles');
  await invoke('library_reindex_artwork',{folderId:null});
  await until(async()=>!['scanning','cancelling'].includes((await invoke<any>('library_overview')).scan.state),'artwork settles');
  assert((await status()).player.sessionId===originalSession,'metadata and artwork workers preserve the audio session');
  const sample=(await status()).player;
  checks.push(`sampled underruns=${sample.underruns}, xruns=${sample.backendXruns}, renderedFrames=${sample.renderedFrames}`);
  await invoke('player_stop');q=await status();assert(q.player.state==='stopped'&&q.entries.length===2,'stop retains queue');
  await invoke('queue_move',{entryId:q.entries[1].id,index:0});await invoke('queue_remove',{entryId:q.entries[0].id});assert((await status()).entries.length===1,'queue move/remove');
  await invoke('queue_clear');assert((await status()).entries.length===0,'clear queue');
  await click('Diagnostics / Advanced',document.querySelector('.sidebar')!);await until(()=>document.getElementById('file-playback-heading'),'old diagnostics accessible');
  assert(document.querySelectorAll('#playback-volume').length===1&&document.querySelectorAll('#playback-position').length===1,'one playback/volume controller mounted');
  const host=document.createElement('div');document.body.append(host);const root=createRoot(host);
  flushSync(()=>root.render(createElement(ArtworkImage,{url:null})));assert(host.querySelector('[aria-label="Artwork unavailable"]'),'artwork component no-image fallback');
  flushSync(()=>root.render(createElement(ArtworkImage,{url:'/src-tauri/icons/32x32.png'})));
  host.querySelector('img')!.dispatchEvent(new Event('error'));await pause(80);assert(!host.querySelector('img'),'artwork image-error fallback');
  flushSync(()=>root.render(createElement(ArtworkImage,{url:'/src-tauri/icons/32x32.png?new'})));assert(host.querySelector('img'),'artwork recovers with a new resource');root.unmount();host.remove();
  assert(!warnings.some(w=>/key|state update|unmounted|hook/i.test(w)),'no React key/state/hook warnings');
  await click('Songs',document.querySelector('.sidebar')!);await filterAvailable();
  await invoke('ui_smoke_report',{report:{passed:true,checks,warnings,sourceRate,physicalListening:false,finderPickerAndDrop:false}});
 }catch(error){await invoke('ui_smoke_report',{report:{passed:false,error:String(error),checks,warnings,sourceRate}});}
 finally{console.error=originalError;console.warn=originalWarn;}
}
