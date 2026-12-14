import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";

type Output = {
  deviceName: string;
  sampleRate: number | null;
  channels: number | null;
  sampleFormat: string | null;
};

type TestToneStatus = {
  playing: boolean;
  output: (Output & { deviceId: string }) | null;
  frequencyHz: number;
  amplitude: number;
  renderedFrames: number;
  error: string | null;
};

export default function AudioTestPanel({ defaultOutput, refreshDevices }: {
  defaultOutput: Output | null;
  refreshDevices: () => Promise<void>;
}) {
  const [tone, setTone] = useState<TestToneStatus | null>(null);
  const [busy, setBusy] = useState<"start" | "stop" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const revision = useRef(0);
  const actionPending = useRef(false);

  useEffect(() => {
    let live = true;
    const current = revision.current;
    if (isTauri()) {
      void invoke<TestToneStatus>("test_tone_status").then((status) => {
        if (live && current === revision.current) setTone(status);
      }).catch((cause) => { if (live) setError(String(cause)); });
    }
    return () => { live = false; };
  }, []);

  // Observe callback failures away from the audio thread; never overlap polls.
  useEffect(() => {
    if (!tone?.playing || busy) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    const current = revision.current;
    const poll = async () => {
      try {
        const status = await invoke<TestToneStatus>("test_tone_status");
        if (live && current === revision.current) setTone(status);
      } catch (cause) {
        if (live && current === revision.current) setError(String(cause));
      } finally {
        if (live) timer = setTimeout(() => void poll(), 500);
      }
    };
    timer = setTimeout(() => void poll(), 500);
    return () => { live = false; clearTimeout(timer); };
  }, [tone?.playing, busy]);

  async function control(action: "start" | "stop") {
    if (actionPending.current) return;
    actionPending.current = true;
    ++revision.current;
    setBusy(action);
    setError(null);
    try {
      if (!isTauri()) throw new Error("Open Quiet Core in the desktop app to use the test tone.");
      setTone(await invoke<TestToneStatus>(`${action}_test_tone`));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
      if (isTauri()) {
        try { setTone(await invoke<TestToneStatus>("test_tone_status")); }
        catch { /* Keep Stop available when a status query fails. */ }
      }
    } finally {
      actionPending.current = false;
      setBusy(null);
      if (isTauri()) void refreshDevices();
    }
  }

  const output = tone?.playing ? tone.output : defaultOutput;
  const status = busy === "start" ? "Starting…" : busy === "stop" ? "Stopping…"
    : tone?.playing ? (tone.renderedFrames > 0 ? "Playing" : "Starting…") : "Stopped";
  const shownError = error ?? tone?.error;

  return (
    <div className="audio-test" aria-labelledby="audio-test-heading">
      <h3 id="audio-test-heading">AUDIO TEST</h3>
      <dl aria-live="polite">
        <dt>Status</dt><dd>{status}</dd>
        <dt>Output</dt><dd>{output?.deviceName ?? "No default output available"}</dd>
        <dt>Sample rate</dt><dd>{output?.sampleRate ? `${output.sampleRate.toLocaleString("en-US")} Hz` : "—"}</dd>
        <dt>Channels</dt><dd>{output?.channels ?? "—"}</dd>
        <dt>Sample format</dt><dd>{output?.sampleFormat ?? "—"}</dd>
        <dt>Frequency</dt><dd>440 Hz</dd>
        <dt>Test level</dt><dd>−20 dBFS peak (0.1)</dd>
      </dl>
      <p className="test-note">Start stops file playback and uses the current system default output. After changing outputs, stop and start again.</p>
      <div className="test-actions">
        <button type="button" onClick={() => void control("start")} disabled={busy !== null || tone?.playing}>
          {busy === "start" ? "Starting…" : "Start Test Tone"}
        </button>
        <button type="button" onClick={() => void control("stop")} disabled={busy !== null}>
          {busy === "stop" ? "Stopping…" : "Stop"}
        </button>
      </div>
      {shownError && <p className="error" role="alert">{shownError}</p>}
    </div>
  );
}
