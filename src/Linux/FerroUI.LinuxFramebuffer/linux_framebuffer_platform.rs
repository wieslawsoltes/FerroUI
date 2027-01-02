//! The standalone Linux framebuffer platform (the port of `LinuxFramebufferPlatform.cs`).
//!
//! Creates and initializes the standalone epoll dispatcher, raw event grouper queue,
//! render loop, input backend selection, and [`FramebufferToplevelImpl`] with zero
//! dependencies on `ferroui-base` or `ferroui-controls`.
//!
//! FerroUI `AppBuilder` extensions (`LinuxFramebufferPlatformExtensions`,
//! `LinuxFramebufferLifetime`) live in `ferroui-platform-integration` (feature `linuxframebuffer`).

use crate::epoll_dispatcher_impl::EpollDispatcherImpl;
use crate::framebuffer_toplevel_impl::FramebufferToplevelImpl;
use crate::input::ev_dev::EvDevBackend;
use crate::input::IInputBackend;
use crate::linux_framebuffer_platform_options::LinuxFramebufferPlatformOptions;
use crate::output::IOutputBackend;
use crate::raw_event_grouping::{
    IRawEventGrouperDispatchQueue, ManualRawEventGrouperDispatchQueue,
    ManualRawEventGrouperDispatchQueueDispatcherInputProvider,
};
use crate::stubs::CursorFactoryStub;
use ferroui_graphics_contracts::platform::IPlatformGraphics;
use ferroui_platform_core::rendering::{IRenderLoop, IRenderTimer, RenderLoop, SleepLoopRenderTimer, UiThreadRenderTimer};
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_rendering_contracts::platform::SharedBitmapImpl;
use ferroui_windowing_contracts::input::platform::{KeyGestureFormatInfo, PlatformHotkeyConfiguration};
use ferroui_windowing_contracts::input::KeyModifiers;
use ferroui_windowing_contracts::platform::{
    DefaultPlatformSettings, ICursorFactory, IPlatformIconLoader, IPlatformSettings, IWindowIconImpl,
};
use std::collections::HashMap;
use std::io;
use std::rc::Rc;
use std::sync::Arc;

/// The icon loader of a platform without window icons.
#[derive(Default)]
pub struct LinuxFramebufferIconLoaderStub;

struct IconStub;

impl IWindowIconImpl for IconStub {
    fn save(&self, _output_stream: &mut dyn io::Write) -> io::Result<()> {
        Ok(())
    }
}

impl IPlatformIconLoader for LinuxFramebufferIconLoaderStub {
    fn load_icon_from_file(&self, _file_name: &str) -> io::Result<Rc<dyn IWindowIconImpl>> {
        Ok(Rc::new(IconStub))
    }

    fn load_icon_from_stream(&self, _stream: &mut dyn io::Read) -> io::Result<Rc<dyn IWindowIconImpl>> {
        Ok(Rc::new(IconStub))
    }

    fn load_icon_from_bitmap(&self, _bitmap: Arc<SharedBitmapImpl>) -> Rc<dyn IWindowIconImpl> {
        Rc::new(IconStub)
    }
}

ferroui_platform_core::ferro_thread_local! {
    /// `EventGrouperDispatchQueue`: the raw input of the top-level, which
    /// the dispatcher implementation hands out one event at a time.
    static EVENT_GROUPER_DISPATCH_QUEUE: Rc<ManualRawEventGrouperDispatchQueue> =
        Rc::new(ManualRawEventGrouperDispatchQueue::new());
}

/// Standalone Linux framebuffer / DRM-KMS platform backend.
///
/// Can be constructed directly via [`LinuxFramebufferPlatform::new`] or
/// [`LinuxFramebufferPlatform::with_options`] without `AppBuilder` or `ferroui-controls`.
pub struct LinuxFramebufferPlatform {
    fb: Arc<dyn IOutputBackend>,
    options: Option<LinuxFramebufferPlatformOptions>,
}

impl LinuxFramebufferPlatform {
    /// Creates a standalone platform over `backend` using default options (or options
    /// registered in `FerroLocator` when [`initialize_platform`](Self::initialize_platform) runs).
    pub fn new(backend: Arc<dyn IOutputBackend>) -> Self {
        Self { fb: backend, options: None }
    }

