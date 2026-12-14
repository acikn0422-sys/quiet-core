//! Hardware-independent integration: real Symphonia -> converter -> SPSC -> real callback/Player.
use super::*;
use crate::audio::{
    conversion::PcmFormat,
    decoder::tests::{wav, Fixture},
    gain::GainSmoother,
};

fn fixture(rate: u32, seconds: u32) -> Fixture {
    let pcm: Vec<_> = (0..rate * seconds)
        .flat_map(|i| {
            let s =
                (12000.0 * (std::f64::consts::TAU * 440.0 * i as f64 / rate as f64).sin()) as i16;
            [s, -s / 2].into_iter().flat_map(i16::to_le_bytes)
        })
        .collect();
    let mut bytes = wav(1, 16, 2, &pcm);
    bytes[24..28].copy_from_slice(&rate.to_le_bytes());
    bytes[28..32].copy_from_slice(&(rate * 4).to_le_bytes());
    Fixture::new(&bytes, "wav")
}

// Minimal, original verbatim FLAC. CRCs are real; an all-zero STREAMINFO MD5 is
// the format's explicit "signature not supplied" value. No optional fixture skip.
fn flac_fixture(rate: u32) -> Fixture {
    fn crc(bytes: &[u8], bits: u32, polynomial: u32) -> u32 {
        let mut c = 0;
        for b in bytes {
            c ^= u32::from(*b) << (bits - 8);
            for _ in 0..8 {
                c = if c & (1 << (bits - 1)) != 0 {
                    (c << 1) ^ polynomial
                } else {
                    c << 1
                };
            }
            c &= (1 << bits) - 1;
        }
        c
    }
    let block = 4096_u16;
    let frames = rate * 2;
    let mut bytes = b"fLaC\x80\x00\x00\x22".to_vec();
    bytes.extend(block.to_be_bytes());
    bytes.extend(block.to_be_bytes());
    bytes.extend([0; 6]);
    bytes.extend(
        ((u64::from(rate) << 44) | (1 << 41) | (15 << 36) | u64::from(frames)).to_be_bytes(),
    );
    bytes.extend([0; 16]);
    for (index, start) in (0..frames).step_by(block as usize).enumerate() {
        let count = u32::from(block).min(frames - start);
        let mut frame = vec![0xff, 0xf8, 0x70, 0x18, index as u8];
        frame.extend(((count - 1) as u16).to_be_bytes());
        frame.push(crc(&frame, 8, 0x07) as u8);
        for channel in 0..2 {
            frame.push(0x02);
            for i in start..start + count {
                let s = (12000.0 * (std::f64::consts::TAU * 440.0 * i as f64 / rate as f64).sin())
                    as i16;
                frame.extend((if channel == 0 { s } else { -s / 2 }).to_be_bytes());
            }
        }
        frame.extend((crc(&frame, 16, 0x8005) as u16).to_be_bytes());
        bytes.extend(frame);
    }
    Fixture::new(&bytes, "flac")
}

fn attach(
    player: &Player,
    path: &Path,
    output_rate: u32,
) -> (rtrb::Consumer<f32>, Arc<PlaybackSignals>) {
    let request = player.prepare_play(path).unwrap();
    let signals = request.signals;
    let decoder = super::super::local_file::prepare_decoder(path).unwrap();
    let source = decoder.info().clone();
    let converter = PcmConverter::new(PcmFormat {
        source_rate: source.sample_rate.unwrap(),
        source_channels: 2,
        output_rate,
        output_channels: 2,
    })
    .unwrap();
    let outcome = Arc::new(Mutex::new(DecodeOutcome::default()));
    let (tx, rx) = mpsc::channel();
    let (stx, srx) = mpsc::channel();
    let ws = signals.clone();
    let wo = outcome.clone();
    let worker = std::thread::spawn(move || {
        if let Err(e) = decoder_worker(decoder, converter, &ws, &rx, &wo, &stx) {
            wo.lock().unwrap().error = Some(e);
            ws.decoder_failed.store(true, Ordering::Release);
            ws.state.stop();
        }
    });
    let setup = srx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
    let mut control = player.lock().unwrap();
    control.loading = None;
    signals.state.start_playing().unwrap();
    control.session = Some(PlaybackSession {
        stream: None,
        decoder_thread: Some(worker),
        signals: signals.clone(),
        outcome,
        initial: PlaybackStatus {
            source: Some(source),
            buffer_capacity_samples: setup.capacity,
            ..Default::default()
        },
        decoder_control: tx,
    });
    (setup.consumer, signals)
}

