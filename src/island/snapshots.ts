import type { QueueStatus } from '../FilePlaybackPanel';
import type { NowPlaying } from '../playback/nowPlaying';
export type Snapshot = { sequence: number; queue: QueueStatus; nowPlaying: NowPlaying };
export type Unlisten = () => void;
export type SnapshotPort = {
  listen: (receive: (snapshot: Snapshot) => void, failed: (error: unknown) => void) => Promise<Unlisten>;
  read: () => Promise<Snapshot>;
};

/** Numbering covers playback as well as queue edits; queue.revision alone cannot order Pause/Seek. */
export class OrderedSnapshots {
  private sequence = -1;
  accept(snapshot: Snapshot): boolean {
    if (!Number.isSafeInteger(snapshot.sequence) || snapshot.sequence <= this.sequence) return false;
    this.sequence = snapshot.sequence;
    return true;
  }
}
/** Listen first, then read. StrictMode/unmount can race either asynchronous operation. */
export function subscribeSnapshots(port: SnapshotPort, receive: (snapshot: Snapshot) => void, failed: (error: unknown) => void) {
  let active = true;
  let unlisten: Unlisten | undefined;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let reading: Promise<void> | undefined;
  const order = new OrderedSnapshots();
  const accept = (snapshot: Snapshot) => { if (active && order.accept(snapshot)) receive(snapshot); };
  const refresh = () => {
    if (!active) return Promise.resolve();
    if (!reading) reading = port.read().then(accept).catch(error => { if (active) failed(error); }).finally(() => { reading = undefined; });
    return reading;
  };
  const start = async () => {
    try {
      const stop = await port.listen(accept, error => { if (active) failed(error); });
      if (!active) { stop(); return; }
      unlisten = stop;
      await refresh();
    } catch (error) {
      if (active) { failed(error); retry = setTimeout(() => void start(), 1000); }
    }
  };
  void start();
  return { refresh, dispose() { active = false; clearTimeout(retry); unlisten?.(); } };
}
