use super::IDrawingContextImpl;
use ferroui_graphics_contracts::platform::IReadableBitmapImpl;

/// Defines the platform-specific interface for a bitmap that can be drawn
/// into.
pub trait IRenderTargetBitmapImpl: IReadableBitmapImpl + Send + Sync {
    /// Creates a drawing context that draws into the bitmap.
    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl>;
}
