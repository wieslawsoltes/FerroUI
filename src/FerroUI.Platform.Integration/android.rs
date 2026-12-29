//! FerroUI `AppBuilder` and UI integration glue for [`ferroui_android`].
//!
//! Wires `ferroui-android` into `ferroui_controls::AppBuilder`, `EmbeddableControlRoot`,
//! `ApplicationLifetime`, `Compositor`, `KeyboardDevice`, `PlatformScrolling`, `PlatformMenu`,
//! and `AutomationPeer` accessibility without creating any dependency from `ferroui-android`
//! on `ferroui-base`, `ferroui-controls`, `ferroui-skia`, `ferroui-harfbuzz`, or `ferroui-printing`.

use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
use ferroui_base::Ref;
use ferroui_controls::application_lifetimes::{
    IActivityApplicationLifetime, IApplicationLifetime, ISingleViewApplicationLifetime,
};
use ferroui_controls::Control;
#[cfg(target_os = "android")]
use ferroui_controls::{application_lifetimes::ISingleTopLevelApplicationLifetime, TopLevel};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

pub use ferroui_android::{AndroidPlatformOptions, AndroidRenderingMode, KeyboardShortcut};

/// The lifetime of an Android application: every main activity asks the
/// factory for its main view.
#[derive(Default)]
pub struct ApplicationLifetime {
    main_view: RefCell<Option<Ref<Control>>>,
    main_view_factory: RefCell<Option<Rc<dyn Fn() -> Ref<Control>>>>,
}

impl ApplicationLifetime {
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }
}

impl IApplicationLifetime for ApplicationLifetime {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_single_view_application_lifetime(&self) -> Option<&dyn ISingleViewApplicationLifetime> {
        Some(self)
    }

    fn as_activity_application_lifetime(&self) -> Option<&dyn IActivityApplicationLifetime> {
        Some(self)
    }

    #[cfg(target_os = "android")]
    fn as_single_top_level_application_lifetime(&self) -> Option<&dyn ISingleTopLevelApplicationLifetime> {
        Some(self)
    }
}

#[cfg(target_os = "android")]
impl ISingleTopLevelApplicationLifetime for ApplicationLifetime {
    fn top_level(&self) -> Option<Ref<TopLevel>> {
        ferroui_android::FerroActivity::current_main_activity()?.view()?.top_level()
    }
}

impl IActivityApplicationLifetime for ApplicationLifetime {
    fn main_view_factory(&self) -> Option<Rc<dyn Fn() -> Ref<Control>>> {
        self.main_view_factory.borrow().clone()
    }

    fn set_main_view_factory(&self, value: Option<Rc<dyn Fn() -> Ref<Control>>>) {
        let previous = self.main_view_factory.replace(value);
        drop(previous);
    }
}

impl ISingleViewApplicationLifetime for ApplicationLifetime {
    fn main_view(&self) -> Option<Ref<Control>> {
        self.main_view.borrow().clone()
    }

    fn set_main_view(&self, value: Option<Ref<Control>>) {
        let previous = self.main_view.replace(value.clone());
        drop(previous);

        if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::ANDROID_PLATFORM) {
            logger.log(
                None,
                "ISingleViewApplicationLifetime.MainView is not fully supported on Android. \
                 Consider setting IActivityApplicationLifetime.MainViewFactory.",
            );
        }
        match value {
            Some(main_view) => self.set_main_view_factory(Some(Rc::new(move || main_view.clone()))),
            None => self.set_main_view_factory(None),
        }
    }
}

#[cfg(target_os = "android")]
pub use imp::{
    current_android_lifetime, initialize_android_platform, on_load, AndroidApplicationExtensions,
    FerroAndroidApplicationExt, FerroViewExt,
};

