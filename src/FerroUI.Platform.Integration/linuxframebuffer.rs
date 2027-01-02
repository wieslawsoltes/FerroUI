//! FerroUI `AppBuilder` and lifetime integration glue for `ferroui-linuxframebuffer`.

use ferroui_base::input::{IKeyboardDevice, InputElement, KeyboardDevice};
use ferroui_base::platform::PixelFormat;
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::threading::CancellationToken;
use ferroui_base::utilities::HandlerList;
#[cfg(feature = "linuxframebuffer-vulkan")]
use ferroui_base::LocatorExtensions;
use ferroui_base::{FerroLocator, Ref};
use ferroui_controls::application_lifetimes::{
    ControlledApplicationLifetimeExitEventArgs, ControlledApplicationLifetimeStartupEventArgs, IApplicationLifetime,
    IControlledApplicationLifetime, ISingleTopLevelApplicationLifetime, ISingleViewApplicationLifetime,
};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::platform::ITopLevelImpl;
use ferroui_controls::{AppBuilder, Control, TopLevel};
use ferroui_linuxframebuffer::input::IInputBackend;
use ferroui_linuxframebuffer::output::{
    DrmOutput, FbDevOutputOptions, FbdevOutput, IOutputBackend, ProGpuDrmOutput, ProGpuDrmOutputOptions,
};
use ferroui_linuxframebuffer::raw_event_grouping::IRawEventGrouperDispatchQueue;
use ferroui_linuxframebuffer::{DrmOutputOptions, FramebufferToplevelImpl, LinuxFramebufferPlatform};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::io;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// Initializes `LinuxFramebufferPlatform` and registers FerroUI UI services
/// (`Compositor`, `IKeyboardDevice`) on `builder`, returning its lifetime.
pub fn initialize_linux_framebuffer(
    builder: &AppBuilder,
    output_backend: Arc<dyn IOutputBackend>,
    input_backend: Option<Rc<dyn IInputBackend>>,
) -> Rc<LinuxFramebufferLifetime> {
    let platform = LinuxFramebufferPlatform::new(output_backend.clone());
    builder
        .use_standard_runtime_platform_subsystem()
        .use_windowing_subsystem(
            move || {
                platform.initialize_platform();
                let locator = FerroLocator::current_mutable();
                let keyboard_device: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
                locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard_device);
                let graphics = platform.output_backend().as_platform_graphics();
                ferroui_base::ensure_platform_core_hooks();
                let compositor = Compositor::new(graphics, false);
                locator.bind_to_self(compositor);
            },
            "fbdev",
        );
    LinuxFramebufferLifetime::with_input(output_backend, input_backend)
}

/// The lifetime of an application on the Linux framebuffer platform: one top-level
/// that shows the main view.
pub struct LinuxFramebufferLifetime {
    this: Weak<LinuxFramebufferLifetime>,
    fb: Arc<dyn IOutputBackend>,
    input_backend: RefCell<Option<Rc<dyn IInputBackend>>>,
    top_level: RefCell<Option<Ref<EmbeddableControlRoot>>>,
    cts: CancellationToken,
    exit_code: Cell<i32>,
    startup: HandlerList<dyn Fn(&ControlledApplicationLifetimeStartupEventArgs)>,
    exit: HandlerList<dyn Fn(&ControlledApplicationLifetimeExitEventArgs)>,
}

impl LinuxFramebufferLifetime {
    pub fn new(fb: Arc<dyn IOutputBackend>) -> Rc<Self> {
        Self::with_input(fb, None)
    }

