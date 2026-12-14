# Task 012-E — Persistent Player Redesign v1.0

Implementation: 2026-10-24; delivery: 2026-10-25. Implemented in the established Quiet Core checkout. This is the same Rust-authoritative player and queue, presented through the accepted 012-C state adapters.

## E1: architecture audit and retained mechanisms

| Domain | Actual owner / retained implementation | 012-E action |
|---|---|---|
| Player / session | Rust `PlaybackCoordinator` + `Player`; `usePlayback` accepts `queue_status` | Retain command serialization, revision rejection, confirmation reads and authoritative state |
| Queue / entry identity | Rust queue with independent `QueueEntryId`, history and `automaticRevision` | No frontend navigation calculation; retain Previous / Next commands and Next automatic revision argument |
| Metadata | `useCurrentTrack`, existing `library_queue_track`, queue entry library summary | Retain entry/revision stale rejection; filename / Local file fallback for unindexed input |
| Artwork | Existing `Cover`, `library_cover`, restricted `convertFileSrc` asset URL | Key the player Cover URL owner by entry / artwork / revision so old artwork cannot accompany new identity |
| Playback clock | Private `ReadStore<PlaybackStatus>` feeding `PlaybackProgress`; bounded RAF interpolation | Keep high-frequency updates at the leaf; tag interpolation with session / seek generation; stop extrapolation after 250 ms |
| Seek | Existing `player_seek`, engine generation handshake and serialized controller | Temporary gesture preview, release-only commit, session/generation checks; optional atomic session guard at IPC/FIFO boundary |
| Volume / mute | Existing `VolumeControls`, `VolumeWriter`, 200 ms confirmation poll | Keep one in-flight / coalesced 25 Hz writer and immediate final commit; change presentation only |
| Shuffle / repeat | Rust queue status and original commands | Icon buttons, explicit On/Off and 1/All/Off labels, accessible pressed state |
| Utility Panel | AppShell visibility + Widget Runtime `activeTab` | Queue intent opens Queue, switches Widgets to Queue, closes active Queue; existing panel reused |
| Errors | Controller error + queue error + player error; Diagnostics | Keep readable global alert; include `PlaybackStatus.error` in low-frequency projection; provide Diagnostics action |
| Polling / lifecycle | One app-owned `usePlayback`, one volume owner, existing native-drop listener cleanup | No new production polling, event subscriptions, audio sessions or state management dependency |

Data flow:

```text
Rust Player / Queue
  -> existing usePlayback acceptance + Widget adapter
     -> stable semantic player / queue projection -> PersistentPlayer
     -> private position feed -> PlaybackProgress
     -> existing metadata lookup -> identity + artwork
```

`SeekPreview` stores only temporary user intent, never actual position or playing state. Utility visibility and active tab remain presentation state. No second player or queue is created.

## E2–E4: presentation and transport

The footer retains the accepted shell row heights (106 px; 110 px at the existing narrow breakpoint). A Grid with equal side columns keeps the center transport aligned to the window center. Artwork and text cannot enlarge the left column. The right column uses two quiet rows, retaining every control at the configured 720 px minimum width.

Title is primary, artist secondary, album optional/tertiary, and a small textual playback state is retained. Full Japanese strings remain in the DOM and title attributes while visually truncating. Missing source and playback errors have text, not just color. The Cover itself is not a button; Expanded Now Playing remains Task 012-F.

Play/Pause/Resume is the gold primary control. Previous and Next retain the same commands. Stop is an explicit icon button in the secondary group with an accessible name and tooltip. No menu hides it. Static local SVGs replace platform-dependent transport glyphs; they are decorative and hidden from accessibility APIs. There are no new animation loops, network assets or UI dependencies.

The player stylesheet is scoped to `.persistent-player` and loaded after the accepted Library stylesheet. It uses 012-B semantic colors, typography, focus and spacing tokens. No palette or global responsive redesign was introduced.

## E5: seek safety

The rail is 4 px visually, inside a 28 px range input hit area, with a visible thumb. Normal time displays minutes/seconds, with hours when needed and tabular numerals; unknown duration uses `—:—`. Diagnostics retain millisecond formatting.

