# Local decode fixtures

`fixtures/local/` is ignored by Git. Do not commit commercial music, artwork,
or other files you do not have permission to redistribute. No audio is bundled
into the app. An audio fixture is optional: an existing absolute local path also
works in DECODE TEST.

Create a reproducible, copyright-free two-second stereo PCM WAV:

```sh
python3 scripts/make_decode_fixture.py
```

The generator creates `fixtures/local/generated-stereo.wav` with 48,000 Hz,
16-bit stereo, 96,000 frames, 192,000 samples, left 440 Hz at 0.1 peak and right
660 Hz at 0.05 peak. Expected decoded peak is approximately 0.1 and NaN/Inf = 0.
The samples are freshly synthesized, with no source recording or music.

To test a second format, encode that WAV to FLAC with a locally available tool.
With FFmpeg:

```sh
ffmpeg -i fixtures/local/generated-stereo.wav -c:a flac fixtures/local/generated-stereo.flac
ffmpeg -i fixtures/local/generated-stereo.wav -c:a libmp3lame fixtures/local/generated-stereo.mp3
```

Paste the **absolute** path into the native app's DECODE TEST. A full, silent CLI
test uses the same backend and reports only JSON metadata/statistics:

```sh
cargo run --locked --manifest-path src-tauri/Cargo.toml --example decode_test -- "$PWD/fixtures/local/generated-stereo.wav"
```

For other local files use `/absolute/path/to/audio.flac` (or WAV/MP3/etc.). Source
bit depth and declared duration may be unavailable for lossy formats. f32 is the
decoded PCM type, not a claim about the file's original bit depth. Stop AUDIO
TEST before verifying silence; it is an independent Task 003 tone control.

For Task 005, paste the same absolute path into FILE PLAYBACK TEST and choose
Play File. This test is audible. The device must support the file's exact rate
and channel count. A two-second fixture should finish at 96,000 played frames,
EOF Yes, drained Yes, with zero buffered samples. Stop File releases the stream.

Generate the original 30-second 44.1 kHz stereo music fixture, 96 kHz two-second
WAV, and intentionally unsupported three-channel fixture with:

```sh
python3 scripts/make_playback_fixtures.py
```

The music fixture has 1,323,000 frames. The 96 kHz file has 192,000 frames.
The three-channel file should produce a clear no-matching-config error on a
stereo-only device. These are synthesized files, not commercial recordings.
