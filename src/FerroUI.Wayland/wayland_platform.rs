//! The start of the backend (the port of `WaylandPlatform.cs`).

use crate::clipboard::wayland_clipboard_impl::WaylandClipboardImpl;
use crate::clipboard::wayland_drag_source::WaylandDragSource;
use crate::ferro_wayland_exception::FerroWaylandError;
use crate::screens::i_wayland_outputs_sink::{IWaylandOutputsSink, WaylandOutputsSinkProxy};
use crate::screens::snapshot_screens_impl::SnapshotScreensImpl;
use crate::server::wayland_worker::WaylandWorker;
use crate::server::wayland_worker_client::WaylandWorkerClient;
use crate::wayland_cursor_factory::WaylandCursorFactory;
use crate::wayland_glib_dispatcher::WaylandGlibDispatcher;
use crate::wayland_platform_options::WaylandPlatformOptions;
use crate::wayland_top_level_factory::WaylandTopLevelFactory;
use ferroui_freedesktop::{DBusPlatformSettings, LinuxMountedVolumeInfoProvider};
use ferroui_linux_common::x11_icon_loader::X11IconLoader;
use ferroui_platform_core::platform::ManagedDispatcherImpl;
use ferroui_platform_core::rendering::IRenderLoop;
use ferroui_platform_core::threading::{Dispatcher, IDispatcherImpl};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_rendering_contracts::platform::{
    render_interface_supports_dawn, render_interface_supports_open_gl, render_interface_supports_vulkan,
};
use ferroui_vulkan::VulkanOptions;
use ferroui_windowing_contracts::input::platform::{
    Clipboard, IClipboard, IClipboardImpl, IPlatformDragSource, KeyGestureFormatInfo, PlatformHotkeyConfiguration,
};
use ferroui_windowing_contracts::input::KeyModifiers;
use ferroui_windowing_contracts::platform::{
    ICursorFactory, IPlatformIconLoader, IPlatformSettings, IScreenImpl, IWindowingPlatform,
};
use ferroui_windowing_contracts::storage::IMountedVolumeInfoProvider;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::sync::Arc;

pub struct WaylandPlatform;

impl WaylandPlatform {
    /// Creates and initializes a standalone Wayland windowing platform directly with `options`,
    /// without requiring `AppBuilder`, `Compositor`, or `ferroui-controls`.
    pub fn new(options: WaylandPlatformOptions) -> Result<Rc<WaylandTopLevelFactory>, FerroWaylandError> {
        Self::try_initialize_standalone(options)
    }

    /// Starts the backend.
    ///
    /// # Panics
    /// Panics when the backend cannot be started (the exception of the reference).
    pub fn initialize(options: WaylandPlatformOptions) {
        if let Some(error) = Self::try_initialize(options) {
            ferroui_platform_core::refuse!(State, (), "{error}");
        }
    }

    /// Starts the backend, or says why it cannot be started. Nothing is registered in the
    /// second case, and the dispatcher of the UI thread has no implementation yet, so
    /// another backend can still be started.
    pub fn try_initialize(options: WaylandPlatformOptions) -> Option<FerroWaylandError> {
        Self::try_initialize_standalone(options).err()
    }