    pub fn with_input(fb: Arc<dyn IOutputBackend>, input: Option<Rc<dyn IInputBackend>>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            fb,
            input_backend: RefCell::new(input),
            top_level: RefCell::new(None),
            cts: CancellationToken::new(),
            exit_code: Cell::new(0),
            startup: HandlerList::new(),
            exit: HandlerList::new(),
        })
    }

    /// The token that is cancelled when the application shuts down.
    pub fn token(&self) -> CancellationToken {
        self.cts.clone()
    }

    pub fn exit_code(&self) -> i32 {
        self.exit_code.get()
    }

    /// Whether the window of the application is there.
    #[doc(hidden)]
    pub fn has_top_level(&self) -> bool {
        self.top_level.borrow().is_some()
    }

    /// Gives the lifetime the input its window is made with, for a caller that opens the
    /// devices itself. It has no effect once the window is there.
    #[doc(hidden)]
    pub fn set_input_backend(&self, input: Rc<dyn IInputBackend>) {
        *self.input_backend.borrow_mut() = Some(input);
    }

    pub fn start(&self, args: &[String]) {
        let e = ControlledApplicationLifetimeStartupEventArgs::new(args.iter().cloned());
        for (_, handler) in self.startup.snapshot().iter() {
            handler(&e);
        }
    }

    fn subscribe<F: ?Sized + 'static>(
        &self,
        select: fn(&Self) -> &HandlerList<F>,
        handler: Rc<F>,
    ) -> Rc<dyn IDisposable> {
        let token = select(self).add(handler);
        let weak = self.this.clone();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                select(&this).remove(token);
            }
        })
    }

    /// `EnsureTopLevel`.
    ///
    /// # Panics
    /// Panics when no input backend was given and the one of the
    /// environment cannot be created.
    fn ensure_top_level(&self) -> Ref<EmbeddableControlRoot> {
        if let Some(top_level) = self.top_level.borrow().clone() {
            return top_level;
        }

        let input_backend = self
            .input_backend
            .borrow()
            .clone()
            .unwrap_or_else(LinuxFramebufferPlatform::default_input_backend);

        let queue: Rc<dyn IRawEventGrouperDispatchQueue> = LinuxFramebufferPlatform::event_grouper_dispatch_queue();
        let platform_impl: Rc<dyn ITopLevelImpl> =
            FramebufferToplevelImpl::new(self.fb.clone(), input_backend, Some(queue));
        let tl = EmbeddableControlRoot::with_impl(platform_impl);
        tl.prepare();
        tl.start_rendering();
        *self.top_level.borrow_mut() = Some(tl.clone());

        let scope: Ref<InputElement> = tl.clone().upcast();
        tl.focus_manager().set_focus_scope(&scope);
        tl
    }
}

impl IApplicationLifetime for LinuxFramebufferLifetime {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_controlled_application_lifetime(&self) -> Option<&dyn IControlledApplicationLifetime> {
        Some(self)
    }

    fn as_single_view_application_lifetime(&self) -> Option<&dyn ISingleViewApplicationLifetime> {
        Some(self)
    }

    fn as_single_top_level_application_lifetime(&self) -> Option<&dyn ISingleTopLevelApplicationLifetime> {
        Some(self)
    }
}

impl IControlledApplicationLifetime for LinuxFramebufferLifetime {
    fn startup(&self, handler: Rc<dyn Fn(&ControlledApplicationLifetimeStartupEventArgs)>) -> Subscription {
        Subscription::new(self.subscribe(|this| &this.startup, handler))
    }

    fn exit(&self, handler: Rc<dyn Fn(&ControlledApplicationLifetimeExitEventArgs)>) -> Subscription {
        Subscription::new(self.subscribe(|this| &this.exit, handler))
    }

    fn shutdown(&self, exit_code: i32) {
        self.exit_code.set(exit_code);
        let e = ControlledApplicationLifetimeExitEventArgs::new(exit_code);
        for (_, handler) in self.exit.snapshot().iter() {
            handler(&e);
        }
        self.exit_code.set(e.application_exit_code());
        self.cts.cancel();
    }
}

impl ISingleViewApplicationLifetime for LinuxFramebufferLifetime {
    fn main_view(&self) -> Option<Ref<Control>> {
        let content = self.top_level.borrow().as_ref()?.content();
        Control::from_boxed(&content?)
    }

    fn set_main_view(&self, value: Option<Ref<Control>>) {
        self.ensure_top_level().set_content(value.map(Control::boxed));
    }
}

impl ISingleTopLevelApplicationLifetime for LinuxFramebufferLifetime {
    fn top_level(&self) -> Option<Ref<TopLevel>> {
        Some(self.ensure_top_level().upcast())
    }
}

