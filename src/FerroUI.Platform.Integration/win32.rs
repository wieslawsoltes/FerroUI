//! FerroUI `AppBuilder` and UI integration glue for the standalone `ferroui-win32`
//! windowing backend (`Win32ApplicationExtensions`, `initialize_win32_platform`,
//! `WindowsMouseDevice`, and the managed tray icon popup menu presenter).

use ferroui_base::input::{
    IKeyboardDevice, InputElement, InputElementImpl, KeyboardDevice, MouseDevice, Pointer, PointerType,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::reactive::Subscription;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::FirstFramePipelines;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, BoxedValue, FerroLocator, FerroObjectImpl, LocatorExtensions,
    PixelPoint, Point, Rect, Ref, Size, StaticType, StyledElementImpl, TypeInfo, VisualImpl, WeakRef,
};
#[cfg(feature = "win32-text-menu")]
use ferroui_base::controls::ResourceKey;
use ferroui_controls::generators::RecycleKey;
use ferroui_controls::platform::INativeMenuModel;
use ferroui_controls::primitives::popup_positioning::{
    IManagedPopupPositionerPopup, IPopupPositioner, ManagedPopupPositioner, ManagedPopupPositionerScreenInfo,
    PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment, PopupPositionerParameters,
};
use ferroui_controls::primitives::{
    SelectingItemsControlImpl, TemplatedControlImpl,
};
use ferroui_controls::{
    create_container_for_native_item, native_menu_from_model, AppBuilder, ContentControlImpl, Control, ControlImpl,
    ItemsControlImpl, ItemsControlImplExt, ItemsSource, MenuBaseImpl, MenuFlyoutPresenter, SizeToContent, TopLevel,
    TopLevelImpl, TopLevelImplExt, Window, WindowBaseImpl, WindowDecorations, WindowImpl as FerroWindowImpl,
    WindowResizeReason, WindowTransparencyLevel, WindowTransparencyLevelCollection,
};
use ferroui_win32::input::{release_window_capture, set_window_capture};
use ferroui_win32::{
    register_tray_icon_menu_presenter, ITrayIconMenuPresenter, Win32Platform, Win32PlatformOptions,
    WindowImpl as Win32WindowImpl,
};
use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    /// Holds the Win32 compositor alive for the process lifetime so GPU resources are not
    /// dropped during thread-local destruction order edge cases at process exit.
    static COMPOSITOR: RefCell<Option<ManuallyDrop<Rc<Compositor>>>> = const { RefCell::new(None) };
}

/// Application builder extensions for the Windows (`Win32`) backend.
pub trait Win32ApplicationExtensions {
    /// Uses the Win32 windowing platform, with the [`Win32PlatformOptions`]
    /// registered with the builder or the default ones.
    fn use_win32(&self) -> AppBuilder;
}

impl Win32ApplicationExtensions for AppBuilder {
    fn use_win32(&self) -> AppBuilder {
        self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            || {
                let options = FerroLocator::current()
                    .get_service::<Win32PlatformOptions>()
                    .map(|options| (*options).clone())
                    .unwrap_or_default();
                initialize_win32_platform(Some(options));
            },
            "Win32",
        )
    }
}

/// Initializes the standalone Win32 backend and registers FerroUI UI integration services
/// (`KeyboardDevice`, `MouseDevice` with Win32 capture, `Compositor`, managed tray icon menu
/// presenter, optional text-menu theme resource lookup, and optional native printing provider).
pub fn initialize_win32_platform(options: Option<Win32PlatformOptions>) -> Rc<Win32Platform> {
    let options = options.unwrap_or_default();
    let platform = Win32Platform::initialize_standalone(options);

    let locator = FerroLocator::current_mutable();
    if FerroLocator::current().get_service::<dyn IKeyboardDevice>().is_none() {
        let keyboard: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard);
    }

    let mouse_device = MouseDevice::with_pointer(WindowsMousePointer::create_pointer());
    locator.bind_to_self(mouse_device);

    register_tray_icon_menu_presenter(Some(Rc::new(ManagedTrayIconMenuPresenter)));

    #[cfg(feature = "win32-text-menu")]
    ferroui_win32::register_text_menu_resource_lookup(Some(Rc::new(|key: &str| {
        let application = ferroui_controls::Application::current()?;
        let value = application.try_get_resource(&ResourceKey::from(key), None).flatten()?;
        value.downcast_ref::<String>().cloned()
    })));

    ferroui_base::ensure_platform_core_hooks();
    let compositor = Compositor::new(platform.platform_graphics(), false);
    if FirstFramePipelines::current() == FirstFramePipelines::Prewarm {
        compositor.prepare_render_interface();
    }
    COMPOSITOR.with(|slot| *slot.borrow_mut() = Some(ManuallyDrop::new(compositor.clone())));
    locator.bind_to_self(compositor);

    #[cfg(feature = "win32-printing")]
    crate::win32_printing::register_win32_print_provider();

    platform
}

