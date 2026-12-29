//! FerroUI `AppBuilder`, `SingleViewLifetime`, `EmbeddableControlRoot`, and UI hook
//! integration glue for the standalone `ferroui-ios` UIKit backend.

use ferroui_controls::AppBuilder;
use ferroui_ios::IFerroAppDelegate;
use std::rc::Rc;

/// What an application overrides of the iOS application delegate.
///
/// The delegate of the reference is a generic class an application derives
/// from; a class of the Objective-C runtime can be neither. The delegate
/// class of the port is one class ([`ferroui_ios::FerroAppDelegate`] on iOS),
/// and the two overridable members are this trait, given to [`run_application_with`].
pub trait FerroApplicationDelegate {
    /// Creates the builder of the application. `app_delegate` is what
    /// `use_ios_with_delegate` takes.
    fn create_app_builder(&self, app_delegate: Rc<dyn IFerroAppDelegate>) -> AppBuilder;

    /// Changes the builder before the application is set up.
    fn customize_app_builder(&self, builder: AppBuilder) -> AppBuilder {
        builder
    }
}

#[cfg(target_os = "ios")]
pub use uikit::{
    create_hosted_ios_view, initialize_ios_platform, run_application, run_application_with, FerroViewExt,
    IosApplicationExtensions, SingleViewLifetime,
};

#[cfg(target_os = "ios")]
mod uikit {
    use super::FerroApplicationDelegate;
    use ferroui_base::input::text_input::{unwrap_text_input_method_client, ITextInputMethodClient};
    use ferroui_base::input::{
        ContextRequestedEventArgs, FocusManager, IKeyboardDevice, InputElement, KeyGesture, KeyboardDevice,
        NavigationDirection,
    };
    use ferroui_base::media::FlowDirection;
    use ferroui_base::reactive::Subscription;
    use ferroui_base::rendering::composition::Compositor;
    use ferroui_base::rendering::FirstFramePipelines;
    use ferroui_base::{FerroLocator, LocatorExtensions, Point, Rect, Ref, StyledElement, Visual, WeakRef};
    use ferroui_controls::application_lifetimes::{
        IApplicationLifetime, ISingleTopLevelApplicationLifetime, ISingleViewApplicationLifetime,
    };
    use ferroui_controls::automation::AutomationProperties;
    use ferroui_controls::embedding::EmbeddableControlRoot;
    use ferroui_controls::platform::ITopLevelImpl;
    use ferroui_controls::presenters::TextPresenter;
    use ferroui_controls::primitives::{AccessText, TemplatedControl};
    use ferroui_controls::{
        AppBuilder, Application, Button, ContentControl, Control, HotKeyManager, MenuItem, NewApplication, TopLevel,
    };
    use ferroui_ios::ios_pointer_interaction::{kind_of_cursor, pointer_shape, PointerKind, PointerShape};
    use ferroui_ios::stubs::standard_cursor_type;
    use ferroui_ios::{
        register_ios_context_menu_hook, register_ios_extra_feature_provider, register_ios_move_focus_next_hook,
        register_ios_pointer_target_provider, register_ios_scope_shortcuts_provider, register_ios_text_hit_test_hook,
        register_memory_trim_hook, register_scene_window_init_hook, run_application_standalone,
        DefaultFerroViewController, FerroView, IFerroAppDelegate, IosAppNotificationManager,
        IosBadgeNotificationManager, IosJumpList, IosSpellChecker, Platform, TopLevelImpl,
    };
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_ui_kit::UIWindow;
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::marker::PhantomData;
    use std::rc::Rc;

    struct HostedViewEntry {
        top_level: WeakRef<EmbeddableControlRoot>,
        _flow_direction_sub: Subscription,
    }

    ferroui_base::ferro_thread_local! {
        static COMPOSITOR: RefCell<Option<Rc<Compositor>>> = const { RefCell::new(None) };
        static VIEW_HOSTS: RefCell<HashMap<usize, HostedViewEntry>> = RefCell::new(HashMap::new());
    }

    fn host_key(top_level_impl: &TopLevelImpl) -> usize {
        top_level_impl as *const TopLevelImpl as usize
    }

    fn hosted_root(top_level_impl: &TopLevelImpl) -> Option<Ref<EmbeddableControlRoot>> {
        let key = host_key(top_level_impl);
        VIEW_HOSTS.with(|hosts| hosts.borrow().get(&key).and_then(|entry| entry.top_level.upgrade()))
    }

