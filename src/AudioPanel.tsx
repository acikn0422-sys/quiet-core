import { useCallback, useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import AudioTestPanel from "./AudioTestPanel";

type AudioDeviceInfo = {
  id: string;
  name: string;
  isDefault: boolean;
  channels: number | null;
  sampleRate: number | null;
  sampleFormat: string | null;
};

type AudioDeviceList = {
  host: string;
  hasDefaultDevice: boolean;
  defaultDeviceId: string | null;
  devices: AudioDeviceInfo[];
  warnings: string[];
};

export default function AudioPanel() {
  const [audio, setAudio] = useState<AudioDeviceList | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const request = useRef(0);
  const defaultDevice = audio?.devices.find((device) => device.isDefault);

  const refreshDevices = useCallback(async () => {
    const current = ++request.current;
    setRefreshing(true);
    setError(null);
    setAudio(null);
    try {
      if (!isTauri()) {
        throw new Error("Open Quiet Core in the desktop app to discover audio output devices.");
      }
      const next = await invoke<AudioDeviceList>("audio_output_devices");
      if (current === request.current) setAudio(next);
    } catch (cause) {
      if (current === request.current) {
        setError(cause instanceof Error ? cause.message : String(cause));
      }
    } finally {
      if (current === request.current) setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void refreshDevices();
    return () => { ++request.current; };
  }, [refreshDevices]);

  return (
    <section aria-labelledby="audio-heading" aria-busy={refreshing}>
      <h2 id="audio-heading">AUDIO</h2>
      <div aria-live="polite">
        <dl><dt>Host</dt><dd>{audio?.host ?? "—"}</dd></dl>
        {refreshing && <p>Discovering output devices…</p>}
        {audio && !audio.hasDefaultDevice && <p>No default output device available.</p>}
        {audio?.hasDefaultDevice && audio.defaultDeviceId === null && (
          <p>The default output device could not be identified.</p>
        )}
        {audio && audio.devices.length === 0 && <p>No output devices available.</p>}
        {audio && audio.devices.length > 0 && (
          <ul className="devices" aria-label="Audio output devices">
            {audio.devices.map((device) => (
              <li key={device.id}>
                <div>
                  <strong>{device.name}</strong>
                  {device.isDefault && <span className="default-label">Default</span>}
                </div>
                <p className="device-config">
                  {device.channels === null ? "Channels unavailable" : `${device.channels} ch`}
                  {" · "}
                  {device.sampleRate === null ? "Sample rate unavailable" : `${(device.sampleRate / 1000).toFixed(1)} kHz`}
                  {" · "}
                  {device.sampleFormat ?? "Sample format unavailable"}
                </p>
                <small className="device-id">ID: {device.id}</small>
              </li>
            ))}
          </ul>
        )}
      </div>
      <button type="button" onClick={() => void refreshDevices()} disabled={refreshing}>
        {refreshing ? "Refreshing…" : "Refresh Devices"}
      </button>
      {error && <p className="error" role="alert">{error}</p>}
      {audio && audio.warnings.length > 0 && (
        <div className="warnings" role="status">
          <p>Some device information is unavailable:</p>
          <ul>{audio.warnings.map((warning, index) => <li key={index}>{warning}</li>)}</ul>
        </div>
      )}
      <AudioTestPanel
        defaultOutput={defaultDevice ? {
          deviceName: defaultDevice.name,
          sampleRate: defaultDevice.sampleRate,
          channels: defaultDevice.channels,
          sampleFormat: defaultDevice.sampleFormat,
        } : null}
        refreshDevices={refreshDevices}
      />
    </section>
  );
}
