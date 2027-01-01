//! The Windows windowing platform: creates the message window of the UI
//! thread, registers the platform services and creates the top-levels.

use crate::clipboard_impl::ClipboardImpl;
use crate::cursor_factory::CursorFactory;
use crate::embedded_window_impl::EmbeddedWindowImpl;
use crate::icon_impl::IconImpl;
use crate::interop::unmanaged_methods::*;
use crate::ole_context::OleContext;
use crate::platform_constants::Version;
use crate::screen_impl::ScreenImpl;
use crate::win32_dispatcher_impl::{Win32DispatcherImpl, SIGNAL_L, SIGNAL_W};
use crate::win32_gl_manager::Win32GlManager;
use crate::win32_platform_options::{Win32DpiAwareness, Win32PlatformOptions};
use crate::win32_platform_settings::{setting_change_of, SettingChange, Win32PlatformSettings};
use crate::win_screen::WinScreen;
use crate::window_impl::WindowImpl;
use crate::wnd_proc_guard;
use ferroui_graphics_contracts::IPlatformGraphics;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{Disposable, FerroLocator, IDisposable, LocatorExtensions};
use ferroui_rendering_contracts::media::imaging::{
    set_platform_image_fetcher, BitmapEncoderOptions, IImageFetcher, PngBitmapEncoderOptions,
};
use ferroui_rendering_contracts::platform::{request_memory_trim, MemoryTrimLevel, SharedBitmapImpl};
use ferroui_platform_core::rendering::{
    IRenderLoop, IRenderTimer, RenderLoop, SleepLoopRenderTimer, UiThreadRenderTimer,
};
use ferroui_windowing_contracts::input::platform::{
    Clipboard, IClipboard, IClipboardImpl, IPlatformDragSource, KeyGestureFormatInfo, PlatformHotkeyConfiguration,
};
use ferroui_windowing_contracts::input::{Key, KeyGesture, KeyModifiers};
use ferroui_windowing_contracts::platform::{
    ICursorFactory, IMountedVolumeInfoProvider, IPlatformIconLoader, IPlatformLifetimeEventsImpl, IPlatformSettings,
    IScreenImpl, ITopLevelImpl, ITrayIconImpl, IWindowBaseImpl, IWindowIconImpl, IWindowImpl, IWindowingPlatform,
    ScreensBaseImplExt, ShutdownRequestedEventArgs,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::rc::{Rc, Weak};
use std::sync::{Arc, OnceLock};

/// The identifier of the timer of the dispatcher on the message window.
pub(crate) const TIMERID_DISPATCHER: usize = 1;
const DEFAULT_FRAMES_PER_SECOND: i32 = 60;

/// `SPI_SETWORKAREA`: the work area of a monitor changed.
const SPI_SETWORKAREA: usize = 0x002F;

ferroui_platform_core::ferro_thread_local! {
    static INSTANCE: RefCell<Option<Rc<Win32Platform>>> = const { RefCell::new(None) };
    static OPTIONS: RefCell<Option<Win32PlatformOptions>> = const { RefCell::new(None) };
    static KEPT_RENDER_SERVICES: RefCell<Option<KeptForTheProcess<KeptWin32RenderServices>>> = const { RefCell::new(None) };
}

/// A value of the UI thread that lives as long as the process, as a static
/// of the reference does: it is never dropped.
///
/// The values of the main thread are destroyed while the process ends,
/// after the system has ended every other thread, wherever each was. The
/// render loop, platform graphics (ANGLE/Direct3D), and composition surface
/// factory are dropped under locks shared with the render/DirectComposition
/// threads; a thread ended inside one of them never leaves it, causing a
/// hang or `STATUS_INVALID_PARAMETER` during `DLL_PROCESS_DETACH`
/// (`docs/porting/win32-platform.md`, section 11.3).
struct KeptForTheProcess<T>(std::mem::ManuallyDrop<T>);

impl<T> KeptForTheProcess<T> {
    fn new(value: T) -> KeptForTheProcess<T> {
        KeptForTheProcess(std::mem::ManuallyDrop::new(value))
    }
}

struct KeptWin32RenderServices {
    _platform_graphics: Option<Arc<dyn IPlatformGraphics>>,
    _render_loop: Option<Arc<dyn IRenderLoop>>,
    _surface_factory: Option<Rc<dyn crate::i_windows_surface_factory::IWindowsSurfaceFactory>>,
}

/// The Windows windowing platform.
pub struct Win32Platform {
    weak_self: Weak<Win32Platform>,
    hwnd: Cell<isize>,
    dispatcher: Rc<Win32DispatcherImpl>,
    screen: RefCell<Option<Rc<ScreenImpl>>>,
    /// The platform settings the platform registered, which it tells about
    /// the changes of the settings of the system. The reference asks the
    /// services for the settings and tells them when they are of this
    /// type.
    pub(crate) win32_platform_settings: RefCell<Option<Rc<Win32PlatformSettings>>>,
    clipboard: RefCell<Option<Rc<dyn IClipboard>>>,
    cursor_factory: RefCell<Option<Rc<dyn ICursorFactory>>>,
    drag_source: RefCell<Option<Rc<dyn IPlatformDragSource>>>,
    icon_loader: RefCell<Option<Rc<dyn IPlatformIconLoader>>>,
    /// The render timer, when it is the timer of the sleep loop, whose rate
    /// follows the displays.
    sleep_loop_render_timer: RefCell<Option<Arc<SleepLoopRenderTimer>>>,
    platform_graphics: RefCell<Option<Arc<dyn IPlatformGraphics>>>,
    render_loop: RefCell<Option<Arc<dyn IRenderLoop>>>,
    shutdown_requested: HandlerList<dyn Fn(&ShutdownRequestedEventArgs)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32_platform_settings::SPI_SETHIGHCONTRAST;

    #[test]
    fn contrast_notifications_refresh_the_native_settings_cache() {
        let _ui_settings = crate::win32_platform_settings::ui_settings_test_lock();
        let platform = Win32Platform::instance();
        let settings = Win32PlatformSettings::new();
        let previous = platform.win32_platform_settings.replace(Some(settings.clone()));
        let color_reports = Rc::new(RefCell::new(Vec::new()));
        let reported_values = color_reports.clone();
        let _color_subscription = settings.color_values_changed(Rc::new(move |values| {
            reported_values.borrow_mut().push(*values);
        }));
        let accessibility_reports = Rc::new(Cell::new(0));
        let _accessibility_subscription = settings.accessibility_settings_changed(Rc::new({
            let reports = accessibility_reports.clone();
            move || reports.set(reports.get() + 1)
        }));
        let hwnd = platform.handle();

        // Send the message to this thread's own window. The desktop settings
        // are only read during the test.
        send_message(hwnd, WindowsMessage::WM_SETTINGCHANGE, 0, 0);
        assert!(color_reports.borrow().is_empty());
        assert_eq!(accessibility_reports.get(), 0);

        send_message(hwnd, WindowsMessage::WM_SETTINGCHANGE, SPI_SETHIGHCONTRAST, 0);
        wnd_proc_guard::resume_pending();
        assert_eq!(color_reports.borrow().len(), 1);
        assert_eq!(accessibility_reports.get(), 1);
        let reported = color_reports.borrow()[0];
        assert_eq!(reported, settings.get_color_values());
        println!("Native contrast setting after WM_SETTINGCHANGE: {reported:?}");

        send_message(hwnd, WindowsMessage::WM_SYSCOLORCHANGE, 0, 0);
        send_message(hwnd, WindowsMessage::WM_THEMECHANGED, 0, 0);
        wnd_proc_guard::resume_pending();
        let reports = color_reports.borrow();
        assert!(reports.windows(2).all(|pair| pair[0] != pair[1]), "duplicate snapshots are suppressed");
        assert_eq!(reports.last().copied(), Some(settings.get_color_values()));
        platform.win32_platform_settings.replace(previous);
    }
}

impl Win32Platform {
    fn new_instance() -> Rc<Win32Platform> {
        let hwnd = Self::create_message_window();
        Rc::new_cyclic(|weak_self| Win32Platform {
            weak_self: weak_self.clone(),
            hwnd: Cell::new(hwnd),
            dispatcher: Rc::new(Win32DispatcherImpl::new(hwnd)),
            screen: RefCell::new(None),
            win32_platform_settings: RefCell::new(None),
            clipboard: RefCell::new(None),
            cursor_factory: RefCell::new(None),
            drag_source: RefCell::new(None),
            icon_loader: RefCell::new(None),
            sleep_loop_render_timer: RefCell::new(None),
            platform_graphics: RefCell::new(None),
            render_loop: RefCell::new(None),
            shutdown_requested: HandlerList::new(),
        })
    }

    /// Creates and initializes a standalone [`Win32Platform`] with the supplied options.
    pub fn new(options: Win32PlatformOptions) -> Rc<Win32Platform> {
        Self::initialize_standalone(options)
    }

    /// The platform of the calling thread, which becomes the UI thread: the
    /// message window is created on first use. Public for the integration
    /// tests of the backend, as the internals of the reference are visible to
    /// its test projects.
    pub fn instance() -> Rc<Win32Platform> {
        if let Some(instance) = INSTANCE.with(|instance| instance.borrow().clone()) {
            return instance;
        }
        let instance = Win32Platform::new_instance();
        INSTANCE.with(|slot| *slot.borrow_mut() = Some(instance.clone()));
        instance
    }

    pub(crate) fn try_instance() -> Option<Rc<Win32Platform>> {
        INSTANCE
            .try_with(|instance| instance.try_borrow().ok().and_then(|instance| instance.clone()))
            .ok()
            .flatten()
    }

    /// Returns the platform settings owned by this Win32 platform instance.
    pub fn platform_settings(&self) -> Rc<dyn IPlatformSettings> {
        if let Some(settings) = self.win32_platform_settings.borrow().clone() {
            return settings;
        }
        let settings = Win32PlatformSettings::new();
        *self.win32_platform_settings.borrow_mut() = Some(settings.clone());
        settings
    }

    /// Returns the clipboard owned by this Win32 platform instance.
    pub fn clipboard(&self) -> Option<Rc<dyn IClipboard>> {
        self.clipboard.borrow().clone()
    }

    /// Returns the cursor factory owned by this Win32 platform instance.
    pub fn cursor_factory(&self) -> Option<Rc<dyn ICursorFactory>> {
        self.cursor_factory.borrow().clone()
    }

    /// Returns the drag source owned by this Win32 platform instance, when OLE initialized.
    pub fn drag_source(&self) -> Option<Rc<dyn IPlatformDragSource>> {
        self.drag_source.borrow().clone()
    }

    /// Returns the icon loader owned by this Win32 platform instance.
    pub fn icon_loader(&self) -> Option<Rc<dyn IPlatformIconLoader>> {
        self.icon_loader.borrow().clone()
    }

    /// Returns the screen service owned by this Win32 platform instance, if initialized.
    pub fn screens(&self) -> Option<Rc<dyn IScreenImpl>> {
        self.screen.borrow().clone().map(|s| s as Rc<dyn IScreenImpl>)
    }

    /// Returns the initialized Win32 platform graphics provider, if GPU rendering is enabled.
    pub fn platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        self.platform_graphics.borrow().clone()
    }

    /// The screens of the platform.
    ///
    /// # Panics
    /// Panics when the platform has not been initialized.
    pub fn screen(&self) -> Rc<ScreenImpl> {
        match self.screen.borrow().clone() {
            Some(screen) => screen,
            None => panic!("Win32Platform hasn't been initialized"),
        }
    }

    /// The handle of the message window.
    pub fn handle(&self) -> isize {
        self.hwnd.get()
    }

    /// The UI-thread Win32 dispatcher.
    pub fn dispatcher(&self) -> Rc<Win32DispatcherImpl> {
        self.dispatcher.clone()
    }

    /// The initialized platform graphics backend, if GPU rendering was initialized.
    pub fn platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        self.platform_graphics.borrow().clone()
    }

    /// The initialized render loop.
    pub fn render_loop(&self) -> Option<Arc<dyn IRenderLoop>> {
        self.render_loop.borrow().clone()
    }

    /// The render timer of the sleep loop, whose rate follows the displays
    /// (`update_timer_fps`); `None` when the platform renders on the UI thread.
    /// The reference finds it as the timer of the render loop of the services;
    /// its integration tests read it there.
    pub fn sleep_loop_render_timer(&self) -> Option<Arc<SleepLoopRenderTimer>> {
        self.sleep_loop_render_timer.borrow().clone()
    }

    /// The handle of the message window of the platform of the calling
    /// thread: the window the system tells about the changes of its
    /// settings.
    pub fn message_window() -> isize {
        Self::instance().handle()
    }

    /// Gets the actual version of Windows: what `RtlGetVersion` reports.
    pub fn windows_version() -> Version {
        static WINDOWS_VERSION: OnceLock<Version> = OnceLock::new();
        *WINDOWS_VERSION.get_or_init(|| {
            let (major, minor, build) = rtl_get_version();
            Version::with_build(major, minor, build)
        })
    }

    pub(crate) fn use_overlay_popups() -> bool {
        Self::options().overlay_popups
    }

    /// The options the platform was initialized with.
    ///
    /// # Panics
    /// Panics when the platform has not been initialized.
    pub fn options() -> Win32PlatformOptions {
        match OPTIONS.with(|options| options.borrow().clone()) {
            Some(options) => options,
            None => panic!("Win32Platform hasn't been initialized"),
        }
    }

    /// Initializes the platform with the default options.
    pub fn initialize_default() {
        Self::initialize(Win32PlatformOptions::default());
    }

    /// Initializes the platform: the calling thread becomes the UI thread,
    /// and the standalone platform services are registered in the service locator.
    ///
    /// # Panics
    /// Panics when a custom graphics context is set with a composition
    /// mode that excludes the redirection surface.
    pub fn initialize(options: Win32PlatformOptions) {
        let _ = Self::initialize_standalone(options);
    }

    /// Initializes the standalone Win32 platform and returns its instance.
    ///
    /// # Panics
    /// Panics when a custom graphics context is set with a composition
    /// mode that excludes the redirection surface.
    pub fn initialize_standalone(options: Win32PlatformOptions) -> Rc<Win32Platform> {
        OPTIONS.with(|slot| *slot.borrow_mut() = Some(options.clone()));

        Self::set_dpi_awareness();

        let instance = Self::instance();
        let dispatcher: Rc<Win32DispatcherImpl> = instance.dispatcher.clone();
        Dispatcher::initialize_ui_thread_dispatcher(dispatcher);
        crate::automation::Win32AutomationEventSink::register();

        let render_timer: Arc<dyn IRenderTimer> = if options.should_render_on_ui_thread {
            Arc::new(UiThreadRenderTimer::new(DEFAULT_FRAMES_PER_SECOND))
        } else {
            let timer = Arc::new(SleepLoopRenderTimer::new(DEFAULT_FRAMES_PER_SECOND));
            *instance.sleep_loop_render_timer.borrow_mut() = Some(timer.clone());
            timer
        };
        let clipboard_impl: Rc<dyn IClipboardImpl> = Rc::new(ClipboardImpl::new());
        let clipboard: Rc<dyn IClipboard> = Clipboard::new(clipboard_impl.clone());
        *instance.clipboard.borrow_mut() = Some(clipboard.clone());

        let screens = ScreenImpl::new();
        *instance.screen.borrow_mut() = Some(screens.clone());
        let screens: Rc<dyn IScreenImpl> = screens;

        let cursor_factory: Rc<dyn ICursorFactory> = CursorFactory::instance();
        *instance.cursor_factory.borrow_mut() = Some(cursor_factory.clone());
        let win32_platform_settings = Win32PlatformSettings::new();
        *instance.win32_platform_settings.borrow_mut() = Some(win32_platform_settings.clone());
        let platform_settings: Rc<dyn IPlatformSettings> = win32_platform_settings;
        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(render_timer);
        *instance.render_loop.borrow_mut() = Some(render_loop.clone());
        let windowing_platform: Rc<dyn IWindowingPlatform> = instance.clone();
        let icon_loader: Rc<dyn IPlatformIconLoader> = instance.clone();
        *instance.icon_loader.borrow_mut() = Some(icon_loader.clone());
        let lifetime_events: Rc<dyn IPlatformLifetimeEventsImpl> = instance.clone();

        let mut hotkeys = PlatformHotkeyConfiguration::new(KeyModifiers::CONTROL);
        // Add Shift+F10
        hotkeys.open_context_menu.push(KeyGesture::new(Key::F10, KeyModifiers::SHIFT));

        let locator = FerroLocator::current_mutable();
        locator
            .bind::<dyn IClipboardImpl>()
            .to_constant(clipboard_impl)
            .bind::<dyn IClipboard>()
            .to_constant(clipboard)
            .bind::<dyn ICursorFactory>()
            .to_constant(cursor_factory)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings)
            .bind::<dyn IScreenImpl>()
            .to_constant(screens)
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind::<dyn IWindowingPlatform>()
            .to_constant(windowing_platform)
            .bind_to_self(Rc::new(hotkeys))
            .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Win", "Ctrl", "Alt", "Shift")))
            .bind::<dyn IPlatformIconLoader>()
            .to_constant(icon_loader)
            .bind::<dyn IPlatformLifetimeEventsImpl>()
            .to_constant(lifetime_events)
            .bind::<dyn IMountedVolumeInfoProvider>()
            .to_constant(Rc::new(crate::windows_mounted_volume_info_provider::WindowsMountedVolumeInfoProvider));
        // The helper of the non-pumping wait is bound here by the
        // reference: the base library has no contract for it.

        // The fetcher of http and https images (#1906) on WinHTTP, made on first use, after a
        // fetcher the application binds in the locator. A hook only the loading of a bitmap image
        // reads, so that an application that loads none keeps none of it (docs/binary-size.md,
        // section 4.36).
        set_platform_image_fetcher(|| {
            crate::win32_image_fetcher::WinHttpImageFetcher::new()
                .map(|fetcher| Rc::new(fetcher) as Rc<dyn IImageFetcher>)
        });

        let platform_graphics: Option<Arc<dyn IPlatformGraphics>> = match &options.custom_platform_graphics {
            Some(custom_platform_graphics) => {
                if !options.custom_platform_graphics_is_compatible() {
                    panic!(
                        "Win32PlatformOptions.custom_platform_graphics is only compatible with \
                         Win32CompositionMode::RedirectionSurface"
                    );
                }

                Some(custom_platform_graphics.clone())
            }
            // The manager registers what it chooses with the services.
            None => Win32GlManager::initialize(&options),
        };
        *instance.platform_graphics.borrow_mut() = platform_graphics.clone();

        if let Some(custom_platform_graphics) = &options.custom_platform_graphics {
            locator
                .bind::<Arc<dyn IPlatformGraphics>>()
                .to_constant(Rc::new(custom_platform_graphics.clone()));
        }

        if OleContext::current().is_some() {
            let drag_source: Rc<dyn IPlatformDragSource> = Rc::new(crate::drag_source::DragSource);
            *instance.drag_source.borrow_mut() = Some(drag_source.clone());
            locator.bind::<dyn IPlatformDragSource>().to_constant(drag_source);
        }

        Self::update_timer_fps();

        let active_render_loop = FerroLocator::current()
            .get_service::<Arc<dyn IRenderLoop>>()
            .map(|r| Arc::clone(&*r));
        *instance.render_loop.borrow_mut() = active_render_loop.clone();
        let active_surface_factory = FerroLocator::current()
            .get_service::<dyn crate::i_windows_surface_factory::IWindowsSurfaceFactory>();
        KEPT_RENDER_SERVICES.with(|slot| {
            *slot.borrow_mut() = Some(KeptForTheProcess::new(KeptWin32RenderServices {
                _platform_graphics: platform_graphics,
                _render_loop: active_render_loop,
                _surface_factory: active_surface_factory,
            }));
        });

        instance
    }

    /// The window procedure of the message window.
    fn wnd_proc(&self, hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize {
        if msg == WindowsMessage::WM_DISPATCH_WORK_ITEM && w_param == SIGNAL_W && l_param == SIGNAL_L {
            self.dispatcher.dispatch_work_item();
        }

        if msg == WindowsMessage::WM_QUERYENDSESSION && !self.shutdown_requested.is_empty() {
            // https://learn.microsoft.com/en-us/windows/win32/shutdown/wm-queryendsession
            // > LPARAM lParam   // logoff option
            // >
            // > This parameter can be one or more of the following values. If this parameter is 0, the system is shutting down or restarting (it is not possible to determine which event is occurring).
            // >
            // > - ENDSESSION_CLOSEAPP 0x00000001 The application is using a file that must be replaced, the system is being serviced, or system resources are exhausted. For more information, see Guidelines for Applications.
            // > - ENDSESSION_CRITICAL 0x40000000 The application is forced to shut down.
            // > - ENDSESSION_LOGOFF 0x80000000 The user is logging off.
            let e = ShutdownRequestedEventArgs::with_is_os_shutdown(l_param == 0);

            let handlers = self.shutdown_requested.snapshot();
            for (_, handler) in handlers.iter() {
                handler(&e);
            }

            if e.cancel() {
                return 0;
            }
        }

        if msg == WindowsMessage::WM_CLIPBOARDUPDATE {
            crate::clipboard_impl::on_clipboard_update();
        }

        if msg == WindowsMessage::WM_DISPLAYCHANGE {
            let screen = self.screen.borrow().clone();
            if let Some(screen) = screen {
                screen.on_changed();
            }
            crate::direct_x::DxgiConnection::on_display_change();
            Self::update_timer_fps();
        }

        if msg == WindowsMessage::WM_COMPACTING {
            request_memory_trim(MemoryTrimLevel::Critical);
        }

        if msg == WindowsMessage::WM_SETTINGCHANGE {
            // Font smoothing, ClearType or its tuning may have changed: the
            // next frame reads the text rendering parameters again.
            crate::win32_text_rendering::invalidate();

            let win32_platform_settings = self.win32_platform_settings.borrow().clone();
            if let Some(win32_platform_settings) = win32_platform_settings {
                // SAFETY: the second parameter of this message names the
                // setting that changed, or is null.
                let changed_setting = unsafe { read_setting_name(l_param) };
                match setting_change_of(w_param, changed_setting.as_deref()) {
                    Some(SettingChange::ColorValues) => {
                        win32_platform_settings.on_color_values_changed();
                        // The transparency effects setting is announced with the colours.
                        win32_platform_settings.on_accessibility_settings_changed();
                    }
                    Some(SettingChange::Language) => win32_platform_settings.on_language_changed(),
                    Some(SettingChange::Accessibility) => win32_platform_settings.on_accessibility_settings_changed(),
                    None => {}
                }
            }

            // Notify WorkingArea changed to Screens
            if w_param == SPI_SETWORKAREA {
                if let Some(screen) = self.screen.borrow().clone() {
                    screen.on_changed();
                }
            }
        }

        if msg == WindowsMessage::WM_SYSCOLORCHANGE || msg == WindowsMessage::WM_THEMECHANGED {
            // The system colours changed (a contrast theme was edited or switched, #560): the
            // colour values carry them while high contrast is on.
            let win32_platform_settings = self.win32_platform_settings.borrow().clone();
            if let Some(win32_platform_settings) = win32_platform_settings {
                win32_platform_settings.on_color_values_changed();
            }
        }

        if msg == WindowsMessage::WM_POWERBROADCAST {
            // The battery saver may have changed (winui-materials.md).
            let win32_platform_settings = self.win32_platform_settings.borrow().clone();
            if let Some(win32_platform_settings) = win32_platform_settings {
                win32_platform_settings.on_power_status_changed();
            }
        }

        if msg == WindowsMessage::WM_TIMER && w_param == TIMERID_DISPATCHER {
            self.dispatcher.fire_timer();
        }

        crate::tray_icon_impl::TrayIconImpl::proc_wnd(hwnd, msg, w_param, l_param);

        def_window_proc(hwnd, msg, w_param, l_param)
    }

    /// Sets the rate of the render timer of the sleep loop to the highest
    /// refresh rate of the screens, and at least 60 frames a second.
    pub(crate) fn update_timer_fps() {
        let Some(instance) = Self::try_instance() else {
            return;
        };
        let Some(timer) = instance.sleep_loop_render_timer.borrow().clone() else {
            return;
        };
        let Some(screen) = instance.screen.borrow().clone() else {
            return;
        };
        let max_display_frequency =
            screen.all_platform_screens().iter().map(|screen: &Rc<WinScreen>| screen.frequency()).max().unwrap_or(0).max(60);
        timer.set_desired_fps(max_display_frequency);
    }

    fn create_message_window() -> isize {
        let class_name = format!("FerroMessageWindow {}-{:?}", std::process::id(), std::thread::current().id());

        let atom = register_class_ex(&class_name, 0, message_wnd_proc, 0);

        if atom == 0 {
            panic!("The class of the message window could not be registered (error code {})", get_last_error());
        }

        let hwnd = create_window_ex(0, atom, 0, 0, 0, 0, 0, 0);
        wnd_proc_guard::resume_pending();

        if hwnd == 0 {
            panic!("The message window could not be created (error code {})", get_last_error());
        }

        crate::tray_icon_impl::TrayIconImpl::change_window_message_filter(hwnd);

        hwnd
    }

    fn set_dpi_awareness() {
        // Ideally we'd set DPI awareness in the manifest but this doesn't work for
        // apps that are run by a console loader. Instead we have to do it in code,
        // but there are various ways to do this depending on the OS version.
        let dpi_awareness = Self::options().dpi_awareness;

        // `None` from a setter: this version of the system does not have
        // the function, and the next way is tried.
        let done = match dpi_awareness {
            Win32DpiAwareness::Unaware => set_process_dpi_awareness_context(DPI_AWARENESS_CONTEXT_UNAWARE),
            Win32DpiAwareness::SystemDpiAware => set_process_dpi_awareness_context(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE),
            Win32DpiAwareness::PerMonitorDpiAware => {
                match set_process_dpi_awareness_context(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) {
                    Some(false) => set_process_dpi_awareness_context(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE),
                    other => other,
                }
            }
        };
        if done == Some(true) {
            return;
        }

        let awareness = match dpi_awareness {
            Win32DpiAwareness::Unaware => PROCESS_DPI_AWARENESS::PROCESS_DPI_UNAWARE,
            Win32DpiAwareness::SystemDpiAware => PROCESS_DPI_AWARENESS::PROCESS_SYSTEM_DPI_AWARE,
            Win32DpiAwareness::PerMonitorDpiAware => PROCESS_DPI_AWARENESS::PROCESS_PER_MONITOR_DPI_AWARE,
        };

        if set_process_dpi_awareness(awareness).is_some() {
            return;
        }

        if dpi_awareness != Win32DpiAwareness::Unaware {
            set_process_dpi_aware();
        }
    }
}

