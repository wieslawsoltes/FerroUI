use super::{
    AcrylicPlatformCompensationLevels, ICursorImpl, IPopupImpl, IWindowBaseImpl, IWindowImpl, PlatformThemeVariant,
    WindowResizeReason, WindowTransparencyLevel,
};
use crate::input::{PlatformRawInputEvent, WindowDecorationsElementRole, WindowId};
use crate::system_backdrops::{PlatformSystemBackdrop, SystemBackdropSupport};
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::{Matrix, PixelPoint, Point, Rect, Size};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_platform_core::{IDisposable, IOptionalFeatureProvider, IPlatformHandle};
use std::any::Any;
use std::rc::Rc;

/// Defines a platform-specific top-level window implementation.
///
/// This is the common contract of [`IWindowImpl`] and [`IPopupImpl`].
///
/// Decoupled from `ferroui-base` and `ferroui-controls`:
/// - Emits UI-agnostic [`PlatformRawInputEvent`] values through [`input`](Self::input).
/// - Performs client-side chrome hit-testing via [`set_chrome_hit_test`](Self::set_chrome_hit_test).
/// - Exposes the accessibility root via [`set_accessibility_root`](Self::set_accessibility_root).
/// - Exposes optional platform features (including `IWin32OptionsTopLevelImpl`,
///   `IInputPane`, `IInsetsManager`, `ITextInputMethodImpl`, `IStorageProvider`, etc.)
///   through [`IOptionalFeatureProvider`].
pub trait ITopLevelImpl: IOptionalFeatureProvider + IDisposable {
    /// Stable identifier of this top-level window.
    fn window_id(&self) -> WindowId {
        WindowId::from_ptr(self as *const Self as *const ())
    }

    /// Gets the scaling factor for window positioning and sizing.
    fn desktop_scaling(&self) -> f64;

    /// Get the platform handle.
    fn handle(&self) -> Option<Rc<dyn IPlatformHandle>>;

    /// Gets the client size of the toplevel.
    fn client_size(&self) -> Size;

    /// Gets the scaling factor for the toplevel. This is used for rendering.
    fn render_scaling(&self) -> f64;

    /// The list of native platform's surfaces that can be consumed by
    /// rendering subsystems.
    fn surfaces(&self) -> Vec<std::sync::Arc<dyn IPlatformRenderSurface>>;