    /// Creates a [`FerroView`] wired to an [`EmbeddableControlRoot`], `PlatformMenu`,
    /// `FlowDirection` RTL synchronization, and compositor rendering.
    pub fn create_hosted_ios_view(mtm: MainThreadMarker) -> Retained<FerroView> {
        let view = FerroView::new(mtm);
        ferroui_controls::PlatformMenu::enable();
        let top_level_impl = view.top_level_impl();
        let key = host_key(&top_level_impl);
        let platform_impl: Rc<dyn ITopLevelImpl> = top_level_impl.clone();
        let top_level = EmbeddableControlRoot::with_impl(platform_impl);

        view.set_is_right_to_left(top_level.flow_direction() == FlowDirection::RightToLeft);
        let flow_direction_sub = {
            let weak_view = objc2::rc::Weak::from_retained(&view);
            let weak_tl = top_level.downgrade();
            top_level.property_changed(move |args| {
                if args.property() == Visual::flow_direction_property().as_property() {
                    if let (Some(view), Some(tl)) = (weak_view.load(), weak_tl.upgrade()) {
                        view.set_is_right_to_left(tl.flow_direction() == FlowDirection::RightToLeft);
                    }
                }
            })
        };

        VIEW_HOSTS.with(|hosts| {
            hosts.borrow_mut().insert(
                key,
                HostedViewEntry {
                    top_level: top_level.downgrade(),
                    _flow_direction_sub: flow_direction_sub,
                },
            );
        });

        top_level
            .closed(move || {
                VIEW_HOSTS.with(|hosts| {
                    hosts.borrow_mut().remove(&key);
                });
            })
            .detach();

        top_level.prepare();
        top_level.start_rendering();

        view
    }

    /// UI control-hosting extensions on [`FerroView`] created via [`create_hosted_ios_view`].
    pub trait FerroViewExt {
        /// The [`TopLevel`] of the view.
        ///
        /// # Panics
        /// Panics if the view was not created via [`create_hosted_ios_view`] or was already disposed.
        fn top_level(&self) -> Ref<TopLevel>;

        /// The [`TopLevel`] of the view, if attached and still alive.
        fn try_top_level(&self) -> Option<Ref<TopLevel>>;

        /// The content of the view.
        ///
        /// # Panics
        /// Panics when the content of the top-level is not a control.
        fn content(&self) -> Option<Ref<Control>>;

        /// Sets the content of the view.
        fn set_content(&self, value: Option<Ref<Control>>);
    }

    impl FerroViewExt for FerroView {
        fn top_level(&self) -> Ref<TopLevel> {
            self.try_top_level()
                .expect("FerroView has no attached EmbeddableControlRoot; create it with create_hosted_ios_view")
        }

        fn try_top_level(&self) -> Option<Ref<TopLevel>> {
            let top_level_impl = self.try_top_level_impl()?;
            hosted_root(&top_level_impl).map(|root| root.upcast())
        }

        fn content(&self) -> Option<Ref<Control>> {
            let top_level_impl = self.try_top_level_impl()?;
            let root = hosted_root(&top_level_impl)?;
            let content = root.content()?;
            match Control::from_boxed(&content) {
                Some(control) => Some(control),
                None => panic!("Unable to cast the content of the view to a control."),
            }
        }

        fn set_content(&self, value: Option<Ref<Control>>) {
            if let Some(top_level_impl) = self.try_top_level_impl() {
                if let Some(root) = hosted_root(&top_level_impl) {
                    root.set_content(value.map(Control::boxed));
                }
            }
        }
    }

    /// The lifetime of an application whose main view is shown in the view of
    /// its scene.
    #[derive(Default)]
    pub struct SingleViewLifetime {
        main_view: RefCell<Option<Ref<Control>>>,
        view: RefCell<Option<Retained<FerroView>>>,
    }

    impl SingleViewLifetime {
        /// Creates a lifetime without a view; the scene delegate sets it.
        pub fn new() -> Rc<Self> {
            Rc::new(Self::default())
        }

        /// The view the main view is shown in.
        pub fn view(&self) -> Option<Retained<FerroView>> {
            self.view.borrow().clone()
        }

        /// Sets the view the main view is shown in; the view that was set
        /// before loses its content and is disposed.
        pub fn set_view(&self, value: Option<Retained<FerroView>>) {
            let old = self.view.borrow_mut().take();
            if let Some(old) = old {
                old.set_content(None);
                old.dispose();
            }
            *self.view.borrow_mut() = value.clone();
            if let Some(view) = value {
                let main_view = self.main_view.borrow().clone();
                view.set_content(main_view);
            }
        }
    }

    impl IApplicationLifetime for SingleViewLifetime {
        fn as_any(&self) -> &dyn Any {
            self
        }

