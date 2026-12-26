//! What an input backend asks of the screen (the port of
//! `IScreenInfoProvider.cs`).

use ferroui_geometry::Size;
use ferroui_graphics_contracts::platform::ISurfaceOrientation;
use ferroui_windowing_contracts::input::WindowId;

pub trait IScreenInfoProvider {
    fn scaled_size(&self) -> Size;

    /// The identifier of the hosting top-level window for stamping raw input events.
    fn window_id(&self) -> WindowId {
        WindowId(0)
    }

    /// The screen as one that has an orientation (the reference tests the
    /// type).
    fn as_surface_orientation(&self) -> Option<&dyn ISurfaceOrientation> {
        None
    }
}
