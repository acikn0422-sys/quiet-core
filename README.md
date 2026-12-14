# Quiet Core

Quiet Core is a local music player built with Tauri, Rust, React and TypeScript.
Browse an indexed library, play a track from its cover, or use the row controls
to play it next or append it to the queue. On macOS, drag Quiet Island by its
title to move it within the current session.

**Task 013-A — Output negotiation, streaming resampling and mono/stereo adaptation**

File playback now negotiates CPAL-reported capabilities and converts PCM on the decoder worker when required.
Source-frame media positions and output-frame device timing remain distinct; the audio callback stays realtime-safe.
The historical exact-rate-only / no-resampling statements below are superseded by Task 013-A.

See the [persistent player design](docs/design/task-012/012-E-persistent-player.md)
for the three-column footer, session-bound seek and keyboard controls.
Local validation reports, hardware logs, private media and build outputs are excluded.
The following Task 010 and earlier sections are historical implementation notes.

Task 010 baseline: **Playback Queue & Playback Navigation**.
The Rust coordinator owns a temporary queue and the existing Player. Open Files
and native multi-file Drop replace and play; Add to Queue appends without interruption.
Next/Previous, actual playback history, stable entry IDs, Shuffle and Repeat
Off/One/All are implemented. Automatic EOF advancement runs on a Rust worker,
independent of React polling. Stop retains the queue; removing the current entry
or Clear Queue stops playback. The queue is not persisted across app restarts.

Earlier sections below document historical increments; Task 010 supersedes their
single-file import and future-queue statements.

Task 001 established Tauri 2 + React + TypeScript + Rust and the CORE IPC round trip. Task 002 added CPAL output discovery. Task 003 adds the project's first sound: a persistent default-device output stream rendering a 440 Hz sine at amplitude 0.1 (−20 dBFS peak, approximately −23 dBFS RMS).

Task 004 adds Symphonia 0.6.1 file probing, standardized metadata and silent,
streaming PCM diagnostics. The existing CORE, device discovery and AUDIO TEST
remain available. File decoding is independent of CPAL; it does not create or
start an output stream.

## Run

Prerequisites: a Vite-supported Node.js version, npm, Rust stable, and the Tauri prerequisites for the target OS. From the project directory, run

```sh
npm ci
npm run tauri dev
```

On macOS, `Open Quiet Core.command` can start the development app after installation.
It also supports an optional local Rust toolchain in `.toolchain.local/` or
`QUIET_CORE_TOOLCHAIN_DIR`. Running `npm run dev` alone starts the browser frontend.
Native audio and CORE commands require the desktop app.

In AUDIO TEST, Start Test Tone selects the system default output at that moment and shows the configuration actually used. Stop pauses and releases the stream. To test a different default, stop, change the system output, and start again. Refresh Devices updates discovery but does not reroute a running stream. Playing is displayed only after at least one data callback has rendered frames.

## Decode a local file

Run `python3 scripts/make_decode_fixture.py` to create an original two-second
stereo WAV under gitignored `fixtures/local/`. In the native app, scroll to
DECODE TEST, paste the absolute path and click Run Decode Test. Existing local
FLAC/MP3/WAV/etc. paths also work; no file picker, copying or library scan is
needed. Stop the independent AUDIO TEST tone before checking silence.

The panel reports file/codec, source rate/channels/bit depth, metadata/duration,
embedded artwork presence/count, decoded frames/samples/duration, finite peak,
NaN/Inf, skipped packets, optional integrity verification and clear status/errors.
Unknown source precision stays unknown (MP3, for example), rather than being
reported as 32-bit just because output PCM is f32.

For a silent command-line smoke test using the same backend:

```sh
cargo run --locked --manifest-path src-tauri/Cargo.toml --example decode_test -- "$PWD/fixtures/local/generated-stereo.wav"
```

See [fixtures/README.md](fixtures/README.md) for fixture generation and additional
formats. Local audio and embedded artwork files are excluded from Git and are
not bundled with the app.

## Structure

