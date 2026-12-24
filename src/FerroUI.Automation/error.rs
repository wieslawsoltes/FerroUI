//! Error types for `ferroui-automation`.

use std::fmt;

/// Result type used across `ferroui-automation`.
pub type Result<T> = std::result::Result<T, AutomationError>;

/// Errors produced by automation drivers, selectors, assertions, scripts, and media recorders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutomationError {
    /// Failed to connect to or communicate with an automation endpoint or driver.
    Transport(String),
    /// The remote host returned a protocol or execution error.
    Protocol(String),
    /// No element matched the requested selector within the timeout.
    NotFound(String),
    /// An assertion failed.
    Assertion(String),
    /// A wait condition expired before succeeding.
    Timeout(String),
    /// Invalid selector syntax, script syntax, or invalid input parameter.
    InvalidInput(String),
    /// A requested platform or OS capability is unavailable in the current environment.
    Unsupported(String),
    /// Media encoding/decoding or filesystem I/O failure.
    Io(String),
}

impl AutomationError {
    pub fn transport(message: impl Into<String>) -> Self {
        Self::Transport(message.into())
    }

    pub fn protocol(message: impl Into<String>) -> Self {
        Self::Protocol(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn assertion(message: impl Into<String>) -> Self {
        Self::Assertion(message.into())
    }

    pub fn timeout(message: impl Into<String>) -> Self {
        Self::Timeout(message.into())
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::Unsupported(message.into())
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::Io(message.into())
    }
}

impl fmt::Display for AutomationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(msg) => write!(f, "transport error: {msg}"),
            Self::Protocol(msg) => write!(f, "protocol error: {msg}"),
            Self::NotFound(msg) => write!(f, "element not found: {msg}"),
            Self::Assertion(msg) => write!(f, "assertion failed: {msg}"),
            Self::Timeout(msg) => write!(f, "timeout: {msg}"),
            Self::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
            Self::Unsupported(msg) => write!(f, "unsupported: {msg}"),
            Self::Io(msg) => write!(f, "io error: {msg}"),
        }
    }
}

impl std::error::Error for AutomationError {}

impl From<std::io::Error> for AutomationError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl From<serde_json::Error> for AutomationError {
    fn from(err: serde_json::Error) -> Self {
        Self::Protocol(err.to_string())
    }
}
