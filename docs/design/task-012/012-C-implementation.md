# Task 012-C — App Shell Refinement & Widget Runtime v0.1

Implemented 2026-10-16–2026-10-19 in the existing Quiet Core checkout. This is production frontend code, not a new scaffold. The accepted 012-A contracts and 012-B public theme tokens remain the design basis.

## What changed

- `src/App.tsx` remains the app owner of native projections. `src/shell/AppShell.tsx` owns navigation/panel visibility and retains Sidebar, Library, Sources, Advanced and PersistentPlayer.
- `src/shell/UtilityPanel.tsx` reuses QueuePanel as the core Queue tab and adds Widgets management. Its narrow layout uses the first grid row with an explicit end line, so it cannot extend into the Player row. Tab arrows/Home/End, Escape, close and focus return are implemented.
- `src/widgets/registry.ts`, `types.ts` and `builtins/index.ts` implement immutable, validated static registration. Invalid definitions fail the Widget layer closed and report in Advanced, without preventing core startup.
- `src/widgets/adapter.ts` and `store.ts` publish bounded, path-free, deeply frozen read snapshots. Player metadata, position and queue are separate. Stats coalesce by library revision with consumer cancellation and bounded stale-result handling.
- `src/widgets/WidgetHost.tsx` supplies slot checks, capacity, controlled capability props, Suspense/empty/error fallback, disable and retry. `WidgetRuntime.tsx` supplies preferences and management without a new settings framework.
- `core.codec-info` and `core.library-stats` are real built-ins, both disabled by default. A test-only static widget verifies registration without AppShell edits.
- `src/playback/PlaybackProgress.tsx` owns clock interpolation and seek preview. `PlaybackDiagnostics.tsx` reads the full status at a leaf. Core/Songs consumers no longer receive position-frame state updates.
- The legacy Advanced Library panel shares the existing `useSources` overview instead of creating another polling owner. Existing file picker/drop, Queue commands, Library queries, playback commands and VolumeControls remain in use.

No production Rust, AudioEngine, CPAL callback, SQLite schema, queue business logic, dependency versions or package lock changes. One new Rust **test example** reuses the existing isolated native fixture; it does not enter the production command handler.

## Navigation

Open the bottom-right Queue button, select **Widgets**, and enable a widget. Choose Sidebar or Right panel from its location selector; the right panel shows one selected enabled widget at a time. Moving an enabled widget into the sidebar replaces its previous occupant. Disable destroys the UI. Closing the right panel preserves selection and stops its widget UI; the sidebar widget remains independent.

## Security and lifecycle

Only trusted, statically imported React source is supported. There is no runtime JS loader, plugin download, eval, write capability or persistent widget service. `player.control` and `queue.modify` are reserved names only. Capabilities and CSS containment are development contracts, **not a real security sandbox**. The Error Boundary isolates React render/lifecycle failures; widget authors must handle their own async/event errors. Widgets cannot own or reset native playback through the SDK.

## Documentation and evidence

- [Developer guide](012-C-developer-guide.md)
- [Preferences JSON schema](widget-config-v1.schema.json)
- [States and data flow](012-C-states-data-flow.md)
