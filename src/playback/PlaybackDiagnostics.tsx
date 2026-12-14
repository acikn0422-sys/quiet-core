import { useSyncExternalStore } from 'react';
import type { PlaybackController, PlaybackStatus } from '../FilePlaybackPanel';
import type { ReadStore } from '../widgets/types';
import { time } from './PlaybackProgress';
const count = (value: number | undefined) => value?.toLocaleString('en-US') ?? '—';
type Props = Pick<PlaybackController, 'queue' | 'pending' | 'opening' | 'error' | 'control' | 'pickFiles' | 'dragging' | 'dragCount'> & {
  feed: ReadStore<PlaybackStatus>; path: string; setPath: (path: string) => void;
};
export default function PlaybackDiagnostics({ feed, path, setPath, queue, pending, opening, error, control, pickFiles, dragging, dragCount }: Props) {
  const playback = useSyncExternalStore(feed.subscribe, feed.getSnapshot).data;
  const source = playback?.source, output = playback?.output, state = playback?.state;
  const label = state ?? 'Awaiting backend';
  const play = (event: React.FormEvent<HTMLFormElement>) => { event.preventDefault(); if (state === 'stopped') void control('play'); };
  return (
    <section aria-labelledby="file-playback-heading" aria-busy={pending !== null || opening !== null}>
      <h2 id="file-playback-heading">PLAYER ENGINE</h2>
      <p className="test-note">Play a temporary queue through the current default output. Source rate and channels must match the device. Pause freezes the position; seek keeps the current play or pause state. File playback and the test tone stop each other.</p>
      <div className="file-open" aria-label="Local file open">
        <h3>OPEN LOCAL AUDIO</h3>
        <p>Drop audio files anywhere in this window, or choose files. Open Files and Drop replace the queue and start playback.</p>
        <button type="button" disabled={opening !== null || pending !== null || state === "loading"}
          onClick={() => pickFiles("replace")}>Open Files</button>
        <p className="test-note">FLAC · MP3 · WAV · M4A/AAC · OGG/Vorbis · AIFF · CAF. Codec and output compatibility are checked before playback. Opus is currently unsupported.</p>
        {opening && <p role="status">{opening === "selecting" ? "Choosing files…" : "Reading and opening audio…"}</p>}
      </div>
      {dragging && <div className="file-drop-overlay" role="status">
        <div><strong>{opening ? "A file is already being opened" : `Drop ${dragCount} audio ${dragCount === 1 ? "file" : "files"} to replace and play`}</strong>
          <p>Folders are not supported.</p></div>
      </div>}
      <form onSubmit={play}>
        <label htmlFor="playback-path">Audio file path</label>
        <input id="playback-path" type="text" value={path} placeholder="/absolute/path/to/test.flac"
          autoComplete="off" spellCheck={false} disabled={state !== "stopped" || pending !== null || opening !== null}
          onChange={(event) => setPath(event.target.value)} />
        <div className="test-actions">
          {state === "stopped" && <button type="submit" disabled={pending !== null || opening !== null || !path}>Play</button>}
          {state === "loading" && <span role="status">Loading…</span>}
          {state === "playing" && <button type="button" disabled={pending !== null || opening !== null} onClick={() => void control("pause")}>Pause</button>}
          {state === "paused" && <button type="button" disabled={pending !== null || opening !== null} onClick={() => void control("resume")}>Resume</button>}
          {state && (state !== "stopped" || opening !== null || pending !== null) && <button type="button" disabled={pending === "stop"} onClick={() => void control("stop")}>Stop</button>}
        </div>
      </form>
      <h3>CLOCK</h3>
      <dl>
        <dt>Status</dt><dd>{label.charAt(0).toUpperCase() + label.slice(1)}</dd>
        <dt>Session ID</dt><dd>{playback?.sessionId ?? "—"}</dd>
        <dt>Queue revision</dt><dd>{queue?.revision ?? "—"}</dd>
        <dt>Current file</dt><dd>{playback?.currentFile ?? "—"}</dd>
        <dt>Source codec</dt><dd>{source?.codec ?? "—"}</dd>
        <dt>Source format</dt><dd>{source ? `${count(source.sampleRate ?? undefined)} Hz / ${source.channels ?? "—"} channels` : "—"}</dd>
        <dt>Output device</dt><dd>{output?.deviceName ?? "—"}</dd>
        <dt>Output format</dt><dd>{output ? `${count(output.sampleRate)} Hz / ${output.sampleFormat} / ${output.channels} channels` : "—"}</dd>
        <dt>Buffer</dt><dd>{playback?.bufferCapacitySamples ? `${playback.bufferDurationMs} ms / ${count(playback.bufferCapacitySamples)} samples` : "—"}</dd>
        <dt>Buffered samples</dt><dd>{count(playback?.bufferedSamples)}</dd>
        <dt>Position source</dt><dd>{playback?.positionSource === "audible" ? "Audible estimate (CPAL)" : "Rendered fallback"}</dd>
        <dt>Backend position</dt><dd>{time(playback?.positionMs ?? 0)}</dd>
        <dt>Rendered / buffered</dt><dd>{time(playback?.renderedPositionMs ?? 0)} / {time(playback?.bufferedPositionMs ?? 0)}</dd>
        <dt>Decoded frontier</dt><dd>{time(playback?.decodedPositionMs ?? 0)}</dd>
        <dt>Output latency</dt><dd>{playback?.outputLatencyMs != null ? `${playback.outputLatencyMs.toFixed(2)} ms (estimated)` : "Unavailable; rendered fallback"}</dd>
        <dt>Rendered frames (total)</dt><dd>{count(playback?.renderedFrames)}</dd>
        <dt>Seek generation</dt><dd>{playback ? `${playback.seekReadyGeneration} ready / ${playback.seekGeneration} requested` : "—"}</dd>
        <dt>Seek target / landed</dt><dd>{playback?.lastSeek ? `${count(playback.lastSeek.requestedFrame)} / ${count(playback.lastSeek.landedFrame)} frames` : "—"}</dd>
        <dt>Seek actual / discarded</dt><dd>{playback?.lastSeek ? `${count(playback.lastSeek.actualFrame)} / ${count(playback.lastSeek.discardedFrames)} frames` : "—"}</dd>
        <dt>Underruns</dt><dd>{count(playback?.underruns)} callbacks</dd>
        <dt>Device xruns</dt><dd>{count(playback?.backendXruns)}</dd>
        <dt>Missing frames</dt><dd>{count(playback?.missingFrames)}</dd>
        <dt>EOF / drained</dt><dd>{playback ? `${playback.eof ? "Yes" : "No"} / ${playback.finished ? "Yes" : "No"}` : "—"}</dd>
        <dt>Skipped packets</dt><dd>{count(playback?.skippedPackets)}</dd>
      </dl>
      {(error ?? queue?.lastError ?? playback?.lastError) && <p className="error" role="alert">{error ?? queue?.lastError ?? playback?.lastError}</p>}
      {!!playback?.warnings.length && <ul className="warnings">{playback.warnings.map((warning, i) => <li key={i}>{warning}</li>)}</ul>}
    </section>
  );
}