    /// Creates a standalone platform over `backend` with explicit options.
    pub fn with_options(backend: Arc<dyn IOutputBackend>, options: LinuxFramebufferPlatformOptions) -> Self {
        Self { fb: backend, options: Some(options) }
    }

    /// The output backend driving this platform.
    pub fn output_backend(&self) -> &Arc<dyn IOutputBackend> {
        &self.fb
    }

    /// The raw input grouper dispatch queue shared with the epoll dispatcher.
    pub fn event_grouper_dispatch_queue() -> Rc<ManualRawEventGrouperDispatchQueue> {
        EVENT_GROUPER_DISPATCH_QUEUE.with(Rc::clone)
    }

    /// Creates the default input backend (`EvDevBackend` when `FERROUI_USE_EVDEV=1`,
    /// otherwise `LibInputBackend`).
    pub fn default_input_backend() -> Rc<dyn IInputBackend> {
        if std::env::var("FERROUI_USE_EVDEV").is_ok_and(|value| value == "1") {
            Rc::new(EvDevBackend::create_from_environment().unwrap_or_else(|error| panic!("{error}")))
        } else {
            Rc::new(crate::input::lib_input::LibInputBackend::new())
        }
    }

    /// Creates a standalone full-screen [`FramebufferToplevelImpl`] wired to this platform's
    /// output backend and event grouper dispatch queue, without requiring `AppBuilder`.
    pub fn create_top_level(&self, input_backend: Option<Rc<dyn IInputBackend>>) -> Rc<FramebufferToplevelImpl> {
        let input = input_backend.unwrap_or_else(Self::default_input_backend);
        let queue: Rc<dyn IRawEventGrouperDispatchQueue> = Self::event_grouper_dispatch_queue();
        FramebufferToplevelImpl::new(self.fb.clone(), input, Some(queue))
    }

    /// Initializes the epoll UI-thread dispatcher and registers standalone platform services
    /// (`IPlatformGraphics`, `IRenderLoop`, `ICursorFactory`, `IPlatformIconLoader`,
    /// `IPlatformSettings`, hotkey configuration) in `FerroLocator`.
    pub fn initialize_platform(&self) {
        let locator = FerroLocator::current_mutable();
        let graphics = self.fb.as_platform_graphics();
        if let Some(graphics) = &graphics {
            locator.bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(graphics.clone()));
        }

        let opts = self.options.unwrap_or_else(|| {
            FerroLocator::current()
                .get_service::<LinuxFramebufferPlatformOptions>()
                .map_or_else(LinuxFramebufferPlatformOptions::default, |opts| *opts)
        });

        let timer: Arc<dyn IRenderTimer> = if opts.should_render_on_ui_thread {
            Arc::new(UiThreadRenderTimer::new(opts.fps))
        } else {
            // The reference uses its default render timer here, which
            // ticks on threads of a pool. The compositor of the port is
            // confined to one render thread, and the default timer starts
            // a thread each time it is started; the timer that keeps one
            // thread is used (DEVIATIONS.md).
            Arc::new(SleepLoopRenderTimer::new(opts.fps))
        };

        Dispatcher::initialize_ui_thread_dispatcher(EpollDispatcherImpl::new(Box::new(
            ManualRawEventGrouperDispatchQueueDispatcherInputProvider::new(Self::event_grouper_dispatch_queue()),
        )));

        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(timer);
        let platform_settings: Rc<dyn IPlatformSettings> = Rc::new(DefaultPlatformSettings::new());
        let cursor_factory: Rc<dyn ICursorFactory> = if self.fb.hardware_cursor().is_some() {
            Rc::new(crate::output::DrmCursorFactory)
        } else {
            Rc::new(CursorFactoryStub)
        };
        locator
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind::<dyn ICursorFactory>()
            .to_constant(cursor_factory)
            .bind::<dyn IPlatformIconLoader>()
            .to_singleton::<LinuxFramebufferIconLoaderStub>(|stub| stub)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings)
            .bind_to_self(Rc::new(PlatformHotkeyConfiguration::new(KeyModifiers::CONTROL)))
            .bind_to_self(Rc::new(KeyGestureFormatInfo::new(Some(HashMap::new()), "Super", "Ctrl", "Alt", "Shift")));
    }
}
