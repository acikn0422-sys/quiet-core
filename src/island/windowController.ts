// WebKit may suspend CSS timelines while an unfocused floating window is marked hidden.
// In that case show the final layout immediately; never wait for a suspended transition.
export const islandMotionMs = (visible: boolean, reduced: boolean) => visible && !reduced ? 180 : 0;
export const ISLAND_LEAVE_GRACE_MS = 150;
export type IslandPhase = 'COLLAPSED' | 'EXPANDED';
export type WindowPort = {
  resize: (expanded: boolean, request: number) => Promise<void>;
  pointerInside: () => Promise<boolean>;
  present: (phase: IslandPhase) => void;
  failed: (error: unknown) => void;
  schedule: (ms: number, run: () => void) => () => void;
  motionMs: () => number;
};
/** One writer for native geometry. CSS shrinks before the hitbox; expansion grows it first. */
export class IslandWindowController {
  private active = true;
  private desired = false;
  private nativeExpanded = false;
  private running = false;
  private shrinking = false;
  private interruptMotion: (() => void) | undefined;
  private phase: IslandPhase = 'COLLAPSED';
  private request = 0;
  private intent = 0;
  private leave = 0;
  private cancelLeave: (() => void) | undefined;
  private pointer = false;
  private focus = false;
  private seeking = false;
  private dragging = false;
  drag(value: boolean) {
    if (!this.active || this.dragging === value) return;
    this.dragging = value;
    this.cancelCollapse();
    this.interruptMotion?.();
    if (value) return;
    if (this.pointer || this.focus || this.seeking) this.want(true);
    else this.scheduleCollapse();
  }
  enter() {
    if (!this.active) return;
    const changed = !this.pointer;
    this.pointer = true; this.cancelCollapse();
    if (changed || !this.desired) this.want(true);
  }
  leavePointer() { if (!this.pointer) return; this.pointer = false; this.scheduleCollapse(); }
  keyboardFocus(value: boolean) { if (this.focus === value) return; this.focus = value; if (value) { this.cancelCollapse(); this.want(true); } else this.scheduleCollapse(); }
  seek(value: boolean) { if (this.seeking === value) return; this.seeking = value; if (value) { this.cancelCollapse(); this.want(true); } else this.scheduleCollapse(); }
  escape() { if (this.seeking) return; this.focus = false; this.cancelCollapse(); this.want(false); }
  constructor(private readonly port: WindowPort) {}
  private cancelCollapse() {
    ++this.leave; this.cancelLeave?.(); this.cancelLeave = undefined;
  }
  private scheduleCollapse() {
    this.cancelCollapse();
    const ticket = this.leave;
    if (!this.active || this.pointer || this.focus || this.seeking || this.dragging) return;
    this.cancelLeave = this.port.schedule(ISLAND_LEAVE_GRACE_MS, () => {
      this.cancelLeave = undefined;
      void this.confirmLeave(ticket);
    });
  }
  private async confirmLeave(ticket: number) {
    const current = () => this.active && ticket === this.leave && !this.focus && !this.seeking && !this.pointer;
    if (!current()) return;
    try {
      const inside = await this.port.pointerInside();
      if (!current()) return;
      // One event-triggered check rejects resize-generated exits. Native tracking
      // supplies the next real leave; never start a cursor polling loop.
      if (inside) this.enter(); else this.want(false);
    } catch (error) { if (current()) this.port.failed(error); }
  }
  private want(value: boolean) {
    if (!this.active) return;
    if (this.dragging) return;
    this.desired = value; ++this.intent;
    this.interruptMotion?.();
    // Reverse CSS immediately inside the existing hitbox. An in-flight native shrink
    // must finish and regrow before we can safely show expanded content again.
    if (!value || (this.nativeExpanded && !this.shrinking)) this.present(value ? 'EXPANDED' : 'COLLAPSED');
    void this.drain();
  }
  private present(phase: IslandPhase) {
    if (this.phase === phase) return;
    this.phase = phase; this.port.present(phase);
  }
  private async waitForCollapse() {
    let cancel: (() => void) | undefined;
    let interrupt!: () => void;
    const finished = new Promise<void>(resolve => {
      interrupt = resolve; this.interruptMotion = resolve;
      cancel = this.port.schedule(this.port.motionMs(), resolve);
    });
    try { await finished; }
    finally { cancel?.(); if (this.interruptMotion === interrupt) this.interruptMotion = undefined; }
  }
  private async drain() {
    if (this.running || !this.active) return;
    this.running = true;
    try {
      while (this.active && !this.dragging) {
        const target = this.desired;
        const intent = this.intent;
        if (target) {
          if (!this.nativeExpanded) { await this.port.resize(true, ++this.request); this.nativeExpanded = true; }
          if (!this.active || this.dragging) break;
          if (!this.desired) continue;
          this.present('EXPANDED');
          // The expanded native hitbox is already ready; CSS need not block new intent.
        } else {
          this.present('COLLAPSED');
          if (this.nativeExpanded) {
            await this.waitForCollapse();
            if (!this.active || this.dragging) break;
            if (this.desired || intent !== this.intent) continue;
            this.shrinking = true;
            try { await this.port.resize(false, ++this.request); this.nativeExpanded = false; }
            finally { this.shrinking = false; }
          }
        }
        if (intent === this.intent) break;
      }
    } catch (error) {
      if (this.active) { this.port.failed(error); this.desired = this.nativeExpanded; this.present(this.nativeExpanded ? 'EXPANDED' : 'COLLAPSED'); }
    } finally { this.running = false; }
  }
  dispose() { this.active = false; this.cancelCollapse(); this.interruptMotion?.(); }
}
