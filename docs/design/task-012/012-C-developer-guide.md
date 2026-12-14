# Task 012-C Widget developer guide

2026-10-19 · Runtime API v1 / Theme API 1.0 / Preferences v1

## Add one trusted widget

Create a function/class component and a typed static definition. Import the definition in `src/widgets/builtins/index.ts` and add it to `builtinWidgets`. No AppShell edits, runtime registration side effects, new polling owners or downloaded JavaScript are needed. Both built-ins are disabled by default.

```tsx
import { useSyncExternalStore } from 'react';
import type { WidgetDefinition, WidgetProps } from '../types';
function QueueCount({ context }: WidgetProps<'queue.read'>) {
  const store = context.api['queue.read'];
  const resource = useSyncExternalStore(store.subscribe, store.getSnapshot);
  return <p>{resource.data ? `${resource.data.entries.length} queued` : 'Waiting for queue…'}</p>;
}
export const queueCount: WidgetDefinition<'queue.read'> = {
  id: 'example.queue-count', apiVersion: 1,
  name: 'Queue Count', description: 'Number of queued entries.',
  supportedSlots: ['sidebar.bottom', 'right.panel'], defaultSlot: 'right.panel',
  defaultEnabled: false, capabilities: ['queue.read'], Component: QueueCount,
};
```

The test-only `test.lifecycle` component in `scripts/task012_c_runtime_tests.tsx` exercises registration, StrictMode, slot rejection, switching, disable, persistence, render failure and retry without modifying AppShell. It is not included in the production registry.

## API and ownership

`src/widgets/types.ts` implements the accepted 012-A contract. `player.read` exposes metadata and position stores; `queue.read` exposes a sanitized queue; `library.read` exposes the existing 011-F stats DTO and a coalesced refresh method. Read snapshots are stable until semantic changes, copied and deeply frozen. The stores cannot invoke playback commands. SDK errors are mapped to generic, path-free messages.

Do not import Tauri, raw invoke, filesystem APIs, the full playback controller or private stores into a widget. Do not poll. No `player.control` or `queue.modify` implementation exists in v1. Capability declarations are compile-time/review conventions, not a hostile-code sandbox. Function/class components are supported; object wrappers such as `memo(...)` as registry Components remain outside v1. A function may render an internally memoized component.

Codec uses actual PlaybackStatus.source and a separately labeled PlaybackStatus.output. Source bit depth is available only from ready `library_get_track` metadata with matching track ID, path and library revision. External unindexed sources display unknown bit depth; no f32 inference, reprobe or filesystem access. Direct-file entries may resolve via the existing `library_queue_track` adapter.

Stats is keyed by observed library revision, coalesces consumers and caches successful reads. Mount requests share that read; a mounted consumer refreshes when the existing source owner reports a settled revision. Stale replies cause at most one reread, followed by a retryable error. Busy IPC uses the pre-existing bounded `retryRead` policy. Abort cancels one consumer's interest, not another consumer or the underlying Tauri Promise. No stats timer is created. A result can populate the shared cache after an individual widget unmounts; that removed listener is never notified.

## Lifecycle and visual boundary

The sidebar has capacity one and a 160 px maximum host height. Right panel has capacity one visible widget. Closing Utility Panel, selecting Queue, disabling, changing selection or changing slot unmounts the affected right widget. Sidebar widgets are independent of the right panel. All timers/listeners/RAF/async local work must be cleaned up in effects; use AbortController and/or an active-generation guard. Audio subscriptions remain app-owned.

Host supplies `.qc-widget`, heading, Disable action, Suspense loading, empty fallback and per-instance render Error Boundary. Retry explicitly remounts. The boundary handles render/lifecycle errors, not event callbacks, Promise rejections, every async exception, infinite loops or malicious imports. Catch async failures and display Result/error states yourself.

Use only the public `--qc-widget-*` theme properties inside widget styles, scoped beneath a component class or `.widget-host`. Never style html/body/:root or generic global controls; never portal/fix an element over the player. Host clips paint and contains layout, but neither CSS nor React is a security boundary. Do not add a background service that must survive unmount.

## Preferences

Key: `quiet-core.widget-layout.v1` in WebView localStorage. Schema: [widget-config-v1.schema.json](widget-config-v1.schema.json). It stores IDs, enabled, active slot, integer order, selected ID and tab; no music, source path, code or database writes. Changing a sidebar slot to an enabled widget explicitly disables the previous occupant. On malformed imported data, the earliest order/ID wins capacity conflicts.

`normalizeWidgetPreferences` rejects unknown IDs, reserved slots, duplicate records and malformed entries, falling back per entry to disabled defaults. Malformed whole JSON uses disabled defaults. Unsupported version or shape is preserved verbatim in storage and never automatically overwritten; session changes are allowed with a visible notice. There is no invented v0 migration because no earlier runtime schema shipped. Future migration requires an explicit converter. Storage access/quota errors keep session configuration functional and visible as unsaved. Writes happen only on user preference actions, never render/initial load.

## Verification

- `npm run check`, `npm test`, `npm run lint`, `npm run build`.
- `npm run lint` is focused architectural lint, not ESLint or a general style formatter.
- `node --test docs/design/task-012/contracts/registry.test.mjs` and `npx --no-install tsc -p docs/design/task-012/contracts/tsconfig.json` retain the accepted design checks.
- Native fixture: run `node scripts/task012_c_dev.mjs`, then `cargo run --locked --offline --example task012_c_ui -- /private/tmp/<new-empty-fixture-directory>`. Use the existing isolated Rust environment from the project launcher. This creates a new temporary library and muted generated WAVs, never opens production library.db. Port 1421 is fixture-only. The fixture server resets only its localhost-origin widget preference key on load and injects render counters into the actual SongTable/CodecInfo source; neither modification enters production builds.
