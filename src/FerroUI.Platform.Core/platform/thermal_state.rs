//! Platform thermal pressure state used by adaptive frame pacing and platform settings.

/// Platform thermal pressure state reported by OS power/thermal APIs
/// (e.g., `NSProcessInfo.thermalState` on macOS/iOS, `PowerManager.getCurrentThermalStatus`
/// on Android, or power-saver heuristics on Windows/Linux).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ThermalState {
    /// Normal operating temperature; full refresh rate and effects permitted.
    #[default]
    Nominal = 0,
    /// Slightly elevated temperature; full interactivity retained.
    Fair = 1,
    /// High thermal pressure; frame pacing caps non-critical refresh at 60 Hz.
    Serious = 2,
    /// Critical thermal pressure; frame pacing throttles to 30 Hz.
    Critical = 3,
}

impl ThermalState {
    /// Converts a raw `u8` discriminant back into [`ThermalState`].
    #[inline]
    pub const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Nominal,
            1 => Self::Fair,
            2 => Self::Serious,
            _ => Self::Critical,
        }
    }
}
