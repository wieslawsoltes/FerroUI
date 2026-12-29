//! FerroUI `AppBuilder` and UI integration glue for the standalone `ferroui-x11`
//! windowing backend (`FerroX11PlatformExtensions`, `initialize_x11_platform`,
//! and [`XEmbedPlug`]).

use ferroui_base::input::{IKeyboardDevice, InputElement, KeyboardDevice};
use ferroui_base::media::Color;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::rendering::FirstFramePipelines;
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use ferroui_base::{BoxedValue, FerroLocator, LocatorExtensions, PixelSize, Ref, Visual, WeakRef};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::platform::{ITopLevelImpl, ManagedStorageFallbackFactory};
use ferroui_controls::{AppBuilder, TopLevel};
use ferroui_x11::x11_platform::{FerroX11Platform, X11PlatformOptions};
use ferroui_x11::x11_window::X11Window;
use ferroui_x11::x11_window_modes::{IXEmbedHost, XEmbedClientWindowMode};
use ferroui_x11::xlib::{self, XID};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// Application builder extensions for the X11 windowing backend.
pub trait FerroX11PlatformExtensions {
    /// Uses the X11 windowing platform, with the [`X11PlatformOptions`]
    /// registered with the builder or the default ones.
    fn use_x11(&self) -> AppBuilder;
}

impl FerroX11PlatformExtensions for AppBuilder {
    fn use_x11(&self) -> AppBuilder {
        self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            || {
                let options = FerroLocator::current()
                    .get_service::<X11PlatformOptions>()
                    .map(|options| (*options).clone())
                    .unwrap_or_default();
                initialize_x11_platform(Some(options));
            },
            "X11",
        )
    }
}

/// Initializes the X11 platform and registers FerroUI UI integration services
/// (`KeyboardDevice`, `Compositor`, managed fallback storage provider, and
/// portal print provider when `freedesktop-printing` is enabled).
pub fn initialize_x11_platform(options: Option<X11PlatformOptions>) -> Rc<FerroX11Platform> {
    let mut options = options.unwrap_or_default();
    if options.fallback_storage_provider_factory.is_none() {
        options.fallback_storage_provider_factory = Some(Rc::new(ManagedStorageFallbackFactory));
    }

    let platform = FerroX11Platform::initialize_standalone(options);

    let locator = FerroLocator::current_mutable();
    if FerroLocator::current().get_service::<dyn IKeyboardDevice>().is_none() {
        let keyboard: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard);
    }

    ferroui_base::ensure_platform_core_hooks();
    let compositor = Compositor::new(platform.platform_graphics(), false);
    if FirstFramePipelines::current() == FirstFramePipelines::Prewarm {
        compositor.prepare_render_interface();
    }
    locator.bind_to_self(compositor);

    #[cfg(all(feature = "freedesktop-printing", unix, not(target_os = "macos"), not(target_os = "ios")))]
    crate::freedesktop_printing::register_portal_print_provider();

    platform
}

ferroui_base::ferro_thread_local! {
    /// Whether `KeyboardDevice`'s `FocusedElement` listener has been installed.
    static FOCUS_LISTENING: Cell<bool> = const { Cell::new(false) };
    /// Active XEmbed hosts keyed by their X11 window ID so focus changes can
    /// save focus and send `_XEMBED` `RequestFocus` to the embedder.
    static PLUG_HOSTS: RefCell<HashMap<XID, Weak<XEmbedPlugHost>>> = RefCell::new(HashMap::new());
}

struct XEmbedPlugHost {
    root: Ref<EmbeddableControlRoot>,
    saved_focus: RefCell<Option<WeakRef<InputElement>>>,
}

impl XEmbedPlugHost {
    fn new(root: Ref<EmbeddableControlRoot>) -> Rc<Self> {
        Rc::new(Self { root, saved_focus: RefCell::new(None) })
    }

