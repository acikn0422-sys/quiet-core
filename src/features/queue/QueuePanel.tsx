import type { TrackSummary } from "../library/queryApi";
export type QueueEntry = { id: string; path: string; displayName: string; library: TrackSummary | null };
export type QueueView = {
  entries: QueueEntry[]; currentEntry: string | null; shuffle: boolean;
  repeat: "off" | "one" | "all"; revision: number; automaticRevision: number;
  playbackOrder: string[]; history: string[]; historyCursor: number | null;
  warnings: string[]; lastError: string | null;
};
type Props = {
  queue: QueueView | null; busy: boolean;
  action: (command: string, args?: Record<string, unknown>) => void;
  addFiles: () => void;
};
export default function QueuePanel({ queue, busy, action, addFiles }: Props) {
  const modes = ["off", "one", "all"] as const;
  return <div className="queue-panel" aria-label="Playback queue">
    <p className="test-note">{queue?.entries.length ?? 0} tracks · {queue?.history.length ?? 0} visits</p>
    <div className="test-actions">
      <button disabled={busy || !queue?.entries.length} onClick={() => action("player_previous")}>Previous</button>
      <button disabled={busy || !queue?.entries.length} onClick={() => action("player_next", { automaticRevision: queue?.automaticRevision })}>Next</button>
      <button disabled={busy || !queue} aria-pressed={queue?.shuffle ?? false}
        onClick={() => action("player_set_shuffle", { enabled: !queue?.shuffle })}>Shuffle: {queue?.shuffle ? "On" : "Off"}</button>
      <button disabled={busy || !queue} onClick={() => action("player_set_repeat", {
        mode: modes[(modes.indexOf(queue?.repeat ?? "off") + 1) % modes.length],
      })}>Repeat: {queue?.repeat ?? "off"}</button>
    </div>
    <ol className="queue-entries">
      {queue?.entries.map((entry, index) => <li key={entry.id}
        aria-current={queue.currentEntry === entry.id ? "true" : undefined}
        onDoubleClick={(event) => {
          if (!busy && !(event.target as Element).closest("button")) action("queue_play_entry", { entryId: entry.id });
        }}>
        <div className="queue-name" title={entry.path}><span>{queue.currentEntry === entry.id ? "● " : ""}{index + 1}. {entry.displayName}</span></div>
        <div className="queue-row-actions">
          <button disabled={busy} onClick={() => action("queue_play_entry", { entryId: entry.id })} aria-label={`Play ${entry.displayName}`}>Play</button>
          <button disabled={busy || queue.currentEntry === entry.id} onClick={() => action("queue_play_next", { entryId: entry.id })}>Play next</button>
          <button disabled={busy || index === 0} onClick={() => action("queue_move", { entryId: entry.id, index: index - 1 })} aria-label={`Move ${entry.displayName} up`}>↑</button>
          <button disabled={busy || index === queue.entries.length - 1} onClick={() => action("queue_move", { entryId: entry.id, index: index + 1 })} aria-label={`Move ${entry.displayName} down`}>↓</button>
          <button disabled={busy} onClick={() => action("queue_remove", { entryId: entry.id })}>Remove</button>
        </div>
      </li>)}
    </ol>
    {!queue?.entries.length && <p className="test-note">The queue is empty.</p>}
    <div className="test-actions">
      <button disabled={busy} onClick={addFiles}>Add local files</button>
      <button disabled={!queue?.entries.length && !busy} onClick={() => action("queue_clear")}>Clear Queue</button>
    </div>
    <p className="test-note">Double-click a row to play. Stop keeps this queue. Clear Queue stops and removes all entries.</p>
    {!!queue?.warnings.length && <ul className="warnings">{queue.warnings.map((warning, i) => <li key={i}>{warning}</li>)}</ul>}
  </div>;
}