/// The pointer of the mouse on Win32: capturing an element captures the mouse for
/// the window the element is in via Win32 `SetCapture` / `ReleaseCapture`.
pub struct WindowsMousePointer;

impl WindowsMousePointer {
    /// Creates the pointer of the mouse backed by Win32 window capture.
    pub fn create_pointer() -> Rc<Pointer> {
        Pointer::with_platform_capture(Pointer::get_next_free_id(), PointerType::Mouse, true, Self::platform_capture)
    }

    fn platform_capture(element: Option<&Ref<InputElement>>) {
        let hwnd = element
            .and_then(|element| TopLevel::get_top_level(Some(element)))
            .and_then(|top_level| top_level.platform_impl())
            .and_then(|platform_impl| Win32WindowImpl::from_top_level(&*platform_impl).map(|window| window.hwnd()));

        match hwnd {
            Some(hwnd) if hwnd != 0 => set_window_capture(hwnd),
            _ => release_window_capture(),
        }
    }
}

struct ManagedTrayIconMenuPresenter;

impl ITrayIconMenuPresenter for ManagedTrayIconMenuPresenter {
    fn show_menu(
        &self,
        menu: Rc<dyn INativeMenuModel>,
        tooltip_text: Option<&str>,
        screen_position: PixelPoint,
    ) {
        let Some(native_menu) = native_menu_from_model(&*menu) else {
            return;
        };
        let items = native_menu.items();
        if items.count() == 0 {
            return;
        }

        let tray_menu = TrayPopupRoot::new();
        tray_menu.set_name(Some(format!("FerroTrayPopupRoot_{}", tooltip_text.unwrap_or(""))));
        tray_menu.set_window_decorations(WindowDecorations::None);
        tray_menu.set_size_to_content(SizeToContent::WIDTH_AND_HEIGHT);
        tray_menu.set_background(None);
        tray_menu.set_transparency_level_hint(WindowTransparencyLevelCollection::new(vec![
            WindowTransparencyLevel::transparent(),
        ]));
        let presenter = TrayIconMenuFlyoutPresenter::new();
        presenter.set_items_source(Some(ItemsSource::from(Rc::new(items))));
        tray_menu.set_content(Some(Control::boxed(presenter)));
        tray_menu.set_position(screen_position);
        tray_menu.show();
    }
}

#[repr(C)]
struct TrayIconMenuFlyoutPresenter {
    base: MenuFlyoutPresenter,
}

ferro_class!(TrayIconMenuFlyoutPresenter: MenuFlyoutPresenter);

ferro_impl_classes!(
    TrayIconMenuFlyoutPresenter: FerroObjectImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl,
    SelectingItemsControlImpl
);

impl TrayIconMenuFlyoutPresenter {
    fn new() -> Ref<Self> {
        instantiate!(Self { base: MenuFlyoutPresenter::construct() })
    }
}

#[ferroui_base::ferro_override]
impl StyledElementImpl for TrayIconMenuFlyoutPresenter {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        <MenuFlyoutPresenter as StaticType>::TYPE
    }
}

#[ferroui_base::ferro_override]
impl MenuBaseImpl for TrayIconMenuFlyoutPresenter {
    fn close(this: &Self) {
        let host = this.find_logical_ancestor_of_type::<TrayPopupRoot>(false);
        if let Some(host) = host {
            this.set_selected_index(-1);
            host.close();
        }
    }
}

#[ferroui_base::ferro_override]
impl ItemsControlImpl for TrayIconMenuFlyoutPresenter {
    fn create_container_for_item_override(
        this: &Self,
        item: &Option<BoxedValue>,
        index: i32,
        recycle_key: Option<RecycleKey>,
    ) -> Ref<Control> {
        create_container_for_native_item(item, index, recycle_key.clone())
            .unwrap_or_else(|| Self::parent_create_container_for_item_override(this, item, index, recycle_key))
    }
}

