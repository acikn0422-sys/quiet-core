use super::*;
fn range(
    channels: u16,
    min: u32,
    max: u32,
    format: SampleFormat,
) -> cpal::SupportedStreamConfigRange {
    cpal::SupportedStreamConfigRange::new(
        channels,
        min,
        max,
        cpal::SupportedBufferSize::Unknown,
        format,
    )
}
#[test]
fn exact_source_wins_over_default_and_float_is_preferred() {
    let default = range(2, 48_000, 48_000, SampleFormat::F32).with_sample_rate(48_000);
    for rate in [44_100, 48_000, 96_000] {
        let config = negotiate_config(
            [
                range(1, 44_100, 96_000, SampleFormat::F32),
                range(2, 44_100, 96_000, SampleFormat::I16),
                range(2, 44_100, 96_000, SampleFormat::F32),
            ],
            Some(&default),
            rate,
            2,
        )
        .unwrap();
        assert_eq!(
            (
                config.sample_rate(),
                config.channels(),
                config.sample_format()
            ),
            (rate, 2, SampleFormat::F32)
        );
    }
}
#[test]
fn bluetooth_like_48k_only_and_reverse_negotiate_without_names() {
    for (source, output) in [(44_100, 48_000), (48_000, 44_100), (192_000, 48_000)] {
        for format in [
            SampleFormat::F32,
            SampleFormat::I16,
            SampleFormat::U16,
            SampleFormat::I24,
            SampleFormat::F64,
        ] {
            let config =
                negotiate_config([range(2, output, output, format)], None, source, 2).unwrap();
            assert_eq!(
                (
                    config.sample_rate(),
                    config.channels(),
                    config.sample_format()
                ),
                (output, 2, format)
            );
        }
    }
}
#[test]
fn default_rate_fallback_range_clamp_and_default_only_capability() {
    let default = range(2, 48_000, 48_000, SampleFormat::I16).with_sample_rate(48_000);
    let c = negotiate_config(
        [range(2, 46_000, 96_000, SampleFormat::F32)],
        Some(&default),
        44_100,
        2,
    )
    .unwrap();
    assert_eq!(
        (c.sample_rate(), c.sample_format()),
        (48_000, SampleFormat::F32)
    );
    let c = negotiate_config(
        [range(2, 46_000, 96_000, SampleFormat::I16)],
        None,
        44_100,
        2,
    )
    .unwrap();
    assert_eq!(c.sample_rate(), 46_000);
    let c = negotiate_config([], Some(&default), 44_100, 2).unwrap();
    assert_eq!(c.sample_rate(), 48_000);
}
#[test]
fn mono_stereo_mapping_and_explicit_unavailable_errors() {
    for (input, output) in [(1, 2), (2, 1)] {
        let c = negotiate_config(
            [range(output, 48_000, 48_000, SampleFormat::F32)],
            None,
            44_100,
            input,
        )
        .unwrap();
        assert_eq!(c.channels(), output);
    }
    assert_eq!(
        negotiate_config([], None, 44_100, 2).unwrap_err().code,
        "no_compatible_output"
    );
    assert_eq!(
        negotiate_config(
            [range(2, 48_000, 48_000, SampleFormat::DsdU8)],
            None,
            44_100,
            2
        )
        .unwrap_err()
        .code,
        "no_compatible_output"
    );
    assert_eq!(
        negotiate_config(
            [range(6, 48_000, 48_000, SampleFormat::F32)],
            None,
            44_100,
            2
        )
        .unwrap_err()
        .code,
        "unsupported_channels"
    );
    assert_eq!(
        negotiate_config([], None, 44_100, 6).unwrap_err().code,
        "unsupported_channels"
    );
    assert!(negotiate_config([], None, 0, 2).is_err());
}
#[test]
fn fresh_device_capabilities_do_not_inherit_previous_config() {
    let speakers = [range(2, 44_100, 96_000, SampleFormat::F32)];
    let wireless = [range(2, 48_000, 48_000, SampleFormat::I16)];
    for (caps, rate) in [
        (&speakers, 44_100),
        (&wireless, 48_000),
        (&speakers, 44_100),
    ] {
        let c = negotiate_config(caps.iter().cloned(), None, 44_100, 2).unwrap();
        assert_eq!(c.sample_rate(), rate);
    }
}