/// The functions that start an application on the Linux framebuffer platform.
pub trait LinuxFramebufferPlatformExtensions {
    /// Starts the application on a framebuffer device (`/dev/fb0`, or the
    /// one the environment variable `FRAMEBUFFER` names, when `fbdev` is
    /// not given) and runs it until it shuts down. Returns the exit code.
    fn start_linux_fb_dev(
        &self,
        args: &[String],
        fbdev: Option<&str>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// As [`start_linux_fb_dev`](Self::start_linux_fb_dev), asking the
    /// device for a pixel format.
    fn start_linux_fb_dev_with_format(
        &self,
        args: &[String],
        fbdev: &str,
        format: Option<PixelFormat>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// As [`start_linux_fb_dev`](Self::start_linux_fb_dev), with the
    /// options of the output.
    fn start_linux_fb_dev_with_options(
        &self,
        args: &[String],
        options: FbDevOutputOptions,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// Starts the application on a KMS output: the first connected
    /// connector of the card `card` (or of the first usable card of
    /// `/dev/dri`) in its preferred mode, and runs it until it shuts down.
    /// Returns the exit code.
    fn start_linux_drm(
        &self,
        args: &[String],
        card: Option<&str>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// As [`start_linux_drm`](Self::start_linux_drm), probing the
    /// connectors when asked to and with the options of the output.
    fn start_linux_drm_with_options(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<DrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// Starts the application on a fullscreen DRM/KMS direct-scanout output
    /// ([`ProGpuDrmOutput`]) with atomic modesetting and hardware cursor plane
    /// support, ideal for ProGPU (`use_progpu` / `use_progpu_rust`) embedded HMIs,
    /// kiosks, and shells.
    fn start_linux_drm_progpu(
        &self,
        args: &[String],
        card: Option<&str>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// As [`start_linux_drm_progpu`](Self::start_linux_drm_progpu), with explicit
    /// connector probing and [`ProGpuDrmOutputOptions`].
    fn start_linux_drm_progpu_with_options(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<ProGpuDrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// Starts the application on an output that is already created and
    /// runs it until it shuts down. Returns the exit code.
    fn start_linux_direct(
        &self,
        args: &[String],
        output_backend: Arc<dyn IOutputBackend>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> i32;

    /// Registers the platform with the builder and returns the lifetime
    /// of its top-level, without setting the application up or running
    /// it.
    fn use_linux_framebuffer(
        &self,
        output_backend: Arc<dyn IOutputBackend>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> Rc<LinuxFramebufferLifetime>;
}

impl LinuxFramebufferPlatformExtensions for AppBuilder {
    fn start_linux_fb_dev(
        &self,
        args: &[String],
        fbdev: Option<&str>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let output = FbdevOutput::with_format(fbdev, None)?;
        output.set_scaling(scaling);
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_fb_dev_with_format(
        &self,
        args: &[String],
        fbdev: &str,
        format: Option<PixelFormat>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let output = FbdevOutput::with_format(Some(fbdev), format)?;
        output.set_scaling(scaling);
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_fb_dev_with_options(
        &self,
        args: &[String],
        options: FbDevOutputOptions,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let output = FbdevOutput::with_options(options)?;
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_drm(
        &self,
        args: &[String],
        card: Option<&str>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let output = DrmOutput::new(card, false, None)?;
        output.set_scaling(scaling);
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_drm_with_options(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<DrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let output = DrmOutput::new(card, connectors_force_probe, options)?;
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_drm_progpu(
        &self,
        args: &[String],
        card: Option<&str>,
        scaling: f64,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let mut opts = ProGpuDrmOutputOptions::default();
        opts.drm_options.scaling = scaling;
        let output = ProGpuDrmOutput::new(card, false, Some(opts))?;
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_drm_progpu_with_options(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<ProGpuDrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let output = ProGpuDrmOutput::new(card, connectors_force_probe, options)?;
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_direct(
        &self,
        args: &[String],
        output_backend: Arc<dyn IOutputBackend>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> i32 {
        let lifetime = initialize_linux_framebuffer(self, output_backend, input_backend);
        self.setup_with_lifetime(lifetime.clone());
        lifetime.start(args);
        let instance = self.instance().unwrap_or_else(|| panic!("The application was not created"));
        instance.run_with_token(&lifetime.token());
        lifetime.exit_code()
    }

    fn use_linux_framebuffer(
        &self,
        output_backend: Arc<dyn IOutputBackend>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> Rc<LinuxFramebufferLifetime> {
        initialize_linux_framebuffer(self, output_backend, input_backend)
    }
}

/// Optional Vulkan DRM/KMS extensions for [`AppBuilder`] (enabled via the `linuxframebuffer-vulkan` feature, #2408).
#[cfg(feature = "linuxframebuffer-vulkan")]
pub trait LinuxFramebufferVulkanExtensions {
    /// Starts the application on a Vulkan DRM/KMS output (`VK_KHR_display` or DRM/KMS DMA-BUF
    /// scanout) and runs it until it shuts down.
    fn start_linux_drm_vulkan(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<ferroui_linuxframebuffer::output::VulkanDrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;

    /// Starts the application preferring Vulkan DRM/KMS when supported by the render interface,
    /// falling back cleanly to EGL/GBM (`DrmOutput`) and then `/dev/fb0` (`FbdevOutput`).
    fn start_linux_drm_with_fallback(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<ferroui_linuxframebuffer::output::VulkanDrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32>;
}

#[cfg(feature = "linuxframebuffer-vulkan")]
impl LinuxFramebufferVulkanExtensions for AppBuilder {
    fn start_linux_drm_vulkan(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<ferroui_linuxframebuffer::output::VulkanDrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        let mut options = options.unwrap_or_default();
        if options.vulkan_options.is_none() {
            options.vulkan_options = FerroLocator::current()
                .get_service::<ferroui_vulkan::VulkanOptions>()
                .map(|vulkan_options| (*vulkan_options).clone());
        }
        let output =
            ferroui_linuxframebuffer::output::VulkanDrmOutput::new(card, connectors_force_probe, Some(options))?;
        Ok(self.start_linux_direct(args, output, input_backend))
    }

    fn start_linux_drm_with_fallback(
        &self,
        args: &[String],
        card: Option<&str>,
        connectors_force_probe: bool,
        options: Option<ferroui_linuxframebuffer::output::VulkanDrmOutputOptions>,
        input_backend: Option<Rc<dyn IInputBackend>>,
    ) -> io::Result<i32> {
        use ferroui_linuxframebuffer::output::output_backend_selection::{
            resolve_output_backend_order, select_output_backend, DrmOutputBackendPreference, OutputBackendKind,
            VulkanDrmPresentationMode,
        };

        let mut vulkan_options = options.unwrap_or_default();
        if vulkan_options.vulkan_options.is_none() {
            vulkan_options.vulkan_options = FerroLocator::current()
                .get_service::<ferroui_vulkan::VulkanOptions>()
                .map(|opts| (*opts).clone());
        }
        let supports_open_gl = ferroui_base::platform::render_interface_supports_open_gl();
        let supports_vulkan = ferroui_base::platform::render_interface_supports_vulkan();
        let candidates = resolve_output_backend_order(
            DrmOutputBackendPreference::VulkanFirst,
            vulkan_options.presentation_mode,
            supports_vulkan,
            supports_open_gl,
        );

        let (_kind, output): (OutputBackendKind, Arc<dyn IOutputBackend>) =
            select_output_backend(&candidates, |kind| match kind {
                OutputBackendKind::VulkanDisplayKhr => {
                    let mut opts = vulkan_options.clone();
                    opts.presentation_mode = VulkanDrmPresentationMode::DisplayKhr;
                    ferroui_linuxframebuffer::output::VulkanDrmOutput::new(card, connectors_force_probe, Some(opts))
                        .map(|out| out as Arc<dyn IOutputBackend>)
                }
                OutputBackendKind::VulkanDrmDmaBuf => {
                    let mut opts = vulkan_options.clone();
                    opts.presentation_mode = VulkanDrmPresentationMode::DrmKmsDmaBuf;
                    ferroui_linuxframebuffer::output::VulkanDrmOutput::new(card, connectors_force_probe, Some(opts))
                        .map(|out| out as Arc<dyn IOutputBackend>)
                }
                OutputBackendKind::DrmEglGbm => {
                    DrmOutput::new(card, connectors_force_probe, Some(vulkan_options.drm_options.clone()))
                        .map(|out| out as Arc<dyn IOutputBackend>)
                }
                OutputBackendKind::Fbdev => {
                    let fb = FbdevOutput::with_format(None, None)?;
                    fb.set_scaling(vulkan_options.drm_options.scaling);
                    Ok(fb as Arc<dyn IOutputBackend>)
                }
            })?;
        Ok(self.start_linux_direct(args, output, input_backend))
    }
}
