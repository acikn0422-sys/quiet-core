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
  let s=await until(s=>win(s)?.visible&&s.page?.origin&&typeof s.page.disabled==='boolean','independent Island ready');
  const origin=s.page.origin;const geometry=()=>observe().then(s=>({x:win(s).x,y:win(s).y,w:win(s).width,h:win(s).height}));
  assert(s.windows.length===2,'one Island and one main window');assert(!win(s).focused,'startup preserves key window');
  assert(win(s).width/win(s).scale===292&&win(s).height/win(s).scale===44,'v0.3 collapsed geometry retained');
  await action('tracking-audit');
  for(let i=0;i<5;i++)await action('setup-again');
  s=await observe();assert(s.windows.length===2&&s.page.origin===origin,'repeated setup does not recreate webview');assert(s.lifecycle.observerTargets===1&&s.lifecycle.trackingTargets===1,'repeated setup retains one observer owner and one hover tracker');
  const root=s.root;await invoke('queue_replace_and_play',{paths:[`${root}/QI-A 静かな時間.wav`,`${root}/QI-B 次の曲.wav`]});
  await until(s=>s.page.state==='playing'&&s.page.title.includes('QI-A'),'independent Now Playing feed');
  await action('hover-enter');s=await until(s=>s.page.phase==='true'&&win(s).height/win(s).scale===228,'background hover bridge expands native hitbox');
  assert(!win(s).focused,'expansion preserves key window');
  await action('blur-island');await action('dom-leave');await wait(400);s=await observe();assert(s.page.phase==='true','v0.2 native hover survives blur and DOM exit');
  await action('hover-leave');await until(s=>s.page.phase==='false'&&win(s).height/win(s).scale===44,'v0.2 leave grace and shrink');
  await action('minimize');s=await until(s=>win(s,'main').minimized&&win(s).visible,'main minimize retains Island');
  const target=s.lifecycle.targetMonitorId;const session=s.queue.player.sessionId;
  await action('hover-enter');await until(s=>s.page.phase==='true','hover while main minimized');
  await action('pause');await until(s=>s.page.state==='paused'&&s.queue.player.state==='paused','Island Pause while main minimized');
  await action('resume');await until(s=>s.page.state==='playing','Island Resume while main minimized');
  await action('next');await until(s=>s.page.title.includes('QI-B'),'Now Playing switches to B');
  await action('pause');await until(s=>s.page.state==='paused','replacement pauses');
  await action('previous');await until(s=>s.page.title.includes('QI-A'),'Now Playing returns to A');
  const activeSession=(await observe()).queue.player.sessionId;
  await action('hover-enter');await until(s=>s.page.phase==='true','expand before Space event');
  await action('space-changed');await until(s=>s.page.phase==='false'&&win(s).height/win(s).scale===44,'Space notification resets transient hover');
  await action('hover-enter');await until(s=>s.page.phase==='true','hover recovers after Space notification');
  await action('system-sleep');await until(s=>s.lifecycle.suspended&&s.page.phase==='false','sleep notification resets React transient state');
  await action('display-sleep');await action('system-wake');await wait(300);assert((await observe()).lifecycle.suspended,'display sleep remains independent of system wake');
  await action('display-wake');s=await until(s=>!s.lifecycle.suspended&&win(s).height/win(s).scale===44,'wake reconciles native collapsed geometry');
  assert(s.queue.player.sessionId===activeSession&&s.page.title.includes('QI-A'),'sleep/wake preserves session and Now Playing');
  await action('hover-enter');await until(s=>s.page.phase==='true','hover recovers after wake');
  const before=await geometry();
  for(let i=0;i<20;i++){await action('system-wake');await action('displays-changed');}
  await wait(400);s=await observe();assert(s.page.phase==='true'&&JSON.stringify(await geometry())===JSON.stringify(before),'duplicate wake/display notifications with unchanged layout do not collapse or move');
  assert(s.windows.length===2&&s.page.origin===origin&&s.lifecycle.targetMonitorId===target,'event storm preserves singleton, target, webview');
  await invoke('quiet_island_set_mode',{mode:'off'});await until(s=>!win(s).visible,'explicit Off hides Island');
  await action('system-sleep');await action('system-wake');await action('space-changed');await action('displays-changed');await wait(400);
  s=await observe();assert(!win(s).visible&&!s.lifecycle.desiredVisible,'system recovery never overrides user Off');
  await invoke('quiet_island_set_mode',{mode:'minimized-only'});await until(s=>win(s).visible,'Minimized Only resumes existing window');
  await action('restore');await until(s=>!win(s).visible,'native deminiaturize notification hides Minimized Only');
  await action('minimize');await until(s=>win(s).visible,'native miniaturize notification shows Minimized Only');
  await invoke('quiet_island_set_mode',{mode:'always'});await action('show-main');
  s=await until(s=>win(s,'main').focused&&!win(s,'main').minimized,'explicit restore entry activates main');
  assert(s.lifecycle.targetMonitorId===target&&s.page.origin===origin,'main restoration retains anchor and webview');
  await action('acl');s=await until(s=>s.page.acl?.length===3,'ACL probes complete');assert(s.page.acl.every((x:any)=>x.denied),'existing capability boundary retained');
  await action('reload');s=await until(s=>s.page.origin!==origin&&s.page.title.includes('QI-A'),'reload restores Now Playing');
  const reloaded=s.page.origin;await action('destroy');s=await until(s=>win(s)?.visible&&s.page.origin!==reloaded,'destroyed handle recovers once from an event');
  await action('tracking-audit');assert(s.windows.length===2&&s.queue.player.sessionId===activeSession,'recreation retains singleton and audio session');
  await action('hover-enter');await until(s=>s.page.phase==='true','recreated tracker can expand');await action('hover-leave');await until(s=>s.page.phase==='false','recreated tracker can collapse');
  s=await observe();assert(s.page.errors.length===0,'no WebView runtime errors');
  await invoke('qi_fixture_finish',{report:{passed:true,detachMain:true,checks,evidence:'Real WKWebView, AppKit and Rust IPC. Injected notifications and synthetic hover/DOM controls; not physical sleep, Spaces, display hotplug, focus clicks or listening.',observation:s}});
 }catch(error){await invoke('qi_fixture_finish',{report:{passed:false,error:String(error),checks,observation:await observe().catch(()=>null)}});}
}
