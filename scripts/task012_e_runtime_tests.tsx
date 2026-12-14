// Component tests with explicitly synthetic status; separate from native playback assertions.
import {StrictMode} from 'react';
import {createRoot} from 'react-dom/client';
import {flushSync} from 'react-dom';
import PlaybackProgress from '../src/playback/PlaybackProgress';
import {ArtworkImage} from '../src/features/library/ArtworkPreview';
import PersistentPlayer from '../src/PersistentPlayer';
import {createReadStore} from '../src/widgets/store';
import type {PlaybackStatus,PlaybackController} from '../src/FilePlaybackPanel';
import type {TrackSummary} from '../src/features/library/queryApi';
const pause=()=>new Promise(r=>setTimeout(r,40));
export async function runPlayerRuntimeTests(assert:(ok:unknown,name:string)=>void){
 const originalMatchMedia=window.matchMedia;
 let reducedMotion=true;
 const motionListeners=new Set<()=>void>();
 // Test-only preference; never changes the user's operating-system setting.
 const motionQuery={get matches(){return reducedMotion;},media:'(prefers-reduced-motion: reduce)',
  addEventListener:(_type:string,listener:()=>void)=>motionListeners.add(listener),
  removeEventListener:(_type:string,listener:()=>void)=>motionListeners.delete(listener)} as unknown as MediaQueryList;
 window.matchMedia=(query)=>query===motionQuery.media?motionQuery:originalMatchMedia.call(window,query);
 const host=document.createElement('div');host.id='player-component-fixture';document.body.append(host);
 const root=createRoot(host);const feed=createReadStore<PlaybackStatus>();
 const snapshot=(patch:Partial<PlaybackStatus>={})=>({sessionId:'synthetic-A',state:'paused',positionMs:1000,durationMs:12000,seekGeneration:0,seeking:false,...patch} as PlaybackStatus);
 const requests:{position:number|undefined;args:Record<string,unknown>|undefined;resolve:()=>void}[]=[];
 const seek=(_action:string,position?:number,args?:Record<string,unknown>)=>new Promise<void>(resolve=>requests.push({position,args,resolve}));
 const publish=(patch:Partial<PlaybackStatus>={})=>flushSync(()=>feed.ready(snapshot(patch)));
 const input=()=>host.querySelector('input')!;
 const change=(value:number)=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(input(),String(value));input().dispatchEvent(new Event('input',{bubbles:true}));};
 try{
  publish();flushSync(()=>root.render(<StrictMode><PlaybackProgress feed={feed.store} busy={false} seek={seek}/></StrictMode>));await pause();
  assert(feed.listenerCount()===1,'component: StrictMode leaves one position subscription');
  assert(motionListeners.size===1,'component: StrictMode leaves one motion preference listener');
  publish({state:'playing'});await pause();assert(input().value==='1000','component: reduced motion uses confirmed position without interpolation');
  reducedMotion=false;flushSync(()=>motionListeners.forEach(listener=>listener()));await pause();
  assert(Number(input().value)>1000,'component: normal motion interpolates the existing position feed');
  reducedMotion=true;flushSync(()=>motionListeners.forEach(listener=>listener()));await pause();
  assert(input().value==='1000','component: live reduced-motion change stops interpolation');
  publish();await pause();
  change(4000);await pause();assert(requests.length===0&&input().value==='4000','component: scrubbing previews without IPC');
  publish({positionMs:2000});assert(input().value==='4000','component: backend position does not overwrite preview');
  input().dispatchEvent(new KeyboardEvent('keyup',{key:'ArrowRight',bubbles:true}));await pause();
  assert(requests.length===1&&requests[0].position===4000&&requests[0].args?.expectedSessionId==='synthetic-A','component: one session-bound release request');
  input().dispatchEvent(new FocusEvent('focusout',{bubbles:true}));assert(requests.length===1,'component: blur after release never double commits');
  publish({sessionId:'synthetic-B',positionMs:500});await pause();assert(input().value==='500','component: replacement session immediately drops old pending preview');
  requests[0].resolve();await pause();assert(input().value==='500','component: delayed seek acknowledgement cannot replace new clock');
  change(6000);await pause();publish({sessionId:'synthetic-C',positionMs:750});
  input().dispatchEvent(new KeyboardEvent('keyup',{key:'ArrowRight',bubbles:true}));await pause();assert(requests.length===1,'component: EOF during drag cancels commit');
  publish({durationMs:0});await pause();assert(input().disabled&&host.textContent?.includes('—:—'),'component: unknown duration disables seek with explicit time fallback');
  publish();await pause();input().dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));await pause();assert(input().value==='6000','component: keyboard arrow preview advances 5 seconds');
  input().dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));input().dispatchEvent(new KeyboardEvent('keyup',{key:'ArrowRight',bubbles:true}));await pause();assert(requests.length===1,'component: Escape cancels keyboard seek');
  flushSync(()=>root.render(<ArtworkImage url={null}/>));assert(feed.listenerCount()===0,'component: timeline unmount releases position subscription');
  assert(host.querySelector('[aria-label="Artwork unavailable"]'),'component: no-cover fallback');
  flushSync(()=>root.render(<ArtworkImage url="/src-tauri/icons/32x32.png"/>));await pause();
  const image=host.querySelector('img')!;await new Promise<void>(resolve=>{if(image.complete)resolve();else {image.onload=()=>resolve();image.onerror=()=>resolve();}});
  assert(image.naturalWidth>0,'component: valid local artwork renders');
  image.dispatchEvent(new Event('error'));await pause();assert(!host.querySelector('img'),'component: failed artwork becomes fallback');
  flushSync(()=>root.render(<ArtworkImage url="/src-tauri/icons/32x32.png?replacement"/>));assert(host.querySelector('img'),'component: new artwork URL recovers');
  const controls:{command:string;args?:Record<string,unknown>}[]=[];
  const player={queue:{entries:[{id:'fixture-entry',displayName:'file.wav'}],currentEntry:'fixture-entry',repeat:'one',shuffle:true,automaticRevision:42},playback:snapshot(),busy:false,
   control:async(command:string,_position?:number,args?:Record<string,unknown>)=>{controls.push({command,args});},progress:<PlaybackProgress feed={feed.store} busy={false} seek={seek}/>} as unknown as PlaybackController;
  const track={title:'グリーンライツ・セレナーデ / アンノウン・マザーグース / 妄想感傷代償連盟',artist:'初音ミク · Fixture',album:'Synthetic album',available:true,artwork:null} as TrackSummary;
  flushSync(()=>root.render(<PersistentPlayer player={player} track={track} revision={0} queueOpen={false} toggleQueue={()=>{}}/>));await pause();
  const title=host.querySelector('.now-playing strong') as HTMLElement;
  assert(title.title===track.title&&getComputedStyle(title).textOverflow==='ellipsis','component: full Japanese title retained with visual truncation');
  const footer=host.querySelector('.persistent-player')!.getBoundingClientRect();
  assert([...host.querySelectorAll('.transport button,.player-utilities button')].every(b=>{const r=b.getBoundingClientRect();return r.left>=footer.left&&r.right<=footer.right;}),'component: long title does not displace controls');
  const left=host.querySelector('.now-playing')!.getBoundingClientRect();
  const center=host.querySelector('.player-center')!.getBoundingClientRect();
  const right=host.querySelector('.player-right')!.getBoundingClientRect();
  assert(left.right<=center.left&&center.right<=right.left,'component: identity, transport and utilities do not overlap');
  assert(Math.abs((center.left+center.right-footer.left-footer.right)/2)<1,'component: transport remains centered in the footer');
  for(const label of ['Resume','Previous track','Next track','Shuffle','Repeat: one','Stop playback']){
   (host.querySelector(`button[aria-label="${label}"]`) as HTMLButtonElement).click();await pause();
  }
  assert(controls.map(c=>c.command).join(',')==='resume,player_previous,player_next,player_set_shuffle,player_set_repeat,stop','component: actual footer buttons use the shared command adapter');
  assert(controls[2].args?.automaticRevision===42&&controls[3].args?.enabled===false&&controls[4].args?.mode==='all','component: footer forwards authoritative queue arguments');
 }finally{flushSync(()=>root.unmount());host.remove();window.matchMedia=originalMatchMedia;}
 assert(feed.listenerCount()===0,'component: all subscriptions released after fixture disposal');
 assert(motionListeners.size===0,'component: motion preference listener released after fixture disposal');
}
