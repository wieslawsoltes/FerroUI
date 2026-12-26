//! Shared macOS `AppBuilder` wiring for `ferroui-native` integration tests.
//!
//! Kept local to `tests/common` instead of enabling `ferroui-platform-integration/macos`
//! in `[dev-dependencies]`, because `ferroui-native` links `libferro_native_osx.a` with
//! `static:+whole-archive` and a dev-dependency cycle back to `ferroui-native` causes
//! duplicate native symbols when linking `ferroui-native` unit tests (`--lib`).

#![cfg(target_os = "macos")]

use ferroui_base::input::{CaptureSource, IKeyboardDevice, IPointer, KeyboardDevice, MouseDevice};
use ferroui_base::media::MediaContext;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::FirstFramePipelines;
use ferroui_base::{FerroLocator, LocatorExtensions, Ref, Visual};
use ferroui_controls::{AppBuilder, Application, NativeMenu, TopLevel};
use ferroui_native::{
    register_default_app_menu_provider, register_extra_feature_provider, register_lost_focus_capture_hook,
    register_paint_wrapper, top_level_of, FerroNativePlatform, FerroNativePlatformOptions, TopLevelImpl,
};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static COMPOSITOR: RefCell<Option<Rc<Compositor>>> = const { RefCell::new(None) };
}

pub trait FerroNativePlatformExtensions {
    fn use_ferro_native(&self) -> AppBuilder;
}

impl FerroNativePlatformExtensions for AppBuilder {
    fn use_ferro_native(&self) -> AppBuilder {
        let builder = self.clone();
        self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            move || {
                let options = FerroLocator::current()
                    .get_service::<FerroNativePlatformOptions>()
                    .as_deref()
                    .cloned();
                let platform = initialize_macos_platform(options);

                builder.after_setup(move |_| {
                    if let Some(app) = Application::current() {
                        if let Some(name) = app.name() {
                            ferroui_platform_core::set_application_name(Some(name));
                        }
                    }
                    platform.setup_application_name();
                    platform.setup_application_menu_exporter();
                    let _ = platform.setup_application_dock_menu_exporter();
                });
            },
            "FerroNative",
        );
        self.clone()
    }
}

fn initialize_macos_platform(options: Option<FerroNativePlatformOptions>) -> Rc<FerroNativePlatform> {
    register_default_app_menu_provider(Some(Rc::new(|| {
        let app = Application::current()?;
        NativeMenu::get_menu(&app).map(|m| m.to_model())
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

    let platform = FerroNativePlatform::initialize_standalone(options.unwrap_or_default());

    let locator = FerroLocator::current_mutable();
    if FerroLocator::current().get_service::<dyn IKeyboardDevice>().is_none() {
        let keyboard: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard);
    }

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

    platform
}
