//! The macOS windowing platform: creates the native factory, registers the
//! standalone platform services and creates the top-levels.

use crate::clipboard_impl::ClipboardImpl;
use crate::cursor::CursorFactory;
use crate::dispatcher_impl::DispatcherImpl;
use crate::embeddable_top_level_impl::EmbeddableTopLevelImpl;
use crate::extensions::as_com_bool;
use crate::ferro_native_application_platform::FerroNativeApplicationPlatform;
use crate::ferro_native_drag_source::{free_data_transfer_handle, FerroNativeDragSource};
use crate::ferro_native_gl_platform_graphics::FerroNativeGlPlatformGraphics;
use crate::ferro_native_menu_exporter::FerroNativeMenuExporter;
use crate::ferro_native_platform_extensions::{
    FerroNativePlatformOptions, FerroNativeRenderingMode, MacOSPlatformOptions,
};
use crate::ferro_native_render_timer::FerroNativeRenderTimer;
use crate::frn_dispatcher::FrnDispatcher;
use crate::frn_string::to_c_string;
use crate::helpers::ComResultExt;
use crate::icon_loader::IconLoader;
use crate::interop::*;
use crate::mac_os_activatable_lifetime::MacOSActivatableLifetime;
#[cfg(feature = "image-fetcher")]
use crate::mac_os_image_fetcher::MacImageFetcher;
use crate::mac_os_mounted_volume_info_provider::MacOSMountedVolumeInfoProvider;
use crate::mac_os_native_menu_commands::MacOSNativeMenuCommands;
use crate::metal::MetalPlatformGraphics;
use crate::native_platform_settings::NativePlatformSettings;
use crate::screen_impl::ScreenImpl;
use crate::storage_provider_api::StorageProviderApi;
use crate::top_level_impl::TopLevelServices;
use crate::tray_icon_impl::TrayIconImpl;
use crate::window_impl::WindowImpl;
use ferroui_graphics_contracts::IPlatformGraphics;
use ferroui_microcom::ComPtr;
use ferroui_platform_core::rendering::{IRenderLoop, RenderLoop, ThreadProxyRenderTimer};
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::{application_name, FerroLocator, LocatorExtensions};
#[cfg(feature = "image-fetcher")]
use ferroui_rendering_contracts::media::imaging::{set_platform_image_fetcher, IImageFetcher};
use ferroui_rendering_contracts::platform::render_interface_supports_open_gl;
use ferroui_windowing_contracts::input::platform::{
    Clipboard, IClipboard, IClipboardImpl, IPlatformDragSource, KeyGestureFormatInfo, PlatformHotkeyConfiguration,
};
use ferroui_windowing_contracts::platform::{
    IActivatableLifetime, ICursorFactory, IMountedVolumeInfoProvider, INativeApplicationCommands, IPlatformIconLoader,
    IPlatformLifetimeEventsImpl, IPlatformSettings, IScreenImpl, IStorageProviderFactory, ITopLevelImpl, ITrayIconImpl,
    IWindowImpl, IWindowingPlatform,
};
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void, CString};
use std::rc::Rc;
use std::sync::Arc;

extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

const RTLD_NOW: c_int = 0x2;

/// Frees the handles native code holds on to: the data transfers of drag
/// operations started by this backend. (Callback objects are reference
/// counted COM objects, never handles.)
struct GCHandleDeallocator;

impl IFrnGCHandleDeallocatorCallbackImpl for GCHandleDeallocator {
    fn free_gc_handle(&self, handle: *mut c_void) {
        // SAFETY: the only handles this backend gives to native code are
        // the data transfer handles of the drag source.
        crate::callback_base::guard((), || unsafe { free_data_transfer_handle(handle) })
    }
}

/// Standalone alias for [`FerroNativePlatform`].
pub type MacOSPlatform = FerroNativePlatform;

/// The macOS windowing platform.
pub struct FerroNativePlatform {
    factory: RefCell<Option<ComPtr<IFerroNativeFactory>>>,
    options: RefCell<Option<FerroNativePlatformOptions>>,
    platform_graphics: RefCell<Option<Arc<dyn IPlatformGraphics>>>,
    render_loop: RefCell<Option<Arc<dyn IRenderLoop>>>,
    clipboard: RefCell<Option<Rc<dyn IClipboard>>>,
    screens: RefCell<Option<Rc<dyn IScreenImpl>>>,
    cursor_factory: RefCell<Option<Rc<dyn ICursorFactory>>>,
    platform_settings: RefCell<Option<Rc<dyn IPlatformSettings>>>,
    drag_source: RefCell<Option<Rc<dyn IPlatformDragSource>>>,
    icon_loader: RefCell<Option<Rc<dyn IPlatformIconLoader>>>,
    is_disposed: Cell<bool>,
    /// The exporters of the application menu and of the dock menu.
    application_menu_exporter: RefCell<Option<Rc<FerroNativeMenuExporter>>>,
    application_dock_menu_exporter: RefCell<Option<Rc<FerroNativeMenuExporter>>>,
}

