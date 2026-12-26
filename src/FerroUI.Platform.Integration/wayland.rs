//! FerroUI `AppBuilder` and UI integration glue for the standalone `ferroui-wayland`
//! windowing backend (`FerroWaylandPlatformExtensions`, `initialize_wayland_platform`,
//! and [`layer_shell::LayerWindow`]).

use ferroui_controls::AppBuilder;

/// [`AppBuilder`] extensions for enabling the Wayland windowing backend.
pub trait FerroWaylandPlatformExtensions {
    /// Configures the application to use the Wayland windowing backend. Options can be supplied by
    /// registering a [`WaylandPlatformOptions`](ferroui_wayland::WaylandPlatformOptions) instance
    /// with the builder.
    ///
    /// The backend exists on Linux only: on another system the windowing
    /// subsystem fails when it is initialized.
    fn use_wayland(&self) -> AppBuilder;

    /// Configures the application to use the Wayland windowing backend when a usable Wayland
    /// compositor is available, falling back to the previously configured windowing backend
    /// otherwise. Call it after `use_x11` or `use_platform_detect`, e. g.
    /// `.use_platform_detect().use_wayland_with_fallback()`. Does nothing on non-Linux platforms.
    ///
    /// # Panics
    /// No windowing backend was configured prior to this call (on Linux).
    fn use_wayland_with_fallback(&self) -> AppBuilder;
}

/// The message of the `InvalidOperationException` of the reference for a missing fallback.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const NO_FALLBACK: &str = "A fallback windowing backend must be configured before calling \
                           use_wayland_with_fallback, e.g. via use_x11 or use_platform_detect.";

impl FerroWaylandPlatformExtensions for AppBuilder {
    fn use_wayland(&self) -> AppBuilder {
        self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            || {
                #[cfg(target_os = "linux")]
                initialize_wayland_platform(current_options());
                #[cfg(not(target_os = "linux"))]
                ferroui_wayland::FerroWaylandError::new("The Wayland backend exists on Linux only").throw();
            },
            "Wayland",
        )
    }

    fn use_wayland_with_fallback(&self) -> AppBuilder {
        #[cfg(not(target_os = "linux"))]
        {
            self.clone()
        }

        #[cfg(target_os = "linux")]
        {
            use ferroui_base::logging::{LogArea, LogEventLevel, Logger};

            let Some(fallback) = self.windowing_subsystem_initializer() else {
                ferroui_base::refuse!(State, return self.clone(), "{NO_FALLBACK}");
            };

            self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
                move || {
                    if let Some(error) = try_initialize_wayland_platform(current_options()) {
                        if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::PLATFORM) {
                            logger.log_with_values(
                                None,
                                "Unable to initialize the Wayland backend, falling back: {Error}",
                                &[&error],
                            );
                        }
                        if let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fallback())) {
                            eprintln!(
                                "The fallback windowing backend failed after the Wayland backend could not be \
                                 initialized: {error}"
                            );
                            std::panic::resume_unwind(payload);
                        }
                    }
                },
                "Wayland",
            )
        }
    }
}

/// The options registered with the builder, or the default ones.
#[cfg(target_os = "linux")]
fn current_options() -> ferroui_wayland::WaylandPlatformOptions {
    use ferroui_base::{FerroLocator, LocatorExtensions};

    FerroLocator::current()
        .get_service::<ferroui_wayland::WaylandPlatformOptions>()
        .map(|options| (*options).clone())
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
struct WaylandRenderHost(std::sync::Arc<ferroui_base::rendering::composition::server::LockedServerCompositor>);

#[cfg(target_os = "linux")]
impl ferroui_wayland::server::wayland_worker::IWaylandRenderHost for WaylandRenderHost {
    fn reset_all_gpu_resources(&self) {
        self.0.with(|server| server.reset_all_gpu_resources());
    }

    fn invalidate_all_composition_targets(&self) {
        self.0.with(|server| server.invalidate_all_composition_targets());
    }
}

/// Initializes the Wayland platform and wires FerroUI's `Compositor`, `KeyboardDevice`,
/// managed fallback storage provider, and (when `freedesktop-printing` is enabled) the
/// portal print provider.
#[cfg(target_os = "linux")]
pub fn try_initialize_wayland_platform(
    mut options: ferroui_wayland::WaylandPlatformOptions,
) -> Option<ferroui_wayland::FerroWaylandError> {
    use ferroui_base::input::{IKeyboardDevice, KeyboardDevice};
    use ferroui_base::media::MediaContext;
    use ferroui_base::rendering::composition::Compositor;
    use ferroui_base::rendering::FirstFramePipelines;
    use ferroui_base::threading::Dispatcher;
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::platform::ManagedStorageFallbackFactory;
    use ferroui_wayland::server::wayland_worker::{with_worker_thread, WorkerJob};
    use ferroui_wayland::server::wayland_worker_client::CommitJobDispatcher;
    use std::rc::Rc;
    use std::sync::Arc;

    if options.fallback_storage_provider_factory.is_none() {
        options.fallback_storage_provider_factory = Some(Rc::new(ManagedStorageFallbackFactory));
    }

    let factory = match ferroui_wayland::WaylandPlatform::try_initialize_standalone(options) {
        Ok(factory) => factory,
        Err(error) => return Some(error),
    };

    let client = factory.client();
    let worker = client.worker().clone();

    let compositor = Compositor::with_render_thread(
        client.render_loop(),
        Some(client.platform_graphics()),
        false,
        &MediaContext::instance().scheduler(),
        Dispatcher::ui_thread(),
        None,
        None,
    );
    worker.set_render_host(Arc::new(WaylandRenderHost(compositor.locked_server())));
    if FirstFramePipelines::current() == FirstFramePipelines::Prewarm {
        compositor.prepare_render_interface();
    }

    let after_commit = {
        let worker = worker.clone();
        compositor.after_commit(move || worker.on_after_commit()).detach()
    };
    let commit_dispatcher: CommitJobDispatcher = {
        let compositor = Rc::downgrade(&compositor);
        Rc::new(move |job: WorkerJob| {
            if let Some(compositor) = compositor.upgrade() {
                compositor.post_server_job(
                    move |_| {
                        with_worker_thread(job);
                    },
                    false,
                );
            }
        })
    };
    client.attach_commit_dispatcher(commit_dispatcher, Some(after_commit));

    let locator = FerroLocator::current_mutable();
    if FerroLocator::current().get_service::<dyn IKeyboardDevice>().is_none() {
        let keyboard: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard);
    }
    locator.bind_to_self(compositor);

    #[cfg(feature = "freedesktop-printing")]
    crate::freedesktop_printing::register_portal_print_provider();

    None
}

