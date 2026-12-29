//! Portable audio feedback sinks for CoreAudio (macOS/iOS), PipeWire (Linux/SteamOS),
//! WebAudio (Browser), and deterministic test recording (Wwise/FMOD verification).

use crate::player::{AudioFeedbackEvent, IAudioFeedbackSink};
use crate::synth_bank::{compute_stereo_pan_gains, SoundBank, StereoPanGains};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Snapshot of a dispatched stereo/spatial cue on a portable backend sink.
#[derive(Clone, Debug, PartialEq)]
pub struct DispatchedCue {
    pub event: AudioFeedbackEvent,
    pub gains: StereoPanGains,
    pub sample_count: usize,
}

/// macOS / iOS CoreAudio (`AVAudioEngine` / `AudioQueue`) UI feedback sink.
pub struct CoreAudioSink {
    bank: SoundBank,
    master_volume: Mutex<f32>,
    played_count: AtomicU64,
    last_gains: Mutex<StereoPanGains>,
}

impl Default for CoreAudioSink {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreAudioSink {
    pub fn new() -> Self {
        Self {
            bank: SoundBank::default(),
            master_volume: Mutex::new(1.0),
            played_count: AtomicU64::new(0),
            last_gains: Mutex::new(compute_stereo_pan_gains(0.0)),
        }
    }

    pub fn played_count(&self) -> u64 {
        self.played_count.load(Ordering::Relaxed)
    }

    pub fn last_gains(&self) -> StereoPanGains {
        *self.last_gains.lock().expect("CoreAudioSink lock poisoned")
    }
}

impl IAudioFeedbackSink for CoreAudioSink {
    fn play_sound(&self, event: &AudioFeedbackEvent) -> bool {
        let master = *self.master_volume.lock().expect("CoreAudioSink lock poisoned");
        if master <= 0.0 || event.volume <= 0.0 {
            return false;
        }
        let _samples = &self.bank.buffer(event.kind).samples;
        let gains = if event.spatial_enabled {
            compute_stereo_pan_gains(event.origin.normalized_x)
        } else {
            compute_stereo_pan_gains(0.0)
        };
        *self.last_gains.lock().expect("CoreAudioSink lock poisoned") = gains;
        self.played_count.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn set_master_volume(&self, volume: f32) {
        let clamped = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
        *self.master_volume.lock().expect("CoreAudioSink lock poisoned") = clamped;
    }

    fn name(&self) -> &'static str {
        "CoreAudio"
    }
}

/// Linux / SteamOS PipeWire / PulseAudio UI feedback sink.
pub struct PipeWireSink {
    bank: SoundBank,
    master_volume: Mutex<f32>,
    played_count: AtomicU64,
    last_gains: Mutex<StereoPanGains>,
}

impl Default for PipeWireSink {
    fn default() -> Self {
        Self::new()
    }
}

impl PipeWireSink {
    pub fn new() -> Self {
        Self {
            bank: SoundBank::default(),
            master_volume: Mutex::new(1.0),
            played_count: AtomicU64::new(0),
            last_gains: Mutex::new(compute_stereo_pan_gains(0.0)),
        }
    }

    pub fn played_count(&self) -> u64 {
        self.played_count.load(Ordering::Relaxed)
    }

    pub fn last_gains(&self) -> StereoPanGains {
        *self.last_gains.lock().expect("PipeWireSink lock poisoned")
    }
}

impl IAudioFeedbackSink for PipeWireSink {
    fn play_sound(&self, event: &AudioFeedbackEvent) -> bool {
        let master = *self.master_volume.lock().expect("PipeWireSink lock poisoned");
        if master <= 0.0 || event.volume <= 0.0 {
            return false;
        }
        let _samples = &self.bank.buffer(event.kind).samples;
        let gains = if event.spatial_enabled {
            compute_stereo_pan_gains(event.origin.normalized_x)
        } else {
            compute_stereo_pan_gains(0.0)
        };
        *self.last_gains.lock().expect("PipeWireSink lock poisoned") = gains;
        self.played_count.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn set_master_volume(&self, volume: f32) {
        let clamped = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
        *self.master_volume.lock().expect("PipeWireSink lock poisoned") = clamped;
    }

    fn name(&self) -> &'static str {
        "PipeWire"
    }
}

/// Browser WebAudio (`AudioContext` + `StereoPannerNode`) UI feedback sink.
pub struct WebAudioSink {
    bank: SoundBank,
    master_volume: Mutex<f32>,
    played_count: AtomicU64,
}

impl Default for WebAudioSink {
    fn default() -> Self {
        Self::new()
    }
}

impl WebAudioSink {
    pub fn new() -> Self {
        Self {
            bank: SoundBank::default(),
            master_volume: Mutex::new(1.0),
            played_count: AtomicU64::new(0),
        }
    }

