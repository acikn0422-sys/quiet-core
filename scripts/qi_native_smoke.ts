// Explicitly native IPC/geometry + synthetic DOM input. No claim of physical hover/listening.
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
const wait=(ms:number)=>new Promise(r=>setTimeout(r,ms));
const checks:string[]=[];
const assert=(value:unknown,name:string)=>{if(!value)throw Error(name);checks.push(name);};
type Observation=any;
const observe=()=>invoke<Observation>('qi_fixture_observe');
const action=(action:string)=>invoke('qi_fixture_action',{action});
async function until(predicate:(s:Observation)=>boolean,name:string){
 for(let i=0;i<100;i++){const s=await observe();if(predicate(s)){assert(true,name);return s;}await wait(100);}
 throw Error('Timeout: '+name);
}
const win=(s:Observation,label='quiet-island')=>s.windows.find((w:any)=>w.label===label);
export async function run(){
 if(getCurrentWindow().label==='quiet-island'){
  const errors:string[]=[];window.addEventListener('error',e=>errors.push(e.message));window.addEventListener('unhandledrejection',e=>errors.push(String(e.reason)));
  setInterval(()=>{const root=document.querySelector('.quiet-island');if(!root)return;const note=document.querySelector('.island-note')!;const details=document.querySelector('.island-details')!;
   void invoke('qi_fixture_publish',{page:{noteBottom:note.getBoundingClientRect().bottom,bottomGap:root.getBoundingClientRect().bottom-note.getBoundingClientRect().bottom,titleWidth:document.querySelector('.island-identity strong')?.clientWidth,titleScroll:document.querySelector('.island-identity strong')?.scrollWidth,summaryWidth:document.querySelector('.island-summary strong')?.clientWidth,summaryScroll:document.querySelector('.island-summary strong')?.scrollWidth,titleEllipsis:getComputedStyle(document.querySelector('.island-identity strong')!).textOverflow,detailsHeight:details.getBoundingClientRect().height,contentBottom:details.getBoundingClientRect().bottom,rootWidth:root.getBoundingClientRect().width,rootHeight:root.getBoundingClientRect().height,opacity:getComputedStyle(document.querySelector('.island-details')!).opacity,visibility:document.visibilityState,origin:performance.timeOrigin,phase:root.getAttribute('data-expanded'),state:root.getAttribute('data-state'),title:document.querySelector('.island-identity strong')?.textContent,summary:document.querySelector('.island-summary')?.textContent,range:(document.querySelector('input[type=range]') as HTMLInputElement)?.value,disabled:(document.querySelector('input[type=range]') as HTMLInputElement)?.disabled,bodyWidth:innerWidth,bodyHeight:innerHeight,scrollWidth:document.documentElement.scrollWidth,error:document.querySelector('.island-note')?.textContent,errors,acl:(window as any).__QI_ACL__??null}});
  },150);return;
 }
 try{
  let s=await until(s=>win(s)?.visible&&s.page?.origin&&typeof s.page.disabled==='boolean'&&s.page.state!=='unavailable','independent island visible at startup');
  assert(s.windows.length===2,'exactly main and quiet-island');assert(win(s).top,'native always-on-top flag');
  assert(!win(s).focused,'island startup does not take keyboard focus');
  assert(win(s).width/win(s).scale===292&&win(s).height/win(s).scale===44,'actual collapsed window 292x44 logical');
  assert(s.page.disabled,'empty player cannot seek');
  const m=s.monitors[0],work=m.workArea;assert(win(s).y>=work.position.y,'island below work area top');
  const center=win(s).x+win(s).width/2;const origin=s.page.origin;
  const root=s.root;await invoke('queue_replace_and_play',{paths:[`${root}/QI-A 静かな時間.wav`,`${root}/QI-B 次の曲.wav`]});
  s=await until(s=>s.page.state==='playing'&&s.page.title.includes('QI-A'),'island receives Rust playback without frontend broadcast');
  await action('tracking-audit');await action('hover-enter');s=await until(s=>s.page.phase==='true'&&win(s).height/win(s).scale===228,'synthetic native hover event expands actual native window');
  s=await until(s=>Math.abs(s.page.rootHeight-228)<0.5&&Math.abs(s.page.rootWidth-420)<0.5&&s.page.opacity==='1','expanded CSS geometry and content finish within native hitbox');
  assert(!win(s).focused,'synthetic expansion does not request keyboard focus');
  assert(s.page.bottomGap>=16&&s.page.bottomGap<=20,'measured footer gap is 16–20 CSS px');
  assert(s.page.contentBottom<=s.page.rootHeight+0.5,'content fits compact native height');
  const expandedLayout={page:s.page,window:win(s)};
  await action('blur-island');await action('dom-leave');await wait(400);s=await observe();
  assert(s.page.phase==='true','focus loss and DOM-generated leave do not override native hover');
  await action('hover-leave');await until(s=>s.page.phase==='false'&&win(s).height/win(s).scale===44,'synthetic native leave collapses after grace and motion');
  await action('hover-enter');await until(s=>s.page.phase==='true','native hover can reexpand without clicking');

  assert(win(s).width/win(s).scale===420,'actual expanded width 420 logical');assert(Math.abs(win(s).x+win(s).width/2-center)<=1,'horizontal center retained');
  assert(s.page.scrollWidth<=s.page.bodyWidth,'expanded CJK UI stays within webview');
  await action('minimize');s=await until(s=>win(s,'main').minimized&&win(s).visible,'main minimized, island remains visible');
  const before=s.queue.player.positionMs;await wait(700);s=await observe();assert(s.queue.player.positionMs>before,'native audio position continues while main minimized');
  await action('pause');s=await until(s=>s.queue.player.state==='paused'&&s.page.state==='paused','island Pause reaches same Rust player');
  const paused=s.queue.player.positionMs;await wait(600);s=await observe();assert(s.queue.player.positionMs===paused,'paused native position stays fixed');
  await action('seek');s=await until(s=>s.queue.player.positionMs>=paused+4900&&!s.queue.player.seeking,'island keyboard seek commits through shared session guard');
  await action('next');s=await until(s=>s.page.title.includes('QI-B'),'island Next uses Rust queue');
  await action('pause');await until(s=>s.page.state==='paused','pause replacement before history check');
  await action('previous');await until(s=>s.page.title.includes('QI-A'),'island Previous uses Rust history');
  await action('show-main');s=await until(s=>!win(s,'main').minimized&&win(s,'main').visible&&win(s,'main').focused,'restore entry unminimizes and focuses existing main');
  assert(s.windows.length===2&&s.page.origin===origin,'restoring main neither duplicates nor reloads island');
  await action('hide');await action('show-main');await until(s=>win(s,'main').visible,'restore entry shows hidden main');
  await action('acl');s=await until(s=>s.page.acl?.length===3,'island capability probes completed');assert(s.page.acl.every((x:any)=>x.denied),'island cannot clear queue, change mode or create arbitrary window');
  await invoke('quiet_island_set_mode',{mode:'minimized-only'});await until(s=>!win(s).visible,'Minimized Only hides while main restored');
  await action('minimize');await until(s=>win(s).visible,'Minimized Only shows after minimize');
  await action('restore');await until(s=>!win(s).visible,'Minimized Only hides again after restore');
  const session=(await observe()).queue.player.sessionId;await invoke('quiet_island_set_mode',{mode:'off'});s=await observe();assert(!win(s).visible&&s.queue.player.sessionId===session,'Off preserves audio session');
  await invoke('quiet_island_set_mode',{mode:'always'});s=await until(s=>win(s).visible,'Always reuses hidden window');assert(s.page.origin===origin,'mode changes do not reload island');
  await action('reload');s=await until(s=>s.page.origin!==origin&&s.page.state==='playing','independent webview reload reacquires current playback');
  assert(s.windows.length===2,'reload does not create duplicate island');
  const reloaded=s.page.origin;await action('destroy');s=await until(s=>win(s)?.visible&&s.page.origin!==reloaded,'unexpected island destruction recreates one ready window');
  await action('tracking-audit');assert(s.windows.length===2,'recovery yields exactly two windows and exactly one native tracker');assert(s.queue.player.sessionId===session,'reload/recovery preserves audio session');
  await action('expand');await until(s=>s.page.phase==='true','recreated island can expand');await action('escape');await until(s=>s.page.phase==='false'&&win(s).height/win(s).scale===44,'Escape finishes CSS then native collapse');
  assert(s.page.errors.length===0,'island has no captured runtime errors');
  await invoke('player_pause');await until(s=>s.page.state==='paused','main command synchronizes island');
  await invoke('player_resume');await until(s=>s.page.state==='playing','main Resume synchronizes island');
  await action('long-text');await action('expand');s=await until(s=>s.page.phase==='true'&&s.page.title.includes('Mixed Unicode')&&Math.abs(s.page.rootHeight-228)<0.5&&Math.abs(s.page.rootWidth-420)<0.5,'long mixed Unicode title rendered');
  assert(s.page.titleScroll>s.page.titleWidth&&s.page.titleEllipsis==='ellipsis','long CJK/Unicode title truncates within identity row');
  assert(s.page.scrollWidth<=s.page.bodyWidth&&s.page.contentBottom<=228&&s.page.bottomGap>=16&&s.page.bottomGap<=20,'long text does not overflow or increase compact height');
  const unicodeLayout={page:s.page,window:win(s)};
  await action('escape');s=await until(s=>s.page.phase==='false'&&win(s).height/win(s).scale===44,'long text returns to collapsed capsule');
  assert(s.page.summaryScroll>s.page.summaryWidth&&s.page.scrollWidth<=s.page.bodyWidth,'long collapsed summary truncates within capsule');
  await action('restore-text');
  await invoke('qi_fixture_finish',{report:{passed:true,detachMain:true,expandedLayout,unicodeLayout,evidence:'Native WKWebView/AppKit tracking audit, real Rust IPC/window geometry and silent audio; synthetic hover bridge events and DOM clicks/keys, no physical hover or listening',checks,observation:await observe()}});
 }catch(error){await invoke('qi_fixture_finish',{report:{passed:false,error:String(error),checks,observation:await observe().catch(()=>null)}});}
}