#[cfg(target_os = "android")]
mod imp {
    use super::{ApplicationLifetime, KeyboardShortcut};
    use ferroui_android::platform::TopLevelImpl;
    use ferroui_android::{
        clear_android_extra_feature_providers, on_load_standalone, register_android_content_eq_hook,
        register_android_extra_feature_provider, register_android_keyboard_shortcuts_hook,
        register_android_main_view_factory, register_android_memory_trim_hook, register_android_move_focus_next_hook,
        register_android_redraw_needed_async_hook, register_android_view_host_factory, AndroidOverscrollEffect,
        AndroidPlatform, AndroidRuntimePlatformServices, AndroidSpellChecker, FerroAndroidApplication, FerroView,
        IAndroidViewHost,
    };
    use ferroui_base::input::{
        IKeyboardDevice, InputElement, KeyGesture, KeyboardDevice, NavigationDirection, OverscrollEffect,
        PlatformScrolling, ScrollPhysicsKind, WindowId,
    };
    use ferroui_base::rendering::composition::Compositor;
    use ferroui_base::rendering::FirstFramePipelines;
    use ferroui_base::{BoxedValue, FerroLocator, Ref, StyledElement};
    use ferroui_controls::application_lifetimes::IActivityApplicationLifetime;
    use ferroui_controls::automation::peers::ControlAutomationPeer;
    use ferroui_controls::automation::{accessibility_node_for_peer, AutomationProperties};
    use ferroui_controls::embedding::EmbeddableControlRoot;
    use ferroui_controls::platform::ITopLevelImpl;
    use ferroui_controls::primitives::AccessText;
    use ferroui_controls::{AppBuilder, ContentControl, Control, HotKeyManager, MenuItem, PlatformMenu, TopLevel};
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::rc::Rc;
    use std::sync::OnceLock;

    static BUILD: OnceLock<fn() -> AppBuilder> = OnceLock::new();

    ferroui_platform_core::ferro_thread_local! {
        static LIFETIME: RefCell<Option<Rc<ApplicationLifetime>>> = const { RefCell::new(None) };
        static COMPOSITOR: RefCell<Option<Rc<Compositor>>> = const { RefCell::new(None) };
    }

    /// Returns the active Android [`ApplicationLifetime`], if created.
    pub fn current_android_lifetime() -> Option<Rc<ApplicationLifetime>> {
        LIFETIME.with(|lifetime| lifetime.borrow().clone())
    }

    /// Extension methods on [`FerroAndroidApplication`] providing access to [`ApplicationLifetime`].
    pub trait FerroAndroidApplicationExt {
        /// The lifetime of the application; `None` before it was created.
        fn lifetime() -> Option<Rc<ApplicationLifetime>>;
    }

    impl FerroAndroidApplicationExt for FerroAndroidApplication {
        fn lifetime() -> Option<Rc<ApplicationLifetime>> {
            current_android_lifetime()
        }
    }

    struct AndroidViewHost {
        root: Ref<EmbeddableControlRoot>,
    }

    impl IAndroidViewHost for AndroidViewHost {
        fn invalidate_measure(&self) {
            self.root.invalidate_measure();
        }

        fn start_rendering(&self) {
            self.root.start_rendering();
        }

        fn stop_rendering(&self) {
            self.root.stop_rendering();
        }

        fn content(&self) -> Option<BoxedValue> {
            self.root.content()
        }

        fn set_content(&self, value: Option<BoxedValue>) {
            self.root.set_content(value);
        }

