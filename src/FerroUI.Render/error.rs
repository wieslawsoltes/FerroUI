//! Error types returned by [`ferroui-render`](crate).

use ferroui_rendering_contracts::RenderTargetError;
use std::fmt;

/// Result alias for [`RenderError`].
pub type Result<T> = std::result::Result<T, RenderError>;

/// Errors produced when selecting a rendering backend, presenting surfaces,
/// resolving/shaping text, or encoding offscreen images.
#[derive(Debug)]
pub enum RenderError {
    /// No 2D rendering backend feature (`vello`, `vello-cpu`, `skia`, `quartz`, `direct2d`) was enabled.
    NoBackendEnabled,
    /// Creating a render surface or backend context failed.
    SurfaceCreationFailed(String),
    /// The underlying render target reported an error (`NotReady` or `Corrupted`).
    RenderTarget(RenderTargetError),
    /// Requested font family or fallback font could not be resolved.
    FontNotFound(String),
    /// Loading or parsing OpenType font tables failed.
    FontLoadFailed(String),
    /// No text shaper is configured on the [`Renderer`](crate::Renderer) (enable `harfbuzz`, `quartz`, or `direct2d`).
    TextShapingUnavailable,
    /// Caller supplied an invalid rendering parameter (e.g. zero bitmap dimensions or undersized pixel buffer).
    InvalidArgument(String),
    /// Underlying I/O error (e.g. saving a PNG file).
    Io(std::io::Error),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBackendEnabled => write!(
                f,
                "no 2D rendering backend enabled; enable one of `vello-cpu`, `vello`, `skia`, `quartz`, or `direct2d`, or construct `Renderer::from_parts`"
            ),
            Self::SurfaceCreationFailed(msg) => write!(f, "render surface creation failed: {msg}"),
            Self::RenderTarget(err) => write!(f, "render target error: {err:?}"),
            Self::FontNotFound(name) => write!(f, "font not found: {name}"),
            Self::FontLoadFailed(msg) => write!(f, "failed to load font: {msg}"),
            Self::TextShapingUnavailable => write!(
                f,
                "text shaping unavailable: enable the `harfbuzz` feature (or use a backend with a native text shaper)"
            ),
            Self::InvalidArgument(msg) => write!(f, "invalid render argument: {msg}"),
            Self::Io(err) => write!(f, "I/O error: {err}"),
        }
    }
}

impl std::error::Error for RenderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for RenderError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<RenderTargetError> for RenderError {
    fn from(value: RenderTargetError) -> Self {
        Self::RenderTarget(value)
    }
}