unsafe extern "system" fn message_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let hwnd = hwnd_to_isize(hwnd);
    let handled = wnd_proc_guard::guard(None, || {
        // While the platform is being created (the first messages of the
        // message window) there is no instance yet.
        Win32Platform::try_instance().map(|platform| platform.wnd_proc(hwnd, msg, w_param, l_param))
    });

    match handled {
        Some(result) => result,
        None => def_window_proc(hwnd, msg, w_param, l_param),
    }
}

impl IPlatformLifetimeEventsImpl for Win32Platform {
    fn shutdown_requested(&self, handler: Rc<dyn Fn(&ShutdownRequestedEventArgs)>) -> Rc<dyn IDisposable> {
        let token = self.shutdown_requested.add(handler);
        let this = self.weak_self.clone();
        Disposable::create(move || {
            if let Some(this) = this.upgrade() {
                this.shutdown_requested.remove(token);
            }
        })
    }
}

impl IWindowingPlatform for Win32Platform {
    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        WindowImpl::new()
    }

    fn create_embeddable_top_level(&self) -> Rc<dyn ITopLevelImpl> {
        self.create_embeddable_window()
    }

    fn create_embeddable_window(&self) -> Rc<dyn IWindowImpl> {
        let embedded = EmbeddedWindowImpl::new();
        embedded.show(false, false);
        embedded
    }

    fn create_tray_icon(&self) -> Option<Rc<dyn ITrayIconImpl>> {
        Some(crate::tray_icon_impl::TrayIconImpl::new())
    }

    fn get_windows_z_order(&self, windows: &[Rc<dyn IWindowImpl>], z_order: &mut [i64]) {
        let mut handles_to_index: HashMap<isize, usize> = HashMap::with_capacity(windows.len());
        let mut output_array = vec![0i64; windows.len()];

        for (i, window) in windows.iter().enumerate() {
            if let Some(platform_impl) = window.as_any().downcast_ref::<WindowImpl>() {
                handles_to_index.insert(platform_impl.hwnd(), i);
            }
        }

        let mut next_z_order = 0i64;
        enum_windows(&mut |hwnd| {
            if let Some(&index) = handles_to_index.get(&hwnd) {
                // We negate the z-order so that the topmost window has the highest number.
                output_array[index] = -next_z_order;
                next_z_order += 1;
            }
            (next_z_order as usize) < windows.len()
        });

        for (target, value) in z_order.iter_mut().zip(output_array) {
            *target = value;
        }
    }
}

impl IPlatformIconLoader for Win32Platform {
    fn load_icon_from_file(&self, file_name: &str) -> io::Result<Rc<dyn IWindowIconImpl>> {
        let mut stream = std::fs::File::open(file_name)?;
        Ok(IconImpl::new(&mut stream)?)
    }

    fn load_icon_from_stream(&self, stream: &mut dyn io::Read) -> io::Result<Rc<dyn IWindowIconImpl>> {
        Ok(IconImpl::new(stream)?)
    }

    /// # Panics
    /// Panics when the bitmap cannot be encoded or the icon cannot be made
    /// from it.
    fn load_icon_from_bitmap(&self, bitmap: Arc<SharedBitmapImpl>) -> Rc<dyn IWindowIconImpl> {
        let mut memory_stream = Vec::new();
        let icon = bitmap
            .save(&mut memory_stream, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::DEFAULT))
            .and_then(|()| IconImpl::new(&mut io::Cursor::new(memory_stream)));
        match icon {
            Ok(icon) => icon,
            Err(error) => panic!("The icon could not be made from the bitmap: {error}"),
        }
    }
}
