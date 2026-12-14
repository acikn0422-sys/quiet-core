import { canSeek, clampPosition, nextRepeat } from './presentation';
import { playerControls, type PlayerControlState } from './playerView';

export type PlayerCommandSink = (command: string, positionMs?: number, args?: Record<string, unknown>) => Promise<void>;

/** Inject the existing controller. No invoke, polling, optimistic state or queue policy. */
export function createPlayerCommands(read: () => PlayerControlState, send: PlayerCommandSink) {
  return {
    async togglePlayback() {
      const state = read();
      if (!playerControls(state).canTogglePlayback) return;
      if (state.playback!.state === 'playing') await send('pause');
      else if (state.playback!.state === 'paused') await send('resume');
      else await send('queue_play_entry', undefined, { entryId: state.queue!.currentEntry });
    },
    async previous() {
      if (playerControls(read()).canNavigate) await send('player_previous');
    },
    async next() {
      const state = read();
      if (playerControls(state).canNavigate) await send('player_next', undefined, { automaticRevision: state.queue!.automaticRevision });
    },
    async stop() {
      if (playerControls(read()).canStop) await send('stop');
    },
    async toggleShuffle() {
      const state = read();
      if (playerControls(state).canChangeMode) await send('player_set_shuffle', undefined, { enabled: !state.queue!.shuffle });
    },
    async cycleRepeat() {
      const state = read();
      if (playerControls(state).canChangeMode) await send('player_set_repeat', undefined, { mode: nextRepeat(state.queue!.repeat) });
    },
    async seek(positionMs: number, expectedSessionId: string) {
      const { playback, busy } = read();
      if (busy || !canSeek(playback) || playback!.sessionId !== expectedSessionId || !Number.isFinite(positionMs)) return;
      // Rust's existing FIFO session guard closes the race after this read.
      await send('seek', Math.round(clampPosition(positionMs, playback!.durationMs)), { expectedSessionId });
    },
  };
}
export type PlayerCommands = ReturnType<typeof createPlayerCommands>;
