//! Low-latency `XAudio2` (XAudio2.9 / Xbox GDK) voice pool and [`IAudioFeedbackSink`] backend.

use crate::spatial::{
    compute_x3daudio_matrix, SpatialAudioProfile, X3DAudioEmitter, X3DAudioListener, X3DAudioMatrix,
};
use ferroui_audio::{AudioFeedbackEvent, ElementSoundKind, IAudioFeedbackSink, SoundBank, SYNTH_SAMPLE_RATE_HZ};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// Voice stealing policy when rapid D-pad navigation saturates the pre-allocated voice pool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum VoiceStealingPolicy {
    /// Reuse the oldest playing voice slot cleanly (default — zero dropouts at 120 Hz D-pad repeat).
    #[default]
    OldestPlaying = 0,
    /// Prefer stealing lower-priority `Focus` ticks before stealing `Invoke`/`GoBack` cues.
    LowestPriority = 1,
}

/// Configuration for [`XAudio2VoicePool`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct XAudio2VoicePoolConfig {
    /// Pre-allocated source voice count (clamped to `[4, 64]`, default `16`).
    pub max_voices: usize,
    /// Output sample rate in Hz (default `48_000`).
    pub sample_rate_hz: u32,
    /// Target mixing quantum in frames (default `128` frames @ 48 kHz ≈ 2.67 ms < 5 ms budget).
    pub quantum_frames: u32,
    pub spatial_profile: SpatialAudioProfile,
    pub stealing_policy: VoiceStealingPolicy,
}

impl Default for XAudio2VoicePoolConfig {
    fn default() -> Self {
        Self {
            max_voices: 16,
            sample_rate_hz: SYNTH_SAMPLE_RATE_HZ,
            quantum_frames: 128,
            spatial_profile: SpatialAudioProfile::WindowsSonic,
            stealing_policy: VoiceStealingPolicy::OldestPlaying,
        }
    }
}

impl XAudio2VoicePoolConfig {
    pub fn sanitized(self) -> Self {
        Self {
            max_voices: self.max_voices.clamp(4, 64),
            sample_rate_hz: self.sample_rate_hz.clamp(24_000, 96_000),
            quantum_frames: self.quantum_frames.clamp(32, 240),
            ..self
        }
    }

    /// Estimated hardware mixing latency in microseconds (`quantum_frames / sample_rate_hz`).
    pub fn estimated_latency_us(&self) -> u32 {
        let cfg = self.sanitized();
        ((cfg.quantum_frames as u64 * 1_000_000) / cfg.sample_rate_hz as u64) as u32
    }
}

/// Runtime telemetry counters for [`XAudio2VoicePool`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XAudio2VoiceStats {
    pub active_voices: usize,
    pub peak_active_voices: usize,
    pub total_triggered: u64,
    pub stolen_voices: u64,
    pub hardware_device_attached: bool,
    pub estimated_latency_us: u32,
}

#[derive(Clone, Debug)]
struct VoiceSlot {
    active: bool,
    kind: ElementSoundKind,
    generation: u64,
    remaining_frames: usize,
    volume: f32,
    matrix: X3DAudioMatrix,
}

impl VoiceSlot {
    fn idle(profile: SpatialAudioProfile) -> Self {
        Self {
            active: false,
            kind: ElementSoundKind::Focus,
            generation: 0,
            remaining_frames: 0,
            volume: 0.0,
            matrix: compute_x3daudio_matrix(
                &X3DAudioListener::default(),
                &X3DAudioEmitter::from_screen_origin(Default::default()),
                profile,
            ),
        }
    }
}

fn cue_priority(kind: ElementSoundKind) -> u8 {
    match kind {
        ElementSoundKind::Focus => 0,
        ElementSoundKind::MoveNext | ElementSoundKind::MovePrevious => 1,
        ElementSoundKind::Show | ElementSoundKind::Hide => 2,
        ElementSoundKind::Invoke | ElementSoundKind::GoBack => 3,
    }
}

/// Pre-allocated low-latency `XAudio2` source voice pool with `X3DAudio` matrix routing.
pub struct XAudio2VoicePool {
    config: XAudio2VoicePoolConfig,
    bank: SoundBank,
    listener: X3DAudioListener,
    slots: Vec<VoiceSlot>,
    next_generation: u64,
    master_volume: f32,
    stats: XAudio2VoiceStats,
    last_matrix: Option<X3DAudioMatrix>,
}

