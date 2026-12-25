//! Cross-platform Spatial UI Audio Engine for FerroUI (Issue #1731, Epic E6.1).
//!
//! Provides:
//! - WinUI-compatible [`ElementSoundPlayer`] (`Focus`, `Invoke`, `Show`, `Hide`, `MoveNext`,
//!   `MovePrevious`, `GoBack`) with [`ElementSoundMode`] (`Auto`, `On`, `Off`) and
//!   [`SpatialAudioMode`] (`Auto`, `On`, `Off`).
//! - [`IAudioFeedbackSink`] trait so AAA game engines using **Wwise** or **FMOD** can intercept
//!   100% of UI sound cues with normalized control screen coordinates and route them through the
//!   game's mixer/ducking buses.
//! - Lightweight procedural in-memory PCM [`SoundBank`] (< 16 kB RAM, zero embedded audio blobs)
//!   plus equal-power stereo panning.
//! - Portable backend sinks ([`CoreAudioSink`], [`PipeWireSink`], [`WebAudioSink`], and
//!   [`RecordingTestSink`]).
//! - Zero-overhead [`ElementSoundPlayer::attach_to_top_level`] routed-event hook into
//!   `FerroUI.Controls` (`GotFocus`, `Button::click_event`, `TopLevel::back_requested_event`).

pub mod backends;
pub mod player;
pub mod synth_bank;

pub use backends::{CoreAudioSink, PipeWireSink, RecordingTestSink, WebAudioSink};
pub use player::{
    AudioFeedbackEvent, ElementSoundKind, ElementSoundMode, ElementSoundPlayer, IAudioFeedbackSink,
    SpatialAudioMode, SpatialSoundOrigin,
};
pub use synth_bank::{
    compute_stereo_pan_gains, PcmSampleBuffer, SoundBank, StereoPanGains, SYNTH_SAMPLE_RATE_HZ,
};
