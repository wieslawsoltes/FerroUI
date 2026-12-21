use crate::browser_activatable_lifetime::BrowserActivatableLifetime;
use crate::browser_app_builder::BrowserPlatformOptions;
use crate::browser_app_state::BrowserAppState;
use crate::browser_image_fetcher::BrowserImageFetcher;
use crate::browser_bitmap_decoder::BrowserBitmapDecoder;
use crate::browser_platform_lifetime_events::BrowserPlatformLifetimeEvents;
use crate::browser_platform_settings::BrowserPlatformSettings;
use crate::browser_runtime_platform::BrowserRuntimePlatform;
use crate::browser_screens::BrowserScreens;
use crate::browser_single_threaded_dispatcher_impl::BrowserSingleThreadedDispatcherImpl;
use crate::browser_system_navigation_manager::BrowserSystemNavigationManagerImpl;
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use crate::browser_window_impl::BrowserWindowImpl;
use crate::cursor::CssCursorFactory;
use crate::interop::{ferro_module, JsObject};
use crate::rendering::BrowserSharedRenderLoop;
use crate::win_stubs::BrowserIconLoader;
use ferroui_base::input::platform::{KeyGestureFormatInfo, PlatformHotkeyConfiguration};
use ferroui_base::input::{IKeyboardDevice, KeyboardDevice, PlatformScrolling};
use ferroui_base::media::imaging::{set_platform_image_fetcher, IImageFetcher};
use ferroui_base::platform::{
    set_platform_bitmap_decoder, IAsyncBitmapDecoder, ICursorFactory, IPlatformSettings, IRuntimePlatform,
    ISystemNavigationManagerImpl,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, LocatorExtensions, Size};
use ferroui_controls::application_lifetimes::IActivatableLifetime;
use ferroui_controls::platform::{
    IPlatformIconLoader, IPlatformLifetimeEventsImpl, IScreenImpl, ITopLevelImpl, ITrayIconImpl, IWindowImpl,
    IWindowingPlatform,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    // Capture the initial global object of the page.
    static GLOBAL_THIS: RefCell<Option<JsObject>> = const { RefCell::new(None) };
    static KEYBOARD: RefCell<Option<Rc<KeyboardDevice>>> = const { RefCell::new(None) };
}

/// The windowing platform of the browser.
///
/// Supports both single-view hosting (`FerroView` inside an HTML element) and
/// real multi-window hosting (`BrowserWindowImpl` creating separate browser
/// windows via `window.open`, enabled by default through
/// [`BrowserPlatformOptions::enable_browser_windows`]).
#[derive(Default)]
pub struct BrowserWindowingPlatform;

impl BrowserWindowingPlatform {
    /// The global object of the page.
    ///
    /// # Panics
    /// Panics when the browser backend has not been initialized.
    pub fn global_this() -> JsObject {
        match GLOBAL_THIS.with(|global_this| global_this.borrow().clone()) {
            Some(global_this) => global_this,
            None => panic!("Browser backend wasn't initialized. GlobalThis is null."),
        }
    }

    pub(crate) fn set_global_this(value: JsObject) {
        GLOBAL_THIS.with(|global_this| *global_this.borrow_mut() = Some(value));
    }

    /// The keyboard device of the platform.
    ///
    /// # Panics
    /// Panics when the windowing platform has not been registered.
    pub fn keyboard() -> Rc<KeyboardDevice> {
        match KEYBOARD.with(|keyboard| keyboard.borrow().clone()) {
            Some(keyboard) => keyboard,
            None => panic!("BrowserWindowingPlatform not registered."),
        }
    }

    /// Sets the keyboard device of the platform without registering the
    /// platform, for the tests of the input handler.
    #[cfg(test)]
    pub(crate) fn set_keyboard_for_unit_tests(keyboard: Option<Rc<KeyboardDevice>>) {
        KEYBOARD.with(|slot| *slot.borrow_mut() = keyboard);
    }