```text
quiet-core/
├── src/
│   ├── App.tsx                  # existing CORE panel and AUDIO composition
│   ├── AudioPanel.tsx           # discovery, Refresh, AUDIO TEST composition
│   ├── AudioTestPanel.tsx       # Start / Stop, configuration and error status
│   ├── DecodeTestPanel.tsx      # absolute path -> metadata and silent PCM statistics
│   ├── App.css
│   └── main.tsx
├── src-tauri/
│   ├── src/
│   │   ├── main.rs
│   │   ├── lib.rs               # managed Arc<AudioOutputState>; IPC registration
│   │   ├── audio/
│   │   │   ├── mod.rs
│   │   │   ├── devices.rs       # existing Task 002 discovery
│   │   │   ├── output.rs        # default device, stream lifecycle and errors
│   │   │   ├── test_tone.rs     # 440 Hz generator, phase and PCM conversion
│   │   │   └── decoder/
│   │   │       ├── mod.rs       # StreamingDecoder + full-drain diagnostics
│   │   │       ├── symphonia.rs # probe, track, metadata, packet -> f32
│   │   │       └── tests.rs     # generated WAV and failure regressions
│   │   ├── commands/
│   │   │   ├── mod.rs
│   │   │   ├── system.rs
│   │   │   ├── audio.rs         # discovery / start / stop / status workers
│   │   │   └── media.rs         # decode_test worker and single-test permit
│   │   └── models/
│   │       ├── mod.rs
│   │       ├── audio.rs         # owned camelCase IPC DTOs
│   │       └── media.rs         # owned file/tags/statistics, backend-only PCM
│   ├── examples/decode_test.rs  # silent JSON CLI
│   ├── Cargo.toml               # CPAL 0.18.2 + Symphonia 0.6.1 (all)
│   ├── Cargo.lock
│   └── tauri.conf.json
├── fixtures/README.md          # fixtures/local/ is gitignored
├── scripts/make_decode_fixture.py
└── README.md
```

## Decoder and IPC contract

`SymphoniaDecoder::open(&Path)` opens a regular file using MediaSourceStream and
Probe. An extension is only a hint. The default audio track is selected with
`TrackType::Audio`, rather than assuming the first track is audio. Probe metadata
(including leading/trailing ID3 in 0.6) and format metadata revisions are drained;
selected-track tags override media tags. The standardized title/artist/album,
track/disc/year/genre fields are copied into owned models. Distinct embedded
images are counted using in-memory fingerprints; their bytes are neither cached
to disk nor sent through IPC.

The backend-only `StreamingDecoder` trait exposes `info`, `diagnostics` and
`next_chunk() -> Result<Option<DecodedChunk>, DecodeError>`. A chunk owns only one
packet's interleaved f32 samples, with its own frame count, rate and channels.
Symphonia's conversion handles planar and integer/float formats. The full test
drops each chunk after accumulating counts, finite peak and non-finite counts.
It does not retain a whole-song PCM array. DecodedChunk deliberately has no
Serialize implementation. No PCM or artwork bytes appear in DecodeTestResult.

`decode_test({ path: string })` runs file IO/decoding in a blocking worker, keeping
the UI responsive. The path must be absolute. A backend permit rejects overlapping
tests and is released on completion/error; the React button also guards duplicate
clicks. The command returns camelCase `DecodeTestResult` or `{code, message}`.

Status is `completed` or `completedWithWarnings`. Recoverable decoder DecodeError
and IoError packets are discarded according to Symphonia semantics, counted and
reported (up to eight retained warnings). Demuxer errors, explicit UnexpectedEof,
unsupported formats/codecs, missing files/tracks, and failed verification return
readable errors without panic. Only `Ok(None)` from the 0.6 demuxer is normal EOF.
Exact known WAV/AIFF/FLAC lengths also detect early EOF; MP3 frame counts can be
bitrate estimates and discrepancies produce a warning rather than a false fatal
error. The test does not prove integrity for a format without a verification
result. Chained streams requiring ResetRequired are rejected explicitly in this
single-track task. Codec verification (for example FLAC MD5) is enabled.

