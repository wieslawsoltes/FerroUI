//! Windows & Xbox GDK `XAudio2` + `X3DAudio` Spatial UI Audio Backend (Issue #1731, Epic E6.2).
//!
//! Provides:
//! - [`X3DAudioListener`] / [`X3DAudioEmitter`] / [`X3DAudioMatrix`] spatialization supporting
//!   stereo panning, 5.1/7.1 surround, and Windows Sonic / Dolby Atmos for Headphones azimuth and
//!   elevation angles derived from focused FerroUI control screen coordinates.
//! - [`XAudio2VoicePool`] & [`XAudio2AudioSink`] implementing [`ferroui_audio::IAudioFeedbackSink`]
//!   with pre-allocated low-latency (< 5 ms) PCM/XMA2 source voices and deterministic voice stealing
//!   for glitch-free 120 Hz rapid D-pad navigation.

pub mod spatial;
pub mod xaudio2;

pub use spatial::{
    compute_x3daudio_matrix, SpatialAudioProfile, X3DAudioEmitter, X3DAudioListener, X3DAudioMatrix,
};
pub use xaudio2::{
    VoiceStealingPolicy, XAudio2AudioSink, XAudio2VoicePool, XAudio2VoicePoolConfig,
    XAudio2VoiceStats,
};
