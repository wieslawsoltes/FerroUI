use crate::PixelSize;

/// A browser WebGPU canvas surface rendered directly through a WebGPU backend
/// (such as ProGPU's JS-WebGPU binary packet bridge).
pub trait IBrowserWebGpuPlatformSurface {
    /// The browser render-target registry id of the canvas.
    fn target_id(&self) -> u32;
    /// Current canvas size in device pixels and device pixel ratio.
    fn current_size(&self) -> (PixelSize, f64);
    /// Whether the canvas has not been disposed and is ready for rendering.
    fn is_webgpu_ready(&self) -> bool;
    /// Ensures the HTML `<canvas>` backing size matches `size` before drawing.
    fn update_canvas_size(&self, size: PixelSize);
    /// Notifies the browser host that a frame of `size` / `scaling` was presented.
    fn on_frame_presented(&self, size: PixelSize, scaling: f64);
}
