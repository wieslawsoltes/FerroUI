//! Procedural low-latency in-memory UI PCM sound bank and equal-power stereo panning law.
//!
//! Generates crisp, short (< 65 ms) studio UI feedback cues at 48 kHz with zero embedded audio
//! asset blobs (total bank footprint < 64 kB in RAM, 0 bytes of embedded files on disk).

use crate::player::ElementSoundKind;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Default PCM synthesis sample rate (48 kHz — native for XAudio2, CoreAudio, PipeWire, WebAudio).
pub const SYNTH_SAMPLE_RATE_HZ: u32 = 48_000;

/// Single pre-decoded mono floating-point PCM sound buffer (`[-1.0, 1.0]`).
#[derive(Clone, Debug, PartialEq)]
pub struct PcmSampleBuffer {
    pub sample_rate_hz: u32,
    pub samples: Vec<f32>,
}

impl PcmSampleBuffer {
    pub fn duration_ms(&self) -> f32 {
        if self.sample_rate_hz == 0 {
            return 0.0;
        }
        (self.samples.len() as f32 / self.sample_rate_hz as f32) * 1000.0
    }
}

/// Equal-power stereo left/right gain pair (`left^2 + right^2 ≈ 1.0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoPanGains {
    pub left: f32,
    pub right: f32,
}

/// Computes constant-power stereo panning gains for `normalized_x ∈ [-1.0, 1.0]`.
///
/// - `-1.0` → `(1.0, 0.0)` (full left)
/// - ` 0.0` → `(0.7071, 0.7071)` (center)
/// - `+1.0` → `(0.0, 1.0)` (full right)
pub fn compute_stereo_pan_gains(normalized_x: f32) -> StereoPanGains {
    let x = if normalized_x.is_finite() {
        normalized_x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let angle = (x + 1.0) * 0.5 * FRAC_PI_2;
    StereoPanGains {
        left: angle.cos().clamp(0.0, 1.0),
        right: angle.sin().clamp(0.0, 1.0),
    }
}

/// Pre-synthesized in-memory UI cue bank indexed by [`ElementSoundKind`].
#[derive(Clone, Debug)]
pub struct SoundBank {
    buffers: [PcmSampleBuffer; 7],
}

impl Default for SoundBank {
    fn default() -> Self {
        Self::synthesize(SYNTH_SAMPLE_RATE_HZ)
    }
}

impl SoundBank {
    /// Synthesizes all 7 standard console UI feedback cues at `sample_rate_hz`.
    pub fn synthesize(sample_rate_hz: u32) -> Self {
        let sr = sample_rate_hz.clamp(8_000, 192_000);
        Self {
            buffers: [
                synth_tone(sr, 740.0, 880.0, 18, 0.35),  // Focus: crisp soft tick
                synth_tone(sr, 523.25, 1046.5, 42, 0.55), // Invoke: affirmative confirm chime
                synth_tone(sr, 392.0, 587.33, 55, 0.40), // Show: upward swell
                synth_tone(sr, 587.33, 392.0, 50, 0.35), // Hide: downward settle
                synth_tone(sr, 659.25, 783.99, 28, 0.40), // MoveNext: forward tab step
                synth_tone(sr, 783.99, 659.25, 28, 0.40), // MovePrevious: backward tab step
                synth_tone(sr, 493.88, 329.63, 45, 0.45), // GoBack: descending cancel cue
            ],
        }
    }

    pub fn buffer(&self, kind: ElementSoundKind) -> &PcmSampleBuffer {
        &self.buffers[kind as usize]
    }

    pub fn total_bytes(&self) -> usize {
        self.buffers.iter().map(|b| b.samples.len() * std::mem::size_of::<f32>()).sum()
    }
}

fn synth_tone(sample_rate_hz: u32, start_hz: f32, end_hz: f32, duration_ms: u32, peak_amp: f32) -> PcmSampleBuffer {
    let count = ((sample_rate_hz as u64 * duration_ms as u64) / 1000).max(1) as usize;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let amp = peak_amp.clamp(0.0, 1.0);
    for i in 0..count {
        let t = i as f32 / count as f32;
        let freq = start_hz + (end_hz - start_hz) * t;
        phase += TAU * freq / sample_rate_hz as f32;
        // Smooth 3ms attack + exponential decay prevents any DC click or pop.
        let attack = (t / 0.08).min(1.0);
        let decay = (1.0 - t).powf(1.8);
        let sample = (phase.sin() * 0.8 + (phase * 2.0).sin() * 0.2) * amp * attack * decay;
        samples.push(sample.clamp(-1.0, 1.0));
    }
    PcmSampleBuffer {
        sample_rate_hz,
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_bank_covers_all_seven_cues_with_bounded_samples() {
        let bank = SoundBank::default();
        for kind in ElementSoundKind::ALL {
            let buf = bank.buffer(kind);
            assert!(buf.samples.len() > 100);
            assert!(buf.duration_ms() <= 60.0);
            assert!(buf.samples.iter().all(|s| s.is_finite() && (-1.0..=1.0).contains(s)));
        }
        assert!(bank.total_bytes() < 128 * 1024);
    }

    #[test]
    fn equal_power_panning_preserves_energy() {
        for x in [-1.0_f32, -0.5, 0.0, 0.5, 1.0] {
            let g = compute_stereo_pan_gains(x);
            let power = g.left * g.left + g.right * g.right;
            assert!((power - 1.0).abs() < 1e-4, "pan power drift at x={x}: {power}");
        }
        let left = compute_stereo_pan_gains(-1.0);
        let right = compute_stereo_pan_gains(1.0);
        assert!(left.left > 0.99 && left.right < 0.01);
        assert!(right.right > 0.99 && right.left < 0.01);
    }
}
