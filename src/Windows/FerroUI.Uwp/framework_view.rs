//! The activation of the application: the view source and the view
//! `CoreApplication.Run` asks for, and what the host does at each step of
//! the life of the view (docs/porting/uwp-xbox.md, section 3).
//!
//! `main` initialises the Windows Runtime and calls `CoreApplication.Run`
//! with the view source ([`run_app`]). The system creates the thread of the
//! view and calls the view there:
//!
//! 1. `Initialize`: the handlers of the activation, the suspension, the
//!    resumption and the exit;
//! 2. `SetWindow`: the window, its dispatcher, the scale of the display,
//!    the layout without scaling (1920 by 1080 effective pixels on a
//!    1080p output) over the whole window, and the handlers of its events;
//! 3. `Load`: the framework is set up on the thread (the platform of the
//!    host, the application, its main view, the top-level over the swap
//!    chain of the window);
//! 4. `Run`: the window is activated and the loop of the dispatcher runs
//!    until the application shuts down; then the framework stops and the
//!    process ends (`process_end.rs`), so `Run` never returns.
//!
//! Every callback of the system runs under the panic guard of the Windows
//! backend (`ferroui_win32::wnd_proc_guard`), or under its own
//! `catch_unwind` where it has no loop to raise the panic again in: a
//! panic is logged with its stack (`uwp_log.rs`) and ends the process.
//! The objects the host gives the system answer to `IAgileObject` and hold
//! no state: the state of the view is a thread-local value of the thread of
//! the view, which a callback on another thread does not see.

/// Presentation surface mode used by the UWP `CoreWindow` host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UwpSurfaceKind {
    /// Flip-model `CreateSwapChainForCoreWindow` wrapped by ANGLE (`SwapChainGlSurface`) for Skia.
    AngleCoreWindow,
    /// XAML-free `Windows.UI.Composition` `ISwapChainPanelNative` surface (`"SwapChainPanel"`) for
    /// Direct3D 12 WebGPU renderers (`ferroui-progpu-rust`, `ferroui-progpu`).
    CompositionSwapChainPanel,
    /// Direct `CoreWindow` native handle surface (`"CoreWindow"`) for Direct3D 11 / Direct2D
    /// (`ferroui-direct2d`) via `IDXGIFactory2::CreateSwapChainForCoreWindow`.
    DirectCoreWindow,
}

impl UwpSurfaceKind {
    /// Default presentation surface for the crate's active compile-time features.
    pub const fn default_for_build() -> Self {
        #[cfg(feature = "angle")]
        {
            Self::AngleCoreWindow
        }
        #[cfg(not(feature = "angle"))]
        {
            Self::CompositionSwapChainPanel
        }
    }
}

#[cfg(all(windows, feature = "debug-server"))]
pub(crate) use imp::run_on_ui_thread;
#[cfg(windows)]
pub(crate) use imp::{cleanup_raw, is_ui_thread, poll_gamepads, queue_gamepad_refresh};
#[cfg(windows)]
pub use imp::{run_app, run_app_with_surface, run_raw_app, RawWindow};

/// Completes a suspension deferral even if the work is dropped or unwinds.
#[cfg(any(windows, test))]
struct SuspensionDeferral<F: FnOnce()>(Option<F>);

#[cfg(any(windows, test))]
impl<F: FnOnce()> SuspensionDeferral<F> {
    fn complete(&mut self) {
        if let Some(complete) = self.0.take() {
            complete();
        }
    }
}

#[cfg(any(windows, test))]
impl<F: FnOnce()> Drop for SuspensionDeferral<F> {
    fn drop(&mut self) {
        self.complete();
    }
}

#[cfg(windows)]
mod imp {
    use super::{SuspensionDeferral, UwpSurfaceKind};
    use crate::app_data;
    use crate::composition_surface::CompositionSwapChainPanelHost;
    use crate::core_window_surface::{self, CoreWindowNativeSurface, WindowMetrics};
    use crate::interop::delegates::*;
    use crate::interop::win_rt::{borrowed_string, factory, flag, to_abi, AgileComPtr};
    use crate::interop::*;
    use crate::process_end::{end_process, FAILURE_EXIT_CODE};
    use crate::uwp_input::{self, KeyOutcome, WindowKey};
    use crate::uwp_log;
    use crate::uwp_platform::{initialize_platform, UwpLifetime};
    use crate::uwp_text_input::{UwpInputPane, UwpInputPaneFeatureProvider, UwpTextInputMethod};
    use ferroui_base::rendering::composition::Compositor;
    use ferroui_base::Ref;
    use ferroui_base::Size as FerroSize;
    use ferroui_controls::application_lifetimes::{
        IApplicationLifetime, IControlledApplicationLifetime,
    };
    use ferroui_controls::{AppBuilder, Application};
    use ferroui_microcom::{make_com_with, ComPtr, HResult, IUnknown, Interface, InterfaceEntry};
    use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
    use ferroui_rendering_contracts::platform::MemoryTrimLevel;
    use ferroui_win32::open_gl::angle::SwapChainGlSurface;
    use ferroui_win32::SwapChainTopLevelImpl;
    use std::cell::{Cell, RefCell};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::rc::Rc;
    use std::sync::{Arc, OnceLock};
    use std::thread::{self, ThreadId};

