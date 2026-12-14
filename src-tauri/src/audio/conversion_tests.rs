use super::*;
fn format(input: u32, output: u32, source_channels: u16, output_channels: u16) -> PcmFormat {
    PcmFormat {
        source_rate: input,
        output_rate: output,
        source_channels,
        output_channels,
    }
}
fn convert(f: PcmFormat, pcm: &[f32], chunk: usize) -> Vec<f32> {
    let mut converter = PcmConverter::new(f).unwrap();
    let mut out = Vec::new();
    for samples in pcm.chunks(chunk * usize::from(f.source_channels)) {
        out.extend(converter.process(samples).unwrap());
    }
    out.extend(converter.finish().unwrap());
    assert!(converter.finish().unwrap().is_empty());
    out
}
fn sine(rate: u32, frames: usize, frequency: f64) -> Vec<f32> {
    (0..frames)
        .flat_map(|i| {
            let s = (std::f64::consts::TAU * frequency * i as f64 / rate as f64).sin() as f32 * 0.7;
            [s, -s * 0.5]
        })
        .collect()
}
#[test]
fn ten_second_440hz_both_directions_length_pitch_quality_and_chunk_continuity() {
    for (input, output) in [(44_100, 48_000), (48_000, 44_100)] {
        let pcm = sine(input, input as usize * 10, 440.0);
        let f = format(input, output, 2, 2);
        let out = convert(f, &pcm, 137);
        let single = convert(f, &pcm, pcm.len() / 2);
        assert_eq!(out, single, "chunk segmentation changed filter history");
        assert_eq!(out.len() / 2, output as usize * 10);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() < 0.72));
        let left: Vec<_> = out
            .as_chunks::<2>()
            .0
            .iter()
            .map(|f| {
                assert!((f[0] * -0.5 - f[1]).abs() < 1e-5);
                f[0]
            })
            .collect();
        // Exclude only 10 ms of zero-extended file edges for frequency/continuity.
        let start = output as usize / 100;
        let mid = &left[start..left.len() - start];
        let crossings: Vec<_> = mid
            .windows(2)
            .enumerate()
            .filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0)
            .map(|(i, _)| i)
            .collect();
        let hz = (crossings.len() - 1) as f64 * output as f64
            / (crossings.last().unwrap() - crossings[0]) as f64;
        let jump = mid
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f32, f32::max);
        let rms = (mid.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / mid.len() as f64).sqrt();
        eprintln!("{input}->{output}: frames={}, frequency={hz:.6}Hz, rms={rms:.6}, max_adjacent_delta={jump:.6}, chunk_error=0", out.len()/2);
        assert!((hz - 440.0).abs() < 0.05);
        assert!((rms - 0.7 / 2.0_f64.sqrt()).abs() < 0.002);
        assert!(jump < 0.05);
    }
}
#[test]
fn downsampling_attenuates_above_output_nyquist() {
    let pcm = sine(48_000, 48_000, 23_000.0);
    let out = convert(format(48_000, 44_100, 2, 2), &pcm, 769);
    let rms = (out[2000..out.len() - 2000]
        .iter()
        .map(|s| (*s as f64).powi(2))
        .sum::<f64>()
        / (out.len() - 4000) as f64)
        .sqrt();
    assert!(rms < 0.005, "alias RMS {rms}");
}
#[test]
fn passthrough_and_mapping_preserve_order_and_bounded_levels() {
    let stereo = [0.8, -0.2, -1.0, 1.0, 0.25, 0.5];
    assert_eq!(convert(format(44_100, 44_100, 2, 2), &stereo, 1), stereo);
    let mono = convert(format(48_000, 48_000, 2, 1), &stereo, 2);
    for (a, b) in mono.iter().zip([0.3, 0.0, 0.375]) {
        assert!((a - b).abs() < 1e-7);
    }
    assert_eq!(
        convert(format(48_000, 48_000, 1, 2), &[0.8, -1.0, 0.0], 2),
        [0.8, 0.8, -1.0, -1.0, 0.0, 0.0]
    );
    let stereo = sine(44_100, 4410, 440.0);
    let mapped = convert(format(44_100, 48_000, 2, 1), &stereo, 81);
    let separate = convert(format(44_100, 48_000, 2, 2), &stereo, 81);
    for (m, s) in mapped.iter().zip(separate.as_chunks::<2>().0.iter()) {
        assert!((m - (s[0] + s[1]) * 0.5).abs() < 1e-5);
    }
}
#[test]
fn partial_exact_block_empty_and_single_frame_tails_have_exact_lengths() {
    for (input, output) in [
        (44_100, 48_000),
        (48_000, 44_100),
        (8_000, 128_000),
        (128_000, 8_000),
    ] {
        for frames in [0, 1, 2, 137, 1023, 1024, 1025, 2048, 2051] {
            let out = convert(format(input, output, 1, 2), &vec![0.25; frames], 113);
            assert_eq!(
                out.len() / 2,
                (frames as u64 * output as u64).div_ceil(input as u64) as usize
            );
            assert!(out.iter().all(|s| s.is_finite() && s.abs() < 0.4));
        }
    }
}
#[test]
fn seek_reset_clears_filter_pending_phase_and_tail() {
    for (input, output) in [(44_100, 48_000), (48_000, 44_100)] {
        let f = format(input, output, 2, 2);
        let mut c = PcmConverter::new(f).unwrap();
        c.process(&vec![0.9; 7778]).unwrap();
        c.reset();
        let pcm = sine(input, 2345, 440.0);
        let mut actual = c.process(&pcm).unwrap();
        actual.extend(c.finish().unwrap());
        assert_eq!(actual, convert(f, &pcm, 77));
        c.reset();
        let mut silence = c.process(&vec![0.0; 4096]).unwrap();
        silence.extend(c.finish().unwrap());
        assert!(silence.iter().all(|s| *s == 0.0));
    }
}
#[test]
fn unsupported_layout_rate_and_nonfinite_inputs_are_readable() {
    for f in [
        format(44_100, 48_000, 6, 2),
        format(44_100, 48_000, 2, 6),
        format(0, 48_000, 2, 2),
        format(1, 48_000, 2, 2),
    ] {
        assert!(PcmConverter::new(f).is_err());
    }
    let mut c = PcmConverter::new(format(44_100, 48_000, 2, 2)).unwrap();
    assert!(c.process(&[0.0]).is_err());
    assert!(c.process(&[f32::NAN, 0.0]).is_err());
    assert!(c.process(&[f32::INFINITY, 0.0]).is_err());
}