When declared duration is unavailable, the test reports the sum of chunk frame
counts divided by each chunk's rate as a decoded-duration fallback. Rate/channel
changes are reported. Peak excludes NaN/Inf so JSON remains valid; those values
are counted separately and produce warnings. No clipping or resampling is done.

## Existing audio IPC

Existing `core_status`, `core_info` and `audio_output_devices` commands are retained. Discovery returns stable CPAL IDs, host, names, default identity, nullable channels/rate/format, and per-device warnings.

`start_test_tone()`, `stop_test_tone()` and `test_tone_status()` return:

```ts
type TestToneStatus = {
  playing: boolean;
  output: {
    deviceId: string;
    deviceName: string;
    sampleRate: number; // Hz
    channels: number;
    sampleFormat: string;
  } | null;
  frequencyHz: number; // 440
  amplitude: number; // 0.1
  renderedFrames: number;
  error: string | null;
};
```

`output` records the most recent stream configuration, including after Stop. The stopped UI displays the refreshed system-default snapshot. `renderedFrames` counts callback frames while active and is zero when stopped. The UI uses it to distinguish Starting from Playing and does not display internal counters.

All device queries, build/play, pause/drop, status collection and logging run on blocking workers, away from Tauri's main UI thread. Tauri owns an `Arc<AudioOutputState>` whose mutex protects commands and an `Option<ActiveTone>` containing the CPAL stream. Command return cannot release a running stream. Repeated backend Start replaces the previous stream, preventing stacked tones; the UI disables Start while playing or an action is pending. Stop is safe before Start and when called repeatedly.

## Audio and failure behavior

The stream uses fresh `default_host()` / `default_output_device()` / `default_output_config()` results, builds the selected typed stream, and explicitly calls `play()`. Samples are `sin(phase) * 0.1`, with `phase += 2π * 440 / sample_rate` once per frame, copied to every output channel. Phase wraps and survives callback boundaries. Incomplete frames are filled with the format's silence value.

Twelve PCM formats are implemented: F32/F64, signed I8/I16/I24/I32/I64, and unsigned U8/U16/U24/U32/U64. CPAL `FromSample<f64>` performs conversion, including unsigned midpoint silence. DSD and unknown formats return explicit errors. Zero channels and sample rates at/below the 440 Hz Nyquist limit are rejected.

The data callback performs only rendering, sample conversion, silence filling and atomic accounting. It has no allocation, file IO, IPC, logging, mutex access, or waits. The error callback hands the first CPAL error to a preallocated bounded channel with `try_send`, then sets an atomic failure flag. Later data callbacks fill silence. The UI polls status every 500 ms while running; the worker formats and logs one readable error, drops the failed stream, and returns Stopped with an error. Start can then retry using the latest default output. Polls do not overlap, and outdated poll responses are ignored during Start/Stop.

No-default, metadata/config, stream-build and play errors reject Start with context and leave no stream running. Stop always drops the stream even if pause fails, and displays/logs that failure. No audio-runtime production path uses unwrap/expect or panic. Device removal is handled through CPAL error results and the error callback; physical removal during playback has not been induced in this session.

## Checks

```sh
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo check --locked --offline --manifest-path src-tauri/Cargo.toml
cargo build --locked --offline --manifest-path src-tauri/Cargo.toml
cargo clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run tauri build -- --bundles app
npm run tauri dev -- --no-watch
```