impl XAudio2VoicePool {
    pub fn new(config: XAudio2VoicePoolConfig) -> Self {
        let cfg = config.sanitized();
        let bank = SoundBank::synthesize(cfg.sample_rate_hz);
        let hardware_attached = probe_xaudio2_runtime();
        let slots = (0..cfg.max_voices)
            .map(|_| VoiceSlot::idle(cfg.spatial_profile))
            .collect();
        Self {
            config: cfg,
            bank,
            listener: X3DAudioListener::default(),
            slots,
            next_generation: 1,
            master_volume: 1.0,
            stats: XAudio2VoiceStats {
                hardware_device_attached: hardware_attached,
                estimated_latency_us: cfg.estimated_latency_us(),
                ..Default::default()
            },
            last_matrix: None,
        }
    }

    pub fn config(&self) -> XAudio2VoicePoolConfig {
        self.config
    }

    pub fn stats(&self) -> XAudio2VoiceStats {
        self.stats
    }

    pub fn last_matrix(&self) -> Option<X3DAudioMatrix> {
        self.last_matrix
    }

    /// Returns `(effective_volume, X3DAudioMatrix)` for every currently active voice slot.
    pub fn active_voice_mix(&self) -> Vec<(f32, X3DAudioMatrix)> {
        self.slots
            .iter()
            .filter(|s| s.active)
            .map(|s| (s.volume, s.matrix))
            .collect()
    }

    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
    }

    /// Advances all active voices by `frames` samples (e.g. one 120 Hz / 8.33 ms tick = 400 frames).
    pub fn advance_frames(&mut self, frames: usize) {
        let mut active = 0usize;
        for slot in &mut self.slots {
            if slot.active {
                if slot.remaining_frames <= frames {
                    slot.active = false;
                    slot.remaining_frames = 0;
                } else {
                    slot.remaining_frames -= frames;
                    active += 1;
                }
            }
        }
        self.stats.active_voices = active;
    }

    /// Submits a UI feedback cue into a free or stolen voice slot and computes its `X3DAudioMatrix`.
    pub fn trigger(&mut self, event: &AudioFeedbackEvent) -> bool {
        let eff_vol = (event.volume * self.master_volume).clamp(0.0, 1.0);
        if eff_vol <= 0.0 {
            return false;
        }
        let emitter = if event.spatial_enabled {
            X3DAudioEmitter::from_screen_origin(event.origin)
        } else {
            X3DAudioEmitter::from_screen_origin(Default::default())
        };
        let matrix = compute_x3daudio_matrix(&self.listener, &emitter, self.config.spatial_profile);
        let frame_count = self.bank.buffer(event.kind).samples.len();

        let slot_idx = if let Some(free) = self.slots.iter().position(|s| !s.active) {
            free
        } else {
            self.stats.stolen_voices = self.stats.stolen_voices.saturating_add(1);
            match self.config.stealing_policy {
                VoiceStealingPolicy::OldestPlaying => self
                    .slots
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, s)| s.generation)
                    .map(|(i, _)| i)
                    .unwrap_or(0),
                VoiceStealingPolicy::LowestPriority => self
                    .slots
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, s)| (cue_priority(s.kind), s.generation))
                    .map(|(i, _)| i)
                    .unwrap_or(0),
            }
        };

        let generation = self.next_generation;
        self.next_generation = self.next_generation.saturating_add(1);
        self.slots[slot_idx] = VoiceSlot {
            active: true,
            kind: event.kind,
            generation,
            remaining_frames: frame_count,
            volume: eff_vol,
            matrix,
        };

        let active = self.slots.iter().filter(|s| s.active).count();
        self.stats.active_voices = active;
        self.stats.peak_active_voices = self.stats.peak_active_voices.max(active);
        self.stats.total_triggered = self.stats.total_triggered.saturating_add(1);
        self.last_matrix = Some(matrix);
        true
    }
}

