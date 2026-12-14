import { useRef, useState, type FormEvent } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";

type AudioFileInfo = {
  path: string; fileName: string; format: string; codec: string;
  sampleRate: number | null; channels: number | null; bitsPerSample: number | null;
  durationSeconds: number | null; durationSource: string | null; declaredFrames: number | null; declaredFramesExact: boolean;
  metadata: { title: string | null; artist: string | null; album: string | null;
    track: number | null; disc: number | null; year: number | null; genre: string | null };
  hasEmbeddedArtwork: boolean; artworkCount: number;
};

type DecodeTestResult = {
  status: "completed" | "completedWithWarnings"; file: AudioFileInfo;
  decodedChunks: number; decodedFrames: number; decodedSamples: number;
  decodedDurationSeconds: number; peak: number; nanCount: number; infCount: number;
  skippedPackets: number; verificationOk: boolean | null; warnings: string[]; elapsedMs: number;
};

function errorMessage(cause: unknown): string {
  if (cause && typeof cause === "object" && "message" in cause) {
    return String(cause.message);
  }
  return String(cause);
}

const count = (value: number | undefined) => value?.toLocaleString("en-US") ?? "—";
const seconds = (value: number | null | undefined) => value == null ? "—" : `${value.toFixed(3)} s`;

export default function DecodeTestPanel({ path, setPath }: { path: string; setPath: (value: string) => void }) {
  const [result, setResult] = useState<DecodeTestResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const pending = useRef(false);

  async function runTest(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      if (!isTauri()) throw new Error("Open Quiet Core in the desktop app to decode a local audio file.");
      setResult(await invoke<DecodeTestResult>("decode_test", { path: path.trim() }));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  const file = result?.file;
  const tags = file?.metadata;
  const status = busy ? "Decoding…" : error ? "Failed" : result
    ? result.status === "completed" ? "Completed" : "Completed with warnings" : "Ready";

  return (
    <section aria-labelledby="decode-test-heading" aria-busy={busy}>
      <h2 id="decode-test-heading">DECODE TEST</h2>
      <p className="test-note">Read a local audio file and check its samples. This test does not play sound.</p>
      <form onSubmit={(event) => void runTest(event)}>
        <label htmlFor="decode-path">Audio file path</label>
        <input id="decode-path" type="text" value={path} placeholder="/absolute/path/to/test.flac"
          autoComplete="off" spellCheck={false} disabled={busy}
          onChange={(event) => { setPath(event.target.value); setResult(null); setError(null); }} />
        <button type="submit" disabled={busy || !path.trim()}>{busy ? "Decoding…" : "Run Decode Test"}</button>
      </form>
      <dl aria-live="polite">
        <dt>Status</dt><dd>{status}</dd>
        <dt>File</dt><dd>{file?.fileName ?? "—"}</dd>
        <dt>Path</dt><dd>{file?.path ?? "—"}</dd>
        <dt>Format / codec</dt><dd>{file ? `${file.format} / ${file.codec}` : "—"}</dd>
        <dt>Sample rate</dt><dd>{file?.sampleRate ? `${count(file.sampleRate)} Hz` : "—"}</dd>
        <dt>Bit depth</dt><dd>{file?.bitsPerSample ? `${file.bitsPerSample} bits` : "Unknown"}</dd>
        <dt>Channels</dt><dd>{file?.channels ?? "—"}</dd>
        <dt>Duration</dt><dd>{seconds(file?.durationSeconds)}{file?.durationSource === "decoded" ? " (from decoded frames)" : ""}</dd>
        <dt>Title</dt><dd>{tags?.title ?? "—"}</dd>
        <dt>Artist</dt><dd>{tags?.artist ?? "—"}</dd>
        <dt>Album</dt><dd>{tags?.album ?? "—"}</dd>
        <dt>Track / disc</dt><dd>{tags ? `${tags.track ?? "—"} / ${tags.disc ?? "—"}` : "—"}</dd>
        <dt>Year / genre</dt><dd>{tags ? `${tags.year ?? "—"} / ${tags.genre ?? "—"}` : "—"}</dd>
        <dt>Embedded artwork</dt><dd>{file ? `${file.hasEmbeddedArtwork ? "Yes" : "No"} (${file.artworkCount})` : "—"}</dd>
        <dt>Decoded frames</dt><dd>{count(result?.decodedFrames)}</dd>
        <dt>Decoded samples</dt><dd>{count(result?.decodedSamples)}</dd>
        <dt>Decoded duration</dt><dd>{seconds(result?.decodedDurationSeconds)}</dd>
        <dt>Peak</dt><dd>{result?.peak.toFixed(6) ?? "—"}</dd>
        <dt>NaN / Inf</dt><dd>{result ? `${count(result.nanCount)} / ${count(result.infCount)}` : "—"}</dd>
        <dt>Skipped packets</dt><dd>{count(result?.skippedPackets)}</dd>
        <dt>Integrity check</dt><dd>{result?.verificationOk == null ? "Not available" : result.verificationOk ? "Passed" : "Failed"}</dd>
      </dl>
      {error && <p className="error" role="alert">{error}</p>}
      {!!result?.warnings.length && <ul className="warnings" role="status">{result.warnings.map((warning, index) => <li key={index}>{warning}</li>)}</ul>}
    </section>
  );
}