        fn as_single_view_application_lifetime(&self) -> Option<&dyn ISingleViewApplicationLifetime> {
            Some(self)
        }

        fn as_single_top_level_application_lifetime(&self) -> Option<&dyn ISingleTopLevelApplicationLifetime> {
            Some(self)
        }
    }

    impl ISingleViewApplicationLifetime for SingleViewLifetime {
        fn main_view(&self) -> Option<Ref<Control>> {
            self.main_view.borrow().clone()
        }

        fn set_main_view(&self, value: Option<Ref<Control>>) {
            if *self.main_view.borrow() != value {
                *self.main_view.borrow_mut() = value.clone();
                if let Some(view) = self.view() {
                    view.set_content(value);
                }
            }
        }
    }

    impl ISingleTopLevelApplicationLifetime for SingleViewLifetime {
        fn top_level(&self) -> Option<Ref<TopLevel>> {
            self.view().and_then(|view| view.try_top_level())
        }
    }

    /// Selects the iOS platform for an application.
    pub trait IosApplicationExtensions {
        /// Uses the iOS platform without an application delegate (an application
        /// that embeds views in a UIKit application of its own).
        fn use_ios(&self) -> AppBuilder;

        /// Uses the iOS platform with the application delegate whose
        /// activations the activatable lifetime of the application reports.
        fn use_ios_with_delegate(&self, app_delegate: Rc<dyn IFerroAppDelegate>) -> AppBuilder;

        /// Registers UIKit's `UITextChecker` as the spell checker of the application once the
        /// platform services are set up.
        fn use_platform_spell_checker(&self) -> AppBuilder;

        /// Registers `UNUserNotificationCenter` as the notification service of the application.
        fn use_platform_app_notifications(&self) -> AppBuilder;

        /// Registers the badge count of the application's icon as the badge service of the application.
        fn use_platform_badge_notifications(&self) -> AppBuilder;

        /// Registers the quick actions of the home screen icon as the jump list service of the application.
        fn use_platform_jump_list(&self) -> AppBuilder;
    }

    fn use_ios(builder: &AppBuilder, app_delegate: Option<Rc<dyn IFerroAppDelegate>>) -> AppBuilder {
        // Text follows Dynamic Type and Bold Text (#1831), as users of a phone expect of every
        // application.
        let builder = builder
            .use_standard_runtime_platform_subsystem()
            .use_windowing_subsystem(move || initialize_ios_platform(app_delegate.clone()), "iOS")
            // The edge swipe back of the platform reaches the application through the back
            // navigation of the top levels (#1827), so it is in use from the start.
            .with_back_navigation()
            .with_controls_text_scaling();
        #[cfg(feature = "ios-quartz-metal")]
        let builder = {
            use crate::QuartzApplicationExtensions;
            builder.use_quartz()
        };
        #[cfg(all(feature = "ios-skia", not(feature = "ios-quartz-metal")))]
        let builder = {
            use crate::{HarfBuzzApplicationExtensions, SkiaApplicationExtensions};
            builder.use_harfbuzz().use_skia()
        };
        builder
    }

    impl IosApplicationExtensions for AppBuilder {
        fn use_ios(&self) -> AppBuilder {
            use_ios(self, None)
        }

        fn use_ios_with_delegate(&self, app_delegate: Rc<dyn IFerroAppDelegate>) -> AppBuilder {
            use_ios(self, Some(app_delegate))
        }

        fn use_platform_spell_checker(&self) -> AppBuilder {
            self.after_platform_services_setup(|_| {
                IosSpellChecker::register();
            })
        }

        fn use_platform_app_notifications(&self) -> AppBuilder {
            self.after_platform_services_setup(|_| IosAppNotificationManager::register())
        }

        fn use_platform_badge_notifications(&self) -> AppBuilder {
            self.after_platform_services_setup(|_| IosBadgeNotificationManager::register())
        }

        fn use_platform_jump_list(&self) -> AppBuilder {
            self.after_platform_services_setup(|_| IosJumpList::register())
        }
    }

    fn pointer_target_at(top_level_impl: &TopLevelImpl, point: Point) -> Option<(PointerShape, Rect)> {
        let top_level: Ref<TopLevel> = hosted_root(top_level_impl)?.upcast();
        let element = top_level.input_hit_test(point)?;
        let mut current: Option<Ref<Visual>> = Some(element.upcast::<Visual>());
        while let Some(visual) = current {
            let kind = if visual.is::<Button>() {
                Some(PointerKind::Button)
            } else {
                visual
                    .cast::<InputElement>()
                    .and_then(|element| element.cursor())
                    .and_then(|cursor| standard_cursor_type(&**cursor.platform_impl()))
                    .and_then(kind_of_cursor)
            };
            if let Some(kind) = kind {
                let size = visual.bounds();
                let rect = visual
                    .transform_to_visual(&top_level)
                    .map(|transform| Rect::new(0.0, 0.0, size.width, size.height).transform_to_aabb(transform))?;
                let control = visual.cast::<TemplatedControl>();
                let corner_radius = control.as_ref().map_or(0.0, |control| control.corner_radius().top_left);
                let font_size = control.as_ref().map_or(0.0, |control| control.font_size());
                return Some((pointer_shape(kind, rect, corner_radius, font_size), rect));
            }
            current = visual.visual_parent();
        }
        None
    }