fn ready(signals: &PlaybackSignals) {
    let until = Instant::now() + Duration::from_secs(5);
    while !signals.ready.load(Ordering::Acquire) {
        assert!(!signals.decoder_failed.load(Ordering::Acquire));
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn actual_flac_decoder_resamples_both_rates_and_drains_exactly() {
    let player = Player::default();
    for (source_rate, output_rate) in [(44_100, 48_000), (48_000, 44_100), (44_100, 48_000)] {
        let source = flac_fixture(source_rate);
        let (mut consumer, signals) = attach(&player, &source.0, output_rate);
        ready(&signals);
        let mut smoother = GainSmoother::new(output_rate, 1.0);
        let mut out = [0.0_f32; 512];
        let mut max = 0.0_f32;
        let until = Instant::now() + Duration::from_secs(5);
        while !signals.finished.load(Ordering::Acquire) {
            buffer::render(&mut out, &mut consumer, 2, &signals, &mut smoother);
            for s in out {
                assert!(s.is_finite());
                max = max.max(s.abs());
            }
            assert!(Instant::now() < until, "{:?}", player.status().unwrap());
            std::thread::sleep(Duration::from_micros(100));
        }
        let status = player.status().unwrap();
        assert!(status.last_error.is_none(), "{:?}", status.last_error);
        assert_eq!(status.state, PlaybackState::Stopped);
        assert_eq!(status.rendered_frames, u64::from(output_rate) * 2);
        assert_eq!((status.position_ms, status.duration_ms), (2000, 2000));
        assert_eq!(status.position_frame, u64::from(source_rate) * 2);
        assert_eq!(status.buffered_samples, 0);
        assert!(status.eof && status.finished);
        assert!(max > 0.3 && max < 0.4);
    }
}

#[test]
fn playing_paused_latest_seek_stop_and_replacement_reset_converted_pcm() {
    let player = Player::default();
    for (input, output_rate) in [(44_100, 48_000), (48_000, 44_100)] {
        let file = fixture(input, 3);
        let (mut consumer, signals) = attach(&player, &file.0, output_rate);
        ready(&signals);
        let mut smoother = GainSmoother::new(output_rate, 1.0);
        let mut frame = [0.0_f32; 2];
        for (paused, target) in [
            (false, 1234),
            (true, 500),
            (true, 2999),
            (true, 0),
            (false, 2345),
        ] {
            if paused && player.status().unwrap().state == PlaybackState::Playing {
                player.pause().unwrap();
            }
            if !paused && player.status().unwrap().state == PlaybackState::Paused {
                player.resume().unwrap();
            }
            player.seek(222).unwrap();
            player.seek(777).unwrap();
            let requested = player.seek(target).unwrap();
            let until = Instant::now() + Duration::from_secs(5);
            while signals.seek_ready.load(Ordering::Acquire) != requested.seek_generation {
                buffer::render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
                // Publication may race this callback; paused always remains silent.
                if paused {
                    assert_eq!(frame, [0.0; 2]);
                }
                assert!(Instant::now() < until, "{:?}", player.status().unwrap());
                std::thread::sleep(Duration::from_millis(1));
            }
            let status = player.status().unwrap();
            assert!(status.last_error.is_none());
            let base = target as u64 * u64::from(input) / 1000;
            assert_eq!(status.seek_base_frame, base);
            if paused {
                let before = status.rendered_frames;
                for _ in 0..4 {
                    buffer::render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
                    assert_eq!(frame, [0.0; 2]);
                }
                assert_eq!(player.status().unwrap().rendered_frames, before);
                assert_eq!(player.status().unwrap().position_frame, base);
                player.resume().unwrap();
                // Compare directly with an independently seeked decoder/converter.
                let mut decoder = SymphoniaDecoder::open(&file.0).unwrap();
                decoder.seek_to_frame(base).unwrap();
                let mut reference = PcmConverter::new(PcmFormat {
                    source_rate: input,
                    source_channels: 2,
                    output_rate,
                    output_channels: 2,
                })
                .unwrap();
                let expected = loop {
                    match decoder.next_chunk().unwrap() {
                        Some(chunk) => {
                            let pcm = reference.process(&chunk.samples).unwrap();
                            if !pcm.is_empty() {
                                break pcm;
                            }
                        }
                        None => break reference.finish().unwrap(),
                    }
                };
                buffer::render(&mut frame, &mut consumer, 2, &signals, &mut smoother);
                assert_eq!(
                    frame,
                    &expected[..2],
                    "stale PCM/filter state after seek {target}"
                );
            }
        }
        let old = signals.clone();
        let stopped = player.stop().unwrap();
        assert_eq!(stopped.buffered_samples, 0);
        assert!(old.stop.load(Ordering::Acquire));
        frame.fill(1.0);
        buffer::render(&mut frame, &mut consumer, 2, &old, &mut smoother);
        assert_eq!(frame, [0.0; 2]);
        // A fresh session cannot share ring, cancellation or filter state.
        let (mut next, new) = attach(&player, &file.0, input);
        ready(&new);
        assert!(!Arc::ptr_eq(&old, &new));
        assert_eq!(new.seek_requested.load(Ordering::SeqCst), 0);
        buffer::render(&mut frame, &mut next, 2, &new, &mut smoother);
        assert_eq!(frame, [0.0; 2]); // Sine's first source frame; no old PCM.
        player.stop().unwrap();
    }
}

#[test]
fn rapid_different_rate_sessions_and_output_failure_do_not_poison_rebuild() {
    let player = Player::default();
    let a = fixture(44_100, 1);
    let b = fixture(48_000, 1);
    for index in 0..20 {
        let (mut consumer, signals) =
            attach(&player, if index % 2 == 0 { &a.0 } else { &b.0 }, 48_000);
        ready(&signals);
        if index % 3 == 0 {
            output::record_file_output_error(&signals, cpal::ErrorKind::DeviceChanged);
            assert_eq!(player.status().unwrap().state, PlaybackState::Stopped);
        }
        let mut frame = [1.0_f32; 2];
        player.stop().unwrap();
        buffer::render(
            &mut frame,
            &mut consumer,
            2,
            &signals,
            &mut GainSmoother::new(48_000, 1.0),
        );
        assert_eq!(frame, [0.0; 2]);
        assert_eq!(player.status().unwrap().buffered_samples, 0);
    }
}
