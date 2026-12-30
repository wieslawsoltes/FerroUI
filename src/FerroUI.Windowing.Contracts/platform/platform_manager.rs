use super::{ITopLevelImpl, ITrayIconImpl, IWindowImpl, IWindowingPlatform};
use ferroui_platform_core::{Disposable, FerroLocator, IDisposable, LocatorExtensions};
use std::cell::Cell;
use std::rc::Rc;

ferroui_platform_core::ferro_thread_local! {
    static DESIGNER_MODE: Cell<bool> = const { Cell::new(false) };
}

/// Creates the platform implementations of windows and other top-levels
/// through the registered [`IWindowingPlatform`].
pub struct PlatformManager;

impl PlatformManager {
    /// Enters the designer mode, in which windows are created as
    /// embeddable windows and no tray icons are created. Disposing the
    /// returned value leaves the mode.
    pub fn designer_mode() -> Rc<dyn IDisposable> {
        DESIGNER_MODE.set(true);
        Disposable::create(|| DESIGNER_MODE.set(false))
    }

    /// Whether the designer mode is entered. For a binding of another language.
    #[doc(hidden)]
    pub fn is_designer_mode() -> bool {
        DESIGNER_MODE.get()
    }

    /// Enters or leaves the designer mode. For a binding of another language.
    #[doc(hidden)]
    pub fn set_is_designer_mode(value: bool) {
        DESIGNER_MODE.set(value);
    }

    pub fn set_designer_scaling_factor(_factor: f64) {}

    /// Creates a tray icon, if a windowing platform is registered and it supports them.
    pub fn create_tray_icon() -> Option<Rc<dyn ITrayIconImpl>> {
        if DESIGNER_MODE.get() {
            None
        } else {
            FerroLocator::current().get_service::<dyn IWindowingPlatform>()?.create_tray_icon()
        }
    }

    /// Whether the registered windowing platform supports creating top-level windows.
    pub fn supports_windows() -> bool {
        FerroLocator::current()
            .get_service::<dyn IWindowingPlatform>()
            .is_some_and(|platform| platform.supports_windows())
    }

    /// Creates a window.
    ///
    /// # Panics
    /// Panics when no windowing platform is registered.
    pub fn create_window() -> Rc<dyn IWindowImpl> {
        let platform = FerroLocator::current().get_required_service::<dyn IWindowingPlatform>();

        if DESIGNER_MODE.get() {
            platform.create_embeddable_window()
        } else {
            platform.create_window()
        }
    }

    /// Creates a window that can be embedded into a foreign window.
    ///
    /// # Panics
    /// Panics when no windowing platform is registered.
    pub fn create_embeddable_window() -> Rc<dyn IWindowImpl> {
        let platform = FerroLocator::current().get_required_service::<dyn IWindowingPlatform>();
        platform.create_embeddable_window()
    }

    /// Creates a top-level that can be embedded into a foreign window.
    ///
    /// # Panics
    /// Panics when no windowing platform is registered.
    pub fn create_embeddable_top_level() -> Rc<dyn ITopLevelImpl> {
        let platform = FerroLocator::current().get_required_service::<dyn IWindowingPlatform>();
        platform.create_embeddable_top_level()
    }
}