    fn context_target(top_level: &Ref<TopLevel>, point: Point) -> Option<(Ref<InputElement>, Option<Rect>)> {
        let element = top_level.input_hit_test(point)?;
        let mut current: Option<Ref<Visual>> = Some(element.clone().upcast::<Visual>());
        let mut bounds = None;
        while let Some(visual) = current {
            if let Some(control) = visual.clone().cast::<Control>() {
                if control.context_flyout().is_some() || control.context_menu().is_some() {
                    let size = control.bounds();
                    bounds = control
                        .transform_to_visual(top_level)
                        .map(|transform| Rect::new(0.0, 0.0, size.width, size.height).transform_to_aabb(transform));
                    break;
                }
            }
            current = visual.visual_parent();
        }
        Some((element, bounds))
    }

    fn shortcut_label(element: &StyledElement) -> Option<String> {
        if let Some(name) = AutomationProperties::get_name(element).filter(|name| !name.trim().is_empty()) {
            return Some(name);
        }
        let text = if let Some(item) = element.downcast_ref::<MenuItem>() {
            item.header().and_then(|header| header.downcast_ref::<String>().cloned())
        } else if let Some(control) = element.downcast_ref::<ContentControl>() {
            control.content().and_then(|content| content.downcast_ref::<String>().cloned())
        } else {
            None
        };
        AccessText::remove_access_key_marker(text.as_deref()).filter(|text| !text.trim().is_empty())
    }

    fn hot_key_labels(top_level: &TopLevel) -> Vec<(KeyGesture, String)> {
        let mut labels = Vec::new();
        for element in top_level.get_logical_descendants() {
            let Some(gesture) = HotKeyManager::get_hot_key(&element) else { continue };
            if let Some(label) = shortcut_label(&element) {
                labels.push((gesture, label));
            }
        }
        labels
    }

    fn scope_shortcuts(top_level: &Ref<TopLevel>) -> Vec<(String, KeyGesture)> {
        let top_visual: Ref<Visual> = top_level.clone().upcast();
        let focused: Option<Ref<Visual>> =
            top_level.focus_manager().get_focused_element().map(|element| element.upcast::<Visual>());
        let mut hot_keys: Option<Vec<(KeyGesture, String)>> = None;
        let mut shortcuts = Vec::new();
        let mut current = Some(focused.unwrap_or_else(|| top_visual.clone()));
        while let Some(visual) = current {
            if let Some(element) = visual.downcast_ref::<InputElement>() {
                for binding in element.key_bindings().snapshot().iter() {
                    let (Some(gesture), Some(command)) = (binding.gesture(), binding.command()) else { continue };
                    if !command.can_execute(binding.command_parameter().as_ref()) {
                        continue;
                    }
                    let label = if visual == top_visual {
                        hot_keys
                            .get_or_insert_with(|| hot_key_labels(top_level))
                            .iter()
                            .find(|(hot_key, _)| *hot_key == gesture)
                            .map(|(_, label)| label.clone())
                    } else {
                        shortcut_label(element)
                    };
                    if let Some(label) = label {
                        shortcuts.push((label, gesture));
                    }
                }
            }
            current = visual.visual_parent();
        }
        shortcuts
    }

    /// Initializes the standalone `ferroui-ios` backend and wires FerroUI's `Compositor`,
    /// `KeyboardDevice`, memory-trim forwarding, iPad pointer interaction, context menus,
    /// keyboard shortcuts, Return-key focus movement, `TextPresenter` hit-testing, and
    /// optional AirPrint printing (`ios-printing` feature).
    pub fn initialize_ios_platform(app_delegate: Option<Rc<dyn IFerroAppDelegate>>) {
        register_memory_trim_hook(Some(Compositor::request_memory_trim));

        let graphics = Platform::register_standalone(app_delegate);

        let locator = FerroLocator::current_mutable();
        if FerroLocator::current().get_service::<dyn IKeyboardDevice>().is_none() {
            let keyboard: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
            locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard);
        }