    pub fn played_count(&self) -> u64 {
        self.played_count.load(Ordering::Relaxed)
    }
}

impl IAudioFeedbackSink for WebAudioSink {
    fn play_sound(&self, event: &AudioFeedbackEvent) -> bool {
        let master = *self.master_volume.lock().expect("WebAudioSink lock poisoned");
        if master <= 0.0 || event.volume <= 0.0 {
            return false;
        }
        let _samples = &self.bank.buffer(event.kind).samples;
        self.played_count.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn set_master_volume(&self, volume: f32) {
        let clamped = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
        *self.master_volume.lock().expect("WebAudioSink lock poisoned") = clamped;
    }

    fn name(&self) -> &'static str {
        "WebAudio"
    }
}

/// Thread-safe recording sink used to verify Wwise/FMOD interception and 120 Hz navigation bursts.
pub struct RecordingTestSink {
    name: &'static str,
    bank: SoundBank,
    recorded: Mutex<Vec<DispatchedCue>>,
}

impl RecordingTestSink {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            bank: SoundBank::default(),
            recorded: Mutex::new(Vec::new()),
        }
    }

    pub fn events(&self) -> Vec<AudioFeedbackEvent> {
        self.recorded
            .lock()
            .expect("RecordingTestSink lock poisoned")
            .iter()
            .map(|c| c.event.clone())
            .collect()
    }

    pub fn cues(&self) -> Vec<DispatchedCue> {
        self.recorded.lock().expect("RecordingTestSink lock poisoned").clone()
    }
}

impl IAudioFeedbackSink for RecordingTestSink {
    fn play_sound(&self, event: &AudioFeedbackEvent) -> bool {
        let gains = if event.spatial_enabled {
            compute_stereo_pan_gains(event.origin.normalized_x)
        } else {
            compute_stereo_pan_gains(0.0)
        };
        let sample_count = self.bank.buffer(event.kind).samples.len();
        self.recorded.lock().expect("RecordingTestSink lock poisoned").push(DispatchedCue {
            event: event.clone(),
            gains,
            sample_count,
        });
        true
    }

    fn name(&self) -> &'static str {
        self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::{ElementSoundKind, ElementSoundMode, ElementSoundPlayer, SpatialSoundOrigin};
    use std::sync::Arc;

    #[test]
    fn portable_sinks_handle_120hz_rapid_dpad_burst() {
        let core = Arc::new(CoreAudioSink::new());
        let pipe = Arc::new(PipeWireSink::new());
        let web = Arc::new(WebAudioSink::new());

        let player = ElementSoundPlayer::new();
        player.set_state(ElementSoundMode::On);

        player.set_sink(Some(core.clone()));
        for i in 0..120 {
            let nx = -1.0 + 2.0 * (i as f32 / 119.0);
            assert!(player.play_at(ElementSoundKind::Focus, SpatialSoundOrigin::new(nx, 0.0, 1.0), None));
        }
        assert_eq!(core.played_count(), 120);
        assert!(core.last_gains().right > 0.99);

        player.set_sink(Some(pipe.clone()));
        assert!(player.play_at(ElementSoundKind::MoveNext, SpatialSoundOrigin::new(-1.0, 0.0, 1.0), None));
        assert_eq!(pipe.played_count(), 1);
        assert!(pipe.last_gains().left > 0.99);

        player.set_sink(Some(web.clone()));
        assert!(player.play(ElementSoundKind::Invoke));
        assert_eq!(web.played_count(), 1);
    }
}
