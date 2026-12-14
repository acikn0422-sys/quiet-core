// Browser-executed component acceptance using the real React DOM and real components.
import React from "react";
import { createRoot } from "react-dom/client";
import { flushSync } from "react-dom";
import { ArtworkImage, ArtworkPreview } from "../src/features/library/ArtworkPreview";
const host=document.querySelector("#test-root")!;
const root=createRoot(host);
const results: string[]=[];
const delay=()=>new Promise<void>(r=>setTimeout(r,40));
function assert(value: unknown, text: string) { if (!value) throw new Error(text); }
function render(value: React.ReactNode) { flushSync(()=>root.render(value)); }
const valid="/src-tauri/icons/32x32.png";
async function run() {
  render(<ArtworkImage url={null}/>);
  assert(host.querySelector('[aria-label="Artwork unavailable"]'),"No-art fallback missing");results.push("PASS no-art fallback");
  render(<ArtworkImage url={valid}/>);assert(host.querySelector("img"),"Ready image missing");
  host.querySelector("img")!.dispatchEvent(new Event("error"));await delay();
  assert(!host.querySelector("img") && host.querySelector('[aria-label="Artwork unavailable"]'),"Image error did not render fallback");results.push("PASS browser image-error fallback");
  render(<ArtworkImage url={`${valid}?recovered=1`}/>);assert(host.querySelector("img"),"New resource did not recover");results.push("PASS changed resource recovers after fallback");
  const pending: Record<string,(v:unknown)=>void>={};
  const global=window as unknown as {__TAURI_INTERNALS__:unknown; isTauri:boolean};
  global.isTauri=true;
  global.__TAURI_INTERNALS__={convertFileSrc:()=>valid,invoke:(_cmd:string,args:{trackId:string})=>new Promise(r=>{pending[args.trackId]=r;})};
  render(<ArtworkPreview trackId="A" revision={0}/>);await delay();
  render(<ArtworkPreview trackId="B" revision={0}/>);await delay();
  pending.B({trackId:"B",status:"none",path:null,width:null,height:null,error:null});await delay();
  pending.A({trackId:"A",status:"ready",path:"old",width:999,height:999,error:null});await delay();
  assert(host.textContent?.includes("No embedded front cover") && !host.textContent.includes("999"),"Stale selection overwrote current preview");results.push("PASS late A response cannot overwrite selected B");
  global.__TAURI_INTERNALS__={convertFileSrc:()=>valid,invoke:async()=>{throw new Error("cache unavailable")}};
  render(<ArtworkPreview trackId="C" revision={1}/>);await delay();
  assert(host.textContent?.includes("You can retry") && host.querySelector('[aria-label="Artwork unavailable"]'),"IPC failure fallback missing");results.push("PASS rejected IPC retains usable fallback");
  render(<ArtworkImage key="retry" url={valid}/>);assert(host.querySelector("img"),"Explicit retry did not reset image error");results.push("PASS remount/retry resets failed image state");
  document.querySelector("#results")!.textContent=results.join("\n")+"\n6 passed; 0 failed";
  document.body.dataset.result="passed";
}
void run().catch(error=>{document.querySelector("#results")!.textContent=results.join("\n")+"\nFAIL "+String(error);document.body.dataset.result="failed";});