impl FerroNativePlatform {
    /// Creates and initializes a standalone macOS platform with the supplied options.
    pub fn new(options: FerroNativePlatformOptions) -> Rc<FerroNativePlatform> {
        Self::initialize_standalone(options)
    }

    /// Initializes the standalone platform over an existing native factory.
    pub fn initialize_with_factory(
        factory: ComPtr<IFerroNativeFactory>,
        options: FerroNativePlatformOptions,
    ) -> Rc<FerroNativePlatform> {
        FerroLocator::current_mutable().bind_to_self(Rc::new(factory.clone()));

        let result = Rc::new(FerroNativePlatform {
            factory: RefCell::new(Some(factory)),
            options: RefCell::new(None),
            platform_graphics: RefCell::new(None),
            render_loop: RefCell::new(None),
            clipboard: RefCell::new(None),
            screens: RefCell::new(None),
            cursor_factory: RefCell::new(None),
            platform_settings: RefCell::new(None),
            drag_source: RefCell::new(None),
            icon_loader: RefCell::new(None),
            is_disposed: Cell::new(false),
            application_menu_exporter: RefCell::new(None),
            application_dock_menu_exporter: RefCell::new(None),
        });

        result.do_initialize(options);

        result
    }

    /// Initializes the standalone platform: creates the native factory (from the
    /// library named by the options, or the one linked into the application)
    /// and registers standalone windowing services. Must be called on the main thread.
    pub fn initialize_standalone(options: FerroNativePlatformOptions) -> Rc<FerroNativePlatform> {
        let factory = match &options.ferro_native_library_path {
            Some(path) => {
                let path = CString::new(path.as_str()).expect("the library path has no NUL");
                // SAFETY: plain dynamic loading; the export, when present,
                // has the signature of the factory entry point.
                unsafe {
                    let lib = dlopen(path.as_ptr(), RTLD_NOW);
                    if lib.is_null() {
                        panic!("Unable to load the native library {path:?}");
                    }
                    let proc = dlsym(lib, c"CreateFerroNative".as_ptr());
                    if proc.is_null() {
                        panic!("Unable to get \"CreateFerroNative\" export from the native library");
                    }
                    let d: unsafe extern "C" fn() -> *mut IFerroNativeFactory = std::mem::transmute(proc);
                    ComPtr::from_raw(d())
                }
            }
            None => create_ferro_native(),
        };

        Self::initialize_with_factory(factory.expect("the native factory"), options)
    }

    /// Initializes the standalone macOS platform.
    pub fn initialize(options: FerroNativePlatformOptions) -> Rc<FerroNativePlatform> {
        Self::initialize_standalone(options)
    }