/// Initializes the Wayland platform for FerroUI or throws a [`FerroWaylandError`].
#[cfg(target_os = "linux")]
pub fn initialize_wayland_platform(options: ferroui_wayland::WaylandPlatformOptions) {
    if let Some(error) = try_initialize_wayland_platform(options) {
        error.throw();
    }
}

/// High-level `Window` wrapper over [`ferroui_wayland::layer_shell::LayerWindowImpl`].
#[cfg(target_os = "linux")]
pub mod layer_shell {
    pub use ferroui_wayland::layer_shell::{Anchors, KeyboardInteractivity, Layer, LayerConfig, LayerWindowImpl};
    use ferroui_base::Ref;
    use ferroui_controls::{Window, WindowDecorations};
    use ferroui_wayland::screens::wayland_output_snapshot::WaylandOutputSnapshot;

    /// Create and update a FerroUI [`Window`] with a native desktop-shell layer role.
    pub struct LayerWindow;

    impl LayerWindow {
        /// Complete, configured outputs, including their names, scale and logical bounds.
        pub fn outputs() -> Result<Vec<WaylandOutputSnapshot>, String> {
            LayerWindowImpl::outputs()
        }

        /// Select an output by the name reported by `wl_output` or `xdg-output`. With `None`,
        /// the compositor chooses.
        pub fn new(namespace: &str, output: Option<&str>, config: LayerConfig) -> Result<Ref<Window>, String> {
            let platform_impl = LayerWindowImpl::create(namespace, output, config)?;
            let window = Window::with_impl(platform_impl);
            window.set_window_decorations(WindowDecorations::None);
            Ok(window)
        }

        /// Apply all placement and keyboard changes with one surface commit.
        pub fn configure(window: &Window, config: LayerConfig) -> Result<(), String> {
            let platform = window.platform_impl().ok_or("The layer window is closed")?;
            LayerWindowImpl::configure(&*platform, config)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn use_wayland_names_the_windowing_subsystem_and_initializes_nothing() {
        let builder = AppBuilder::configure::<Application>().use_wayland();
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("Wayland"));
        assert_eq!(builder.runtime_platform_services_name().as_deref(), Some("StandardRuntimePlatform"));
        assert!(builder.windowing_subsystem_initializer().is_some());
        assert!(builder.instance().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[should_panic(expected = "A fallback windowing backend must be configured")]
    fn the_fallback_has_to_be_configured_first() {
        let _ = AppBuilder::configure::<Application>().use_wayland_with_fallback();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_fallback_keeps_the_place_of_the_windowing_subsystem() {
        let builder = AppBuilder::configure::<Application>()
            .use_windowing_subsystem(|| {}, "Other")
            .use_wayland_with_fallback();
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("Wayland"));
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn the_fallback_does_nothing_on_other_systems() {
        let builder = AppBuilder::configure::<Application>().use_wayland_with_fallback();
        assert_eq!(builder.windowing_subsystem_name(), None);
        let builder = AppBuilder::configure::<Application>()
            .use_windowing_subsystem(|| {}, "Other")
            .use_wayland_with_fallback();
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("Other"));
    }
}
