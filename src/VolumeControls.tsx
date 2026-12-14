import { useEffect, useRef, useState, type CSSProperties } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { VolumeWriter, type VolumeStatus } from "./volumeWriter";
import PlayerIcon from './playback/PlayerIcon';

export default function VolumeControls() {
  const [confirmed, setConfirmed] = useState<VolumeStatus | null>(null);
  const confirmedRef = useRef<VolumeStatus | null>(null);
  const [preview, setPreview] = useState<number | null>(null);
  const previewRef = useRef<number | null>(null);
  const editing = useRef(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const writer = useRef<VolumeWriter | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    const accept = (status: VolumeStatus) => {
      if (!live || status.revision < (confirmedRef.current?.revision ?? 0)) return;
      confirmedRef.current = status;
      setConfirmed(status);
      setError(null);
    };
    const current = new VolumeWriter(
      (write) => "volume" in write
        ? invoke<VolumeStatus>("player_set_volume", write)
        : invoke<VolumeStatus>("player_set_muted", write),
      accept,
      (cause) => setError(String(cause)),
      () => {
        if (!live) return;
        setPending(current.pending);
        if (!current.pending && !editing.current) {
          previewRef.current = null;
          setPreview(null);
        }
      },
    );
    writer.current = current;
    const poll = async () => {
      const version = current.version;
      try {
        const status = await invoke<VolumeStatus>("player_volume_status");
        if (live && version === current.version && !current.pending) accept(status);
      } catch (cause) {
        if (live && version === current.version && !current.pending) setError(String(cause));
      } finally {
        if (live) timer = setTimeout(() => void poll(), 200);
      }
    };
    void poll();
    return () => { live = false; clearTimeout(timer); current.dispose(); writer.current = null; };
  }, []);

  function changeVolume(percent: number) {
    editing.current = true;
    previewRef.current = percent;
    setPreview(percent);
    setError(null);
    writer.current?.request({ volume: percent / 100 });
  }
  function commitVolume() {
    if (!editing.current || previewRef.current === null) return;
    editing.current = false;
    writer.current?.request({ volume: previewRef.current / 100 }, true);
  }
  const shown = preview ?? (confirmed ? confirmed.volume * 100 : 100);
  return (
    <div className="volume-controls" aria-label="File playback volume">
      <label className="sr-only" htmlFor="playback-volume">Volume</label>
      <button type="button" disabled={!confirmed || pending || preview !== null}
        aria-label={confirmed?.muted ? 'Unmute' : 'Mute'} title={`${confirmed?.muted ? 'Unmute' : 'Mute'} · ${Math.round(shown)}%`}
        aria-pressed={confirmed?.muted ?? false}
        onClick={() => writer.current?.request({ muted: !confirmed?.muted }, true)}>
        <PlayerIcon name={confirmed?.muted ? 'muted' : 'volume'} /><span className="sr-only">{confirmed?.muted ? 'Unmute' : 'Mute'}</span>
      </button>
      <input id="playback-volume" type="range" min={0} max={100} step={1} value={shown}
        disabled={!confirmed} aria-valuetext={`${Math.round(shown)} percent${confirmed?.muted ? ', muted' : ''}`} title={`Volume: ${Math.round(shown)}%`}
        style={{ '--player-fill': `${shown}%` } as CSSProperties}
        onChange={(event) => changeVolume(Number(event.target.value))}
        onPointerDown={(event) => event.currentTarget.setPointerCapture(event.pointerId)}
        onPointerUp={commitVolume} onPointerCancel={commitVolume} onBlur={commitVolume}
        onKeyUp={(event) => {
          if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(event.key)) commitVolume();
        }} />
      <output htmlFor="playback-volume" className={`volume-value ${preview !== null ? 'is-editing' : ''}`}>{Math.round(shown)}%</output>
      <span className="sr-only" role="status">{pending ? 'Applying volume…' : confirmed?.muted ? 'Muted' : ''}</span>
      {error && <details className="volume-error"><summary role="alert">Volume error</summary><p>{error}</p></details>}
    </div>
  );
}