    /// The initialized platform graphics backend, if GPU rendering was initialized.
    pub fn platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        self.platform_graphics.borrow().clone()
    }

    /// The initialized render loop.
    pub fn render_loop(&self) -> Option<Arc<dyn IRenderLoop>> {
        self.render_loop.borrow().clone()
    }

    /// Returns the clipboard owned by this macOS platform instance.
    pub fn clipboard(&self) -> Option<Rc<dyn IClipboard>> {
        self.clipboard.borrow().clone()
    }

    /// Returns the screens service owned by this macOS platform instance.
    pub fn screens(&self) -> Option<Rc<dyn IScreenImpl>> {
        self.screens.borrow().clone()
    }

    /// Returns the cursor factory owned by this macOS platform instance.
    pub fn cursor_factory(&self) -> Option<Rc<dyn ICursorFactory>> {
        self.cursor_factory.borrow().clone()
    }

    /// Returns the platform settings owned by this macOS platform instance.
    pub fn platform_settings(&self) -> Option<Rc<dyn IPlatformSettings>> {
        self.platform_settings.borrow().clone()
    }

    /// Returns the drag source owned by this macOS platform instance.
    pub fn drag_source(&self) -> Option<Rc<dyn IPlatformDragSource>> {
        self.drag_source.borrow().clone()
    }

    /// Returns the icon loader owned by this macOS platform instance.
    pub fn icon_loader(&self) -> Option<Rc<dyn IPlatformIconLoader>> {
        self.icon_loader.borrow().clone()
    }

    fn top_level_services(&self) -> TopLevelServices {
        TopLevelServices {
            clipboard: self.clipboard(),
            screens: self.screens(),
            cursor_factory: self.cursor_factory(),
        }
    }

    /// Returns the application menu exporter, if initialized.
    pub fn application_menu_exporter(&self) -> Option<Rc<FerroNativeMenuExporter>> {
        self.application_menu_exporter.borrow().clone()
    }

    /// Returns the dock menu exporter, if initialized.
    pub fn dock_menu_exporter(&self) -> Option<Rc<FerroNativeMenuExporter>> {
        self.application_dock_menu_exporter.borrow().clone()
    }

    #[track_caller]
    pub fn factory(&self) -> ComPtr<IFerroNativeFactory> {
        match self.factory.borrow().clone() {
            Some(factory) => factory,
            None => panic!("Cannot access a disposed object: the native factory"),
        }
    }

    /// Exports the application menu: the menu attached to the application
    /// or, without one, a default menu; the standard items (Services, Hide,
    /// Quit, ...) are appended unless the options disable them.
    pub fn setup_application_menu_exporter(&self) -> Rc<FerroNativeMenuExporter> {
        let exporter = FerroNativeMenuExporter::for_application(&self.factory());
        *self.application_menu_exporter.borrow_mut() = Some(exporter.clone());
        exporter
    }

    /// Exports the dock menu attached to the application.
    pub fn setup_application_dock_menu_exporter(&self) -> Rc<FerroNativeMenuExporter> {
        let exporter = FerroNativeMenuExporter::for_dock(&self.factory());
        *self.application_dock_menu_exporter.borrow_mut() = Some(exporter.clone());
        exporter
    }

    /// Sets the application title shown by the system (menu bar, dock) to
    /// the registered application name (`ferroui_platform_core::application_name()`),
    /// unless it is empty or whitespace.
    pub fn setup_application_name(&self) {
        self.setup_application_name_with(application_name().as_deref());
    }

    /// [`setup_application_name`](Self::setup_application_name) for a host
    /// with an explicit name.
    pub fn setup_application_name_with(&self, name: Option<&str>) {
        Self::show_application_name(&self.factory(), name);
    }

    /// Shows the currently registered application name, for a host that gives
    /// it one after the platform was set up.
    pub fn update_application_name() {
        let factory = FerroLocator::current().get_service::<ComPtr<IFerroNativeFactory>>();
        if let Some((factory, name)) = factory.zip(application_name()) {
            Self::show_application_name(&factory, Some(&name));
        }
    }

    fn show_application_name(factory: &IFerroNativeFactory, name: Option<&str>) {
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            if let Some(mac_options) = factory.get_mac_options() {
                mac_options.set_application_title(Some(&to_c_string(name))).check();
            }
        }
    }

    fn do_initialize(self: &Rc<Self>, options: FerroNativePlatformOptions) {
        *self.options.borrow_mut() = Some(options.clone());
        let factory = self.factory();
        let locator = FerroLocator::current_mutable();
        locator.bind_to_self(self.clone());

        let application_platform = FerroNativeApplicationPlatform::new(Rc::downgrade(self));

        let mac_opts = FerroLocator::current().get_service::<MacOSPlatformOptions>();
        let mac_opts = mac_opts.as_deref().cloned().unwrap_or_default();

        if let Some(mac_options) = factory.get_mac_options() {
            mac_options.set_disable_app_delegate(as_com_bool(mac_opts.disable_ferro_app_delegate)).check();
        }

        let deallocator = IFrnGCHandleDeallocatorCallback::from_impl(GCHandleDeallocator);
        let application_events = IFrnApplicationEvents::from_impl(application_platform.clone());
        let dispatcher = IFrnDispatcher::from_impl(FrnDispatcher);
        factory.initialize(Some(&deallocator), Some(&application_events), Some(&dispatcher)).check();

        if let Some(mac_options) = factory.get_mac_options() {
            mac_options.set_show_in_dock(as_com_bool(mac_opts.show_in_dock)).check();
            mac_options.set_disable_set_process_name(as_com_bool(mac_opts.disable_set_process_name)).check();
        }

        let clipboard_impl: Rc<dyn IClipboardImpl> =
            Rc::new(ClipboardImpl::new(factory.create_clipboard().check().expect("the native clipboard")));
        let clipboard: Rc<dyn IClipboard> = Clipboard::new(clipboard_impl.clone());

        Dispatcher::initialize_ui_thread_dispatcher(DispatcherImpl::new(
            factory.create_platform_threading_interface().check().expect("the native threading interface"),
        ));

        let cursor_factory: Rc<dyn ICursorFactory> =
            Rc::new(CursorFactory::new(factory.create_cursor_factory().check().expect("the native cursor factory")));
        let screens: Rc<dyn IScreenImpl> = {
            let factory = factory.clone();
            ScreenImpl::new(move |events| factory.create_screens(Some(events)).check())
        };
        let platform_settings: Rc<dyn IPlatformSettings> =
            NativePlatformSettings::new(factory.create_platform_settings().check().expect("the native settings"));
        let windowing_platform: Rc<dyn IWindowingPlatform> = self.clone();
        let render_timer = Arc::new(FerroNativeRenderTimer::new(
            factory.create_platform_render_timer().check().expect("the native render timer"),
        ));
        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(ThreadProxyRenderTimer::new(render_timer));
        *self.render_loop.borrow_mut() = Some(render_loop.clone());
        let lifetime_events: Rc<dyn IPlatformLifetimeEventsImpl> = application_platform;
        let application_commands: Rc<dyn INativeApplicationCommands> = Rc::new(MacOSNativeMenuCommands::new(
            factory.create_application_commands().check().expect("the native application commands"),
        ));

        let activatable_lifetime = Rc::new(MacOSActivatableLifetime::new());
        let drag_source: Rc<dyn IPlatformDragSource> = Rc::new(FerroNativeDragSource::new());
        let icon_loader: Rc<dyn IPlatformIconLoader> = Rc::new(IconLoader::new());
        *self.clipboard.borrow_mut() = Some(clipboard.clone());
        *self.screens.borrow_mut() = Some(screens.clone());
        *self.cursor_factory.borrow_mut() = Some(cursor_factory.clone());
        *self.platform_settings.borrow_mut() = Some(platform_settings.clone());
        *self.drag_source.borrow_mut() = Some(drag_source.clone());
        *self.icon_loader.borrow_mut() = Some(icon_loader.clone());

        locator
            .bind::<dyn ICursorFactory>()
            .to_constant(cursor_factory)
            .bind::<dyn IScreenImpl>()
            .to_constant(screens)
            .bind::<dyn IPlatformIconLoader>()
            .to_constant(icon_loader)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings)
            .bind::<dyn IWindowingPlatform>()
            .to_constant(windowing_platform)
            .bind::<dyn IClipboardImpl>()
            .to_constant(clipboard_impl)
            .bind::<dyn IClipboard>()
            .to_constant(clipboard)
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind::<dyn IMountedVolumeInfoProvider>()
            .to_constant(Rc::new(MacOSMountedVolumeInfoProvider))
            .bind::<dyn IPlatformDragSource>()
            .to_constant(drag_source)
            .bind::<dyn IPlatformLifetimeEventsImpl>()
            .to_constant(lifetime_events)
            .bind::<dyn INativeApplicationCommands>()
            .to_constant(application_commands)
            .bind::<dyn IActivatableLifetime>()
            .to_constant(activatable_lifetime.clone())
            // With its concrete type, for the application events of the
            // native side: they only go to the lifetime of this backend.
            .bind_to_self(activatable_lifetime);
        // The URL session of the `http:` and `https:` images, made by the first one (#1906): a hook
        // only the loading of a bitmap image reads, so that an application that loads none keeps
        // neither the fetcher nor its native session (docs/binary-size.md, section 4.36).
        #[cfg(feature = "image-fetcher")]
        set_platform_image_fetcher(|| Some(Rc::new(MacImageFetcher) as Rc<dyn IImageFetcher>));

        let storage_provider_api = StorageProviderApi::new(
            factory.create_storage_provider().check().expect("the native storage provider"),
            options.app_sandbox_enabled,
        );
        let storage_provider_factory: Rc<dyn IStorageProviderFactory> = storage_provider_api.clone();
        locator
            .bind::<dyn IStorageProviderFactory>()
            .to_constant(storage_provider_factory)
            // With its concrete type, for the receivers of files of this
            // backend (file activation, the clipboard): they ask for the
            // storage API of this backend only.
            .bind_to_self(storage_provider_api);

        locator.bind_to_self(Rc::new(PlatformHotkeyConfiguration::apple()));
        locator.bind_to_self(Rc::new(KeyGestureFormatInfo::apple()));

        let mut open_gl_skipped = false;
        for mode in &options.rendering_mode {
            match mode {
                FerroNativeRenderingMode::OpenGl => {
                    // A render backend built without OpenGL cannot draw with these graphics
                    // (the default Skia build on macOS is Graphite on Metal): the next mode.
                    if !render_interface_supports_open_gl() {
                        open_gl_skipped = true;
                        continue;
                    }
                    // A failure is ignored, as in the original: the next
                    // mode is tried.
                    let Ok(Some(display)) = factory.obtain_gl_display() else {
                        continue;
                    };
                    let Ok(gl) = FerroNativeGlPlatformGraphics::new(display, &factory) else {
                        continue;
                    };
                    *self.platform_graphics.borrow_mut() = Some(Arc::new(gl));
                    break;
                }
                FerroNativeRenderingMode::Metal => {
                    let Ok(metal) = MetalPlatformGraphics::new(&factory) else {
                        continue;
                    };
                    if metal.probe().is_err() {
                        continue;
                    }
                    *self.platform_graphics.borrow_mut() = Some(Arc::new(metal));
                    break;
                }
                FerroNativeRenderingMode::Dawn => {
                    #[cfg(feature = "dawn")]
                    {
                        if ferroui_rendering_contracts::platform::render_interface_supports_dawn() {
                            if let Some(dawn) = crate::dawn::MacOSDawnSupport::try_initialize(None, None, None) {
                                *self.platform_graphics.borrow_mut() = Some(dawn);
                                break;
                            }
                        }
                    }
                    continue;
                }
                FerroNativeRenderingMode::Software => break,
            }
        }

        let platform_graphics = self.platform_graphics.borrow().clone();
        if open_gl_was_the_only_way(&options.rendering_mode, open_gl_skipped, platform_graphics.is_some()) {
            panic!(
                "FerroNativePlatformOptions.rendering_mode has a value of {:?}, but no options were applied: \
                 the render backend of this build cannot render with OpenGL (docs/porting/apple-opengl.md).",
                options.rendering_mode
            );
        }
        if let Some(platform_graphics) = &platform_graphics {
            // One object for the services of this thread and for the
            // thread that renders, as in the reference: shared by its
            // contract.
            locator.bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(platform_graphics.clone()));
        }
    }

    /// Releases the native factory. A host calls this before the process
    /// exits; the native side calls it when the system terminates the
    /// application.
    pub fn dispose(&self) {
        if self.is_disposed.replace(true) {
            return;
        }

        let exporter = self.application_menu_exporter.borrow_mut().take();
        drop(exporter);
        let exporter = self.application_dock_menu_exporter.borrow_mut().take();
        drop(exporter);
        let factory = self.factory.borrow_mut().take();
        drop(factory);
    }

    fn options(&self) -> FerroNativePlatformOptions {
        self.options.borrow().clone().unwrap_or_default()
    }
}