    /// Starts the backend and returns its [`WaylandTopLevelFactory`] (which also owns the
    /// [`WaylandWorkerClient`]), or returns the initialization error without mutating global state.
    pub fn try_initialize_standalone(
        options: WaylandPlatformOptions,
    ) -> Result<Rc<WaylandTopLevelFactory>, FerroWaylandError> {
        // In some cases we aren't allowed to open multiple connections (e. g. WAYLAND_SOCKET env
        // is used), so we can't do separate usability checks and bail before doing any initialization.
        // Instead we do full startup sequence with the worker on its thread and wait for it
        // to get to the globals, which is the point where we can make an informed decision
        // about wl_display being usable.
        let mut worker_options = options.for_worker();
        worker_options.render_interface_supports_open_gl = render_interface_supports_open_gl();
        worker_options.render_interface_supports_vulkan = render_interface_supports_vulkan();
        worker_options.render_interface_supports_dawn = render_interface_supports_dawn();
        worker_options.vulkan_options =
            FerroLocator::current().get_service::<VulkanOptions>().map(|vulkan_options| (*vulkan_options).clone());
        let connection = match WaylandWorker::probe(&worker_options) {
            Ok(connection) => connection,
            Err(error) => return Err(FerroWaylandError::with_inner("Unable to connect to Wayland display", error)),
        };

        // The dispatcher over GLib needs its libraries: asked before the worker is started,
        // so that a failure leaves nothing running.
        let dispatcher_impl: Rc<dyn IDispatcherImpl> = if options.use_g_lib_main_loop {
            WaylandGlibDispatcher::new(options.external_g_lib_main_loop_exception_logger.clone())?
        } else {
            Rc::new(ManagedDispatcherImpl::new(None))
        };

        let worker = WaylandWorker::new()?;

        // NOTE: This technically mutates the global state since it touches the dispatcher,
        // which designates the current thread as the UI one, but it's generally safe to do
        let screens = SnapshotScreensImpl::new();
        let screens_sink: Rc<dyn IWaylandOutputsSink> = screens.clone();
        let screens_proxy = WaylandOutputsSinkProxy::new(screens_sink, Dispatcher::ui_thread());

        let (init_sender, init_receiver) = channel();
        worker.start(worker_options, connection, Some(screens_proxy), init_sender)?;

        match init_receiver.recv() {
            Ok(None) => {}
            Ok(Some(init_error)) => return Err(init_error),
            Err(_) => return Err(FerroWaylandError::new("The Wayland worker ended before it bound its globals")),
        }

        Dispatcher::initialize_ui_thread_dispatcher(dispatcher_impl);

        let client = WaylandWorkerClient::with_fallback_storage(
            worker.clone(),
            options.fallback_storage_provider_factory.clone(),
        );

        let clipboard_impl = WaylandClipboardImpl::new(worker.clone());
        let clipboard: Rc<dyn IClipboard> = Clipboard::new(clipboard_impl.clone());
        let clipboard_impl: Rc<dyn IClipboardImpl> = clipboard_impl;
        let drag_source: Rc<dyn IPlatformDragSource> = Rc::new(WaylandDragSource::new());

        let render_loop: Arc<dyn IRenderLoop> = worker.render_loop().clone();
        let cursor_factory: Rc<dyn ICursorFactory> = Rc::new(WaylandCursorFactory::new(client.clone()));
        let platform_settings: Rc<dyn IPlatformSettings> = DBusPlatformSettings::new();
        let mounted_volumes: Rc<dyn IMountedVolumeInfoProvider> = Rc::new(LinuxMountedVolumeInfoProvider::new());
        let icon_loader: Rc<dyn IPlatformIconLoader> = Rc::new(X11IconLoader::new());
        let screens_impl: Rc<dyn IScreenImpl> = screens.clone();
        let factory = Rc::new(WaylandTopLevelFactory::with_services(
            client.clone(),
            screens_impl.clone(),
            clipboard.clone(),
            cursor_factory.clone(),
            platform_settings.clone(),
            drag_source.clone(),
            icon_loader.clone(),
        ));
        let windowing_platform: Rc<dyn IWindowingPlatform> = factory.clone();

        FerroLocator::current_mutable()
            .bind::<dyn IWindowingPlatform>()
            .to_constant(windowing_platform)
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind_to_self(Rc::new(PlatformHotkeyConfiguration::new(KeyModifiers::CONTROL)))
            .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Super", "Ctrl", "Alt", "Shift")))
            .bind::<dyn ICursorFactory>()
            .to_constant(cursor_factory)
            .bind::<dyn IClipboardImpl>()
            .to_constant(clipboard_impl)
            .bind::<dyn IClipboard>()
            .to_constant(clipboard)
            .bind::<dyn IPlatformDragSource>()
            .to_constant(drag_source)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings)
            .bind::<dyn IMountedVolumeInfoProvider>()
            .to_constant(mounted_volumes)
            .bind::<dyn IPlatformIconLoader>()
            .to_constant(icon_loader)
            .bind::<dyn IScreenImpl>()
            .to_constant(screens_impl)
            // Not in the reference: the client and the screens under their own types, for
            // code that asks the backend about itself (the example does).
            .bind_to_self(factory.clone())
            .bind_to_self(client)
            .bind_to_self(screens);

        Ok(factory)
    }
}