The default suite includes decoder regression tests and two ignored hardware tests. To explicitly query devices or play two short real tones:

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml real_output_devices_smoke -- --ignored --nocapture
cargo test --locked --manifest-path src-tauri/Cargo.toml real_test_tone_smoke -- --ignored --nocapture
```

The tone smoke test asserts callback progress after Start returns and two Start/Stop cycles. Run it from a normal local terminal with audio-service access.

## Task 005

Consume the streaming decoder on a dedicated decoder thread, feed a bounded ring
buffer, and have the existing CPAL output callback read PCM from it. This joins
file -> PCM and PCM -> speaker. Define end-of-stream, underrun, stop, sample-rate
and channel conversion behavior before implementing full playback.

Task 004 does not add a ring buffer, playback of decoded files, SQLite, library
scan, Night Mode, artwork cache or a full player state.

Symphonia references: [0.6.1](https://docs.rs/symphonia/0.6.1/symphonia/),
[FormatReader EOF/reset contract](https://docs.rs/symphonia-core/0.6.1/symphonia_core/formats/trait.FormatReader.html),
[AudioDecoder packet-error contract](https://docs.rs/symphonia-core/0.6.1/symphonia_core/codecs/audio/trait.AudioDecoder.html).

API references: [CPAL 0.18.2](https://docs.rs/cpal/0.18.2/cpal/), [DeviceTrait](https://docs.rs/cpal/0.18.2/cpal/traits/trait.DeviceTrait.html), [StreamTrait](https://docs.rs/cpal/0.18.2/cpal/traits/trait.StreamTrait.html), [SampleFormat](https://docs.rs/cpal/0.18.2/cpal/enum.SampleFormat.html).


## Task 005: continuous local-file playback

FILE PLAYBACK TEST shares the absolute path input with DECODE TEST. Play File
replaces the previous file session and stops the Task 003 tone; Start Test Tone
stops file playback. Stop File cancels the producer, drops output and joins the
decoder. No file picker, pause, seek, queue, volume, resampler or library is added.

The pipeline is `SymphoniaDecoder -> dedicated thread -> rtrb 0.4.0 SPSC<f32>
-> CPAL callback -> output device`. The buffer holds 500 ms of source PCM
(`ceil(rate * 0.5) * channels`; 48 kHz stereo = 48,000 samples / 192,000 bytes).
Startup prefills the buffer or reaches EOF, with a two-second timeout.
Supported output ranges must match the source rate AND channel count exactly;
F32 is preferred, and the existing 12 PCM output formats remain supported.
Unsupported configurations return "Resampling/channel mapping not implemented yet."

PCM publications contain complete interleaved frames. The callback only reads,
converts, writes silence on underflow and updates atomics. Underruns count
callbacks that lack frames before EOF; missingFrames counts those missing
frames. Normal silence after draining EOF is excluded. playedFrames counts
consumed source frames, not silent output or an audible position clock.
EOF is published after all PCM commits; Finished means the ring is drained.
The CPAL stream remains alive and silent until Stop or the next Play. React
queries playback_status sequentially at about 3 Hz. Device errors use only
atomic flags; nonfatal CPAL xrun/scheduling notices are counted or surfaced as warnings,
while invalidated/disconnected streams are stopped; the next status/control command releases the session off the
audio thread and presents a readable error.

Audio responsibilities:

- `audio/decoder/`: unchanged independent streaming decoder and silent tests.
- `audio/buffer.rs`: fixed-capacity SPSC, cancellation-aware producer and realtime rendering.
- `audio/output.rs`: CPAL device/config selection and typed output-stream construction.
- `audio/playback.rs`: persistent Player / PlaybackSession, prefill, EOF and cleanup.
- `audio/test_tone.rs`: retained oscillator and moved Task 003 tone lifecycle state.
- `models/playback.rs`, `commands/audio.rs`: owned diagnostics and worker commands.
- `src/FilePlaybackPanel.tsx`: file playback diagnostics; no PCM crosses IPC.

Explicitly audible CLI smoke check with the same Player as native commands:

```sh
cargo run --locked --manifest-path src-tauri/Cargo.toml --example playback_test -- /absolute/audio.flac --repeat 2
cargo run --locked --manifest-path src-tauri/Cargo.toml --example playback_test -- /absolute/audio.wav --stop-after-ms 500 --repeat 3
```

Use an existing local file in place or ignored `fixtures/local/`; do not commit
copyrighted audio.
Next: Task 006 formal Stopped/Loading/Playing/Paused and play/pause/resume/stop;
seek remains deferred.


## Task 006: Player Engine control (historical increment)

PLAYER ENGINE uses Rust `PlaybackState` as its only lifecycle source:
`Stopped -> Loading -> Playing <-> Paused -> Stopped`.
`player_play(path)`, `player_pause()`, `player_resume()`, `player_stop()` and
`player_status()` replace the diagnostic API in React. Old command names remain
aliases. Invalid Pause/Resume return readable PlayerError messages; Stop is
idempotent. A new Play cancels/joins the previous session and starts the new file.

`models/playback.rs` defines the serializable enum/status DTO.
`audio/player_state.rs` owns type-safe atomic transition rules.
`audio/playback.rs` owns Player, its mutex-protected control data, current path,
last error, loading generation and optional PlaybackSession. Loading registers
its state under the lock, then builds outside it; Stop can cancel while status
remains queryable. Each generation has separate atomics, so an obsolete build
cannot publish into a newer session. Cancellation is cooperative between file,
device, buffer and stream stages; it cannot interrupt an OS-blocked file read.

Logical pause leaves CPAL running. Its callback fills silence and never pops
PCM unless state is Playing, checking again at each complete frame. A small
atomic callback acknowledgement lets Pause return after final in-flight frame
statistics are published. The decoder eventually waits on the full 500 ms ring,
checking Stop every 1 ms. Resume changes only Paused -> Playing, preserving the
same decoder, ring, stream and next PCM frame. Stop sets cancellation, drops the
stream and joins the producer on the control plane. No CPAL hardware pause is
required. Callback code has no locks, allocations, file IO, IPC or logging.

EOF drains all buffered PCM and atomically publishes finished + Stopped. The next
status or control operation releases the session off the realtime thread. Device
and decoder failures publish terminal signals; control formats lastError and
cleans up. Nonfatal xruns/scheduling warnings retain Task 005 behavior.

Status contains state, currentFile, lastError, source/output, EOF/finished and
existing scalar diagnostics. The old status/error fields are compatibility
projections. currentFile and final diagnostics remain visible after stopping;
Play clears them for a new source. playedFrames counts consumed PCM frames,
excluding silence; it is deliberately not a position/progress clock.

React derives Play / Loading+Stop / Pause+Stop / Resume+Stop from backend state.
It polls during Loading, permits cancellation of an outstanding Play, and ignores
obsolete command/poll responses. Local pending state describes requests only.

No seek, positionMs, volume, queue, resampler/channel mapping, library, file picker,
album art, Night Mode or full player UI is included.
Next: Task 007 played-position
clock + seek, separating decoded, buffered and played positions before UI polish.


## Task 007: authoritative position clock + seek

The existing Player Engine now exposes `player_seek({ positionMs })` alongside
`player_status`. Rust owns state and position. Signed milliseconds clamp to
`[0, duration]`; Stopped/Loading reject seek, and an unknown duration rejects seek
until resolved. Seek acceptance is asynchronous: `seeking` and generation fields
show progress; the latest accepted generation wins. Poll until requested/ready
match to observe completion. Playing and Paused remain the same lifecycle state.

- `audio/clock.rs`: integer media-frame clock, duration/rate, seek base,
  submissions since seek, decoded/buffered frontiers and atomic timestamp history.
- `audio/buffer.rs`: frame-aligned SPSC publication, RT silence gate, consumer-only
  flush acknowledgement, PCM submission accounting and predicted DAC EOF drain.
- `audio/playback.rs`: decoder owner thread from open through Stop, formal Seek/Stop
  control channel, newest-generation handshake, cleanup and authoritative status.
- `audio/decoder/symphonia.rs`: Accurate timestamp seek, codec reset, MPEG preroll,
  packet PTS-to-frame conversion and decode/discard to requested frame.
- `models/{media,playback}.rs`, `commands/audio.rs`, `lib.rs`: scalar diagnostics
  and registered command; no decoder/PCM/stream handles cross IPC.
- `src/FilePlaybackPanel.tsx`: 200 ms backend polling, display interpolation and
  a functional progress slider with commit-only seek.

`renderedFrames` replaces ambiguous `playedFrames`: total successful PCM
submissions across seeks. `renderedFrontierFrame` is the media frontier for the
current seek base. `decodedFrontierFrame` can be beyond the buffer; the buffer
frontier counts complete PCM commits. Underrun/pause/seek silence advances none
of these media counters. Discontinuous decoded PCM stops with a readable error
rather than creating an inaccurate clock.

On audited macOS CoreAudio, CPAL 0.18.2 callback `playback` timestamps map PCM
intervals to the same stream clock queried through `stream.now()`. A preallocated
256-entry atomic history represents separate contiguous PCM runs, so silence
gaps cannot be extrapolated as song time. Atomic sequence validation prevents
mixed tuple reads; there is no RT reader retry loop or mutex. Clock queries
clamp to the rendered frontier and duration, and are monotonic within a seek.
Zero, backward, implausible or stale timestamps and unaudited hosts use explicit
`renderedFallback` with null output latency. CPAL time is a prediction, not a DAC
measurement; Bluetooth/downstream hardware may add latency CPAL cannot measure.

Pause gates consumption, acknowledges the last in-flight callback, then freezes
the current audible estimate. Resume invalidates pre-pause anchors and keeps the
same decoder, ring and stream. The frozen position holds until resumed PCM's
playback timestamp; it then joins the actual submitted media timeline. PCM already
submitted to the OS cannot be recalled by logical pause/seek: a short device tail
may remain audible, and resume may reconcile that small submitted/audible gap.
No paused wall-clock interval is added, and no buffered PCM is skipped on resume.

Seek protocol: request generation + in-flight callback acknowledgement -> producer quiesces -> callback discards all
old readable PCM in one chunk commit -> flush acknowledgement -> decoder Accurate
seek + reset + decode/discard -> reset media clock -> fill 500 ms (or reach EOF)
-> ready generation -> consume only when state is Playing. Paused seek completes
with its new frozen position and a prefilled buffer, while output remains silent.
An interrupted prefill checks the new generation every 1 ms. Superseded results
cannot unlock newer output. Stop cancels waiting handshakes; a missing callback
flush acknowledgement times out after two seconds and stops safely. Actual OS
file IO or a demuxer seek is not interruptible; Stop/cleanup may still await an
OS-blocked operation, as in Task 006.

MPEG seeks add 4,608 frames of preroll before Accurate seek to rebuild reservoir
and synthesis state, then discard full frames and trim the first retained chunk.
`lastSeek` reports requested/actual/landed/discarded frames. Whole-file checksum
verification is unavailable after a partial seek; a normal linear decode still
verifies it. Source metadata supplies initial duration; EOF resolves estimates
or unknown duration to the actual decoded PCM frontier. Seeking exactly to a
known end demuxes one frame earlier and discards forward to the end.

The frontend renders from the newest backend sample plus `performance.now()` /
`requestAnimationFrame`, capped at 250 ms of local extrapolation. Each next
backend response corrects the display; Paused, Stopped and seeking never
interpolate. Slider movement changes only local preview; pointer release,
keyboard commit or blur sends one seek, with duplicate commits suppressed.

No volume, queue, resampler/channel mapping, library, file picker, artwork,
Night Mode or full player UI was added.

Next: Task 008 Volume/Gain Stage: dB curve, mute and smooth gain ramp;
EQ and ReplayGain remain excluded.


## Task 008 — Volume & Gain Stage

FILE PLAYBACK / PLAYER ENGINE now includes a 0–100% Volume slider, independent
Mute/Unmute, backend-confirmed percentage and target amplitude/dB. Rust owns the
settings for the entire Player lifetime; Stop, new files, seek and session
rebuilds retain them. Restarting the application resets to 100% and unmuted.
Dragging volume also clears explicit mute. Mute continues consuming source PCM
and advancing PlaybackClock; Pause keeps its existing PCM/clock gate.

UI volume maps to amplitude `volume²`: 100% = 1 / 0 dB, 50% = 0.25 /
−12.0412 dB, 0% = 0 / −∞ dB. No positive gain, system-volume changes, EQ,
ReplayGain, limiter, compressor, crossfade or settings persistence is added.

`audio/gain.rs` provides pure mapping/ramp math, `VolumeSettings` and `SharedGain`.
PlayerControl serializes settings updates with its existing control-plane mutex;
the output callback never accesses that mutex. Its only shared gain input is a
cloned `Arc<AtomicU32>` storing f32 bits with Relaxed ordering. This independent
scalar does not synchronize other data. Each stream owns one local `GainSmoother`.
The linear amplitude ramp lasts the nearest integer number of frames to 10 ms
(441 / 480 / 960 at 44.1 / 48 / 96 kHz), reaches its target exactly on the final
frame, and restarts from its current gain when the target changes mid-ramp.
A new stream starts at the current target; seek does not reset gain or add a fade.
Paused/seek-gated callbacks keep the ramp frozen; changes take a full ramp on the
next Playing frame. Underrun silence advances ramp time without media time.

The ring stays raw f32. The consumer reserves/commits complete frames and applies
one gain to all channels before format conversion. Partial frames remain queued
until complete; callback remainders are silence. Nonfinite products become zero;
integer formats obey the converter's `−1 <= x < 1` contract (also for I24/U24).
Float PCM remains finite and unclipped. This is format safety, not a limiter.
EOF, missing-frame and rendered-frame accounting retain Task 007 semantics.
Test tone has its original, independent amplitude and conversion path.

IPC commands: `player_set_volume(volume: f32)`, `player_set_muted(muted: bool)`,
`player_volume_status()`. Each returns camelCase `{volume, muted, effectiveGain,
gainDb, revision}`. These are **targets**, not instantaneous ramp telemetry.
JSON `gainDb: null` represents −∞ at zero effective gain. Invalid volume
(NaN, Infinity, <0 or >1) rejects without mutating either volume or mute.

`VolumeControls.tsx` polls backend volume at 200 ms without overlapping polls.
Only a temporary drag preview is local. `volumeWriter.ts` allows one in-flight
write, coalesces unsent targets and sends at most every 40 ms while dragging
(25 Hz); release/key-up/blur submits the final value immediately after any
in-flight command. Request generations suppress outdated acknowledgements;
backend revision guards status reads. Play/seek polling remains independent.

Additional validation: `node --test scripts/test_volume_writer.mjs` tests
throttling, coalescing, final commit, stale replies/errors, mute ordering and
unmount cleanup.

Task 009 now adds the native File Picker and single-file Drag & Drop described below,
while retaining player-owned volume and lifecycle behavior.


## Task 009 — Native File Picker + Drag & Drop

In PLAYER ENGINE, **Open File** opens the native single-file chooser and starts
playback after validation. Cancel leaves the existing session alone. Dropping one
local audio file anywhere on the native window uses the same `openLocalFile(path)`
entry as the chooser and original diagnostic path form. Folders and multi-file
imports are explicitly rejected; no copying or scanning occurs. The static overlay
shows drag enter/over and clears on leave/drop. Only `dialog:allow-open` was added
alongside the existing core capability; no frontend filesystem permissions.

The UI reserves one open across picker selection, play and authoritative status
refresh. Busy duplicate requests do not invoke playback. An asynchronous listener
that registers after unmount is immediately removed. Stop and unmount invalidate
late UI results; Rust independently guards concurrent opens and generation-safe
Loading/Stop completion.

Rust validates absolute/existing/access/regular-file paths, canonicalizes symlinks,
filters the extension, probes the real container/audio track/codec, decodes and
retains the first PCM packet, and selects an exact output configuration **before
releasing the existing track**. The prepared decoder/file handle moves into the
existing decoder thread without reopening or dropping its first packet. Invalid
preflight B leaves A Playing or Paused with its clock and gain settings intact.
Only then does the existing session replacement/cleanup/start flow run. Source
sample rate and channels still must match; no resampling or mapping is included.
Later corruption or output startup failures after the handoff cannot roll back A.

`player_play({path})` retains its existing PlaybackStatus success shape but now
rejects with `{code, message}`. The opener always refreshes `player_status()`;
there is no frontend playback truth. Stable error codes include `file_not_found`,
`not_a_file`, `permission_denied`, `unsupported_format`, `no_audio_track`,
`unsupported_codec`, `no_compatible_output`, `decode_failed`, `busy`, `cancelled`.
The original `start_file_playback` diagnostic alias keeps string-error compatibility.
Preflight rejection is returned to its caller, without replacing A's terminal status.
VolumeSettings/SharedGain and all Pause/Resume/Stop/Seek/clock controls stay in use.

Picker filters mirror Symphonia 0.6.1 features=["all"]: FLAC, MP1/MP2/MP3,
WAV/WAVE, M4A/MP4/AAC, OGG/OGA, AIFF/AIF, CAF and MKA/MKV. Probe, codec and
first PCM checks remain decisive. **Opus is not supported by this decoder build**;
`.opus` is excluded from the picker, and Opus inside OGG reports UnsupportedCodec.
Names with spaces, Chinese or Japanese are preserved exactly and canonicalized by
Rust. Native drag/drop is explicitly enabled in Tauri 2 configuration.

Validation: `node --test scripts/test_file_open.mjs scripts/test_volume_writer.mjs`.

Next boundary: **Task 010 Queue** should add an in-memory ordered list, current
index, Next/Previous and an explicit EOF advancement/error policy, reusing the
same Player and prepared-file transaction. Multiple selection/drop may populate
that queue then. Folder/library scanning, SQLite/persistence, artwork caching,
crossfade, resampling/channel mapping and a complete player UI remain later tasks.


## Task 010 — Queue controls and native acceptance

The Queue Panel retains the diagnostics layout. Double-click a row or use its
Play button; Play next schedules an existing entry, arrows move its display
position, and Remove targets its independent ID. Shuffle leaves display order
and current audio unchanged. Repeat One affects natural EOF only. Next at the
end stops under Off/One and starts a fresh round under All.

The authoritative `queue_status` snapshot includes queue revision, original and
playback orders, selected entry, history/cursor, playback/clock/session diagnostics,
warnings, and an automatic-transition revision for EOF/Next overlap suppression.
Legacy `player_play(path)` now replaces the queue with that one file.

Explicit hardware verification with the same coordinator and Player:

```sh
cargo run --manifest-path src-tauri/Cargo.toml --example task010_probe --locked --offline -- "$PWD/fixtures/local"
```

This opt-in probe plays locally generated WAV/FLAC/MP3 fixtures at 12% volume,
then mutes its remaining checks. It requires the three generated-stereo files
already present in the private fixture directory; it also checks >3s Previous
when the existing `task006-pause-48k.wav` fixture is available. Audio files remain
ignored and are never bundled. See `fixtures/README.md` for creating original
fixtures and encoding them with an installed encoder.


## Task 011 — Persistent Music Library

Use **Add Folder** in Music Library to index a local folder. Songs, Albums,
Artists, Search and Recently Added load from SQLite after restart. **Rescan**
uses file size/mtime to skip unchanged audio; progress and cancellation run in
the background. Double-click/Play uses the existing queue/player; Add appends.
Source folders and scan warnings are available below the list.

The index and hashed cover thumbnails live in the Tauri app-data `library/`
directory. Startup does not rescan music. Group lists currently cap at 200;
song pages contain 50 rows. No source files are copied into app-data.

- [Task 011 architecture, schema and limitations](TASK-011-DESIGN.md)

Run `bash scripts/validate_library.sh` for the private 500-file acceptance;
set `QUIET_CORE_NATIVE=1` for the additional muted real-output test. It requires
local FLAC/MP3 fixtures and cover art, which are excluded from this repository.
