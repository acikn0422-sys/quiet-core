// Native fixture only: record IPC and optionally delay an acknowledgement after Rust executed it.
import {invoke as nativeInvoke} from '../node_modules/@tauri-apps/api/core';
export * from '../node_modules/@tauri-apps/api/core';
export async function invoke<T>(...args:Parameters<typeof nativeInvoke>):Promise<T>{
 const counts=((window as any).__QC_TEST_IPC_COUNTS__ ??= {});counts[args[0]]=(counts[args[0]]??0)+1;
 const failure=args[0]==='player_seek' && (window as any).__QC_E_FAIL_SEEK_REPLY__;
 const delay=args[0]==='player_seek' && (window as any).__QC_E_DELAY_SEEK_REPLY__;
 const value=await nativeInvoke<T>(...args);
 if(delay)await new Promise(r=>setTimeout(r,700));
 if(failure)throw new Error(String(failure));
 return value;
}