    fn saved_focus(&self) -> Option<Ref<InputElement>> {
        self.saved_focus.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    fn set_saved_focus(&self, element: Option<&Ref<InputElement>>) {
        *self.saved_focus.borrow_mut() = element.map(Ref::downgrade);
    }
}

impl IXEmbedHost for XEmbedPlugHost {
    fn start_rendering(&self) {
        self.root.start_rendering();
    }

    fn stop_rendering(&self) {
        self.root.stop_rendering();
    }

    fn on_activation_changed(&self, active: bool) {
        if active {
            let scope: Ref<InputElement> = self.root.clone().upcast();
            self.root.focus_manager().set_focus_scope(&scope);
            if let Some(saved_focus) = self.saved_focus() {
                saved_focus.focus();
            }
            self.set_saved_focus(None);
        } else {
            let focused = self
                .root
                .is_keyboard_focus_within()
                .then(|| self.root.focus_manager().get_focused_element())
                .flatten();
            self.set_saved_focus(focused.as_ref());
        }
    }
}

fn ensure_focus_listener() {
    if FOCUS_LISTENING.with(Cell::get) {
        return;
    }
    let Some(keyboard_device) = KeyboardDevice::instance() else {
        return;
    };
    FOCUS_LISTENING.with(|listening| listening.set(true));

    // The subscription lasts as long as the device.
    keyboard_device
        .property_changed(|property_name| {
            if property_name != "FocusedElement" {
                return;
            }
            let Some(focused) = KeyboardDevice::instance().and_then(|device| device.focused_element()) else {
                return;
            };
            let visual: Ref<Visual> = focused.clone().upcast();
            let Some(root) =
                TopLevel::get_top_level(Some(&visual)).and_then(|tl| tl.cast::<EmbeddableControlRoot>())
            else {
                return;
            };
            let Some(handle) = root.try_get_platform_handle() else {
                return;
            };
            let xid = handle.handle() as XID;
            let Some(window) = XEmbedClientWindowMode::window_for_xid(xid) else {
                return;
            };
            if let Some(xembed_mode) = window.mode().x_embed() {
                if xembed_mode.current_embedder() != 0 {
                    if let Some(host) =
                        PLUG_HOSTS.with(|hosts| hosts.borrow().get(&xid).and_then(Weak::upgrade))
                    {
                        host.set_saved_focus(Some(&focused));
                    }
                    xembed_mode.request_focus(&window);
                }
            }
        })
        .detach();
}

/// An XEmbed plug: a control tree hosted in an X11 window that another toolkit
/// embeds inside one of its sockets (the port of `XEmbedPlug.cs`).
pub struct XEmbedPlug {
    root: RefCell<Option<Ref<EmbeddableControlRoot>>>,
    host: RefCell<Option<Rc<XEmbedPlugHost>>>,
    background_color: Cell<Color>,
    window: Rc<X11Window>,
    platform: Rc<FerroX11Platform>,
}

impl XEmbedPlug {
    fn new(parent_xid: Option<XID>) -> Self {
        ensure_focus_listener();
        let platform = FerroLocator::current()
            .get_service::<FerroX11Platform>()
            .unwrap_or_else(|| panic!("The X11 platform is not registered"));
        let window = X11Window::with_mode(&platform, None, Box::new(XEmbedClientWindowMode::new()), false);
        let platform_impl: Rc<dyn ITopLevelImpl> = window.clone();
        let root = EmbeddableControlRoot::with_impl(platform_impl);
        let host = XEmbedPlugHost::new(root.clone());
        let xid = window.xid();
        if let Some(xembed_mode) = window.mode().x_embed() {
            let host_trait: Rc<dyn IXEmbedHost> = host.clone();
            xembed_mode.set_host(Some(Rc::downgrade(&host_trait)));
        }
        PLUG_HOSTS.with(|hosts| {
            hosts.borrow_mut().insert(xid, Rc::downgrade(&host));
        });
        root.prepare();
        let this = Self {
            root: RefCell::new(Some(root)),
            host: RefCell::new(Some(host)),
            background_color: Cell::new(Color::default()),
            window,
            platform,
        };
        if let Some(parent_xid) = parent_xid {
            xlib::x_reparent_window(this.platform.display(), this.handle(), parent_xid, 0, 0);
        }

        // Make sure that the newly created XID is visible for other clients
        xlib::x_sync(this.platform.display(), false);
        this
    }

