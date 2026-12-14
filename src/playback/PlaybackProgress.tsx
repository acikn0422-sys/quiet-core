import { useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import type { PlaybackStatus } from '../FilePlaybackPanel';
import type { ReadStore } from '../widgets/types';
import { canSeek, clampPosition, durationOf, formatPlaybackTime, keyboardSeek, SeekPreview } from './presentation';
import { createPlayerCommands } from './playerCommands';

// The diagnostics retain their millisecond formatter; the persistent timeline uses musical time.
export const time = (ms: number) => {
  const value = Number.isFinite(ms) ? Math.max(0, ms) : 0;
  return `${Math.floor(value / 60000)}:${String(Math.floor(value / 1000) % 60).padStart(2, '0')}.${String(Math.floor(value % 1000)).padStart(3, '0')}`;
};
export default function PlaybackProgress({ feed, busy, seek }: {
  feed: ReadStore<PlaybackStatus>; busy: boolean;
  seek: (action: string, position?: number, args?: Record<string, unknown>) => Promise<void>;
}) {
  const playback = useSyncExternalStore(feed.subscribe, feed.getSnapshot).data;
  const [reducedMotion, setReducedMotion] = useState(() => typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  const [clock, setClock] = useState({ sessionId: null as string | null, generation: -1, position: 0 });
  const [gesture] = useState(() => new SeekPreview());
  const [, redraw] = useState(0);
  const [pending, setPending] = useState<{ sessionId: string; position: number; request: number } | null>(null);
  const request = useRef(0);
  const mounted = useRef(false);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; request.current++; gesture.cancel(); }; }, [gesture]);
  useEffect(() => {
    const preference = window.matchMedia('(prefers-reduced-motion: reduce)');
    const update = () => setReducedMotion(preference.matches);
    update();
    preference.addEventListener('change', update);
    return () => preference.removeEventListener('change', update);
  }, []);
  useEffect(() => {
    if (!playback) return;
    let frame = 0;
    const at = performance.now();
    const draw = () => {
      const animate = !reducedMotion && playback.state === 'playing' && !playback.seeking;
      const elapsed = animate ? Math.min(250, Math.max(0, performance.now() - at)) : 0;
      const position = clampPosition(playback.positionMs + elapsed, playback.durationMs);
      setClock(previous => previous.sessionId === playback.sessionId && previous.generation === playback.seekGeneration && previous.position === position
        ? previous : { sessionId: playback.sessionId, generation: playback.seekGeneration, position });
      // Re-anchor on the existing feed; do not keep rendering a frozen extrapolation if IPC stalls.
      if (animate && elapsed < 250) frame = requestAnimationFrame(draw);
    };
    draw(); return () => cancelAnimationFrame(frame);
  }, [playback, reducedMotion]);
  const current = () => feed.getSnapshot().data;
  const commands = createPlayerCommands(() => ({ playback: current(), queue: null, busy }), seek);
  const duration = durationOf(playback?.durationMs);
  const actual = clock.sessionId === playback?.sessionId && clock.generation === playback?.seekGeneration ? clock.position : playback?.positionMs ?? 0;
  const preview = gesture.shown(playback);
  const submitted = pending?.sessionId === playback?.sessionId ? pending : null;
  const seeking = submitted !== null || !!playback?.seeking;
  const shown = clampPosition(preview ?? submitted?.position ?? (playback?.seeking ? playback.lastSeekTargetMs ?? actual : actual), duration);
  const disabled = busy || seeking || !canSeek(playback);
  const update = (position: number) => { if (busy || seeking) return; gesture.change(position, current()); redraw(n => n + 1); };
  function cancel() { gesture.cancel(); redraw(n => n + 1); }
  function commitSeek() {
    const target = gesture.take(current()); redraw(n => n + 1);
    if (!target || busy || seeking) return;
    const token = ++request.current;
    setPending({ sessionId: target.sessionId, position: target.position, request: token });
    void commands.seek(target.position, target.sessionId).finally(() => {
      // A late acknowledgement may clear only its own preview; actual state always comes from feed.
      if (mounted.current && token === request.current) setPending(p => p?.request === token ? null : p);
    });
  }
  return <div className="playback-progress" data-scrubbing={preview !== null || undefined} aria-busy={seeking}>
    <label htmlFor="playback-position">Playback position</label>
    <input id="playback-position" type="range" min={0} max={duration || 1} step={1}
      value={shown} disabled={disabled} style={{ '--player-fill': `${duration ? shown / duration * 100 : 0}%` } as CSSProperties}
      aria-describedby="playback-position-help" aria-valuetext={duration ? `${formatPlaybackTime(shown)} of ${formatPlaybackTime(duration)}${preview !== null ? ', preview' : seeking ? ', seeking' : ''}` : 'Duration unavailable'}
      onChange={event => update(Number(event.target.value))}
      onPointerDown={event => { gesture.begin(current(), shown); event.currentTarget.setPointerCapture(event.pointerId); }}
      onPointerUp={commitSeek} onPointerCancel={cancel} onLostPointerCapture={cancel}
      onKeyDown={event => {
        if (event.key === 'Escape') { event.preventDefault(); cancel(); return; }
        if (event.key === ' ') { event.preventDefault(); event.stopPropagation(); return; }
        const target = keyboardSeek(event.key, gesture.shown(current()) ?? shown, duration);
        if (target !== null) { event.preventDefault(); event.stopPropagation(); gesture.begin(current(), shown); update(target); }
      }}
      onKeyUp={event => { if (keyboardSeek(event.key, 0, duration) !== null) { event.preventDefault(); event.stopPropagation(); commitSeek(); } }}
      onBlur={commitSeek} />
    <div className="playback-times"><span>{formatPlaybackTime(shown)}</span><span className="timeline-state" role="status">{preview !== null ? 'Preview' : seeking ? 'Seeking…' : ''}</span><span>{duration ? formatPlaybackTime(duration) : '—:—'}</span></div>
    <span id="playback-position-help" className="sr-only">Arrow keys seek 5 seconds; Page Up or Down 10 seconds. Home and End seek to the limits. Release to apply; Escape cancels.</span>
  </div>;
}