impl IWindowingPlatform for FerroNativePlatform {
    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        WindowImpl::new(self.factory(), self.options(), self.top_level_services())
    }

    fn create_embeddable_top_level(&self) -> Rc<dyn ITopLevelImpl> {
        EmbeddableTopLevelImpl::new(self.factory(), self.top_level_services())
    }

    fn create_embeddable_window(&self) -> Rc<dyn IWindowImpl> {
        panic!("The method or operation is not implemented.");
    }

    fn create_tray_icon(&self) -> Option<Rc<dyn ITrayIconImpl>> {
        Some(Rc::new(TrayIconImpl::new(&self.factory())))
    }

    fn get_windows_z_order(&self, windows: &[Rc<dyn IWindowImpl>], z_order: &mut [i64]) {
        for (window, z_order) in windows.iter().zip(z_order.iter_mut()) {
            *z_order = window
                .as_any()
                .downcast_ref::<WindowImpl>()
                .and_then(|window| window.z_order())
                .map_or(0, |z| z as i64);
        }
    }
}

fn open_gl_was_the_only_way(modes: &[FerroNativeRenderingMode], open_gl_skipped: bool, has_graphics: bool) -> bool {
    open_gl_skipped
        && !has_graphics
        && !modes.contains(&FerroNativeRenderingMode::Software)
        && !modes.contains(&FerroNativeRenderingMode::Metal)
        && !modes.contains(&FerroNativeRenderingMode::Dawn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipping_open_gl_fails_only_when_it_was_the_only_way() {
        assert!(open_gl_was_the_only_way(&[FerroNativeRenderingMode::OpenGl], true, false));
        assert!(!open_gl_was_the_only_way(
            &[FerroNativeRenderingMode::OpenGl, FerroNativeRenderingMode::Software],
            true,
            false
        ));
        assert!(!open_gl_was_the_only_way(
            &[FerroNativeRenderingMode::OpenGl, FerroNativeRenderingMode::Metal],
            true,
            false
        ));
        assert!(!open_gl_was_the_only_way(&[FerroNativeRenderingMode::OpenGl], false, false));
        assert!(!open_gl_was_the_only_way(&[FerroNativeRenderingMode::OpenGl], true, true));
    }
}
