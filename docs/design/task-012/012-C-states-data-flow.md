# Task 012-C states and data flow

```mermaid
flowchart TD
 Rust[Existing Rust Queue / Player] --> Poll[Single usePlayback owner: queue_status after completion + 200 ms]
 Poll --> Full[Private full status feed]
 Full --> Clock[PlaybackProgress leaf: bounded interpolation and seek preview]
 Full --> Diagnostics[PlaybackDiagnostics leaf]
 Poll --> Semantic[Stable core queue and playback semantics]
 Semantic --> Shell[AppShell / PersistentPlayer / Library current identity]
 Poll --> Adapter[App-owned Widget adapter]
 Sources[One useSources owner: overview + settled library revision] --> Adapter
 Sources --> Advanced[Sources and Advanced Library]
 CurrentTrack[Existing library_queue_track lookup] --> Adapter
 Detail[Existing library_get_track: matching ID/path/revision] --> Adapter
 Adapter --> Metadata[metadata store]
 Adapter --> Position[position store]
 Adapter --> Queue[queue store]
 Adapter --> Stats[stats cache / coalesced reads]
 Metadata --> Codec[CodecInfo]
 Stats --> LibraryStats[LibraryStats]
 Preferences[Version 1 localStorage preferences] --> Host[Slot and capability checked Host]
 Host --> Codec
 Host --> LibraryStats
```

AppShell owns navigation and right-panel visibility. WidgetProvider owns layout/selection/tab preferences, all pure UI state. App owns projections and existing hooks. No frontend audio state machine was added. QueuePanel still calls the original serialized controller and stays independent of widget registry/enable state. The former QueueDrawer file is retained for provenance but is not mounted.

The core queue excludes the embedded clock when comparing snapshots. Only state/session/source/output/duration/seek/finished/error changes update the core playback projection; full diagnostics and progress subscribe separately. LibraryBrowser is memoized on the actual fields it consumes (view, revision, current track, busy, stable control callback). Widget metadata excludes clock values and paths. Domain snapshots are updated together before notifying listeners; consumers needing multiple domains must still check session/entry identity.

| Transition | UI / side-effect result | Audio/Queue result |
|---|---|---|
| Default startup | Both built-ins disabled | Existing core starts normally |
| Enable supported widget | Mount only when its slot is visible; capabilities restricted | No transport command |
| Queue → Widgets | Only selected enabled right widget mounts | Queue state retained |
| Widgets → Queue / Close | Right Widget unmount, local cleanup | Core polling continues |
| Disable / switch / slot move | Old instance destroyed | No stop/clear/reset |
| Widget throws in render | Host fallback with Retry; controls remain | Core unaffected |
| Async read fails | Generic explicit Result / retryable error | Core unaffected |
| Pause / seek | Metadata state changes; clock freezes/reanchors | Rust owns actual operation |
| Track/session changes | Old current-track details discarded; source from accepted status | Rust session authoritative |
| Library revision advances | Matching detail invalidated; subscribed stats refreshed | No scan/query added in audio path |
| Future preferences | Defaults disabled, original string preserved; session-only changes | Core unaffected |

Slots `nowPlaying.side` and `nowPlaying.bottom` and write capabilities remain type-reserved only. No 012-D/E/F/G/H redesign, Technical Drawer, Companion or Night Mode implementation is included.
