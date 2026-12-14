//! Pure gain mapping/ramp math and a single independent atomic RT target.
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

pub const RAMP_MS: u32 = 10;

pub fn volume_to_gain(volume: f32) -> Result<f32, &'static str> {
    if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
        return Err("Volume must be finite and between 0 and 1 inclusive.");
    }
    Ok(volume * volume)
}

/// Zero gain is -infinity. None is the JSON-safe representation of that value.
pub fn gain_to_db(gain: f32) -> Option<f32> {
    (gain > 0.0 && gain.is_finite()).then(|| 20.0 * gain.log10())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeSettings {
    pub volume: f32,
    pub muted: bool,
}
impl Default for VolumeSettings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
        }
    }
}
impl VolumeSettings {
    pub fn set_volume(&mut self, volume: f32) -> Result<(), &'static str> {
        volume_to_gain(volume)?;
        self.volume = volume;
        self.muted = false;
        Ok(())
    }
    pub fn effective_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            self.volume * self.volume
        }
    }
}

#[derive(Clone)]
pub struct SharedGain(Arc<AtomicU32>);
impl Default for SharedGain {
    fn default() -> Self {
        Self(Arc::new(AtomicU32::new(1.0_f32.to_bits())))
    }
}
impl SharedGain {
    /// Only validated control-plane settings can publish a target. This scalar
    /// does not publish any other data, so Relaxed ordering is sufficient.
    pub(super) fn publish(&self, settings: VolumeSettings) {
        self.0
            .store(settings.effective_gain().to_bits(), Ordering::Relaxed);
    }
    pub fn target(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// Callback-local state; no allocations, locks or shared mutable ramp fields.
pub struct GainSmoother {
    current: f32,
    target: f32,
    start: f32,
    elapsed: u32,
    ramp_frames: u32,
}
impl GainSmoother {
    /// Validated device rate and SharedGain target are supplied at stream build.
    pub fn new(sample_rate: u32, initial_gain: f32) -> Self {
        let ramp_frames =
            ((u64::from(sample_rate) * u64::from(RAMP_MS) + 500) / 1000).max(1) as u32;
        let initial_gain = if initial_gain.is_finite() {
            initial_gain.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            current: initial_gain,
            target: initial_gain,
            start: initial_gain,
            elapsed: ramp_frames,
            ramp_frames,
        }
    }
    /// Call once per output frame, then share its result across every channel.
    /// A changed target restarts a full ramp from the current amplitude.
    pub fn next_frame(&mut self, target: f32) -> f32 {
        if target != self.target {
            self.start = self.current;
            self.target = target;
            self.elapsed = 0;
        }
        if self.elapsed < self.ramp_frames {
            self.elapsed += 1;
            self.current = if self.elapsed == self.ramp_frames {
                self.target
            } else {
                self.start
                    + (self.target - self.start) * (self.elapsed as f32 / self.ramp_frames as f32)
            };
        }
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_endpoints_half_and_db() {
        assert_eq!(volume_to_gain(0.0), Ok(0.0));
        assert_eq!(volume_to_gain(1.0), Ok(1.0));
        assert_eq!(volume_to_gain(0.5), Ok(0.25));
        assert_eq!(gain_to_db(0.0), None);
        assert_eq!(gain_to_db(1.0), Some(0.0));
        assert!((gain_to_db(0.25).unwrap() + 12.0412).abs() < 0.0001);
        assert!((gain_to_db(volume_to_gain(0.1).unwrap()).unwrap() + 40.0).abs() < 0.0001);
    }

    #[test]
    fn invalid_volume_preserves_settings_and_mute() {
        let mut settings = VolumeSettings {
            volume: 0.72,
            muted: true,
        };
        for value in [-0.01, 1.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(volume_to_gain(value).is_err());
            assert!(settings.set_volume(value).is_err());
            assert_eq!(
                settings,
                VolumeSettings {
                    volume: 0.72,
                    muted: true
                }
            );
        }
        assert_eq!(settings.effective_gain(), 0.0);
        settings.muted = false;
        assert_eq!(settings.effective_gain(), 0.72 * 0.72);
        settings.muted = true;
        settings.set_volume(0.5).unwrap();
        assert!(!settings.muted);
        assert_eq!(settings.effective_gain(), 0.25);
    }

    #[test]
    fn ramp_reaches_target_exactly_at_ten_ms_for_each_rate() {
        for (rate, frames) in [(44_100, 441), (48_000, 480), (96_000, 960)] {
            let mut smoother = GainSmoother::new(rate, 1.0);
            for n in 1..=frames {
                let expected = 1.0 - 0.75 * n as f32 / frames as f32;
                let gain = smoother.next_frame(0.25);
                assert!((gain - expected).abs() < 0.000001);
                if n < frames {
                    assert!(gain > 0.25);
                }
            }
            assert_eq!(smoother.next_frame(0.25), 0.25);
            for _ in 1..frames {
                smoother.next_frame(0.0);
            }
            assert!(smoother.current > 0.0);
            assert_eq!(smoother.next_frame(0.0), 0.0);
            for _ in 0..frames {
                smoother.next_frame(1.0);
            }
            assert_eq!(smoother.current, 1.0);
        }
    }

    #[test]
    fn continuous_targets_restart_from_current_without_resetting_on_equal_target() {
        let mut smoother = GainSmoother::new(1000, 1.0);
        for _ in 0..5 {
            smoother.next_frame(0.0);
        }
        assert_eq!(smoother.current, 0.5);
        assert!((smoother.next_frame(0.8) - 0.53).abs() < 0.000001);
        for _ in 1..10 {
            smoother.next_frame(0.8);
        }
        assert_eq!(smoother.current, 0.8);
        assert!((smoother.next_frame(0.2) - 0.74).abs() < 0.000001);
        for _ in 1..10 {
            smoother.next_frame(0.2);
        }
        assert_eq!(smoother.current, 0.2);
    }

    #[test]
    fn shared_target_is_independent_of_callback_local_ramps() {
        let shared = SharedGain::default();
        let reader = shared.clone();
        let mut ramp = GainSmoother::new(48_000, reader.target());
        shared.publish(VolumeSettings {
            volume: 0.5,
            muted: false,
        });
        assert_eq!(reader.target(), 0.25);
        assert!(ramp.next_frame(reader.target()) > 0.25);
        shared.publish(VolumeSettings {
            volume: 0.5,
            muted: true,
        });
        for _ in 0..480 {
            ramp.next_frame(reader.target());
        }
        assert_eq!(ramp.current, 0.0);
    }
}