        fn dispose(&self) {
            self.root.dispose();
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// UI framework extension methods on [`FerroView`].
    pub trait FerroViewExt {
        /// The top-level of the view; `None` once the view is disposed.
        fn top_level(&self) -> Option<Ref<TopLevel>>;

        /// The number of the virtual view that stands for a control in the
        /// accessibility tree of the view.
        fn accessibility_virtual_view_id(&self, control: &Control) -> i32;
    }

    impl FerroViewExt for FerroView {
        fn top_level(&self) -> Option<Ref<TopLevel>> {
            self.view_host()
                .and_then(|host| host.as_any().downcast_ref::<AndroidViewHost>().map(|h| h.root.clone()))
                .map(|root| root.upcast())
        }

        fn accessibility_virtual_view_id(&self, control: &Control) -> i32 {
            let peer = ControlAutomationPeer::create_peer_for_element(control);
            let node = accessibility_node_for_peer(&peer);
            self.accessibility_virtual_view_id_for_node(&node)
        }
    }

    /// The label of a shortcut of an element: its automation name, else the text of its header or its
    /// content, without the access key marker.
    fn shortcut_label(element: &Ref<StyledElement>) -> Option<String> {
        if let Some(name) = AutomationProperties::get_name(element).filter(|name| !name.trim().is_empty()) {
            return Some(name);
        }
        let text = if let Some(item) = element.cast::<MenuItem>() {
            item.header().and_then(|header| header.downcast_ref::<String>().cloned())
        } else if let Some(control) = element.cast::<ContentControl>() {
            control.content().and_then(|content| content.downcast_ref::<String>().cloned())
        } else {
            None
        };
        AccessText::remove_access_key_marker(text.as_deref()).filter(|text| !text.trim().is_empty())
    }

    /// The keyboard shortcuts of a top level for the shortcuts helper.
    fn keyboard_shortcuts(top_level: &TopLevel) -> Vec<KeyboardShortcut> {
        let mut shortcuts: Vec<KeyboardShortcut> = Vec::new();
        let mut seen: Vec<KeyGesture> = Vec::new();
        for element in top_level.get_logical_descendants() {
            let Some(input) = element.cast::<InputElement>() else { continue };
            if !input.is_effectively_enabled() {
                continue;
            }
            let menu_item = element.cast::<MenuItem>();
            // Items of a closed menu are not shown, but their accelerators work.
            if menu_item.is_none() && !input.is_effectively_visible() {
                continue;
            }
            let gesture = HotKeyManager::get_hot_key(&element)
                .or_else(|| menu_item.as_ref().and_then(|item| item.input_gesture()));
            let Some(gesture) = gesture else { continue };
            if seen.contains(&gesture) {
                continue;
            }
            let Some(label) = shortcut_label(&element) else { continue };
            if let Some(shortcut) = KeyboardShortcut::new(label, gesture) {
                seen.push(gesture);
                shortcuts.push(shortcut);
            }
        }
        shortcuts
    }

    /// Initializes the Android platform along with FerroUI's compositor, input, scrolling,
    /// view host, accessibility, and menu hooks.
    pub fn initialize_android_platform() {
        AndroidPlatform::initialize();

        let keyboard_device: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        let locator = FerroLocator::current_mutable();
        locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard_device);

        if let Some(android_settings) = AndroidPlatform::settings() {
            locator.bind::<PlatformScrolling>().to_func(move || {
                let info = android_settings.scrolling_info();
                if !info.has_context {
                    return Some(Rc::new(PlatformScrolling::STANDARD));
                }
                let overscroll_effect = match info.overscroll_effect {
                    AndroidOverscrollEffect::None => OverscrollEffect::None,
                    AndroidOverscrollEffect::Glow => OverscrollEffect::Glow,
                    AndroidOverscrollEffect::Stretch => OverscrollEffect::Stretch,
                };
                Some(Rc::new(PlatformScrolling {
                    physics: ScrollPhysicsKind::Android,
                    overscroll_effect,
                    fling_velocity_range: info.fling_velocity_range,
                }))
            });
        }

        ferroui_base::ensure_platform_core_hooks();
        let compositor = Compositor::new(AndroidPlatform::graphics(), false);
        if FirstFramePipelines::current() == FirstFramePipelines::Prewarm {
            compositor.prepare_render_interface();
        }
        COMPOSITOR.with(|slot| *slot.borrow_mut() = Some(compositor.clone()));
        locator.bind_to_self(compositor);

        PlatformMenu::enable();

        register_android_view_host_factory(Some(Rc::new(|view: &Rc<TopLevelImpl>| {
            let top_level_impl: Rc<dyn ITopLevelImpl> = view.clone();
            let root = EmbeddableControlRoot::with_impl(top_level_impl);
            root.prepare();
            let peer = ControlAutomationPeer::create_peer_for_element(&root);
            let root_node = Some(accessibility_node_for_peer(&peer));
            let host: Rc<dyn IAndroidViewHost> = Rc::new(AndroidViewHost { root });
            (host, root_node)
        })));

        register_android_main_view_factory(Some(Rc::new(|| {
            current_android_lifetime()
                .and_then(|lifetime| lifetime.main_view_factory())
                .map(|factory| Control::boxed(factory()))
        })));

        register_android_content_eq_hook(Some(Rc::new(|a: &BoxedValue, b: &BoxedValue| {
            match (Control::from_boxed(a), Control::from_boxed(b)) {
                (Some(a), Some(b)) => a == b,
                (None, None) => Rc::ptr_eq(a, b),
                _ => false,
            }
        })));

        register_android_memory_trim_hook(Some(Rc::new(|level| {
            Compositor::request_memory_trim(level);
        })));

        register_android_keyboard_shortcuts_hook(Some(Rc::new(|view: &FerroView| {
            let Some(top_level) = view.top_level() else {
                return Vec::new();
            };
            keyboard_shortcuts(&top_level)
        })));

        clear_android_extra_feature_providers();
        register_android_extra_feature_provider(Rc::new(|_top_level: &TopLevelImpl, feature_type: TypeId| {
            if feature_type == TypeId::of::<Compositor>() {
                let compositor = COMPOSITOR
                    .with(|slot| slot.borrow().clone())
                    .expect("Android backend wasn't initialized. Make sure use_android() was executed.");
                return Some(Rc::new(compositor));
            }
            None
        }));

        #[cfg(feature = "android-printing")]
        crate::android_printing::register_android_print_provider();

        register_android_redraw_needed_async_hook(Some(Rc::new(
            |_top_level: &TopLevelImpl, drawing_finished: Box<dyn FnOnce() + Send>| {
                let Some(compositor) = COMPOSITOR.with(|slot| slot.borrow().clone()) else {
                    return false;
                };
                compositor
                    .request_commit_async()
                    .rendered()
                    .on_completed(move || drawing_finished());
                compositor.render_loop().request_frame_out_of_turn();
                true
            },
        )));

        register_android_move_focus_next_hook(Some(Rc::new(|window_id: WindowId| {
            if let Some(focus_manager) = TopLevel::from_window_id(window_id).map(|tl| tl.focus_manager()) {
                focus_manager.try_move_focus(NavigationDirection::Next, None);
            }
        })));
    }