    // The function of `main` that starts the Windows Runtime on its thread, from the API set of
    // the Windows Runtime (the certification kit rejects it imported from combase.dll).
    #[cfg_attr(
        not(target_arch = "x86"),
        link(name = "api-ms-win-core-winrt-l1-1-0", kind = "raw-dylib")
    )]
    #[cfg_attr(
        target_arch = "x86",
        link(
            name = "api-ms-win-core-winrt-l1-1-0",
            kind = "raw-dylib",
            import_name_type = "undecorated"
        )
    )]
    extern "system" {
        fn RoInitialize(init_type: i32) -> i32;
    }
    const RO_INIT_MULTITHREADED: i32 = 1;

    /// The function of the application that configures its builder (the
    /// application type, the renderer, the text shaping, the options),
    /// called on the thread of the view. A plain function, so that the main
    /// thread can hand it to that thread.
    static CREATE_APP_BUILDER: OnceLock<fn() -> AppBuilder> = OnceLock::new();
    static SURFACE_KIND: OnceLock<UwpSurfaceKind> = OnceLock::new();

    static RUN_RAW: OnceLock<fn(RawWindow) -> Result<(), HResult>> = OnceLock::new();

    type Cleanup = Rc<dyn Fn(bool)>;

    ferroui_base::ferro_thread_local! {
        static RAW_CLEANUP: RefCell<Option<Cleanup>> = const { RefCell::new(None) };
    }

    pub(crate) fn cleanup_raw(suspending: bool) {
        let cleanup = RAW_CLEANUP.try_with(|slot| slot.try_borrow().ok()?.clone());
        if let Ok(Some(cleanup)) = cleanup {
            cleanup(suspending);
        }
    }

    /// The CoreWindow and event pump for a renderer that owns its graphics stack.
    pub struct RawWindow(Rc<Host>);

    impl RawWindow {
        /// Gets the window identity for CreateSwapChainForCoreWindow.
        pub fn window(&self) -> Result<ComPtr<IUnknown>, HResult> {
            self.0.window().ok_or(HResult::POINTER)?.cast()
        }

        /// Physical dimensions of the window at the current display scale.
        pub fn pixel_size(&self) -> (i32, i32) {
            self.0.metrics.pixel_size()
        }

        /// Installs cleanup for suspension, exit and the panic hook. The
        /// argument is true during suspension, when the renderer must also Trim.
        pub fn set_cleanup(&self, cleanup: impl Fn(bool) + 'static) {
            RAW_CLEANUP.with(|slot| *slot.borrow_mut() = Some(Rc::new(cleanup)));
        }

        /// Dispatches events between small units of graphics work. Returns false
        /// when Back, suspension or exit interrupted the current operation.
        pub fn checkpoint(&self) -> Result<bool, HResult> {
            let dispatcher = self.0.dispatcher.borrow().clone().ok_or(HResult::POINTER)?;
            dispatcher.process_events(CoreProcessEventsOption::ProcessAllIfPresent)?;
            let interrupted = self.0.raw_interrupted.replace(false);
            while !self.exiting() && (self.0.suspended.get() || !self.0.visible.get()) {
                dispatcher.process_events(CoreProcessEventsOption::ProcessOneAndAllPending)?;
            }
            let interrupted_while_hidden = self.0.raw_interrupted.replace(false);
            Ok(!(interrupted || interrupted_while_hidden || self.exiting()))
        }

        /// Whether View, CoreWindow.Close or CoreApplication.Exiting requested exit.
        pub fn exiting(&self) -> bool {
            self.0.raw_exit.get()
        }
    }

    /// Run a native CoreWindow renderer with the host's activation and lifecycle.
    /// The renderer drives the dispatcher with [RawWindow::checkpoint].
    pub fn run_raw_app(run: fn(RawWindow) -> Result<(), HResult>) -> ! {
        let _ = RUN_RAW.set(run);
        run_core()
    }

    /// The dispatcher of the window, for a callback the system raises on
    /// another thread (it posts its work to the UI thread).
    static UI_DISPATCHER: OnceLock<AgileComPtr<ICoreDispatcher>> = OnceLock::new();

    /// Only this thread has a dispatcher loop that can re-raise a pending panic.
    static UI_THREAD: OnceLock<ThreadId> = OnceLock::new();

    pub(crate) fn is_ui_thread() -> bool {
        UI_THREAD.get() == Some(&thread::current().id())
    }

    /// Active presentation surface backing `SwapChainTopLevelImpl`.
    enum HostSurface {
        Angle(Arc<SwapChainGlSurface>),
        Composition(CompositionSwapChainPanelHost),
        CoreWindow(Arc<CoreWindowNativeSurface>),
    }

    impl HostSurface {
        fn platform_surface(&self) -> Arc<dyn IPlatformRenderSurface> {
            match self {
                HostSurface::Angle(surface) => surface.clone(),
                HostSurface::Composition(host) => host.surface(),
                HostSurface::CoreWindow(surface) => surface.clone(),
            }
        }

        fn resize(&self, width: f32, height: f32) {
            if let HostSurface::Composition(host) = self {
                host.resize(width, height);
            }
        }

        fn dispose(&self) {
            match self {
                HostSurface::Angle(surface) => surface.dispose_swap_chain(),
                HostSurface::Composition(host) => host.dispose(),
                HostSurface::CoreWindow(surface) => surface.invalidate(),
            }
        }
    }

    /// The state of the view, on the thread of the view.
    struct Host {
        window: RefCell<Option<Rc<ComPtr<ICoreWindow>>>>,
        dispatcher: RefCell<Option<ComPtr<ICoreDispatcher>>>,
        display_information: RefCell<Option<ComPtr<IDisplayInformation>>>,
        metrics: Arc<WindowMetrics>,
        surface: RefCell<Option<HostSurface>>,
        input_pane: RefCell<Option<Rc<UwpInputPane>>>,
        text_input: RefCell<Option<Rc<UwpTextInputMethod>>>,
        pending_high_surrogate: Cell<Option<u16>>,
        lifetime: RefCell<Option<Rc<UwpLifetime>>>,
        application: RefCell<Option<Ref<Application>>>,
        visible: Cell<bool>,
        suspended: Cell<bool>,
        raw_exit: Cell<bool>,
        raw_interrupted: Cell<bool>,
        subscriptions: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    ferroui_base::ferro_thread_local! {
        static HOST: RefCell<Option<Rc<Host>>> = const { RefCell::new(None) };
    }

    fn with_host<R>(action: impl FnOnce(&Rc<Host>) -> R) -> Option<R> {
        let host = HOST.try_with(|host| host.borrow().clone()).ok().flatten()?;
        Some(action(&host))
    }

    /// Runs `body` of a callback of the system that has no loop to raise a
    /// panic in: a panic is logged by the hook and ends the process.
    fn fatal_guard<R>(what: &str, body: impl FnOnce() -> Result<R, HResult>) -> Result<R, HResult> {
        match catch_unwind(AssertUnwindSafe(body)) {
            Ok(result) => {
                if let Err(error) = &result {
                    uwp_log::error(&format!("{what} failed: {error}"));
                    #[cfg(feature = "debug-server")]
                    crate::debug_server::stop();
                    with_host(|host| host.unsubscribe_events());
                }
                result
            }
            Err(_) => {
                uwp_log::error(&format!("{what} panicked: the application ends"));
                #[cfg(feature = "debug-server")]
                crate::debug_server::stop();
                with_host(|host| host.unsubscribe_events());
                end_process(FAILURE_EXIT_CODE)
            }
        }
    }

    /// Runs the application: called by `main`, never returns.
    ///
    /// `create_app_builder` configures the builder of the application (its
    /// type, `use_skia`, `use_harfbuzz`, options); the host adds its
    /// platform and its lifetime, on the thread of the view. The main view
    /// is set through the single-view lifetime
    /// (`ISingleViewApplicationLifetime::set_main_view`) when the
    /// framework's initialisation completes.
    pub fn run_app(create_app_builder: fn() -> AppBuilder) -> ! {
        run_app_with_surface(UwpSurfaceKind::default_for_build(), create_app_builder)
    }

    /// Runs the application using an explicit presentation surface mode (`AngleCoreWindow`,
    /// `CompositionSwapChainPanel` for ProGPU D3D12, or `DirectCoreWindow` for Direct2D).
    pub fn run_app_with_surface(
        surface: UwpSurfaceKind,
        create_app_builder: fn() -> AppBuilder,
    ) -> ! {
        let _ = SURFACE_KIND.set(surface);
        let _ = CREATE_APP_BUILDER.set(create_app_builder);
        run_core()
    }

    fn configure_shader_cache_dir() {
        if std::env::var_os("FERROUI_SHADER_CACHE_DIR").is_some() {
            return;
        }
        let Some(cache_dir) = app_data::local_cache_folder().or_else(app_data::local_folder) else {
            return;
        };
        // SAFETY: called once on the main thread during `run_core` before `CoreApplication.Run`
        // spawns view or renderer worker threads.
        unsafe { std::env::set_var("FERROUI_SHADER_CACHE_DIR", &cache_dir) };
        uwp_log::info(&format!(
            "configured FERROUI_SHADER_CACHE_DIR={}",
            cache_dir.display()
        ));
    }

    fn configure_graphics_backend() {
        if RUN_RAW.get().is_some() || std::env::var_os("PROGPU_WGPU_BACKEND").is_some() {
            return;
        }
        let surface_kind = SURFACE_KIND
            .get()
            .copied()
            .unwrap_or_else(UwpSurfaceKind::default_for_build);
        if surface_kind == UwpSurfaceKind::CompositionSwapChainPanel {
            // `wgpu-hal` only implements `SurfaceTargetUnsafe::SwapChainPanel` on the Direct3D 12
            // backend (`#[cfg(dx12)]`). Defaulting `PROGPU_WGPU_BACKEND=dx12` prevents Vulkan/GL
            // adapter selection from rejecting the UWP composition panel.
            // SAFETY: called once on the main thread during `run_core` before `CoreApplication.Run`
            // spawns view or renderer worker threads.
            unsafe { std::env::set_var("PROGPU_WGPU_BACKEND", "dx12") };
            uwp_log::info("configured PROGPU_WGPU_BACKEND=dx12 for CompositionSwapChainPanel");
        }
    }

    fn run_core() -> ! {
        uwp_log::install();
        uwp_log::info(&format!("ferroui-uwp {} starts", env!("CARGO_PKG_VERSION")));
        // SAFETY: takes a number.
        let hr = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        if hr < 0 {
            uwp_log::error(&format!("RoInitialize failed: 0x{:08X}", hr as u32));
            end_process(FAILURE_EXIT_CODE);
        }
        match app_data::local_folder() {
            Some(folder) => uwp_log::open_file(&folder),
            None => {
                uwp_log::warn("the local folder of the package is not known: the log goes to the debug output alone");
                uwp_log::no_file();
            }
        }
        configure_shader_cache_dir();
        configure_graphics_backend();
        app_data::log_app_memory("startup");

        let result = (|| -> Result<(), HResult> {
            let application =
                factory::<ICoreApplication>("Windows.ApplicationModel.Core.CoreApplication")?;
            let source: ComPtr<IFrameworkViewSource> =
                make_com_with(ViewSource, [InterfaceEntry::of::<IAgileObject>()]);
            uwp_log::info("CoreApplication.Run");
            application.run(Some(&source))
        })();
        // Run returns once the view has ended, which the host never lets it
        // do: the end of the process comes from the view.
        match result {
            Ok(()) => {
                uwp_log::warn("CoreApplication.Run returned");
                end_process(0)
            }
            Err(error) => {
                uwp_log::error(&format!("CoreApplication.Run failed: {error}"));
                end_process(FAILURE_EXIT_CODE)
            }
        }
    }

    /// The view source: one view, the host's.
    struct ViewSource;

    inspectable!(ViewSource, "FerroUI.Uwp.ViewSource", [IFrameworkViewSource]);

    impl IFrameworkViewSourceImpl for ViewSource {
        fn create_view(&self) -> Result<Option<ComPtr<IFrameworkView>>, HResult> {
            Ok(Some(make_com_with(
                View,
                [InterfaceEntry::of::<IAgileObject>()],
            )))
        }
    }

    impl IAgileObjectImpl for ViewSource {}

    /// The view. Its state is the thread-local [`Host`] of the thread of the
    /// view.
    struct View;

    inspectable!(View, "FerroUI.Uwp.View", [IFrameworkView]);

    impl IAgileObjectImpl for View {}

    impl IFrameworkViewImpl for View {
        fn initialize(
            &self,
            application_view: Option<&ICoreApplicationView>,
        ) -> Result<(), HResult> {
            fatal_guard("IFrameworkView.Initialize", || {
                uwp_log::info("IFrameworkView.Initialize");
                let _ = UI_THREAD.set(thread::current().id());
                let host = Rc::new(Host {
                    window: RefCell::new(None),
                    dispatcher: RefCell::new(None),
                    display_information: RefCell::new(None),
                    metrics: Arc::new(WindowMetrics::new(1920.0, 1080.0, 1.0)),
                    surface: RefCell::new(None),
                    input_pane: RefCell::new(None),
                    text_input: RefCell::new(None),
                    pending_high_surrogate: Cell::new(None),
                    lifetime: RefCell::new(None),
                    application: RefCell::new(None),
                    visible: Cell::new(true),
                    suspended: Cell::new(false),
                    raw_exit: Cell::new(false),
                    raw_interrupted: Cell::new(false),
                    subscriptions: RefCell::new(Vec::new()),
                });
                HOST.with(|slot| *slot.borrow_mut() = Some(host.clone()));

                if let Some(view) = application_view {
                    // A view must activate its window, or the splash screen
                    // stays.
                    host.track_subscription(
                        "CoreApplicationView.Activated",
                        view,
                        view.add_activated(Some(&activated_handler(|_, _| {
                            with_host(|host| host.activate_window("Activated"));
                        })))?,
                        ICoreApplicationView::remove_activated,
                    );
                }

                let application =
                    factory::<ICoreApplication>("Windows.ApplicationModel.Core.CoreApplication")?;
                host.track_subscription(
                    "CoreApplication.Suspending",
                    &*application,
                    application.add_suspending(Some(&suspending_handler(|_, args| {
                        on_suspending(args);
                    })))?,
                    ICoreApplication::remove_suspending,
                );
                host.track_subscription(
                    "CoreApplication.Resuming",
                    &*application,
                    application.add_resuming(Some(&object_handler(|_, _| {
                        run_on_ui_thread("Resuming", || {
                            with_host(|host| host.resume());
                        });
                    })))?,
                    ICoreApplication::remove_resuming,
                );
                if let Ok(exit) = application.cast::<ICoreApplicationExit>() {
                    host.track_subscription(
                        "CoreApplication.Exiting",
                        &*exit,
                        exit.add_exiting(Some(&object_handler(|_, _| {
                            run_on_ui_thread("Exiting", || {
                                uwp_log::info("CoreApplication.Exiting");
                                with_host(|host| host.shut_down(0));
                            });
                        })))?,
                        ICoreApplicationExit::remove_exiting,
                    );
                }
                if let Ok(memory_manager) =
                    factory::<IMemoryManagerStatics>("Windows.System.MemoryManager")
                {
                    if let Ok(token) =
                        memory_manager.add_app_memory_usage_increased(Some(&object_handler(|_, _| {
                            let level = app_data::app_memory_usage_level();
                            if app_data::is_high_memory_pressure(level) {
                                let level_val = level.unwrap_or(app_data::HIGH_MEMORY_PRESSURE_LEVEL);
                                uwp_log::warn(&format!(
                                    "MemoryManager.AppMemoryUsageIncreased: high pressure (level={level_val}), scheduling critical GPU/compositor trim"
                                ));
                                run_on_ui_thread("AppMemoryUsageIncreased", move || {
                                    with_host(|host| host.trim_for_memory_pressure(level_val));
                                });
                            }
                        })))
                    {
                        host.track_subscription(
                            "MemoryManager.AppMemoryUsageIncreased",
                            &*memory_manager,
                            token,
                            IMemoryManagerStatics::remove_app_memory_usage_increased,
                        );
                    }
                }
                Ok(())
            })
        }

        fn set_window(&self, window: Option<&ICoreWindow>) -> Result<(), HResult> {
            fatal_guard("IFrameworkView.SetWindow", || {
                let window = window.map(ComPtr::from_ref).ok_or(HResult::POINTER)?;
                with_host(|host| host.set_window(window)).ok_or(HResult::POINTER)?
            })
        }

        fn load(&self, entry_point: isize) -> Result<(), HResult> {
            fatal_guard("IFrameworkView.Load", || {
                uwp_log::info(&format!(
                    "IFrameworkView.Load ({})",
                    borrowed_string(entry_point).unwrap_or_default()
                ));
                if RUN_RAW.get().is_some() {
                    return Ok(());
                }
                with_host(|host| host.load()).ok_or(HResult::POINTER)?
            })
        }

        fn run(&self) -> Result<(), HResult> {
            fatal_guard("IFrameworkView.Run", || {
                let host = with_host(Rc::clone).ok_or(HResult::POINTER)?;
                let code = host.run();
                end_process(code)
            })
        }

        fn uninitialize(&self) -> Result<(), HResult> {
            // `Run` normally ends the process. Clean up here if the system
            // uninitializes the view before entering Run.
            fatal_guard("IFrameworkView.Uninitialize", || {
                uwp_log::info("IFrameworkView.Uninitialize");
                #[cfg(feature = "debug-server")]
                crate::debug_server::stop();
                with_host(|host| host.unsubscribe_events());
                Ok(())
            })
        }
    }

    /// Runs `work` on the UI thread: at once when this is the UI thread,
    /// posted to the dispatcher of the window when the system raised the
    /// event on another thread.
    pub(crate) fn run_on_ui_thread(what: &'static str, work: impl FnOnce() + Send + 'static) {
        if is_ui_thread() {
            work();
            return;
        }
        post_to_ui_thread(what, work);
    }

    fn post_to_ui_thread(what: &'static str, work: impl FnOnce() + Send + 'static) {
        match UI_DISPATCHER.get() {
            Some(dispatcher) => {
                if let Err(error) = dispatcher.get().run_async(
                    CoreDispatcherPriority::High,
                    Some(&dispatched_handler(work)),
                ) {
                    uwp_log::error(&format!("{what}: CoreDispatcher.RunAsync failed: {error}"));
                }
            }
            None => uwp_log::warn(&format!("{what} before the window: nothing to do")),
        }
    }

    /// Post even from the UI thread. WinRT can report hotplug during a
    /// controller call, where refreshing the list would reenter polling.
    pub(crate) fn queue_gamepad_refresh() {
        post_to_ui_thread("Gamepad hotplug", || {
            if let Some(lifetime) = with_host(|host| host.lifetime()).flatten() {
                lifetime.refresh_gamepads();
            }
        });
    }

    pub(crate) fn poll_gamepads(from_frame: bool) -> bool {
        with_host(|host| host.lifetime())
            .flatten()
            .is_some_and(|lifetime| lifetime.poll_gamepads(from_frame))
    }

    /// `CoreApplication.Suspending`: rendering stops and the device is
    /// trimmed, under a deferral, on the UI thread.
    fn on_suspending(args: Option<&ISuspendingEventArgs>) {
        let deferral = args
            .and_then(|args| args.suspending_operation().ok().flatten())
            .and_then(|operation| operation.get_deferral().ok().flatten());
        // SAFETY: a deferral of a suspension is agile (it may be completed
        // on any thread).
        let deferral = deferral.map(|deferral| unsafe { AgileComPtr::new(deferral) });
        let mut deferral = SuspensionDeferral(deferral.map(|deferral| {
            move || {
                if let Err(error) = deferral.get().complete() {
                    uwp_log::warn(&format!("SuspendingDeferral.Complete failed: {error}"));
                }
            }
        }));
        run_on_ui_thread("Suspending", move || {
            with_host(|host| host.suspend());
            deferral.complete();
        });
    }

    impl Host {
        fn track_subscription<T: Interface>(
            &self,
            event: &'static str,
            source: &T,
            token: EventRegistrationToken,
            remove: fn(&T, EventRegistrationToken) -> Result<(), HResult>,
        ) {
            let source = ComPtr::from_ref(source);
            self.subscriptions.borrow_mut().push(Box::new(move || {
                if let Err(error) = remove(&source, token) {
                    uwp_log::warn(&format!("Unsubscribing {event} failed: {error}"));
                }
            }));
        }

        fn unsubscribe_events(&self) {
            if let Some(text_input) = self.text_input.borrow_mut().take() {
                text_input.dispose();
            }
            if let Some(input_pane) = self.input_pane.borrow_mut().take() {
                input_pane.dispose();
            }
            if let Some(lifetime) = self.lifetime() {
                lifetime.close_gamepads();
            }
            let subscriptions = std::mem::take(&mut *self.subscriptions.borrow_mut());
            for unsubscribe in subscriptions.into_iter().rev() {
                unsubscribe();
            }
        }

        fn window(&self) -> Option<ComPtr<ICoreWindow>> {
            self.window.borrow().as_ref().map(|w| (**w).clone())
        }

        fn lifetime(&self) -> Option<Rc<UwpLifetime>> {
            self.lifetime.borrow().clone()
        }

        fn activate_window(&self, why: &str) {
            if let Some(window) = self.window() {
                match window.activate() {
                    Ok(()) => uwp_log::info(&format!("CoreWindow.Activate ({why})")),
                    Err(error) => {
                        uwp_log::warn(&format!("CoreWindow.Activate ({why}) failed: {error}"))
                    }
                }
            }
        }

        /// The scale of the display: `RawPixelsPerViewPixel`, or the
        /// resolution scale where the display has no second interface.
        fn display_scale(&self) -> f64 {
            let Some(display) = self.display_information.borrow().clone() else {
                return 1.0;
            };
            if let Some(scale) = display
                .cast::<IDisplayInformation2>()
                .ok()
                .and_then(|display| display.raw_pixels_per_view_pixel().ok())
            {
                if scale > 0.0 {
                    return scale;
                }
            }
            match display.resolution_scale() {
                Ok(percent) if percent > 0 => f64::from(percent) / 100.0,
                _ => 1.0,
            }
        }

        fn set_window(&self, window: ComPtr<ICoreWindow>) -> Result<(), HResult> {
            uwp_log::info("IFrameworkView.SetWindow");
            let dispatcher = window.dispatcher()?.ok_or(HResult::POINTER)?;
            // SAFETY: CoreDispatcher is agile.
            let _ = UI_DISPATCHER.set(unsafe { AgileComPtr::new(dispatcher.clone()) });
            *self.dispatcher.borrow_mut() = Some(dispatcher);
            *self.window.borrow_mut() = Some(Rc::new(window.clone()));
            core_window_surface::set_window(Some(window.clone()));

            // The layout in physical pixels of the output (1920 by 1080
            // effective pixels on a 1080p output, rather than 960 by 540 at
            // the scale of 200 % an Xbox gives an application by default),
            // over the whole window rather than its TV-safe part: the sample
            // keeps its own margin.
            match factory::<IApplicationViewScalingStatics>(
                "Windows.UI.ViewManagement.ApplicationViewScaling",
            )
            .and_then(|scaling| scaling.try_set_disable_layout_scaling(to_abi(true)))
            {
                Ok(done) => uwp_log::info(&format!(
                    "ApplicationViewScaling.TrySetDisableLayoutScaling: {}",
                    done != 0
                )),
                Err(error) => uwp_log::warn(&format!(
                    "ApplicationViewScaling.TrySetDisableLayoutScaling failed: {error}"
                )),
            }
            let bounds_mode =
                factory::<IApplicationViewStatics2>("Windows.UI.ViewManagement.ApplicationView")
                    .and_then(|statics| statics.get_for_current_view()?.ok_or(HResult::POINTER))
                    .and_then(|view| view.cast::<IApplicationView2>())
                    .and_then(|view| {
                        view.set_desired_bounds_mode(ApplicationViewBoundsMode::UseCoreWindow)
                    });
            match bounds_mode {
                Ok(done) => uwp_log::info(&format!(
                    "ApplicationView.SetDesiredBoundsMode(UseCoreWindow): {}",
                    done != 0
                )),
                Err(error) => uwp_log::warn(&format!(
                    "ApplicationView.SetDesiredBoundsMode failed: {error}"
                )),
            }

            match factory::<IDisplayInformationStatics>(
                "Windows.Graphics.Display.DisplayInformation",
            )
            .and_then(|statics| statics.get_for_current_view())
            {
                Ok(display) => *self.display_information.borrow_mut() = display,
                Err(error) => uwp_log::warn(&format!(
                    "DisplayInformation.GetForCurrentView failed: {error}"
                )),
            }
            let bounds = window.bounds()?;
            let scale = self.display_scale();
            self.metrics
                .set_size(f64::from(bounds.width), f64::from(bounds.height));
            self.metrics.set_scale(scale);
            let (pixel_width, pixel_height) = self.metrics.pixel_size();
            uwp_log::info(&format!(
                "the window is {} x {} effective pixels at the scale {scale}: {pixel_width} x {pixel_height} pixels",
                bounds.width, bounds.height
            ));
            self.track_subscription(
                "CoreWindow.SizeChanged",
                &*window,
                window.add_size_changed(Some(&size_changed_handler(|_, args| {
                    let size = args.and_then(|args| args.size().ok());
                    with_host(|host| host.on_size_changed(size));
                })))?,
                ICoreWindow::remove_size_changed,
            );
            self.track_subscription(
                "CoreWindow.VisibilityChanged",
                &*window,
                window.add_visibility_changed(Some(&visibility_changed_handler(|_, args| {
                    let visible = args.map(|args| flag(args.visible()));
                    with_host(|host| host.on_visibility_changed(visible.unwrap_or(true)));
                })))?,
                ICoreWindow::remove_visibility_changed,
            );
            self.track_subscription(
                "CoreWindow.Activated",
                &*window,
                window.add_activated(Some(&window_activated_handler(|_, args| {
                    let state = args.and_then(|args| args.window_activation_state().ok());
                    with_host(|host| host.on_window_activated(state));
                })))?,
                ICoreWindow::remove_activated,
            );
            self.track_subscription(
                "CoreWindow.Closed",
                &*window,
                window.add_closed(Some(&window_closed_handler(|_, _| {
                    uwp_log::info("CoreWindow.Closed");
                    with_host(|host| host.shut_down(0));
                })))?,
                ICoreWindow::remove_closed,
            );
            self.track_subscription(
                "CoreWindow.KeyDown",
                &*window,
                window.add_key_down(Some(&key_event_handler(|_, args| {
                    if let Some(Ok(key)) = args.map(WindowKey::from_key_event) {
                        with_host(|host| host.on_key(true, &key));
                    }
                })))?,
                ICoreWindow::remove_key_down,
            );
            self.track_subscription(
                "CoreWindow.KeyUp",
                &*window,
                window.add_key_up(Some(&key_event_handler(|_, args| {
                    if let Some(Ok(key)) = args.map(WindowKey::from_key_event) {
                        with_host(|host| host.on_key(false, &key));
                    }
                })))?,
                ICoreWindow::remove_key_up,
            );
            self.track_subscription(
                "CoreWindow.CharacterReceived",
                &*window,
                window.add_character_received(Some(&character_received_handler(|_, args| {
                    if let Some(args) = args {
                        with_host(|host| host.on_character_received(args));
                    }
                })))?,
                ICoreWindow::remove_character_received,
            );
            self.subscribe_system_keys(&window);

            let display = self.display_information.borrow().clone();
            if let Some(display) = display {
                self.track_subscription(
                    "DisplayInformation.DpiChanged",
                    &*display,
                    display.add_dpi_changed(Some(&dpi_changed_handler(|_, _| {
                        with_host(|host| host.on_dpi_changed());
                    })))?,
                    IDisplayInformation::remove_dpi_changed,
                );
            }

            // B raises BackRequested on an Xbox: handled, so that the system
            // never navigates away from the application on it. The key of B
            // reaches the window as well (milestone 2: Escape).
            match factory::<ISystemNavigationManagerStatics>(
                "Windows.UI.Core.SystemNavigationManager",
            )
            .and_then(|statics| statics.get_for_current_view()?.ok_or(HResult::POINTER))
            {
                Ok(navigation) => {
                    self.track_subscription(
                        "SystemNavigationManager.BackRequested",
                        &*navigation,
                        navigation.add_back_requested(Some(&back_requested_handler(
                            |_, args| {
                                if let Some(args) = args {
                                    let _ = args.set_handled(to_abi(true));
                                }
                                uwp_log::info("BackRequested: handled");
                            },
                        )))?,
                        ISystemNavigationManager::remove_back_requested,
                    );
                }
                Err(error) => uwp_log::warn(&format!(
                    "SystemNavigationManager.GetForCurrentView failed: {error}"
                )),
            }
            Ok(())
        }

        /// Sets the framework up on this thread: the platform of the host,
        /// the application (whose initialisation sets the main view and so
        /// creates the top-level over the window), all before the window is
        /// shown.
        fn load(self: &Rc<Self>) -> Result<(), HResult> {
            let dispatcher = self.dispatcher.borrow().clone().ok_or(HResult::POINTER)?;
            let create_app_builder = *CREATE_APP_BUILDER.get().ok_or(HResult::POINTER)?;

            let metrics = self.metrics.clone();
            let surface_kind = SURFACE_KIND
                .get()
                .copied()
                .unwrap_or_else(UwpSurfaceKind::default_for_build);
            let host_surface = match surface_kind {
                UwpSurfaceKind::AngleCoreWindow => {
                    HostSurface::Angle(core_window_surface::create_surface(metrics.clone()))
                }
                UwpSurfaceKind::CompositionSwapChainPanel => {
                    HostSurface::Composition(CompositionSwapChainPanelHost::create(metrics.clone())?)
                }
                UwpSurfaceKind::DirectCoreWindow => {
                    let window = self.window().ok_or(HResult::POINTER)?;
                    HostSurface::CoreWindow(core_window_surface::create_core_window_native_surface(
                        &window,
                        metrics.clone(),
                    ))
                }
            };
            let surface = host_surface.platform_surface();
            *self.surface.borrow_mut() = Some(host_surface);
            let host_weak = Rc::downgrade(self);
            let lifetime = UwpLifetime::new(Box::new(move || {
                let top_level_impl = SwapChainTopLevelImpl::new(surface.clone());
                let (width, height) = metrics.size();
                top_level_impl.set_client_size(FerroSize::new(width, height));
                top_level_impl.set_render_scaling(metrics.scale());
                if let Some(host) = host_weak.upgrade() {
                    let input_pane = UwpInputPane::try_create();
                    if let Some(pane) = &input_pane {
                        top_level_impl.set_extra_feature_provider(Some(Rc::new(
                            UwpInputPaneFeatureProvider::new(pane.clone()),
                        )));
                    }
                    let window_weak = host
                        .window
                        .borrow()
                        .as_ref()
                        .map(Rc::downgrade)
                        .unwrap_or_default();
                    let host_for_root = host_weak.clone();
                    let text_input = UwpTextInputMethod::new(
                        Rc::downgrade(&top_level_impl),
                        Box::new(move || {
                            host_for_root
                                .upgrade()
                                .and_then(|host| host.lifetime()?.input_root())
                        }),
                        window_weak,
                        input_pane.clone(),
                    );
                    top_level_impl.set_text_input_method(Some(text_input.clone()));
                    *host.input_pane.borrow_mut() = input_pane;
                    *host.text_input.borrow_mut() = Some(text_input);
                }
                top_level_impl
            }));
            *self.lifetime.borrow_mut() = Some(lifetime.clone());

            let builder = create_app_builder()
                .use_standard_runtime_platform_subsystem()
                .use_windowing_subsystem(
                    move || initialize_platform(dispatcher.clone(), surface_kind),
                    "UWP",
                );
            let lifetime_for_setup: Rc<dyn IApplicationLifetime> = lifetime;
            builder.setup_with_lifetime(lifetime_for_setup);
            *self.application.borrow_mut() = builder.instance();
            uwp_log::info("the framework is set up");
            Ok(())
        }

        /// Activates the window and runs the loop of the dispatcher until
        /// the application shuts down; then stops the framework. Returns the
        /// exit code.
        fn run(self: &Rc<Self>) -> i32 {
            uwp_log::info("IFrameworkView.Run");
            // The window is taken as visible until `VisibilityChanged` says
            // otherwise: right after `Activate` its `Visible` is still false
            // for a moment, and reading it here stopped the rendering and
            // started it again a few milliseconds later, at every start.
            self.activate_window("Run");
            if let Some(run) = RUN_RAW.get() {
                let result = run(RawWindow(self.clone()));
                cleanup_raw(false);
                RAW_CLEANUP.with(|slot| slot.borrow_mut().take());
                self.unsubscribe_events();
                core_window_surface::set_window(None);
                return match result {
                    Ok(()) => 0,
                    Err(error) => {
                        uwp_log::error(&format!("Raw renderer failed: {error}"));
                        FAILURE_EXIT_CODE
                    }
                };
            }
            let Some(lifetime) = self.lifetime() else {
                uwp_log::error("Run without Load");
                self.unsubscribe_events();
                return FAILURE_EXIT_CODE;
            };
            self.update_rendering();
            let args: Vec<String> = std::env::args().skip(1).collect();
            lifetime.start(&args);

            let code = match catch_unwind(AssertUnwindSafe(|| {
                let application = self.application.borrow().clone();
                match application {
                    Some(application) => application.run_with_token(&lifetime.token()),
                    None => uwp_log::error("no application after the setup"),
                }
            })) {
                Ok(()) => lifetime.exit_code(),
                Err(_) => {
                    uwp_log::error("the loop of the dispatcher ended in a panic (logged above)");
                    FAILURE_EXIT_CODE
                }
            };
            uwp_log::info(&format!(
                "the loop of the dispatcher has ended (exit code {code})"
            ));

            #[cfg(feature = "debug-server")]
            crate::debug_server::stop();

            // Unsubscribe before stopping the top-level and releasing its
            // render target and swap chain while the window still exists.
            let teardown = catch_unwind(AssertUnwindSafe(|| {
                self.unsubscribe_events();
                lifetime.tear_down();
                if let Some(surface) = self.surface.borrow_mut().take() {
                    surface.dispose();
                }
                core_window_surface::set_window(None);
            }));
            if teardown.is_err() {
                uwp_log::error("the teardown panicked (logged above)");
            }
            code
        }

        fn update_rendering(&self) {
            let rendering = self.visible.get() && !self.suspended.get();
            if let Some(lifetime) = self.lifetime() {
                lifetime.set_rendering(rendering);
            }
        }

        fn suspend(&self) {
            uwp_log::info("CoreApplication.Suspending");
            self.suspended.set(true);
            #[cfg(feature = "debug-server")]
            crate::debug_server::set_suspended(true);
            if let Some(text_input) = self.text_input.borrow().clone() {
                text_input.on_suspend();
            }
            self.update_rendering();
            self.raw_interrupted.set(true);
            cleanup_raw(true);
            // Trim FerroUI compositor & active renderer (ProGPU/Direct2D/Skia) caches on suspend
            // so Xbox UWP suspend memory/GPU limits are met and pipeline caches flush to disk.
            Compositor::trim_all_on_current_thread(MemoryTrimLevel::Background);
            core_window_surface::trim_device();
            app_data::log_app_memory("suspend");
        }

        fn trim_for_memory_pressure(&self, level: i32) {
            Compositor::trim_all_on_current_thread(MemoryTrimLevel::Critical);
            core_window_surface::trim_device();
            app_data::log_app_memory(&format!("memory-pressure-level-{level}"));
        }

        fn resume(&self) {
            uwp_log::info("CoreApplication.Resuming");
            self.suspended.set(false);
            #[cfg(feature = "debug-server")]
            crate::debug_server::set_suspended(false);
            self.update_rendering();
        }

        fn on_visibility_changed(&self, visible: bool) {
            uwp_log::info(&format!("CoreWindow.VisibilityChanged: {visible}"));
            self.visible.set(visible);
            self.update_rendering();
        }

        fn on_size_changed(&self, size: Option<Size>) {
            let size = match size {
                Some(size) => size,
                None => match self.window().and_then(|window| window.bounds().ok()) {
                    Some(bounds) => Size {
                        width: bounds.width,
                        height: bounds.height,
                    },
                    None => return,
                },
            };
            self.metrics
                .set_size(f64::from(size.width), f64::from(size.height));
            if let Some(surface) = self.surface.borrow().as_ref() {
                surface.resize(size.width, size.height);
            }
            let (pixel_width, pixel_height) = self.metrics.pixel_size();
            uwp_log::info(&format!(
                "CoreWindow.SizeChanged: {} x {} effective pixels, {pixel_width} x {pixel_height} pixels",
                size.width, size.height
            ));
            if let Some(lifetime) = self.lifetime() {
                lifetime.resize(FerroSize::new(
                    f64::from(size.width),
                    f64::from(size.height),
                ));
            }
        }

        fn on_dpi_changed(&self) {
            let scale = self.display_scale();
            self.metrics.set_scale(scale);
            uwp_log::info(&format!(
                "DisplayInformation.DpiChanged: the scale is {scale}"
            ));
            if let Some(lifetime) = self.lifetime() {
                lifetime.set_scaling(scale);
            }
        }

        fn on_window_activated(&self, state: Option<CoreWindowActivationState>) {
            let activated = state != Some(CoreWindowActivationState::Deactivated);
            uwp_log::info(&format!("CoreWindow.Activated: {state:?}"));
            if let Some(text_input) = self.text_input.borrow().clone() {
                text_input.on_window_focus_changed(activated);
            }
            if let Some(lifetime) = self.lifetime() {
                lifetime.set_window_activated(activated);
            }
        }

        fn on_character_received(&self, args: &ICharacterReceivedEventArgs) {
            if self.suspended.get() || !self.visible.get() || RUN_RAW.get().is_some() {
                return;
            }
            // When WinRT CoreTextEditContext has focus for an active text client,
            // it delivers text through TextUpdating / CompositionCompleted.
            if self
                .text_input
                .borrow()
                .as_ref()
                .is_some_and(|im| im.is_core_text_active())
            {
                return;
            }
            let Some(lifetime) = self.lifetime() else {
                return;
            };
            let top_level_impl = lifetime.top_level_impl();
            let input_root = lifetime.input_root();
            let mut pending = self.pending_high_surrogate.get();
            uwp_input::dispatch_character(
                args,
                &mut pending,
                top_level_impl.as_deref(),
                input_root,
            );
            self.pending_high_surrogate.set(pending);
        }

        /// Alt, the keys pressed with it and F10, which the window does not
        /// raise as `KeyDown`. Without them the application only lacks these
        /// keys, so a failure is logged and the start goes on.
        fn subscribe_system_keys(&self, window: &ICoreWindow) {
            let subscribed = (|| {
                let dispatcher = window.dispatcher()?.ok_or(HResult::POINTER)?;
                let keys = dispatcher.cast::<ICoreAcceleratorKeys>()?;
                let token = keys.add_accelerator_key_activated(Some(&accelerator_key_handler(
                    |_, args| {
                        let Some(args) = args else { return };
                        let Some(down) = args
                            .event_type()
                            .ok()
                            .and_then(uwp_input::system_key_is_down)
                        else {
                            return;
                        };
                        if let Ok(key) = WindowKey::from_accelerator_key(args) {
                            with_host(|host| host.on_key(down, &key));
                        }
                    },
                )))?;
                self.track_subscription(
                    "CoreDispatcher.AcceleratorKeyActivated",
                    &*keys,
                    token,
                    ICoreAcceleratorKeys::remove_accelerator_key_activated,
                );
                Ok::<(), HResult>(())
            })();
            if let Err(error) = subscribed {
                uwp_log::warn(&format!(
                    "CoreDispatcher.AcceleratorKeyActivated failed: {error}"
                ));
            }
        }

        fn on_key(&self, down: bool, key: &WindowKey) {
            if self.suspended.get() || !self.visible.get() {
                return;
            }
            #[cfg(feature = "debug-server")]
            crate::debug_server::record_key(key.virtual_key, down, down && key.was_down());
            if RUN_RAW.get().is_some() {
                if !down {
                    return;
                }
                match uwp_input::resolve_key_event(key.virtual_key, 0, false, false) {
                    uwp_input::KeyAction::Shutdown => {
                        key.mark_handled();
                        self.shut_down(0);
                    }
                    uwp_input::KeyAction::Framework {
                        key: ferroui_base::input::Key::Escape,
                        ..
                    } => {
                        key.mark_handled();
                        self.raw_interrupted.set(true);
                    }
                    _ => {}
                }
                return;
            }
            let Some(lifetime) = self.lifetime() else {
                return;
            };
            let top_level_impl = lifetime.top_level_impl();
            let input_root = lifetime.input_root();
            let window = self.window();
            match uwp_input::dispatch_key(
                down,
                window.as_deref(),
                key,
                top_level_impl.as_deref(),
                input_root,
            ) {
                KeyOutcome::Shutdown => self.shut_down(0),
                KeyOutcome::Input(input) => lifetime.raise_key_input(&input),
            }
        }

        fn shut_down(&self, code: i32) {
            #[cfg(feature = "debug-server")]
            crate::debug_server::stop();
            self.raw_exit.set(true);
            if let Some(lifetime) = self.lifetime() {
                lifetime.shutdown(code);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SuspensionDeferral;
    use std::cell::Cell;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    #[test]
    fn an_explicitly_completed_deferral_is_completed_once() {
        let completed = Cell::new(0);
        {
            let mut deferral = SuspensionDeferral(Some(|| completed.set(completed.get() + 1)));
            deferral.complete();
            deferral.complete();
            assert_eq!(1, completed.get());
        }
        assert_eq!(1, completed.get());
    }

    #[test]
    fn dropping_undispatched_work_completes_the_deferral() {
        let completed = Cell::new(false);
        let deferral = SuspensionDeferral(Some(|| completed.set(true)));
        let work = move || drop(deferral);
        drop(work);
        assert!(completed.get());
    }

    #[test]
    fn a_panic_while_suspending_completes_the_deferral() {
        let completed = Cell::new(false);
        let deferral = SuspensionDeferral(Some(|| completed.set(true)));
        let result = catch_unwind(AssertUnwindSafe(move || {
            let _deferral = deferral;
            panic!("suspension failed");
        }));
        assert!(result.is_err());
        assert!(completed.get());
    }
}
