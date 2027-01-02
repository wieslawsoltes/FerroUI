//! FerroUI `AppBuilder` and UI integration glue for the standalone `ferroui-native`
//! macOS windowing backend (`FerroNativePlatformExtensions`, `initialize_macos_platform`,
//! `MacOSNativeMenuCommandsExt`, `Compositor`, `MediaContext` paint wrapper, implicit
//! mouse capture release on lost focus, and `NativeMenu`/`NativeDock` wiring).

use ferroui_base::{ferro_property, AttachedProperty, FerroProperty, StaticType, TypeInfo};
use ferroui_controls::{AppBuilder, NativeMenu};
#[cfg(target_os = "macos")]
use ferroui_base::input::{CaptureSource, IKeyboardDevice, IPointer, KeyboardDevice, MouseDevice};
#[cfg(target_os = "macos")]
use ferroui_base::media::MediaContext;
#[cfg(target_os = "macos")]
use ferroui_base::rendering::composition::Compositor;
#[cfg(target_os = "macos")]
use ferroui_base::rendering::FirstFramePipelines;
#[cfg(target_os = "macos")]
use ferroui_base::{FerroLocator, LocatorExtensions, Ref, Visual};
#[cfg(target_os = "macos")]
use ferroui_controls::platform::INativeMenuExporter;
#[cfg(target_os = "macos")]
use ferroui_controls::{Application, NativeDock, TopLevel};
#[cfg(target_os = "macos")]
use ferroui_native::{
    register_app_menu_quit_handler, register_default_app_menu_provider, register_extra_feature_provider,
    register_jump_list_dock_menu_hook, register_lost_focus_capture_hook, register_paint_wrapper, top_level_of,
    FerroNativePlatform, FerroNativePlatformOptions, TopLevelImpl,
};
#[cfg(target_os = "macos")]
use std::any::{Any, TypeId};
#[cfg(target_os = "macos")]
use std::cell::RefCell;
#[cfg(target_os = "macos")]
use std::rc::Rc;

/// Type tag for the attached `MacOSNativeMenuCommands.IsServicesSubmenu` property.
pub struct MacOSNativeMenuCommandsExt;

impl StaticType for MacOSNativeMenuCommandsExt {
    const TYPE: &'static TypeInfo = {
        static TYPE: TypeInfo = TypeInfo::new("MacOSNativeMenuCommands", None);
        &TYPE
    };
}

impl MacOSNativeMenuCommandsExt {
    ferro_property!(
        /// Marks a [`NativeMenu`] as the Services submenu of the macOS application menu:
        /// AppKit populates it with the system's Services items.
        pub fn is_services_submenu_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached::<MacOSNativeMenuCommandsExt, NativeMenu, _>("IsServicesSubmenu", false)
        }
    );
}

/// Convenience free-function alias for [`MacOSNativeMenuCommandsExt::is_services_submenu_property`].
pub fn is_services_submenu_property() -> &'static AttachedProperty<bool> {
    MacOSNativeMenuCommandsExt::is_services_submenu_property()
}

/// Application builder extensions for the macOS native (`FerroNative`) backend.
pub trait FerroNativePlatformExtensions {
    /// Uses the macOS native windowing platform with the [`FerroNativePlatformOptions`]
    /// registered with the builder (or the default options).
    fn use_ferro_native(&self) -> AppBuilder;

    /// Alias for [`use_ferro_native`](Self::use_ferro_native).
    fn use_osx(&self) -> AppBuilder {
        self.use_ferro_native()
    }
}

impl FerroNativePlatformExtensions for AppBuilder {
    fn use_ferro_native(&self) -> AppBuilder {
        #[cfg(target_os = "macos")]
        {
            let builder = self.clone();
            self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
                move || {
                    let options = FerroLocator::current()
                        .get_service::<FerroNativePlatformOptions>()
                        .as_deref()
                        .cloned();
                    let platform = initialize_macos_platform(options);
                    #[cfg(feature = "platform-menu")]
                    ferroui_controls::PlatformMenu::enable();

                    builder.after_setup(move |_| {
                        if let Some(app) = Application::current() {
                            if let Some(name) = app.name() {
                                ferroui_platform_core::set_application_name(Some(name));
                            }
                        }
                        platform.setup_application_name();
                        platform.setup_application_menu_exporter();
                        let dock_exporter = platform.setup_application_dock_menu_exporter();
                        wire_application_dock_menu(&dock_exporter);
                    });
                },
                "FerroNative",
            );
        }

        self.clone()
    }
}

#[cfg(target_os = "macos")]
ferroui_base::ferro_thread_local! {
    static COMPOSITOR: RefCell<Option<Rc<Compositor>>> = const { RefCell::new(None) };
}

/// Syncs `Application::current().name()` to `ferroui-native`'s application title
/// (menu bar and dock).
#[cfg(target_os = "macos")]
pub fn update_macos_application_name() {
    if let Some(app) = Application::current() {
        ferroui_platform_core::set_application_name(app.name());
    }
    FerroNativePlatform::update_application_name();
}