    /// The surfaces as the thread that renders asks for them.
    fn render_surfaces(
        &self,
    ) -> std::sync::Arc<dyn Fn() -> Vec<std::sync::Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        let surfaces = self.surfaces();
        std::sync::Arc::new(move || surfaces.clone())
    }

    /// Gets the method called when the toplevel receives raw platform input.
    fn input(&self) -> Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>>;

    /// Sets a method called when the toplevel receives raw platform input.
    fn set_input(&self, value: Option<Rc<dyn Fn(Rc<PlatformRawInputEvent>)>>);

    /// Gets the callback used by native window chrome hit-testing (e.g. Win32 `WM_NCHITTEST`
    /// or macOS title bar hit testing) to classify a client DIP point.
    fn chrome_hit_test(&self) -> Option<Rc<dyn Fn(Point) -> Option<WindowDecorationsElementRole>>> {
        None
    }

    /// Sets the callback used by native window chrome hit-testing.
    fn set_chrome_hit_test(&self, _value: Option<Rc<dyn Fn(Point) -> Option<WindowDecorationsElementRole>>>) {}

    /// Gets the callback returning the root accessibility node for OS accessibility bridges
    /// (UI Automation, AT-SPI, NSAccessibility, UIAccessibility, Android, DOM).
    fn accessibility_root(&self) -> Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>> {
        None
    }

    /// Sets the callback returning the root accessibility node for OS accessibility bridges.
    fn set_accessibility_root(&self, _value: Option<Rc<dyn Fn() -> Option<Rc<dyn IAccessibilityNode>>>>) {}

    /// Gets the method called when the toplevel requires painting.
    fn paint(&self) -> Option<Rc<dyn Fn(Rect)>>;

    /// Sets a method called when the toplevel requires painting.
    fn set_paint(&self, value: Option<Rc<dyn Fn(Rect)>>);

    /// Gets the method called when the toplevel is resized.
    fn resized(&self) -> Option<Rc<dyn Fn(Size, WindowResizeReason)>>;

    /// Sets a method called when the toplevel is resized.
    fn set_resized(&self, value: Option<Rc<dyn Fn(Size, WindowResizeReason)>>);

    /// Gets the method called when the toplevel's scaling changes.
    fn scaling_changed(&self) -> Option<Rc<dyn Fn(f64)>>;

    /// Sets a method called when the toplevel's scaling changes.
    fn set_scaling_changed(&self, value: Option<Rc<dyn Fn(f64)>>);

    /// Gets the method called when the toplevel's transparency level changes.
    fn transparency_level_changed(&self) -> Option<Rc<dyn Fn(WindowTransparencyLevel)>>;

    /// Sets a method called when the toplevel's transparency level changes.
    fn set_transparency_level_changed(&self, value: Option<Rc<dyn Fn(WindowTransparencyLevel)>>);

    /// Gets the platform-specific scene info, which is passed to the render target of the toplevel.
    fn platform_specific_scene_info(&self) -> Option<std::sync::Arc<dyn Any + Send + Sync>> {
        None
    }

    /// Gets the method called when the platform-specific scene info changes.
    fn platform_specific_scene_info_changed(&self) -> Option<Rc<dyn Fn(Option<std::sync::Arc<dyn Any + Send + Sync>>)>> {
        None
    }

    /// Sets a method called when the platform-specific scene info changes.
    fn set_platform_specific_scene_info_changed(&self, _value: Option<Rc<dyn Fn(Option<std::sync::Arc<dyn Any + Send + Sync>>)>>) {}

    /// Converts a point from screen to client coordinates.
    fn point_to_client(&self, point: PixelPoint) -> Point;

    /// Converts a point from client to screen coordinates.
    fn point_to_screen(&self, point: Point) -> PixelPoint;

    /// A continuous client-DIP to desktop transform in the coordinate space of `point_to_screen`.
    fn client_to_screen_transform(&self) -> Option<Matrix> {
        None
    }

    /// Sets the cursor associated with the toplevel; `None` stands for the default cursor.
    fn set_cursor(&self, cursor: Option<Rc<dyn ICursorImpl>>);

    /// Gets the method called when the underlying implementation is destroyed.
    fn closed(&self) -> Option<Rc<dyn Fn()>>;

    /// Sets a method called when the underlying implementation is destroyed.
    fn set_closed(&self, value: Option<Rc<dyn Fn()>>);

    /// Gets the method called when the input focus is lost.
    fn lost_focus(&self) -> Option<Rc<dyn Fn()>>;

    /// Sets a method called when the input focus is lost.
    fn set_lost_focus(&self, value: Option<Rc<dyn Fn()>>);

    /// Creates a popup that belongs to the toplevel, if the platform supports native popups.
    fn create_popup(&self) -> Option<Rc<dyn IPopupImpl>>;

    /// Creates what shows a popup that the platform of a binding made.
    #[cfg(feature = "language-binding")]
    fn create_popup_for_given(&self) -> Option<Rc<dyn IPopupImpl>> {
        self.create_popup()
    }

    /// Sets the transparency level hint of the toplevel, in order of preference.
    fn set_transparency_level_hint(&self, transparency_levels: &[WindowTransparencyLevel]);

    /// Gets the current transparency level of the toplevel.
    fn transparency_level(&self) -> WindowTransparencyLevel;

    /// Gets the acrylic compensation levels for the platform.
    fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels;

    /// Asks the platform to draw a system backdrop behind the top level (`None` removes it).
    fn set_system_backdrop(&self, _backdrop: Option<&PlatformSystemBackdrop>) -> SystemBackdropSupport {
        SystemBackdropSupport::None
    }

    /// Sets the theme variant on the frame if it should be dark or light; `None` follows the system.
    fn set_frame_theme_variant(&self, theme_variant: Option<PlatformThemeVariant>);

    /// Lets callers recover the concrete implementation type.
    fn as_any(&self) -> &dyn Any;

    /// The toplevel as a window base implementation, if it is one.
    fn as_window_base_impl(&self) -> Option<&dyn IWindowBaseImpl> {
        None
    }

    /// The toplevel as a window implementation, if it is one.
    fn as_window_impl(&self) -> Option<&dyn IWindowImpl> {
        None
    }

    /// The toplevel as a popup implementation, if it is one.
    fn as_popup_impl(&self) -> Option<&dyn IPopupImpl> {
        None
    }
}