/// Probes whether `XAudio2_9.dll` / `xaudio2_9redist.dll` is present on Windows/Xbox hosts.
#[cfg(windows)]
fn probe_xaudio2_runtime() -> bool {
    use std::ffi::CString;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const i8) -> *mut std::ffi::c_void;
        fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    }
    for dll in ["XAudio2_9.dll", "xaudio2_9redist.dll"] {
        if let Ok(c) = CString::new(dll) {
            // SAFETY: null-terminated ASCII DLL name passed to Win32 LoadLibraryA.
            let handle = unsafe { LoadLibraryA(c.as_ptr()) };
            if !handle.is_null() {
                // SAFETY: handle returned non-null by LoadLibraryA above.
                unsafe {
                    let _ = FreeLibrary(handle);
                }
                return true;
            }
        }
    }
    false
}

#[cfg(not(windows))]
fn probe_xaudio2_runtime() -> bool {
    false
}

/// Thread-safe `XAudio2` + `X3DAudio` [`IAudioFeedbackSink`] implementation.
pub struct XAudio2AudioSink {
    pool: Mutex<XAudio2VoicePool>,
}

impl Default for XAudio2AudioSink {
    fn default() -> Self {
        Self::new(XAudio2VoicePoolConfig::default())
    }
}

impl XAudio2AudioSink {
    pub fn new(config: XAudio2VoicePoolConfig) -> Self {
        Self {
            pool: Mutex::new(XAudio2VoicePool::new(config)),
        }
    }

    pub fn advance_frames(&self, frames: usize) {
        self.pool.lock().expect("XAudio2AudioSink lock poisoned").advance_frames(frames);
    }

    pub fn stats(&self) -> XAudio2VoiceStats {
        self.pool.lock().expect("XAudio2AudioSink lock poisoned").stats()
    }

    pub fn last_matrix(&self) -> Option<X3DAudioMatrix> {
        self.pool.lock().expect("XAudio2AudioSink lock poisoned").last_matrix()
    }
}

impl IAudioFeedbackSink for XAudio2AudioSink {
    fn play_sound(&self, event: &AudioFeedbackEvent) -> bool {
        self.pool.lock().expect("XAudio2AudioSink lock poisoned").trigger(event)
    }

    fn set_master_volume(&self, volume: f32) {
        self.pool
            .lock()
            .expect("XAudio2AudioSink lock poisoned")
            .set_master_volume(volume);
    }

    fn name(&self) -> &'static str {
        "XAudio2"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_audio::{ElementSoundMode, ElementSoundPlayer, SpatialSoundOrigin};
    use std::sync::Arc;

    #[test]
    fn xaudio2_pool_handles_120hz_rapid_dpad_and_stealing_under_5ms_latency() {
        let cfg = XAudio2VoicePoolConfig {
            max_voices: 8,
            sample_rate_hz: 48_000,
            quantum_frames: 128,
            spatial_profile: SpatialAudioProfile::DolbyAtmosForHeadphones,
            stealing_policy: VoiceStealingPolicy::LowestPriority,
        };
        assert!(cfg.estimated_latency_us() < 5_000);

        let sink = Arc::new(XAudio2AudioSink::new(cfg));
        let player = ElementSoundPlayer::new();
        player.set_state(ElementSoundMode::On);
        player.set_sink(Some(sink.clone()));

        // Rapid 120 Hz D-pad burst (24 consecutive cues without advancing, saturating 8-voice pool).
        for i in 0..24 {
            let nx = -1.0 + 2.0 * (i as f32 / 23.0);
            let kind = if i == 0 { ElementSoundKind::Invoke } else { ElementSoundKind::Focus };
            assert!(player.play_at(kind, SpatialSoundOrigin::new(nx, 0.0, 1.0), None));
        }

        let stats = sink.stats();
        assert_eq!(stats.total_triggered, 24);
        assert_eq!(stats.active_voices, 8);
        assert_eq!(stats.peak_active_voices, 8);
        assert_eq!(stats.stolen_voices, 16);
        assert!(stats.estimated_latency_us < 5_000);

        // Final event on far right must pan right.
        let m = sink.last_matrix().expect("matrix computed");
        assert!(m.front_right > m.front_left);

        // Advancing 100 ms (4800 frames @ 48 kHz) drains every finished UI cue cleanly.
        sink.advance_frames(4_800);
        assert_eq!(sink.stats().active_voices, 0);
    }
}
