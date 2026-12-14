import type { PlaybackStatus } from '../FilePlaybackPanel';

export function formatPlaybackTime(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return '—:—';
  const seconds = Math.floor(Math.max(0, ms) / 1000);
  const minutes = Math.floor(seconds / 60);
  return `${minutes >= 60 ? `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}` : minutes}:${String(seconds % 60).padStart(2, '0')}`;
}
export function durationOf(value: number | undefined): number {
  return value !== undefined && Number.isFinite(value) && value > 0 ? value : 0;
}
export function clampPosition(position: number, duration: number): number {
  return Math.min(durationOf(duration), Math.max(0, Number.isFinite(position) ? position : 0));
}
export function keyboardSeek(key: string, position: number, duration: number): number | null {
  const offsets: Record<string, number> = { ArrowLeft: -5000, ArrowDown: -5000, ArrowRight: 5000, ArrowUp: 5000, PageDown: -10000, PageUp: 10000 };
  const target = key === 'Home' ? 0 : key === 'End' ? duration : key in offsets ? position + offsets[key] : null;
  return target === null ? null : clampPosition(target, duration);
}
export const nextRepeat = (mode: 'off' | 'one' | 'all') => ({ off: 'one', one: 'all', all: 'off' } as const)[mode];
export const queueToggleOpens = (open: boolean, tab: 'queue' | 'widgets') => !open || tab !== 'queue';

type Snapshot = Pick<PlaybackStatus, 'sessionId' | 'state' | 'durationMs' | 'seekGeneration' | 'seeking'>;
export const canSeek = (s: Snapshot | null) => !!s?.sessionId && !!durationOf(s.durationMs) && !s.seeking && (s.state === 'playing' || s.state === 'paused');
type Target = { sessionId: string; generation: number; position: number; changed: boolean };
/** Temporary gesture only. Never owns actual position, playback or queue state. */
export class SeekPreview {
  active = false;
  private target: Target | null = null;
  begin(s: Snapshot | null, position: number) {
    if (this.active) return;
    this.active = true;
    this.target = canSeek(s) ? { sessionId: s!.sessionId!, generation: s!.seekGeneration, position: clampPosition(position, s!.durationMs), changed: false } : null;
  }
  private matches(s: Snapshot | null) {
    return canSeek(s) && this.target?.sessionId === s!.sessionId && this.target?.generation === s!.seekGeneration;
  }
  change(position: number, s: Snapshot | null) {
    if (!this.active) this.begin(s, position);
    // A cancelled pointer stays bound to its original session until release.
    if (!this.matches(s)) { this.target = null; return; }
    this.target = { ...this.target!, position: clampPosition(position, s!.durationMs), changed: true };
  }
  shown(s: Snapshot | null) { return this.matches(s) && this.target?.changed ? this.target.position : null; }
  take(s: Snapshot | null) {
    const result = this.matches(s) && this.target?.changed ? this.target : null;
    this.cancel(); return result;
  }
  cancel() { this.active = false; this.target = null; }
}
