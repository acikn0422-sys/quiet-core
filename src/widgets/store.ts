import type { DeepReadonly, ReadStore, Resource } from './types';
export function freezeCopy<T>(value: T): DeepReadonly<T> {
  if (value === null || typeof value !== 'object') return value as DeepReadonly<T>;
  if (Array.isArray(value)) return Object.freeze(value.map(item => freezeCopy(item))) as DeepReadonly<T>;
  return Object.freeze(Object.fromEntries(Object.entries(value).map(([k, v]) => [k, freezeCopy(v)]))) as DeepReadonly<T>;
}
export function createReadStore<T>(onSubscribe?: () => void) {
  let snapshot: Resource<T> = Object.freeze({ status: 'idle', data: null, stale: false, error: null });
  let signature = JSON.stringify(snapshot);
  const listeners = new Set<() => void>();
  const store: ReadStore<T> = Object.freeze({
    getSnapshot: () => snapshot,
    subscribe: (listener: () => void) => { listeners.add(listener); onSubscribe?.(); return () => { listeners.delete(listener); }; },
  });
  return {
    store, listenerCount: () => listeners.size,
    publish(next: Resource<T>, notify = true) {
      const key = JSON.stringify(next);
      if (key === signature) return false;
      signature = key; snapshot = freezeCopy(next) as Resource<T>;
      if (notify) for (const listener of [...listeners]) listener();
      return true;
    },
    notify: () => { for (const listener of [...listeners]) listener(); },
    ready(data: DeepReadonly<T>) { return this.publish({ status: 'ready', data, error: null, stale: false }); },
  };
}