    fn init_android_app() {
        let Some(build) = BUILD.get() else {
            panic!("The library has no application: write `ferroui_platform_integration::android_application!(build)`.");
        };
        let builder = build();
        let lifetime = ApplicationLifetime::new();
        LIFETIME.with(|slot| *slot.borrow_mut() = Some(lifetime.clone()));
        builder.setup_with_lifetime(lifetime);
    }

    /// Loads the library and registers `build` (`fn() -> AppBuilder`) for `FerroApplication.onCreate`.
    ///
    /// # Safety
    /// `vm` is the pointer the Java virtual machine passed to `JNI_OnLoad`.
    pub unsafe fn on_load(vm: *mut c_void, build: fn() -> AppBuilder) -> i32 {
        let _ = BUILD.set(build);
        // SAFETY: `vm` is forwarded directly from `JNI_OnLoad`.
        unsafe { on_load_standalone(vm, init_android_app) }
    }

    /// Selects the Android platform for an application.
    pub trait AndroidApplicationExtensions {
        /// Uses the Android platform, with the [`AndroidPlatformOptions`]
        /// registered with the builder or the default ones. When the `android-skia`
        /// feature of `ferroui-platform-integration` is enabled, also configures
        /// HarfBuzz and Skia.
        fn use_android(&self) -> AppBuilder;