        // The synchronous commits (`paint`, after a layout of the view) render on this thread,
        // the main thread, so that the frame of a new size is presented with the transaction that
        // gives the layer that size (`MetalRenderTarget::begin_rendering`), as on macOS.
        ferroui_base::ensure_platform_core_hooks();
        let compositor = Compositor::new(Some(graphics), true);
        if FirstFramePipelines::current() == FirstFramePipelines::Prewarm {
            compositor.prepare_render_interface();
        }
        COMPOSITOR.with(|slot| *slot.borrow_mut() = Some(compositor.clone()));
        locator.bind_to_self(compositor);

        register_ios_extra_feature_provider(Rc::new(|_top_level: &TopLevelImpl, feature_type: TypeId| {
            if feature_type == TypeId::of::<Compositor>() {
                return COMPOSITOR
                    .with(|slot| slot.borrow().clone())
                    .map(|c| c as Rc<dyn Any>);
            }
            None
        }));

        register_ios_pointer_target_provider(Some(Rc::new(pointer_target_at)));

        register_ios_context_menu_hook(Some(Rc::new(|top_level_impl, point, capture| {
            let top_level: Ref<TopLevel> = hosted_root(top_level_impl)?.upcast();
            let (element, bounds) = context_target(&top_level, point)?;
            if let Some(capture) = capture {
                let args = ContextRequestedEventArgs::new();
                args.set_placement_rect(&top_level, Rect::new(point.x, point.y, 0.0, 0.0));
                capture(&mut || {
                    element.raise_event(&args);
                });
            }
            bounds
        })));

        register_ios_scope_shortcuts_provider(Some(Rc::new(|top_level_impl| {
            let Some(root) = hosted_root(top_level_impl) else {
                return Vec::new();
            };
            let top_level: Ref<TopLevel> = root.upcast();
            scope_shortcuts(&top_level)
        })));

        register_ios_move_focus_next_hook(Some(Rc::new(|top_level_impl| {
            if let Some(root) = hosted_root(top_level_impl) {
                let top_level: Ref<TopLevel> = root.upcast();
                if let Some(focus) = FocusManager::get_focus_manager(&top_level) {
                    focus.try_move_focus(NavigationDirection::Next, None);
                }
            }
        })));

        register_ios_text_hit_test_hook(Some(Rc::new(|client: &dyn ITextInputMethodClient, point: Point| {
            let ui_client = unwrap_text_input_method_client(client)?;
            let presenter = ui_client.text_view_visual().and_then(|visual| visual.cast::<TextPresenter>())?;
            Some(presenter.text_layout().hit_test_point(point).text_position())
        })));

        #[cfg(feature = "ios-printing")]
        crate::ios_printing::register_ios_print_provider();
    }

    struct DefaultDelegate<TApp>(PhantomData<TApp>);

    impl<TApp: NewApplication + 'static> FerroApplicationDelegate for DefaultDelegate<TApp> {
        fn create_app_builder(&self, app_delegate: Rc<dyn IFerroAppDelegate>) -> AppBuilder {
            AppBuilder::configure::<TApp>().use_ios_with_delegate(app_delegate)
        }
    }

    fn init_scene_window(window: &UIWindow, mtm: MainThreadMarker) {
        let Some(lifetime) = Application::current().and_then(|application| application.application_lifetime()) else {
            return;
        };
        let Some(lifetime) = lifetime.as_any().downcast_ref::<SingleViewLifetime>() else {
            return;
        };
        let view = create_hosted_ios_view(mtm);
        lifetime.set_view(Some(view.clone()));

        let controller = DefaultFerroViewController::new(mtm);
        controller.setView(Some(&view));
        window.setRootViewController(Some(&controller));
        view.init_with_controller(controller.controller());
    }

    /// Starts the UIKit application with the application type `TApp`.
    /// Never returns.
    pub fn run_application<TApp: NewApplication + 'static>() -> ! {
        run_application_with(Rc::new(DefaultDelegate::<TApp>(PhantomData)))
    }

    /// Starts the UIKit application with `application`, which creates and
    /// customizes the application builder when UIKit has launched.
    /// Never returns.
    pub fn run_application_with(application: Rc<dyn FerroApplicationDelegate>) -> ! {
        register_scene_window_init_hook(Some(Rc::new(init_scene_window)));
        run_application_standalone(Rc::new(move |app_delegate| {
            let builder = application.create_app_builder(app_delegate);
            let builder = application.customize_app_builder(builder);
            let lifetime: Rc<dyn IApplicationLifetime> = SingleViewLifetime::new();
            builder.setup_with_lifetime(lifetime);
        }))
    }
}
