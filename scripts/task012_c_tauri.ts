// Fixture-server-only transparent native IPC instrumentation. Never imported by production App.
import { invoke as nativeInvoke } from '../node_modules/@tauri-apps/api/core';
export * from '../node_modules/@tauri-apps/api/core';
export async function invoke<T>(...args: Parameters<typeof nativeInvoke>): Promise<T> {
  const counters = ((window as any).__QC_TEST_IPC_COUNTS__ ??= {});
  counters[args[0]] = (counters[args[0]] ?? 0) + 1;
  const value = await nativeInvoke<T>(...args);
  if (args[0] === 'library_query_tracks' && (args[1] as any)?.query?.search === (window as any).__QC_TEST_DELAY_SEARCH__) await new Promise(resolve => setTimeout(resolve, 700));
  return value;
}