        /// Registers the notification manager of the system as the notification service of the
        /// application once the platform services are set up.
        fn use_platform_app_notifications(&self) -> AppBuilder;

        /// Registers the dynamic shortcuts of the launcher as the jump list service of the
        /// application once the platform services are set up.
        fn use_platform_jump_list(&self) -> AppBuilder;

        /// Registers the spell checker of the system as the spell checker of the application
        /// once the platform services are set up.
        fn use_platform_spell_checker(&self) -> AppBuilder;
    }

    impl AndroidApplicationExtensions for AppBuilder {
        fn use_android(&self) -> AppBuilder {
            let builder = self
                .use_runtime_platform_subsystem(
                    || AndroidRuntimePlatformServices::register(None),
                    "AndroidRuntimePlatform",
                )
                .use_windowing_subsystem(initialize_android_platform, "Android");
            #[cfg(feature = "android-skia")]
            let builder = {
                use crate::{HarfBuzzApplicationExtensions, SkiaApplicationExtensions};
                builder.use_harfbuzz().use_skia()
            };
            // The system back reaches the application only through the back navigation of the
            // top levels (the back callback of API 33 is registered while one takes a back,
            // #1825), so it is in use from the start.
            builder.with_back_navigation().with_controls_text_scaling()
        }

        fn use_platform_app_notifications(&self) -> AppBuilder {
            self.after_platform_services_setup(|_| {
                ferroui_android::platform::AndroidAppNotificationManager::register();
            })
        }

        fn use_platform_jump_list(&self) -> AppBuilder {
            self.after_platform_services_setup(|_| {
                ferroui_android::platform::AndroidJumpList::register();
            })
        }

        fn use_platform_spell_checker(&self) -> AppBuilder {
            self.after_platform_services_setup(|_| {
                AndroidSpellChecker::register();
            })
        }
    }
}

/// Makes a shared library the native side of an Android FerroUI application.
///
/// `$build` is a function that returns the application builder (`fn() -> AppBuilder`),
/// usually `AppBuilder::configure::<App>().use_android()`. The macro exports `JNI_OnLoad`.
#[macro_export]
macro_rules! android_application {
    ($build:expr) => {
        /// Called by the Java virtual machine when the library is loaded.
        ///
        /// # Safety
        /// Called by the virtual machine only, with its own pointer.
        #[cfg(target_os = "android")]
        #[no_mangle]
        pub unsafe extern "system" fn JNI_OnLoad(
            vm: *mut ::std::ffi::c_void,
            _reserved: *mut ::std::ffi::c_void,
        ) -> i32 {
            // SAFETY: `vm` is the pointer the virtual machine passes to this function.
            unsafe { $crate::android::on_load(vm, $build) }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lifetime_is_a_single_view_and_an_activity_lifetime() {
        let lifetime = ApplicationLifetime::new();
        let lifetime: &dyn IApplicationLifetime = &*lifetime;

        assert!(lifetime.as_single_view_application_lifetime().is_some());
        assert!(lifetime.as_activity_application_lifetime().is_some());
        assert!(lifetime.as_controlled_application_lifetime().is_none());
        assert!(lifetime.as_classic_desktop_style_application_lifetime().is_none());
    }

    #[test]
    fn a_lifetime_starts_without_a_view_and_without_a_factory() {
        let lifetime = ApplicationLifetime::new();

        assert!(lifetime.main_view().is_none());
        assert!(lifetime.main_view_factory().is_none());
    }

    #[test]
    fn clearing_the_main_view_clears_the_factory() {
        let lifetime = ApplicationLifetime::new();
        lifetime.set_main_view_factory(Some(Rc::new(|| panic!("not called"))));

        lifetime.set_main_view(None);

        assert!(lifetime.main_view_factory().is_none());
    }
}