    /// Registers the services of the platform with the current service
    /// locator and installs the dispatcher of the browser.
    pub fn register() {
        let instance: Rc<dyn IWindowingPlatform> = Rc::new(BrowserWindowingPlatform);

        let keyboard = KeyboardDevice::new();
        KEYBOARD.with(|slot| *slot.borrow_mut() = Some(keyboard.clone()));
        let keyboard_device: Rc<dyn IKeyboardDevice> = keyboard;
        let platform_settings = BrowserPlatformSettings::new();
        #[cfg(target_arch = "wasm32")]
        let platform = crate::interop::dom_helper::get_navigator_platform(&Self::global_this());
        #[cfg(not(target_arch = "wasm32"))]
        let platform: Option<String> = None;
        let hotkeys = match platform.as_deref() {
            Some(platform) if platform.starts_with("Mac") || matches!(platform, "iPhone" | "iPad" | "iPod") => {
                PlatformHotkeyConfiguration::apple()
            }
            _ => PlatformHotkeyConfiguration::default(),
        };
        let activatable_lifetime = BrowserActivatableLifetime::new();
        let lifetime_events = BrowserPlatformLifetimeEvents::new();
        let app_state = BrowserAppState::new();
        let system_navigation_manager = Rc::new(BrowserSystemNavigationManagerImpl::default());
        let locator = FerroLocator::current_mutable();
        locator
            .bind::<dyn IRuntimePlatform>()
            .to_singleton::<BrowserRuntimePlatform>(|instance| instance)
            .bind::<dyn ICursorFactory>()
            .to_singleton::<CssCursorFactory>(|instance| instance)
            .bind::<dyn IKeyboardDevice>()
            .to_constant(keyboard_device)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings.clone())
            // The scrolling of the platform of the user agent (#1844), asked when scrolling first
            // needs it: the target of a browser build does not tell the system.
            .bind::<PlatformScrolling>()
            .to_func({
                let settings = platform_settings.clone();
                move || Some(Rc::new(settings.scrolling()))
            })
            // With their concrete types, for the callbacks of the page: they
            // only go to the services of this backend.
            .bind_to_self(platform_settings)
            .bind::<dyn ISystemNavigationManagerImpl>()
            .to_constant(system_navigation_manager.clone())
            .bind_to_self(system_navigation_manager)
            // Created on first use, as the screens subscribe to the changes of the page.
            .bind::<dyn IScreenImpl>()
            .to_func(|| Some(BrowserScreens::instance() as Rc<dyn IScreenImpl>))
            .bind::<BrowserScreens>()
            .to_func(|| Some(BrowserScreens::instance()))
            .bind::<dyn IWindowingPlatform>()
            .to_constant(instance)
            .bind::<dyn IPlatformIconLoader>()
            .to_singleton::<BrowserIconLoader>(|instance| instance)
            .bind_to_self(Rc::new(hotkeys))
            .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Cmd", "Ctrl", "Alt", "Shift")))
            .bind::<dyn IActivatableLifetime>()
            .to_constant(activatable_lifetime.clone())
            .bind_to_self(activatable_lifetime)
            .bind::<dyn IPlatformLifetimeEventsImpl>()
            .to_constant(lifetime_events.clone())
            .bind_to_self(lifetime_events)
            .bind_to_self(app_state);
        // The fetch() fetcher of http and https images, created by the first such image (#1906),
        // after a fetcher the application binds in the locator. A hook only the loading of a bitmap
        // image reads, so that a module that loads none keeps none of it (docs/binary-size.md,
        // section 4.36).
        set_platform_image_fetcher(|| Some(Rc::new(BrowserImageFetcher) as Rc<dyn IImageFetcher>));
        // The decoder of images in a web worker, created by the first image decoded without
        // threads (#1908): a hook only the decoding of a bitmap image reads, so that a module that
        // decodes no image keeps none of it (docs/binary-size.md, section 4.36).
        set_platform_bitmap_decoder(|| Some(Rc::new(BrowserBitmapDecoder) as Rc<dyn IAsyncBitmapDecoder>));

        Dispatcher::initialize_ui_thread_dispatcher(BrowserSingleThreadedDispatcherImpl::new());

        // The render thread of a module built with threads. Upstream starts
        // its render worker before the platform is set up and waits for it;
        // here it is started when the dispatcher exists (the thread wakes it
        // up) and before anything asks for the render loop, and nobody
        // waits: a view created before the thread has reported itself is
        // not ready until it has. Without threads this does nothing.
        let options = FerroLocator::current().get_service::<BrowserPlatformOptions>();
        if options.as_ref().is_none_or(|options| options.render_thread) {
            BrowserSharedRenderLoop::start_render_thread();
        }

        if let Some(options) = options {
            if options.register_ferro_service_worker {
                let sw_path = ferro_module::resolve_service_worker_path();
                ferro_module::register_service_worker(sw_path, options.ferro_service_worker_scope.as_deref());
            }
        }
    }
}

impl IWindowingPlatform for BrowserWindowingPlatform {
    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        let enabled = FerroLocator::current()
            .get_service::<BrowserPlatformOptions>()
            .is_none_or(|opts| opts.enable_browser_windows);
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
    use ferroui_base::rendering::testing::ManualRenderLoop;
    use ferroui_base::rendering::IRenderLoop;
    use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
    use std::sync::Arc;

    fn start_test_app() -> UnitTestApplicationScope {
        let app = UnitTestApplication::start(TestServices::new());
        let render_loop: Arc<dyn IRenderLoop> = ManualRenderLoop::new();
        FerroLocator::current_mutable().bind_to_self(Rc::new(render_loop));
        app
    }

    #[test]
    fn there_is_no_tray_icon() {
        assert!(BrowserWindowingPlatform.create_tray_icon().is_none());
    }

    #[test]
    fn windows_are_created_by_default() {
        let _app = start_test_app();
        let window = BrowserWindowingPlatform.create_window();
        assert!(window.as_any().downcast_ref::<BrowserWindowImpl>().is_some());
        window.dispose();
    }

    #[test]
    #[should_panic(expected = "Browser doesn't support windowing platform")]
    fn windows_cannot_be_created_when_explicitly_disabled() {
        let _app = start_test_app();
        let mut opts = BrowserPlatformOptions::default();
        opts.enable_browser_windows = false;
        FerroLocator::current_mutable().bind_to_self(Rc::new(opts));
        BrowserWindowingPlatform.create_window();
    }

    #[test]
    #[should_panic(expected = "Browser doesn't support embeddable windowing platform")]
    fn embeddable_windows_cannot_be_created() {
        BrowserWindowingPlatform.create_embeddable_window();
    }

    #[test]
    fn z_order_is_supported_for_browser_windows() {
        let _app = start_test_app();
        let w1 = BrowserWindowingPlatform.create_window();
        let w2 = BrowserWindowingPlatform.create_window();
        let mut z = [0_i64; 2];
        BrowserWindowingPlatform.get_windows_z_order(&[w1.clone(), w2.clone()], &mut z);
        assert!(z[1] > z[0]);
        w1.dispose();
        w2.dispose();
    }
}
