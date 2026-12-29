use crate::{DawnError, DawnTextureInfo, DawnTextureUsage};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurfaceRenderTarget;
use ferroui_rendering_contracts::PixelSize;
use std::rc::Rc;

/// A Dawn render target bound to a platform surface.
///
/// Mirrors `IVulkanRenderTarget`.
pub trait IDawnRenderTarget: IPlatformRenderSurfaceRenderTarget {
    /// Starts rendering a frame and returns a session holding the target texture.
    ///
    /// # Panics
    /// Panics if the surface texture cannot be acquired or configured. Prefer
    /// [`try_begin_draw`](Self::try_begin_draw) when handling recoverable surface loss or resize.
    fn begin_draw(&self) -> Rc<dyn IDawnRenderSession> {
        match self.try_begin_draw() {
            Ok(session) => session,
            Err(error) => panic!("{error}"),
        }
    }

    /// Fallible variant of [`begin_draw`](Self::begin_draw) allowing callers to react cleanly to
    /// temporary unavailability or surface/device loss.
    fn try_begin_draw(&self) -> Result<Rc<dyn IDawnRenderSession>, DawnError>;

    /// Requests additional [`DawnTextureUsage`] flags beyond the default Graphite set
    /// (`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC | COPY_DST`). Takes effect on the next
    /// surface configuration or texture allocation.
    fn request_texture_usage(&self, usage: DawnTextureUsage) {
        let _ = usage;
    }

    /// Releases the render target and its owned surface resources.
    fn dispose(&self);
}

/// One frame being rendered to a Dawn surface. Disposing the session finishes and presents the
/// frame.
///
/// Mirrors `IVulkanRenderSession`.
pub trait IDawnRenderSession {
    /// Scaling factor from logical units to device pixels.
    fn scaling(&self) -> f64;

    /// Texture dimensions in device pixels.
    fn size(&self) -> PixelSize;

    /// Whether the texture origin is bottom-left (`false` for standard WebGPU/Dawn top-left).
    fn is_y_flipped(&self) -> bool;

    /// Descriptor of the acquired `WGPUTexture` (or `WGPUTextureView`) to render into.
    fn texture_info(&self) -> DawnTextureInfo;

    /// Whether the channels of the target texture are in RGBA order (rather than BGRA).
    fn is_rgba(&self) -> bool {
        self.texture_info().is_rgba()
    }

    /// Finishes and presents the frame. Must be idempotent when called more than once.
    fn dispose(&self);
}
