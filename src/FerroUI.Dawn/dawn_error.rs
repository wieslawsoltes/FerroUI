use std::fmt;

/// Numeric status codes reported by Dawn / WebGPU operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DawnStatus {
    /// Operation completed successfully (`WGPUStatus_Success` / `WGPUWaitStatus_Success`).
    Success,
    /// Generic WebGPU error (`WGPUStatus_Error`).
    Error,
    /// A wait operation reached its timeout (`WGPUWaitStatus_TimedOut`).
    TimedOut,
    /// A non-zero timeout was requested without `TimedWaitAny` or yielding support.
    UnsupportedTimeout,
    /// Too many futures were passed to `WaitAny`.
    UnsupportedCount,
    /// Futures from multiple instances or sources were mixed in one `WaitAny`.
    UnsupportedMixedSources,
    /// The surface configuration is outdated and must be reconfigured.
    SurfaceOutdated,
    /// The platform surface was lost.
    SurfaceLost,
    /// The Dawn device was lost.
    DeviceLost,
    /// An unmapped backend status code.
    Unknown(u32),
}

impl DawnStatus {
    /// Converts a raw `WGPUStatus` numeric value (`1 = Success`, `2 = Error`).
    pub const fn from_wgpu_status(raw: u32) -> Self {
        match raw {
            1 => Self::Success,
            2 => Self::Error,
            other => Self::Unknown(other),
        }
    }

    /// Converts a raw `WGPUWaitStatus` numeric value.
    pub const fn from_wait_status(raw: u32) -> Self {
        match raw {
            1 => Self::Success,
            2 => Self::TimedOut,
            3 => Self::UnsupportedTimeout,
            4 => Self::UnsupportedCount,
            5 => Self::UnsupportedMixedSources,
            other => Self::Unknown(other),
        }
    }

    /// Human-readable status name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Success => "WGPU_STATUS_SUCCESS",
            Self::Error => "WGPU_STATUS_ERROR",
            Self::TimedOut => "WGPU_WAIT_STATUS_TIMED_OUT",
            Self::UnsupportedTimeout => "WGPU_WAIT_STATUS_UNSUPPORTED_TIMEOUT",
            Self::UnsupportedCount => "WGPU_WAIT_STATUS_UNSUPPORTED_COUNT",
            Self::UnsupportedMixedSources => "WGPU_WAIT_STATUS_UNSUPPORTED_MIXED_SOURCES",
            Self::SurfaceOutdated => "WGPU_SURFACE_OUTDATED",
            Self::SurfaceLost => "WGPU_SURFACE_LOST",
            Self::DeviceLost => "WGPU_DEVICE_LOST",
            Self::Unknown(_) => "WGPU_STATUS_UNKNOWN",
        }
    }
}

impl fmt::Display for DawnStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(code) => write!(f, "WGPU_STATUS_UNKNOWN({code})"),
            other => f.write_str(other.name()),
        }
    }
}

/// A failure reported by Dawn / WebGPU or by the platform code driving it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DawnError {
    message: String,
    status: Option<DawnStatus>,
}

impl DawnError {
    /// A failure with a descriptive message and no backend status code.
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), status: None }
    }

    /// A failure reported by a named Dawn / WebGPU entry point with a status code.
    pub fn from_status(func_name: &str, status: DawnStatus) -> Self {
        Self { message: format!("{func_name} returned {status}"), status: Some(status) }
    }

    /// The diagnostic message of the failure.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The Dawn status code, when the failure came from a WebGPU status return.
    pub fn status(&self) -> Option<DawnStatus> {
        self.status
    }
}

impl fmt::Display for DawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DawnError {}
