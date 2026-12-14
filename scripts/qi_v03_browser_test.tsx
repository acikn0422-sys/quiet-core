// Synthetic browser acceptance: real React/Island/Cover, controlled IPC. No native claims.
import React from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import QuietIsland from '../src/island/QuietIsland';
const pending: { hash: string; resolve: (path: string) => void; reject: (e: Error) => void }[] = [];
const callbacks = new Map<number, (value: unknown) => void>();
const listeners = new Map<string, number>();
let serial = 0, reads = 0, controls = 0;
const defer = <T,>() => { let resolve!: (value:T)=>void; const promise = new Promise<T>(r=>{resolve=r;});return {promise,resolve}; };
const initial = defer<unknown>();
function snapshot(sequence:number, name:string, album:string|null='アルバム', hash:string|null=null) {
 const entryId='entry-'+name,sessionId='session-'+name;
 const player={state:'playing',sessionId,positionMs:1000,durationMs:60000,seeking:false,seekGeneration:0,source:{fileName:name+'.flac'},output:null};
 return {sequence,queue:{entries:[{id:entryId,displayName:name+'.flac',library:null}],currentEntry:entryId,revision:sequence,player,repeat:'off',shuffle:false},
  nowPlaying:{entryId,sessionId,trackId:'track-'+name,revision:sequence,libraryRevision:sequence,title:name,artist:'歌手 · Artist',album,artwork:hash?{id:hash,trackId:'track-'+name,thumbnailVersion:1,thumbnailStatus:'ready'}:null,metadataStatus:'library'}};
}
let current=snapshot(1,'Old snapshot');
const internal={
 transformCallback:(fn:(v:unknown)=>void)=>{const id=++serial;callbacks.set(id,fn);return id;},
 unregisterCallback:(id:number)=>callbacks.delete(id),
 convertFileSrc:(path:string)=>path,
 invoke:async(command:string,args:Record<string,unknown>={})=>{
  if(command==='plugin:event|listen'){listeners.set(args.event as string,args.handler as number);return args.handler;}
  if(command==='plugin:event|unlisten'){if(listeners.get(args.event as string)===args.eventId)listeners.delete(args.event as string);return;}
  if(command==='quiet_island_ready')return {epoch:1,nativeHover:true,inside:false};
  if(command==='quiet_island_geometry'||command==='quiet_island_show_main')return;
  if(command==='quiet_island_pointer_inside')return false;
  if(command==='quiet_island_snapshot'){reads++;return reads===1?initial.promise:current;}
  if(command==='library_cover')return new Promise<string>((resolve,reject)=>pending.push({hash:args.hash as string,resolve,reject}));
  if(command.startsWith('player_')){controls++;return;}
  throw Error('Unexpected IPC '+command);
 }
};
Object.assign(window,{__TAURI_INTERNALS__:internal,isTauri:true,__TAURI_EVENT_PLUGIN_INTERNALS__:{unregisterListener:()=>{}}});
const root=createRoot(document.querySelector('#root')!);
const delay=(ms=70)=>new Promise(r=>setTimeout(r,ms));
const results:string[]=[];
function assert(ok:unknown,message:string){if(!ok)throw Error(message);}
function emit(event:string,payload:unknown){const id=listeners.get(event);assert(id!==undefined,'Missing listener '+event);callbacks.get(id!)!({event,id,payload});}
function send(value:ReturnType<typeof snapshot>){current=value;emit('quiet-island://snapshot',value);}
const title=()=>document.querySelector('.island-summary strong')?.textContent;
const image=()=>document.querySelector('.island-identity img') as HTMLImageElement|null;
function pass(text:string){results.push(text);}
async function run(){
 flushSync(()=>root.render(<React.StrictMode><QuietIsland/></React.StrictMode>));await delay();
 send(snapshot(2,'ローリンガール'));await delay();initial.resolve(snapshot(1,'Stale initial'));await delay();
 assert(title()==='ローリンガール','Late initial snapshot replaced event');pass('listener-before-read / StrictMode / late initialization');
 emit('quiet-island://hover',true);await delay(240);
 assert(document.querySelector('.quiet-island')?.getAttribute('data-expanded')==='true','Hover did not expand');
 assert(document.querySelector('.island-album')?.textContent==='アルバム','Album missing');pass('real title, artist and album rendered');
 send(snapshot(3,'A','Album A','a'.repeat(64)));await delay();const oldA=pending.at(-1)!;
 send(snapshot(4,'B',null,'b'.repeat(64)));await delay();const b=pending.at(-1)!;
 assert(!image(),'Old cover visible before new cover lookup');b.resolve('/src-tauri/icons/32x32.png?B');await delay();oldA.resolve('/src-tauri/icons/32x32.png?A');await delay();
 assert(image()?.src.includes('?B'),'Late A cover overwrote B');assert(!document.querySelector('.island-album'),'Empty album row rendered');pass('late A cache reply cannot overwrite B; empty album omitted');
 send(snapshot(5,'A','Album A','a'.repeat(64)));await delay();const a2=pending.at(-1)!;
 assert(!image(),'B cover flashed on A remount');a2.reject(Error('missing cache'));await delay();assert(!image()&&document.querySelector('.library-placeholder'),'Missing cache fallback absent');pass('A B A clears old cover; rejected cache uses placeholder');
 send(snapshot(6,'A','Album A','a'.repeat(64)));await delay();pending.at(-1)!.resolve('/src-tauri/icons/32x32.png?repaired');await delay();assert(image(),'Same hash revision did not retry');
 image()!.dispatchEvent(new Event('error'));await delay();assert(!image()&&document.querySelector('.library-placeholder'),'Corrupt image did not fall back');pass('same hash repair revision retries; image decode error falls back');
 const long='長い曲名 café é 🎵 '.repeat(20);send(snapshot(7,long,'アルバム '+long));await delay();
 const island=document.querySelector('.quiet-island')!,details=document.querySelector('.island-details')!,identity=document.querySelector('.island-identity')!,info=identity.querySelector('div')!;
 const box=island.getBoundingClientRect(), d=details.getBoundingClientRect(), ib=identity.getBoundingClientRect(),tb=info.getBoundingClientRect();
 assert(box.width===420&&box.height===228,'v0.2 dimensions changed');assert(island.scrollWidth<=420,'Horizontal overflow');assert(d.bottom<=box.bottom,'Details overflow');assert(tb.height<=ib.height,'Three metadata lines exceed identity row');
 const lines=[...info.children].map(e=>({tag:e.tagName,height:e.getBoundingClientRect().height,text:e.textContent?.slice(0,30)}));
 Object.assign(window,{__QI_V03_LAYOUT__:{width:box.width,height:box.height,detailsBottom:d.bottom,identityHeight:ib.height,textHeight:tb.height,lines}});pass('long Unicode metadata fits 420×228 with three lines and no overflow');
 (document.querySelector('.island-play') as HTMLButtonElement).click();await delay();assert(controls===1,'Playback command changed');pass('existing playback control remains connected');
 // Simulated reload: reinitialize from command without an event or any main-window state.
 root.unmount();await delay();const reload=createRoot(document.querySelector('#root')!);flushSync(()=>reload.render(<QuietIsland/>));await delay();assert(title()===long,'Reload did not restore snapshot');
 assert(!listeners.has('main://anything'),'Unexpected main-window dependency');pass('remount restores initial snapshot independently of main-window UI');
 emit('quiet-island://hover',true);await delay(240);
 document.querySelector('#results')!.textContent=results.map(x=>'PASS '+x).join('\n')+`\n${results.length} passed; 0 failed\nSYNTHETIC BROWSER ONLY`;
 document.body.dataset.result='passed';Object.assign(window,{__QI_V03_RESULTS__:results});
}
void run().catch(error=>{document.querySelector('#results')!.textContent=results.join('\n')+'\nFAIL '+String(error);document.body.dataset.result='failed';console.error(error);});
