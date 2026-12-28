//! `X3DAudio` / Windows Sonic / Dolby Atmos spatial audio panning and channel matrix solver.

use ferroui_audio::SpatialSoundOrigin;
use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_PI_2;

/// Target spatial output bus on Windows 10/11 and Xbox Series X|S.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SpatialAudioProfile {
    #[default]
    Stereo = 0,
    WindowsSonic = 1,
    DolbyAtmosForHeadphones = 2,
    Surround51 = 3,
    Surround71 = 4,
}

impl SpatialAudioProfile {
    pub const fn channel_count(self) -> usize {
        match self {
            Self::Stereo | Self::WindowsSonic | Self::DolbyAtmosForHeadphones => 2,
            Self::Surround51 => 6,
            Self::Surround71 => 8,
        }
    }

    pub const fn uses_spatial_objects(self) -> bool {
        matches!(self, Self::WindowsSonic | Self::DolbyAtmosForHeadphones)
    }
}

/// Listener position in right-handed UI audio space (meters).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct X3DAudioListener {
    pub position: [f32; 3],
    pub front: [f32; 3],
    pub top: [f32; 3],
}

impl Default for X3DAudioListener {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            front: [0.0, 0.0, 1.0],
            top: [0.0, 1.0, 0.0],
        }
    }
}

/// 3D UI sound emitter mapped from a focused FerroUI control's [`SpatialSoundOrigin`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct X3DAudioEmitter {
    pub position: [f32; 3],
    pub inner_radius: f32,
    pub curve_distance_scaler: f32,
}

impl X3DAudioEmitter {
    /// Projects a normalized UI screen origin into a subtle 10-foot living-room arc in front of
    /// the listener (`x ∈ [-1.5 m, +1.5 m]`, `y ∈ [-0.8 m, +0.8 m]`, `z = depth_z`).
    pub fn from_screen_origin(origin: SpatialSoundOrigin) -> Self {
        let clamped = SpatialSoundOrigin::new(origin.normalized_x, origin.normalized_y, origin.depth_z);
        Self {
            position: [clamped.normalized_x * 1.5, clamped.normalized_y * 0.8, clamped.depth_z],
            inner_radius: 0.5,
            curve_distance_scaler: 1.0,
        }
    }
}

/// Computed `X3DAudio` output matrix + HRTF spherical angles for Windows Sonic / Dolby Atmos.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct X3DAudioMatrix {
    pub profile: SpatialAudioProfile,
    /// Front-Left and Front-Right channel gains in `[0.0, 1.0]`.
    pub front_left: f32,
    pub front_right: f32,
    /// Center channel gain (`5.1`/`7.1`, `0.0` for stereo).
    pub center: f32,
    /// Horizontal azimuth in degrees (`[-90.0, +90.0]`, negative = left, positive = right).
    pub azimuth_deg: f32,
    /// Vertical elevation in degrees (`[-45.0, +45.0]`, negative = down, positive = up).
    pub elevation_deg: f32,
    /// Distance attenuation multiplier in `(0.0, 1.0]`.
    pub distance_attenuation: f32,
}

/// Solves channel gains and HRTF spatial-object angles from listener + emitter + target profile.
pub fn compute_x3daudio_matrix(
    listener: &X3DAudioListener,
    emitter: &X3DAudioEmitter,
    profile: SpatialAudioProfile,
) -> X3DAudioMatrix {
    let dx = emitter.position[0] - listener.position[0];
    let dy = emitter.position[1] - listener.position[1];
    let dz = (emitter.position[2] - listener.position[2]).max(0.25);

    let horizontal = (dx * dx + dz * dz).sqrt().max(0.25);
    let dist = (dx * dx + dy * dy + dz * dz).sqrt().max(0.25);

    let azimuth_rad = dx.atan2(dz);
    let elevation_rad = dy.atan2(horizontal);
    let azimuth_deg = azimuth_rad.to_degrees().clamp(-90.0, 90.0);
    let elevation_deg = elevation_rad.to_degrees().clamp(-45.0, 45.0);

    // Gentle inverse-distance attenuation clamped so distant panels remain clearly audible.
    let atten = (1.0 / (1.0 + 0.15 * (dist - 1.0).max(0.0))).clamp(0.35, 1.0);

    // Normalized pan factor [-1, +1] from azimuth.
    let pan = (azimuth_deg / 60.0).clamp(-1.0, 1.0);
    let angle = (pan + 1.0) * 0.5 * FRAC_PI_2;
    let fl = angle.cos().clamp(0.0, 1.0) * atten;
    let fr = angle.sin().clamp(0.0, 1.0) * atten;
    let center = match profile {
        SpatialAudioProfile::Surround51 | SpatialAudioProfile::Surround71 => {
            (1.0 - pan.abs()) * 0.35 * atten
        }
        _ => 0.0,
    };

    X3DAudioMatrix {
        profile,
        front_left: fl,
        front_right: fr,
        center,
        azimuth_deg,
        elevation_deg,
        distance_attenuation: atten,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_matrix_tracks_left_center_right_focus_transitions() {
        let listener = X3DAudioListener::default();
        let left_e = X3DAudioEmitter::from_screen_origin(SpatialSoundOrigin::new(-1.0, 0.0, 1.0));
        let center_e = X3DAudioEmitter::from_screen_origin(SpatialSoundOrigin::CENTER);
        let right_e = X3DAudioEmitter::from_screen_origin(SpatialSoundOrigin::new(1.0, 0.0, 1.0));

        let m_left = compute_x3daudio_matrix(&listener, &left_e, SpatialAudioProfile::WindowsSonic);
        let m_center = compute_x3daudio_matrix(&listener, &center_e, SpatialAudioProfile::WindowsSonic);
        let m_right = compute_x3daudio_matrix(&listener, &right_e, SpatialAudioProfile::DolbyAtmosForHeadphones);

        assert!(m_left.front_left > m_left.front_right);
        assert!(m_left.azimuth_deg < -40.0);
        assert!((m_center.front_left - m_center.front_right).abs() < 1e-4);
        assert!(m_right.front_right > m_right.front_left);
        assert!(m_right.azimuth_deg > 40.0);
        assert!(SpatialAudioProfile::DolbyAtmosForHeadphones.uses_spatial_objects());
        assert_eq!(SpatialAudioProfile::Surround71.channel_count(), 8);
    }
}
