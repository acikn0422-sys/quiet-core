import { useCallback, useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { type QueueView } from "./features/queue/QueuePanel";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import type { Event } from "@tauri-apps/api/event";
import { AUDIO_EXTENSIONS, bindNativeDrop, FileOpener, fileOpenMessage } from "./fileOpen";

import { createReadStore } from './widgets/store';
import type { WidgetAdapter } from './widgets/adapter';
import PlaybackProgress from './playback/PlaybackProgress';
import PlaybackDiagnostics from './playback/PlaybackDiagnostics';

type PlaybackState = "stopped" | "loading" | "playing" | "paused";
type Action = string;
export type PlaybackStatus = {
  state: PlaybackState; sessionId: string | null; currentFile: string | null; lastError: string | null;
  source: { path: string; fileName: string; codec: string; sampleRate: number | null; channels: number | null } | null;
  output: { deviceName: string; sampleRate: number; sampleFormat: string; channels: number } | null;
  bufferCapacitySamples: number; bufferDurationMs: number; bufferedSamples: number;
  renderedFrames: number; positionMs: number; durationMs: number; positionSource: string;
  positionFrame: number; renderedPositionMs: number; decodedPositionMs: number; bufferedPositionMs: number;
  outputLatencyMs: number | null; seeking: boolean; seekGeneration: number; seekReadyGeneration: number;
  lastSeekTargetMs: number | null;
  lastSeek: { requestedFrame: number; actualFrame: number; landedFrame: number; discardedFrames: number } | null; underruns: number; missingFrames: number; backendXruns: number;
  eof: boolean; finished: boolean; skippedPackets: number; warnings: string[]; error: string | null;
};
export type QueueStatus = QueueView & { player: PlaybackStatus };
export function usePlayback(path: string, setPath: (value: string) => void, adapter: WidgetAdapter) {
  const [queue, setQueue] = useState<QueueView | null>(null);
  const acceptedRevision = useRef(-1);
  const [playback, setPlayback] = useState<PlaybackStatus | null>(null);
  const [pending, setPending] = useState<Action | null>(null);
  const [error, setError] = useState<string | null>(null);
  const revision = useRef(0);
  const opener = useRef<FileOpener<QueueStatus> | null>(null);
  const [opening, setOpening] = useState<"selecting" | "opening" | null>(null);
  const [dragging, setDragging] = useState(false);
  const [dragCount, setDragCount] = useState(1);
  const live = useRef(false);
  const [feed] = useState(() => createReadStore<PlaybackStatus>());
  const queueSignature = useRef('');
  const playbackSignature = useRef('');
  function acceptQueue(status: QueueStatus) {
    if (status.revision < acceptedRevision.current) return;
    acceptedRevision.current = status.revision;
    const { player: next, ...nextQueue } = status;
    adapter.acceptPlayback(next, nextQueue);
    feed.ready(next);
    const queueKey = JSON.stringify(nextQueue);
    if (queueKey !== queueSignature.current) { queueSignature.current = queueKey; setQueue(nextQueue); }
    // Only low-frequency playback semantics reach the app owner. Clock/diagnostics subscribe at leaves.
    const playerKey = JSON.stringify([next.state, next.sessionId, next.currentFile, next.source, next.output, next.lastError, next.error, next.seeking, next.durationMs, next.finished]);
    if (playerKey !== playbackSignature.current) { playbackSignature.current = playerKey; setPlayback(next); }
    if (next.currentFile) setPath(next.currentFile);
  }
  useEffect(() => {
    live.current = true;
    const coordinator = new FileOpener<QueueStatus>(
      async (paths, mode) => {
        if (pendingRequest.current !== null) throw new Error("A queue action is already in progress. Please wait.");
        if (!isTauri()) throw new Error("Open Quiet Core in the desktop app to open a local audio file.");
        ++revision.current;
        await invoke(mode === "append" ? "queue_append" : "queue_replace_and_play", { paths });
      },
      () => invoke<QueueStatus>("queue_status"),
      {
        busy: (phase) => { ++revision.current; setOpening(phase); },
        error: setError,
        status: (status) => {
          ++revision.current; // Reject polls started before this authoritative confirmation.
          acceptQueue(status);
        },
      },
    );
    opener.current = coordinator;
    const stopDrop = isTauri() ? bindNativeDrop<Event<DragDropEvent>>(
      (handler) => getCurrentWebview().onDragDropEvent(handler),
      (event) => {
        const payload = event.payload;
        switch (payload.type) {
          case "enter": setDragCount(payload.paths.length); setDragging(true); break;
          case "over": setDragging(true); break;
          case "leave": setDragging(false); break;
          case "drop": setDragging(false); void coordinator.dropFiles(payload.paths); break;
        }
      },
      (cause) => setError(`Native file drop unavailable: ${fileOpenMessage(cause)}`),
    ) : () => {};
    return () => { live.current = false; ++revision.current; coordinator.dispose(); stopDrop(); opener.current = null; };
  }, [setPath]);

  const pendingRequest = useRef<Action | null>(null);

  // Serialized snapshots; UI polling is never responsible for EOF advancement.
  useEffect(() => {
    if (!isTauri()) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      const current = revision.current;
      try {
        const status = await invoke<QueueStatus>("queue_status");
        if (live && current === revision.current) acceptQueue(status);
      } catch (cause) {
        if (live && current === revision.current) setError(fileOpenMessage(cause));
      } finally {
        if (live) timer = setTimeout(() => void poll(), 200);
      }
    };
    void poll();
    return () => { live = false; clearTimeout(timer); };
  }, []);

  const control = useCallback(async (action: Action, positionMs?: number, args: Record<string, unknown> = {}) => {
    if (action === "play") { await opener.current?.openLocalFile(path); return; }
    if (!["stop", "queue_clear"].includes(action) && (pendingRequest.current !== null || opener.current?.busy)) return;
    if (pendingRequest.current === action) return;
    if (action === 'seek' && args.expectedSessionId !== undefined && args.expectedSessionId !== feed.store.getSnapshot().data?.sessionId) return;
    const seekSession = action === 'seek' ? args.expectedSessionId : undefined;
    const seekEntry = adapter.api['queue.read'].getSnapshot().data?.currentEntry;
    const errorStillApplies = (status: QueueStatus) => !seekSession || status.player.sessionId === seekSession
      || (status.player.sessionId === null && status.currentEntry === seekEntry);
    if (["stop", "queue_clear"].includes(action)) opener.current?.invalidate();
    pendingRequest.current = action;
    const current = ++revision.current;
    setPending(action);
    setError(null);
    try {
      if (!isTauri()) throw new Error("Open Quiet Core in the desktop app to play a local audio file.");
      await invoke(action.startsWith("queue_") || action.startsWith("player_") || action.startsWith("library_") ? action : `player_${action}`, action === "seek" ? { positionMs: Math.round(positionMs ?? 0), expectedSessionId: args.expectedSessionId ?? null } : args);
      const status = await invoke<QueueStatus>("queue_status");
      if (live.current && current === revision.current) acceptQueue(status);
    } catch (cause) {
      if (live.current && current === revision.current) {
        // A failed seek reply can arrive after an external/automatic replacement too.
        // Confirm identity before attaching that request's error to the current track.
        if (!seekSession) setError(fileOpenMessage(cause));
        if (isTauri()) {
          try {
            const status = await invoke<QueueStatus>("queue_status");
            if (live.current && current === revision.current) {
              acceptQueue(status);
              if (seekSession && errorStillApplies(status)) setError(fileOpenMessage(cause));
            }
          } catch {
            if (live.current && current === revision.current && seekSession === feed.store.getSnapshot().data?.sessionId) setError(fileOpenMessage(cause));
            // Next poll retries status; never attach an old seek failure to a known new session.
          }
        }
      }
    } finally {
      if (live.current && pendingRequest.current === action) {
        ++revision.current;
        pendingRequest.current = null;
        setPending(null);
      }
    }
  }, [path]);

  const pickFiles = useCallback((mode: "replace" | "append") => {
    if (pendingRequest.current !== null) return;
    void opener.current?.pickFile(() => {
      if (!isTauri()) return Promise.reject(new Error("Open Quiet Core in the desktop app to use the native file picker."));
      return open({ title: mode === "append" ? "Add Audio Files" : "Open Audio Files", multiple: true, directory: false,
        filters: [{ name: "Supported audio", extensions: AUDIO_EXTENSIONS }] });
    }, mode);
  }, []);
  const diagnostics = <PlaybackDiagnostics feed={feed.store} {...{ path, setPath, queue, pending, opening, error, control, pickFiles, dragging, dragCount }} />;
  return { queue, playback, pending, error, busy: pending !== null || opening !== null, control, pickFiles, dragging, dragCount, opening, diagnostics,
    progress: <PlaybackProgress feed={feed.store} busy={pending !== null || opening !== null} seek={control} />,
  };
}
export type PlaybackController = ReturnType<typeof usePlayback>;