#[cfg(target_os = "macos")]
fn wire_application_dock_menu(dock_exporter: &Rc<ferroui_native::FerroNativeMenuExporter>) {
    let Some(app) = Application::current() else {
        return;
    };
    let exporter_for_prop = dock_exporter.clone();
    app.property_changed(move |e| {
        if e.property() == NativeDock::menu_property().as_property() {
            let menu = Application::current()
                .and_then(|app| NativeDock::get_menu(&app))
                .map(|m| m.to_model());
            exporter_for_prop.set_native_menu(menu);
        }
    })
    .detach();
    if let Some(dock_menu) = NativeDock::get_menu(&app) {
        dock_exporter.set_native_menu(Some(dock_menu.to_model()));
    }
}

/// Initializes the standalone macOS (`ferroui-native`) backend and wires all FerroUI
/// integration services:
/// - `KeyboardDevice` & `Compositor` (with `FirstFramePipelines::Prewarm`)
/// - `MediaContext::paint_with_render_pass` wrapper around `updateLayer` paint
/// - Implicit mouse-capture release on lost focus / window disable
/// - `NativeMenu` Services-submenu predicate, default app menu provider, and quit handler
/// - `JumpList` -> dock menu hook
/// - Optional AppKit printing (`macos-printing` feature)
#[cfg(target_os = "macos")]
pub fn initialize_macos_platform(options: Option<FerroNativePlatformOptions>) -> Rc<FerroNativePlatform> {
    ferroui_controls::register_services_submenu_predicate(Some(Rc::new(|menu: &Ref<NativeMenu>| {
        menu.get_value(MacOSNativeMenuCommandsExt::is_services_submenu_property())
    })));

    register_default_app_menu_provider(Some(Rc::new(|| {
        let app = Application::current()?;
        NativeMenu::get_menu(&app).map(|m| m.to_model())
    })));

    register_app_menu_quit_handler(Some(Rc::new(|| {
        let lifetime = Application::current().and_then(|app| app.application_lifetime());
        let Some(lifetime) = lifetime else {
            return;
        };
        if let Some(lifetime) = lifetime.as_classic_desktop_style_application_lifetime() {
            lifetime.try_shutdown(0);
        } else if let Some(controlled_lifetime) = lifetime.as_controlled_application_lifetime() {
            controlled_lifetime.shutdown(0);
        }
    })));

    register_paint_wrapper(Some(Rc::new(|body: &mut dyn FnMut()| {
        MediaContext::instance().paint_with_render_pass(body);
    })));

    register_lost_focus_capture_hook(Some(Rc::new(|top_level: &TopLevelImpl, implicit_only: bool| {
        let mouse = MouseDevice::primary();
        if !implicit_only {
            mouse.platform_capture_lost();
            return;
        }
        let pointer = mouse.pointer();
        let Some(captured) = pointer.captured() else {
            return;
        };
        let captured: Ref<Visual> = captured.upcast();
        let owned_by_top_level = TopLevel::get_top_level(Some(&captured))
            .and_then(|tl| tl.platform_impl())
            .and_then(|platform_impl| top_level_of(&*platform_impl).cloned())
            .is_some_and(|owner| std::ptr::eq(&*owner, top_level));
        if pointer.capture_source() == CaptureSource::Implicit && owned_by_top_level {
            mouse.platform_capture_lost();
        }
    })));

    register_jump_list_dock_menu_hook(Some(Rc::new(|menu| {
        if let Some(platform) = FerroLocator::current().get_service::<FerroNativePlatform>() {
            if let Some(exporter) = platform.dock_menu_exporter() {
                exporter.set_native_menu(menu);
                return true;
            }
        }
        false
    })));

    let options = options.unwrap_or_default();
    let platform = FerroNativePlatform::initialize_standalone(options);

    let locator = FerroLocator::current_mutable();
    if FerroLocator::current().get_service::<dyn IKeyboardDevice>().is_none() {
        let keyboard: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard);
    }

    ferroui_base::ensure_platform_core_hooks();
    let compositor = Compositor::new(platform.platform_graphics(), true);
    if FirstFramePipelines::current() == FirstFramePipelines::Prewarm {
        compositor.prepare_render_interface();
    }
    COMPOSITOR.with(|slot| *slot.borrow_mut() = Some(compositor.clone()));
    locator.bind_to_self(compositor);

    register_extra_feature_provider(Rc::new(|_top_level: &TopLevelImpl, feature_type: TypeId| {
        if feature_type == TypeId::of::<Compositor>() {
            return COMPOSITOR
                .with(|slot| slot.borrow().clone())
                .map(|c| c as Rc<dyn Any>);
        }
        None
    }));

    #[cfg(feature = "macos-printing")]
    crate::macos_printing::register_macos_print_provider();

    platform
}