#[repr(C)]
struct TrayPopupRoot {
    base: Window,
    positioner: ManagedPopupPositioner,
    positioner_helper: Rc<TrayIconManagedPopupPositionerPopupImplHelper>,
    deactivated: RefCell<Option<Subscription>>,
}

ferro_class!(TrayPopupRoot: Window);

ferro_impl_classes!(
    TrayPopupRoot: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl,
    WindowBaseImpl,
    FerroWindowImpl
);

impl TrayPopupRoot {
    fn new() -> Ref<Self> {
        let positioner_helper = Rc::new(TrayIconManagedPopupPositionerPopupImplHelper::new());
        let this = instantiate!(Self {
            base: Window::construct(ferroui_controls::platform::PlatformManager::create_window()),
            positioner: ManagedPopupPositioner::new(positioner_helper.clone()),
            positioner_helper,
            deactivated: RefCell::new(None),
        });
        *this.positioner_helper.target.borrow_mut() = Some(this.downgrade());
        this.set_topmost(true);

        let weak = this.downgrade();
        *this.deactivated.borrow_mut() = Some(this.deactivated(move || {
            if let Some(this) = weak.upgrade() {
                this.tray_popup_root_deactivated();
            }
        }));

        this.set_show_in_taskbar(false);
        this.set_show_activated(true);
        this
    }

    fn tray_popup_root_deactivated(&self) {
        self.close();
    }

    fn move_resize(&self, position: PixelPoint, size: Size, _scaling: f64) {
        if let Some(platform_impl) = Window::platform_impl(self) {
            platform_impl.move_(position);
            platform_impl.resize(size, WindowResizeReason::Layout);
        }
    }
}

#[ferroui_base::ferro_override]
impl TopLevelImpl for TrayPopupRoot {
    fn on_closed(this: &Self) {
        Self::parent_on_closed(this);
        if let Some(deactivated) = this.deactivated.borrow_mut().take() {
            deactivated.dispose();
        }
        this.positioner_helper.dispose();
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for TrayPopupRoot {
    fn arrange_core(this: &Self, final_rect: Rect) {
        Self::parent_arrange_core(this, final_rect);

        let scaling = this.screens().primary().map_or(1.0, |screen| screen.scaling());
        let mut parameters = PopupPositionerParameters::default();
        parameters.set_anchor(PopupAnchor::TOP_LEFT);
        parameters.set_gravity(PopupGravity::BOTTOM_RIGHT);
        parameters.anchor_rectangle = Rect::from_position_size(this.position().to_point(scaling), Size::new(1.0, 1.0));
        parameters.size = final_rect.size();
        parameters.constraint_adjustment =
            PopupPositionerConstraintAdjustment::FLIP_X | PopupPositionerConstraintAdjustment::FLIP_Y;
        this.positioner.update(parameters);
    }
}

struct TrayIconManagedPopupPositionerPopupImplHelper {
    target: RefCell<Option<WeakRef<TrayPopupRoot>>>,
    hidden_window: Ref<Window>,
}

impl TrayIconManagedPopupPositionerPopupImplHelper {
    fn new() -> Self {
        Self { target: RefCell::new(None), hidden_window: Window::new() }
    }

    fn dispose(&self) {
        self.hidden_window.close();
    }
}

impl IManagedPopupPositionerPopup for TrayIconManagedPopupPositionerPopupImplHelper {
    fn screens(&self) -> Vec<ManagedPopupPositionerScreenInfo> {
        self.hidden_window
            .screens()
            .all()
            .iter()
            .map(|s| ManagedPopupPositionerScreenInfo::new(s.bounds().to_rect(1.0), s.bounds().to_rect(1.0)))
            .collect()
    }

    fn parent_client_area_screen_geometry(&self) -> Rect {
        if let Some(screen) = self.hidden_window.screens().primary() {
            let bounds = screen.bounds();
            let point = bounds.top_left();
            let size = bounds.size();
            return Rect::new(
                f64::from(point.x),
                f64::from(point.y),
                f64::from(size.width) * screen.scaling(),
                f64::from(size.height) * screen.scaling(),
            );
        }
        Rect::default()
    }

    fn move_and_resize(&self, device_point: Point, virtual_size: Size) {
        let target = self.target.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(target) = target {
            target.move_resize(PixelPoint::new(device_point.x as i32, device_point.y as i32), virtual_size, self.scaling());
        }
    }

    fn scaling(&self) -> f64 {
        self.hidden_window.screens().primary().map_or(1.0, |screen| screen.scaling())
    }
}