1. Pointer or keyboard interaction captures the current session and seek generation.
2. Input changes only update a local preview. Position polling cannot replace that preview.
3. Release/key-up/blur consumes the target once; a following blur cannot double-submit.
4. Arrow keys preview 5 seconds, Page Up/Down 10 seconds, Home/End the bounds. Holding a key changes preview; release submits once. Escape/pointer cancellation discards the preview. Space is consumed by the range itself.
5. Busy, seeking, unknown/zero/nonfinite duration, stopped, loading or absent session disables seeking.
6. A changed session or seek generation invalidates the gesture. A pending preview is displayed only for its matching session; late acknowledgement clears only its own temporary request.
7. Existing controller serialization remains in force. Accepted errors trigger the existing authoritative refresh; obsolete seek errors are not attached to a replacement session. Genuine failures remain visible and link to Diagnostics.

### Narrow Rust change required by the audit

The old `player_seek(positionMs)` API had no target identity. Frontend checks alone cannot close the interval between the last 200 ms status read and an EOF/Next transition inside Rust. A scrub for A could otherwise seek B.

`player_seek` now accepts optional `expectedSessionId`. The new `SeekForSession` action checks the active session and engine status **inside the existing coordinator FIFO** before forwarding to the unchanged engine seek. Stale gestures are no-ops. Omitting the parameter retains the old command behavior. No SQLite schema, queue transition rule, decoder, CPAL callback, gain mapping, artwork cache or engine seek implementation changed.

Two Rust tests cover matching paused sessions and obsolete gestures after Next, Previous back to the same entry with a new session, Stop and EOF. The native suite also sends a stale session request after a real replacement.

## E6: secondary controls

Volume still uses separate `volume` and `muted` fields. Mute/unmute commands never overwrite the retained volume with zero. Existing square gain mapping and smoothing remain unchanged. The audited backend intentionally unmutes when a new volume is selected; that pre-existing behavior is retained rather than silently changed by this redesign. Confirmation polling cannot overwrite a newer slider preview. Percentage is available in slider value text/tooltips and becomes visible on hover/focus/editing. Volume errors remain expandable and readable.

Repeat Off / One / All has explicit Off / 1 / All text and mode-specific accessible names. Shuffle has On / Off text and `aria-pressed`. Both are driven by confirmed queue status. Queue count is available in its label/tooltip. Queue toggling neither unloads Rust state nor creates another drawer; Widget mounting remains controlled by the existing Utility Panel.

## E7: state / accessibility / performance

| State | Presentation / behavior |
|---|---|
| Stopped | Retained identity and queue; Play enabled when a current entry exists; seek disabled |
| Loading / applying | Main control busy/disabled; existing operation status; Stop remains reachable |
| Playing / paused | Pause / Resume icon and accessible name; explicit textual state |
| Scrubbing | Local preview, preview value text, no move-by-move IPC |
| Seeking | Target preview / Seeking text; input disabled until confirmation |
| Muted / unmuted | Distinct speaker icon, Mute/Unmute name, pressed state, retained percentage |
| Shuffle / repeat | Explicit text markers and backend-driven ARIA state |
| Missing source | Source-unavailable text and original readable action error |
| Artwork missing/error | Existing fixed-size fallback; changed identity remounts URL owner |
| Playback error | Visible global alert and Diagnostics action; footer state points to the message |
| Unavailable backend | Explicit unavailable state and disabled controls |

Native buttons and range inputs remain in normal tab order. Focus uses the existing token outline. No global Space listener was introduced. There is no continuous decorative motion, and reduced-motion settings remain respected.

High-frequency clock work is confined to `PlaybackProgress`. Equal clock samples reuse their snapshot, and stalled interpolation stops after its existing 250 ms bound. Metadata, AppShell, Songs and Codec are not subscribed to that RAF state. No Widget Registry, Library or artwork work was added to the position loop. Native instrumentation checks stable SongTable/Codec/AppShell render counts during playback and bounded queue polling with widgets mounted.

## Task 012-F boundary

F can consume the same semantic projection, current-track lookup and position feed. This increment does not add an expanded view, an inactive cover button, reserved widget slots, or another PlaybackSession. Technical Info Drawer, Night Mode, Companion, full motion and full-app responsive work remain separate tasks.
