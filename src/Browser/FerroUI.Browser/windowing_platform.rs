use crate::browser_activatable_lifetime::BrowserActivatableLifetime;
use crate::browser_app_state::BrowserAppState;
use crate::browser_bitmap_decoder::BrowserBitmapDecoder;
use crate::browser_image_fetcher::BrowserImageFetcher;
use crate::browser_options::BrowserPlatformOptions;
use crate::browser_platform_lifetime_events::BrowserPlatformLifetimeEvents;
use crate::browser_platform_settings::BrowserPlatformSettings;
use crate::browser_runtime_platform::BrowserRuntimePlatform;
use crate::browser_screens::BrowserScreens;
use crate::browser_single_threaded_dispatcher_impl::BrowserSingleThreadedDispatcherImpl;
use crate::browser_system_navigation_manager::BrowserSystemNavigationManagerImpl;
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use crate::browser_window_impl::BrowserWindowImpl;
use crate::cursor::CssCursorFactory;
use crate::interop::{dom_helper, ferro_module, JsObject};
use crate::rendering::{set_fail_if_major_performance_caveat, BrowserSharedRenderLoop};
use crate::win_stubs::BrowserIconLoader;
use ferroui_geometry::Size;
use ferroui_platform_core::platform::IRuntimePlatform;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_rendering_contracts::media::imaging::{set_platform_image_fetcher, IImageFetcher};
use ferroui_rendering_contracts::platform::{set_platform_bitmap_decoder, IAsyncBitmapDecoder};
use ferroui_windowing_contracts::platform::IActivatableLifetime;
use ferroui_windowing_contracts::input::platform::{KeyGestureFormatInfo, PlatformHotkeyConfiguration};
use ferroui_windowing_contracts::platform::{
    ICursorFactory, IPlatformIconLoader, IPlatformLifetimeEventsImpl, IPlatformSettings, IScreenImpl,
    ISystemNavigationManagerImpl, ITopLevelImpl, ITrayIconImpl, IWindowImpl, IWindowingPlatform,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

ferroui_platform_core::ferro_thread_local! {
    // Capture the initial global object of the page.
    static GLOBAL_THIS: RefCell<Option<JsObject>> = const { RefCell::new(None) };
}

/// Standalone entry point for creating a [`BrowserWindowingPlatform`] without
/// `AppBuilder`, `FerroLocator` UI services, or any FerroUI rendering backend.
pub struct BrowserPlatform;

impl BrowserPlatform {
    /// Initializes the standalone browser platform with `options` and returns its
    /// [`BrowserWindowingPlatform`] instance.
    pub fn new(options: BrowserPlatformOptions) -> Rc<BrowserWindowingPlatform> {
        let instance = Rc::new(BrowserWindowingPlatform::with_options(options.clone()));
        #[cfg(target_arch = "wasm32")]
        {
            BrowserWindowingPlatform::set_global_this(dom_helper::get_global_this());
            set_fail_if_major_performance_caveat(options.fail_if_major_performance_caveat);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (&dom_helper::get_global_this, set_fail_if_major_performance_caveat);
        }
        FerroLocator::current_mutable().bind_to_self(Rc::new(options));
        BrowserWindowingPlatform::register_with_instance(instance.clone());
        instance
    }
}

/// The windowing platform of the browser.
///
/// Supports both single-view hosting (embedded canvas inside an HTML element) and
/// real multi-window hosting (`BrowserWindowImpl` creating separate browser
/// windows via `window.open`, enabled by default through
/// [`BrowserPlatformOptions::enable_browser_windows`]).
#[derive(Clone, Default)]
pub struct BrowserWindowingPlatform {
    options: Option<BrowserPlatformOptions>,
    screens: RefCell<Option<Rc<dyn IScreenImpl>>>,
    cursor_factory: RefCell<Option<Rc<dyn ICursorFactory>>>,
    platform_settings: RefCell<Option<Rc<dyn IPlatformSettings>>>,
    icon_loader: RefCell<Option<Rc<dyn IPlatformIconLoader>>>,
}

impl BrowserWindowingPlatform {
    /// Creates a browser windowing platform configured with explicit `options`.
    pub fn with_options(options: BrowserPlatformOptions) -> Self {
        Self {
            options: Some(options),
            screens: RefCell::new(None),
            cursor_factory: RefCell::new(None),
            platform_settings: RefCell::new(None),
            icon_loader: RefCell::new(None),
        }
    }

    /// Returns the browser screens service owned by this platform instance.
    pub fn screens(&self) -> Rc<dyn IScreenImpl> {
        self.screens
            .borrow_mut()
            .get_or_insert_with(|| BrowserScreens::instance() as Rc<dyn IScreenImpl>)
            .clone()
    }

    /// Returns the CSS cursor factory owned by this platform instance.
    pub fn cursor_factory(&self) -> Rc<dyn ICursorFactory> {
        self.cursor_factory
            .borrow_mut()
            .get_or_insert_with(|| Rc::new(CssCursorFactory::default()) as Rc<dyn ICursorFactory>)
            .clone()
    }

    /// Returns the browser platform settings owned by this platform instance.
    pub fn platform_settings(&self) -> Rc<dyn IPlatformSettings> {
        self.platform_settings
            .borrow_mut()
            .get_or_insert_with(|| BrowserPlatformSettings::new() as Rc<dyn IPlatformSettings>)
            .clone()
    }

    /// Returns the browser icon loader owned by this platform instance.
    pub fn icon_loader(&self) -> Rc<dyn IPlatformIconLoader> {
        self.icon_loader
            .borrow_mut()
            .get_or_insert_with(|| Rc::new(BrowserIconLoader::default()) as Rc<dyn IPlatformIconLoader>)
            .clone()
    }

    /// The global object of the page.
    ///
    /// # Panics
    /// Panics when the browser backend has not been initialized.
    pub fn global_this() -> JsObject {
        match GLOBAL_THIS.with(|global_this| global_this.borrow().clone()) {
            Some(global_this) => global_this,
            None => ferroui_platform_core::refuse!(
                State,
                JsObject::UNDEFINED,
                "Browser backend wasn't initialized. GlobalThis is null."
            ),
        }
    }

    /// Sets the captured `globalThis` object of the page.
    pub fn set_global_this(value: JsObject) {
        GLOBAL_THIS.with(|global_this| *global_this.borrow_mut() = Some(value));
    }

    /// Registers the standalone services of the platform with the current service
    /// locator and installs the dispatcher of the browser.
    pub fn register() {
        let instance = Rc::new(BrowserWindowingPlatform::default());
        Self::register_with_instance(instance);
    }

    fn register_with_instance(platform: Rc<BrowserWindowingPlatform>) {
        let instance: Rc<dyn IWindowingPlatform> = platform.clone();

        let platform_settings = BrowserPlatformSettings::new();
        let cursor_factory: Rc<dyn ICursorFactory> = Rc::new(CssCursorFactory::default());
        let icon_loader: Rc<dyn IPlatformIconLoader> = Rc::new(BrowserIconLoader::default());
        *platform.platform_settings.borrow_mut() = Some(platform_settings.clone());
        *platform.cursor_factory.borrow_mut() = Some(cursor_factory.clone());
        *platform.icon_loader.borrow_mut() = Some(icon_loader.clone());
        let activatable_lifetime = BrowserActivatableLifetime::new();
        let lifetime_events = BrowserPlatformLifetimeEvents::new();
        let app_state = BrowserAppState::new();
        let system_navigation_manager = Rc::new(BrowserSystemNavigationManagerImpl::default());
        let locator = FerroLocator::current_mutable();
        locator
            .bind::<dyn IRuntimePlatform>()
            .to_singleton::<BrowserRuntimePlatform>(|instance| instance)
            .bind::<dyn ICursorFactory>()
            .to_constant(cursor_factory)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings.clone())
            .bind_to_self(platform_settings)
            .bind::<dyn ISystemNavigationManagerImpl>()
            .to_constant(system_navigation_manager.clone())
            .bind_to_self(system_navigation_manager)
            .bind::<dyn IScreenImpl>()
            .to_func(|| Some(BrowserScreens::instance() as Rc<dyn IScreenImpl>))
            .bind::<BrowserScreens>()
            .to_func(|| Some(BrowserScreens::instance()))
            .bind::<dyn IWindowingPlatform>()
            .to_constant(instance)
            .bind::<dyn IPlatformIconLoader>()
            .to_constant(icon_loader)
            .bind::<dyn IActivatableLifetime>()
            .to_constant(activatable_lifetime.clone())
            .bind_to_self(activatable_lifetime)
            .bind::<dyn IPlatformLifetimeEventsImpl>()
            .to_constant(lifetime_events.clone())
            .bind_to_self(lifetime_events)
            .bind_to_self(app_state);

        set_platform_image_fetcher(|| Some(Rc::new(BrowserImageFetcher) as Rc<dyn IImageFetcher>));
        set_platform_bitmap_decoder(|| Some(Rc::new(BrowserBitmapDecoder) as Rc<dyn IAsyncBitmapDecoder>));

        // Command is the shortcut modifier of the browser on macOS, iOS and iPadOS.
        #[cfg(target_arch = "wasm32")]
        let is_apple = ferro_module::is_apple_platform();
        #[cfg(not(target_arch = "wasm32"))]
        let is_apple = false;

        if is_apple {
            locator
                .bind_to_self(Rc::new(PlatformHotkeyConfiguration::apple()))
                .bind_to_self(Rc::new(KeyGestureFormatInfo::apple()));
        } else {
            locator
                .bind_to_self_singleton::<PlatformHotkeyConfiguration>()
                .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Cmd", "Ctrl", "Alt", "Shift")));
        }

        Dispatcher::initialize_ui_thread_dispatcher(BrowserSingleThreadedDispatcherImpl::new());

        let options = platform
            .options
            .clone()
            .map(Rc::new)
            .or_else(|| FerroLocator::current().get_service::<BrowserPlatformOptions>());
        if options.as_ref().is_none_or(|options| options.render_thread) {
            BrowserSharedRenderLoop::start_render_thread();
        }

        #[cfg(target_arch = "wasm32")]
        if let Some(options) = options {
            if options.register_ferro_service_worker {
                let sw_path = ferro_module::resolve_service_worker_path();
                ferro_module::register_service_worker(sw_path, options.ferro_service_worker_scope.as_deref());
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = ferro_module::is_apple_platform;
    }

    fn effective_options(&self) -> BrowserPlatformOptions {
        if let Some(opts) = &self.options {
            return opts.clone();
        }
        FerroLocator::current()
            .get_service::<BrowserPlatformOptions>()
            .map(|opts| (*opts).clone())
            .unwrap_or_default()
    }
}

impl IWindowingPlatform for BrowserWindowingPlatform {
    fn supports_windows(&self) -> bool {
        self.effective_options().enable_browser_windows
    }

    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        let enabled = self.effective_options().enable_browser_windows;
        if !enabled {
            panic!(
                "Browser doesn't support windowing platform. In order to display a single-view content, set ISingleViewApplicationLifetime.MainView."
            );
        }
        BrowserWindowImpl::new()
    }

    fn create_embeddable_top_level(&self) -> Rc<dyn ITopLevelImpl> {
        BrowserTopLevelImpl::new_deferred(Size::new(800.0, 600.0))
    }

    fn create_embeddable_window(&self) -> Rc<dyn IWindowImpl> {
        panic!("Browser doesn't support embeddable windowing platform.");
    }

    fn create_tray_icon(&self) -> Option<Rc<dyn ITrayIconImpl>> {
        None
    }

    fn get_windows_z_order(&self, windows: &[Rc<dyn IWindowImpl>], z_order: &mut [i64]) {
        BrowserWindowImpl::fill_z_order(windows, z_order);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_no_tray_icon() {
        assert!(BrowserWindowingPlatform::default().create_tray_icon().is_none());
    }

    #[test]
    fn standalone_platform_creates_windows_without_app_builder() {
        let _scope = crate::test_ui_scope();
        let platform = BrowserPlatform::new(BrowserPlatformOptions::default());
        assert!(platform.supports_windows());
        let window = platform.create_window();
        assert!(window.as_any().downcast_ref::<BrowserWindowImpl>().is_some());
        window.dispose();
    }

    #[test]
    #[should_panic(expected = "Browser doesn't support windowing platform")]
    fn windows_cannot_be_created_when_explicitly_disabled() {
        let _scope = crate::test_ui_scope();
        let mut opts = BrowserPlatformOptions::default();
        opts.enable_browser_windows = false;
        let platform = BrowserPlatform::new(opts);
        assert!(!platform.supports_windows());
        platform.create_window();
    }

    #[test]
    #[should_panic(expected = "Browser doesn't support embeddable windowing platform")]
    fn embeddable_windows_cannot_be_created() {
        BrowserWindowingPlatform::default().create_embeddable_window();
    }

    #[test]
    fn z_order_is_supported_for_browser_windows() {
        let _scope = crate::test_ui_scope();
        let platform = BrowserPlatform::new(BrowserPlatformOptions::default());
        let w1 = platform.create_window();
        let w2 = platform.create_window();
        let mut z = [0_i64; 2];
        platform.get_windows_z_order(&[w1.clone(), w2.clone()], &mut z);
        assert!(z[1] > z[0]);
        w1.dispose();
        w2.dispose();
    }
}
