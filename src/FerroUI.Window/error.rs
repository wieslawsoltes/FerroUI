//! Error types returned by [`ferroui-window`](crate).

use raw_window_handle::HandleError;
use std::fmt;

/// Result alias for [`WindowError`].
pub type Result<T> = std::result::Result<T, WindowError>;

/// Errors returned when initializing a windowing backend, creating a window,
/// sending cross-thread events, or querying OS handles.
#[derive(Debug)]
pub enum WindowError {
    /// No enabled windowing backend could be selected for the current target/environment.
    NoBackendAvailable(&'static str),
    /// The selected OS windowing backend failed to initialize.
    BackendInitFailed(String),
    /// Creating or configuring a native window failed.
    WindowCreationFailed(String),
    /// Querying a `raw-window-handle` 0.6 handle failed or the handle is unavailable.
    HandleUnavailable(HandleError),
    /// The requested operation is not supported by the active backend.
    Unsupported(&'static str),
    /// The target [`EventLoop`](crate::EventLoop) has already closed.
    EventLoopClosed,
    /// Caller passed an invalid argument (e.g. mismatched RGBA cursor buffer size).
    InvalidArgument(String),
    /// Underlying I/O error.
    Io(std::io::Error),
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBackendAvailable(msg) => write!(f, "no windowing backend available: {msg}"),
            Self::BackendInitFailed(msg) => write!(f, "windowing backend initialization failed: {msg}"),
            Self::WindowCreationFailed(msg) => write!(f, "window creation failed: {msg}"),
            Self::HandleUnavailable(err) => write!(f, "raw window/display handle unavailable: {err}"),
            Self::Unsupported(feature) => write!(f, "unsupported windowing operation: {feature}"),
            Self::EventLoopClosed => write!(f, "event loop is closed"),
            Self::InvalidArgument(msg) => write!(f, "invalid argument: {msg}"),
            Self::Io(err) => write!(f, "I/O error: {err}"),
        }
    }
}

impl std::error::Error for WindowError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<HandleError> for WindowError {
    fn from(value: HandleError) -> Self {
        Self::HandleUnavailable(value)
    }
}

impl From<std::io::Error> for WindowError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}