    /// The root of the controls of the plug.
    ///
    /// # Panics
    /// Once the plug is disposed.
    pub fn root(&self) -> Ref<EmbeddableControlRoot> {
        self.try_root().unwrap_or_else(|| panic!("Cannot access a disposed object: XEmbedPlug"))
    }

    /// The root of the controls of the plug, `None` once the plug is disposed.
    pub fn try_root(&self) -> Option<Ref<EmbeddableControlRoot>> {
        self.root.borrow().clone()
    }

    fn mode(&self) -> &XEmbedClientWindowMode {
        self.window.mode().x_embed().expect("the window of a plug has the mode of an embedded window")
    }

    /// The window of the plug on the server.
    pub fn handle(&self) -> XID {
        let handle = self.root().try_get_platform_handle().expect("the root of a plug has a platform handle");
        handle.handle() as XID
    }

    pub fn content(&self) -> Option<BoxedValue> {
        self.root().content()
    }

    pub fn set_content(&self, value: Option<BoxedValue>) {
        self.root().set_content(value);
    }

    pub fn background_color(&self) -> Color {
        self.background_color.get()
    }

    pub fn set_background_color(&self, value: Color) {
        self.background_color.set(value);
        let display = self.platform.display();
        xlib::x_set_window_background(display, self.handle(), (value.to_uint32() | 0xff00_0000) as i32 as _);
        xlib::x_flush(display);
    }

    pub fn scale_factor(&self) -> f64 {
        self.mode().scaling(&self.window)
    }

    pub fn set_scale_factor(&self, value: f64) {
        self.mode().set_scaling(&self.window, value);
    }

    pub fn process_interactive_resize(&self, size: PixelSize) {
        let events = self.platform.dispatcher_impl();
        events.event_dispatcher().dispatch_x11_events(&CancellationToken::none());
        self.mode().process_interactive_resize(&self.window, size);
        Dispatcher::ui_thread().run_jobs(Some(DispatcherPriority::UI_THREAD_RENDER));
    }

    /// Places the plug at `x`, `y` in the window it is embedded in, `size` in pixels, maps it,
    /// and lays it out for that size: for an embedder that is a window of its own rather than an
    /// XEmbed socket, which maps and sizes its plug itself (a host-driven application, #1490).
    pub fn place(&self, x: i32, y: i32, size: PixelSize) {
        let display = self.platform.display();
        let handle = self.handle();
        xlib::x_move_resize_window(display, handle, x, y, size.width.max(1) as u32, size.height.max(1) as u32);
        xlib::x_map_window(display, handle);
        xlib::x_flush(display);
        self.process_interactive_resize(size);
    }

    pub fn dispose(&self) {
        let xid = self.window.xid();
        if let Some(xembed_mode) = self.window.mode().x_embed() {
            xembed_mode.set_host(None);
        }
        PLUG_HOSTS.with(|hosts| {
            hosts.borrow_mut().remove(&xid);
        });
        let _ = self.host.borrow_mut().take();
        let root = self.root.borrow_mut().take();
        if let Some(root) = root {
            root.stop_rendering();
            root.dispose();
        }
    }

    /// A plug that is not embedded yet: an embedder takes it by its
    /// [`handle`](Self::handle).
    pub fn create() -> XEmbedPlug {
        Self::new(None)
    }

    /// A plug in the window `embedder_xid`.
    ///
    /// # Panics
    /// When `embedder_xid` is 0 (the reference throws an argument
    /// exception).
    pub fn create_in(embedder_xid: XID) -> XEmbedPlug {
        if embedder_xid == 0 {
            panic!("Value does not fall within the expected range.");
        }
        Self::new(Some(embedder_xid))
    }
}
