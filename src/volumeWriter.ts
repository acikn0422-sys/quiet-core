// One in-flight command; coalesce unsent drag targets. This preserves backend
// arrival order as well as hiding stale responses. 40 ms between sends = 25 Hz.
export type VolumeStatus = {
  volume: number; muted: boolean; effectiveGain: number; gainDb: number | null; revision: number;
};
export type VolumeWrite = { volume: number } | { muted: boolean };
type Scheduler = { now: () => number; later: (fn: () => void, ms: number) => unknown; cancel: (id: unknown) => void };
const scheduler: Scheduler = {
  now: () => performance.now(),
  later: (fn, ms) => setTimeout(fn, ms),
  cancel: (id) => clearTimeout(id as ReturnType<typeof setTimeout>),
};

export class VolumeWriter {
  version = 0;
  private queued: { write: VolumeWrite; version: number; final: boolean } | null = null;
  private inflight = false;
  private timer: unknown = null;
  private lastSent = -Infinity;
  private live = true;
  constructor(
    private send: (write: VolumeWrite) => Promise<VolumeStatus>,
    private accept: (status: VolumeStatus) => void,
    private fail: (cause: unknown) => void,
    private changed: () => void,
    private clock: Scheduler = scheduler,
  ) {}
  get pending() { return this.inflight || this.queued !== null; }
  request(write: VolumeWrite, final = false) {
    if (!this.live) return;
    this.queued = { write, version: ++this.version, final };
    this.changed();
    this.pump();
  }
  dispose() {
    this.live = false;
    if (this.timer !== null) this.clock.cancel(this.timer);
    this.timer = null;
    this.queued = null;
  }
  private pump() {
    if (!this.live || this.inflight || !this.queued) return;
    if (this.timer !== null) this.clock.cancel(this.timer);
    this.timer = null;
    const wait = this.queued.final ? 0 : Math.max(0, 40 - (this.clock.now() - this.lastSent));
    if (wait > 0) {
      this.timer = this.clock.later(() => { this.timer = null; this.pump(); }, wait);
      return;
    }
    const request = this.queued;
    this.queued = null;
    this.inflight = true;
    this.lastSent = this.clock.now();
    void this.send(request.write).then(
      (status) => { if (this.live && request.version === this.version) this.accept(status); },
      (cause) => { if (this.live && request.version === this.version) this.fail(cause); },
    ).finally(() => {
      this.inflight = false;
      if (this.live) { this.changed(); this.pump(); }
    });
  }
}
