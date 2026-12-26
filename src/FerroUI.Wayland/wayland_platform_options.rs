//! The options of the Wayland backend (the port of
//! `WaylandPlatformOptions.cs`).

use crate::ferro_wayland_exception::FerroWaylandError;
use ferroui_opengl::{GlProfileType, GlVersion};
use ferroui_vulkan::VulkanOptions;
use ferroui_windowing_contracts::storage::IStorageProviderFactory;
use std::any::Any;
use std::fmt;
use std::rc::Rc;

/// Represents the rendering mode for Wayland platform graphics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WaylandRenderingMode {
    /// The application is rendered into a `wl_shm` software framebuffer.
    Software = 1,

    /// Enables Wayland EGL rendering (`wl_egl_window` WSI or `zwp_linux_dmabuf_v1` + GBM).
    Egl = 2,

    /// Enables native Wayland Vulkan rendering (`VK_KHR_wayland_surface`).
    Vulkan = 3,

    /// Enables Dawn (WebGPU over Vulkan / OpenGLES / DesktopGL) on `wl_surface` (#2420).
    /// Requires the opt-in `dawn` feature; otherwise skipped during mode resolution.
    Dawn = 4,
}

impl WaylandRenderingMode {
    /// Parses a rendering mode name (case-insensitive).
    #[cfg(any(feature = "dawn", test))]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "software" | "shm" => Some(Self::Software),
            "egl" | "opengl" | "gl" => Some(Self::Egl),
            "vulkan" | "vk" => Some(Self::Vulkan),
            "dawn" | "webgpu" => Some(Self::Dawn),
            _ => None,
        }
    }
}

impl std::fmt::Display for WaylandRenderingMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Software => "Software",
            Self::Egl => "Egl",
            Self::Vulkan => "Vulkan",
            Self::Dawn => "Dawn",
        })
    }
}

/// Platform-specific options for the Wayland windowing backend, registered
/// with the application builder before `use_wayland`.
#[derive(Clone)]
pub struct WaylandPlatformOptions {
    /// Attach native evdev, modifiers and XKB keymap snapshots to routed keyboard events.
    pub capture_native_keyboard: bool,

    /// Gets or sets the rendering modes with fallbacks.
    /// The first element in the array has the highest priority.
    /// The default value is: [`WaylandRenderingMode::Egl`], [`WaylandRenderingMode::Software`].
    ///
    /// If the application should work on as wide a range of devices as possible, at least add
    /// [`WaylandRenderingMode::Software`] as a fallback value.
    ///
    /// The platform fails to initialize when no value is matched.
    pub rendering_mode: Vec<WaylandRenderingMode>,
    /// The default AppId for Wayland windows (`xdg_toplevel.set_app_id`).
    /// If `None`, no application identifier is sent. Defaults to the file name of the executable
    /// (the reference: the name of the entry assembly).
    pub app_id: Option<String>,

    /// The name of the Wayland display to connect to (e.g. `wayland-0`). When `None`,
    /// the `WAYLAND_DISPLAY` environment variable is used. Ignored when [`display_fd`](Self::display_fd) is set.
    pub wl_display_name: Option<String>,

    /// An already-opened file descriptor for the Wayland display socket.
    /// When set, [`wl_display_name`](Self::wl_display_name) is ignored and the connection is made over
    /// the descriptor instead of a socket found by name.
    /// Reconnects are automatically disabled in this mode because the fd
    /// is consumed by the connection and cannot be reused.
    pub display_fd: Option<i32>,

    /// Whether to automatically attempt to reconnect to the compositor if the connection is lost.
    /// Defaults to enabled. Reconnects are always disabled when [`display_fd`](Self::display_fd) is set, because
    /// the file descriptor is consumed by the connection and cannot be reused.
    pub enable_reconnects: Option<bool>,

    /// Suppresses server-side decoration negotiation
    /// (`zxdg_decoration_manager_v1`): toplevels behave as if the
    /// compositor never advertised SSD support. Used primarily for
    /// testing the CSD path on compositors that would otherwise enforce
    /// server-side decorations (KWin, etc.). Equivalent in intent to
    /// `X11PlatformOptions::force_drawn_decorations`.
    ///
    /// Experimental, used mostly for testing.
    pub force_drawn_decorations: bool,

    /// The OpenGL/OpenGL ES versions to try, in priority order, when creating the GL context.
    /// The first profile the driver supports is used.
    pub gl_profiles: Vec<GlVersion>,

    /// Whether to use a dmabuf-based swapchain for GPU rendering. When `None`, the backend
    /// decides based on compositor and driver capabilities.
    pub use_dmabuf_swapchain: Option<bool>,

    /// Enables partial presentation where the rendering backend supports it: with the EGL
    /// window surface, a frame repaints what changed in its buffer and is presented with the
    /// region that changed (upstream 070c3be990). `None`, the default, lets the platform
    /// decide (currently: off).
    pub use_partial_presentation: Option<bool>,

    /// If this option is set to true, a GMainLoop and GSource based dispatcher implementation will be used for the
    /// UI thread instead of the default managed one.
    /// Use this if you need to use GLib-based libraries on the main thread.
    pub use_g_lib_main_loop: bool,

    /// If the framework is in control of a run loop, we propagate exceptions by stopping the run loop frame
    /// and rethrowing an exception. However, if there is no run loop frame of the framework,
    /// there is no way to report such exceptions, since allowing those to escape native->managed call boundary
    /// will likely brick GLib machinery since it's not aware of them.
    /// This property allows to inspect such exceptions before they will be ignored.
    /// Only used when [`use_g_lib_main_loop`](Self::use_g_lib_main_loop) is enabled.
    pub external_g_lib_main_loop_exception_logger: Option<Rc<dyn Fn(&(dyn Any + Send))>>,

    /// Optional fallback storage provider factory used after the desktop portal
    /// file chooser is unavailable (e.g. FerroUI's managed file picker injected
    /// by `ferroui-platform-integration`).
    pub fallback_storage_provider_factory: Option<Rc<dyn IStorageProviderFactory>>,
}

impl WaylandPlatformOptions {
    pub fn new() -> Self {
        Self {
            capture_native_keyboard: false,
            rendering_mode: vec![WaylandRenderingMode::Egl, WaylandRenderingMode::Software],
            app_id: Self::entry_app_id(),
            wl_display_name: None,
            display_fd: None,
            enable_reconnects: None,
            force_drawn_decorations: false,
            gl_profiles: vec![
                GlVersion::new(GlProfileType::OpenGL, 4, 0),
                GlVersion::new(GlProfileType::OpenGL, 3, 2),
                GlVersion::new(GlProfileType::OpenGL, 3, 0),
                GlVersion::new(GlProfileType::OpenGLES, 3, 2),
                GlVersion::new(GlProfileType::OpenGLES, 3, 0),
                GlVersion::new(GlProfileType::OpenGLES, 2, 0),
            ],
            use_dmabuf_swapchain: None,
            use_partial_presentation: None,
            use_g_lib_main_loop: false,
            external_g_lib_main_loop_exception_logger: None,
            fallback_storage_provider_factory: None,
        }
    }

    pub(crate) fn force_drawn_decorations_internal(&self) -> bool {
        self.force_drawn_decorations
    }

    /// The default of [`app_id`](Self::app_id): the file name of the executable, where the
    /// reference takes the name of the entry assembly (and ignores a failure to get it).
    fn entry_app_id() -> Option<String> {
        let executable = std::env::current_exe().ok()?;
        Some(executable.file_stem()?.to_string_lossy().into_owned())
    }

    /// What the worker thread needs of the options, as values.
    pub fn for_worker(&self) -> WaylandWorkerOptions {
        WaylandWorkerOptions {
            capture_native_keyboard: self.capture_native_keyboard,
            rendering_mode: self.rendering_mode.clone(),
            wl_display_name: self.wl_display_name.clone(),
            display_fd: self.display_fd,
            enable_reconnects: self.enable_reconnects,
            force_drawn_decorations: self.force_drawn_decorations_internal(),
            gl_profiles: self.gl_profiles.clone(),
            use_dmabuf_swapchain: self.use_dmabuf_swapchain,
            use_partial_presentation: self.use_partial_presentation.unwrap_or(false),
            app_id: self.app_id.clone(),
            render_interface_supports_open_gl: true,
            render_interface_supports_vulkan: true,
            render_interface_supports_dawn: true,
            vulkan_options: None,
        }
    }
}

impl Default for WaylandPlatformOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// The options the worker thread reads. The options object itself holds a callback of the UI
/// thread, so the worker gets the values it needs.
#[derive(Clone)]
pub struct WaylandWorkerOptions {
    /// Attach native evdev, modifiers and XKB keymap snapshots to routed keyboard events.
    pub capture_native_keyboard: bool,
    pub rendering_mode: Vec<WaylandRenderingMode>,
    pub wl_display_name: Option<String>,
    pub display_fd: Option<i32>,
    pub enable_reconnects: Option<bool>,
    pub force_drawn_decorations: bool,
    pub gl_profiles: Vec<GlVersion>,
    pub use_dmabuf_swapchain: Option<bool>,
    pub use_partial_presentation: bool,
    pub app_id: Option<String>,
    /// Snapshot of `render_interface_supports_open_gl()` taken on the UI thread before spawning
    /// the worker (since `FerroLocator` is thread-local).
    pub render_interface_supports_open_gl: bool,
    /// Snapshot of whether the render interface supports Vulkan, taken on the UI thread before
    /// spawning the worker.
    pub render_interface_supports_vulkan: bool,
    /// Snapshot of whether the render interface supports Dawn, taken on the UI thread before
    /// spawning the worker.
    pub render_interface_supports_dawn: bool,
    /// Snapshot of registered [`VulkanOptions`] taken on the UI thread before spawning the worker.
    pub vulkan_options: Option<VulkanOptions>,
}

impl fmt::Debug for WaylandWorkerOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WaylandWorkerOptions")
            .field("rendering_mode", &self.rendering_mode)
            .field("wl_display_name", &self.wl_display_name)
            .field("display_fd", &self.display_fd)
            .field("enable_reconnects", &self.enable_reconnects)
            .field("force_drawn_decorations", &self.force_drawn_decorations)
            .field("gl_profiles", &self.gl_profiles)
            .field("use_dmabuf_swapchain", &self.use_dmabuf_swapchain)
            .field("use_partial_presentation", &self.use_partial_presentation)
            .field("app_id", &self.app_id)
            .field("render_interface_supports_open_gl", &self.render_interface_supports_open_gl)
            .field("render_interface_supports_vulkan", &self.render_interface_supports_vulkan)
            .field("render_interface_supports_dawn", &self.render_interface_supports_dawn)
            .field("has_vulkan_options", &self.vulkan_options.is_some())
            .finish()
    }
}

impl WaylandWorkerOptions {
    /// Whether a lost connection ends the worker instead of starting the reconnect probes.
    pub fn reconnects_disabled(&self) -> bool {
        self.enable_reconnects == Some(false) || self.display_fd.is_some()
    }
}

/// Walks the configured Wayland rendering modes in priority order.
///
/// - [`WaylandRenderingMode::Software`] ends the walk with `Ok(None)` (`wl_shm` framebuffer).
/// - [`WaylandRenderingMode::Vulkan`] is attempted only when `supports_vulkan` is `true`
///   (decoupled from `supports_open_gl` so Graphite/Vulkan-only renderers never fall back to CPU).
/// - [`WaylandRenderingMode::Egl`] is attempted only when `supports_open_gl` is `true`.
/// - Returns `Err` when `modes` is empty or no mode succeeded (and `Software` was not listed).
pub fn resolve_rendering_mode<G, F>(
    modes: &[WaylandRenderingMode],
    supports_open_gl: bool,
    supports_vulkan: bool,
    try_create: F,
) -> Result<Option<G>, FerroWaylandError>
where
    F: FnMut(WaylandRenderingMode) -> Option<G>,
{
    resolve_rendering_mode_with_dawn(modes, supports_open_gl, supports_vulkan, true, try_create)
}

/// Walks the configured Wayland rendering modes in priority order, gating OpenGL, Vulkan, and
/// Dawn independently against the active render interface's capabilities.
pub fn resolve_rendering_mode_with_dawn<G, F>(
    modes: &[WaylandRenderingMode],
    supports_open_gl: bool,
    supports_vulkan: bool,
    supports_dawn: bool,
    mut try_create: F,
) -> Result<Option<G>, FerroWaylandError>
where
    F: FnMut(WaylandRenderingMode) -> Option<G>,
{
    if modes.is_empty() {
        return Err(FerroWaylandError::new("WaylandPlatformOptions.rendering_mode must not be empty"));
    }

    for &rendering_mode in modes {
        match rendering_mode {
            WaylandRenderingMode::Software => return Ok(None),
            WaylandRenderingMode::Vulkan => {
                if !supports_vulkan {
                    continue;
                }
                if let Some(graphics) = try_create(WaylandRenderingMode::Vulkan) {
                    return Ok(Some(graphics));
                }
            }
            WaylandRenderingMode::Egl => {
                if !supports_open_gl {
                    continue;
                }
                if let Some(graphics) = try_create(WaylandRenderingMode::Egl) {
                    return Ok(Some(graphics));
                }
            }
            WaylandRenderingMode::Dawn => {
                if !supports_dawn {
                    continue;
                }
                if let Some(graphics) = try_create(WaylandRenderingMode::Dawn) {
                    return Ok(Some(graphics));
                }
            }
        }
    }

    let names: Vec<String> = modes.iter().map(|mode| format!("{mode:?}")).collect();
    Err(FerroWaylandError::new(format!(
        "WaylandPlatformOptions.rendering_mode has a value of \"{}\", but no options were applied.",
        names.join(", ")
    )))
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests for this file.
    use super::*;

    #[test]
    fn the_default_options_are_those_of_the_reference() {
        let options = WaylandPlatformOptions::default();
        assert_eq!(options.rendering_mode, vec![WaylandRenderingMode::Egl, WaylandRenderingMode::Software]);
        assert_eq!(options.wl_display_name, None);
        assert_eq!(options.display_fd, None);
        assert_eq!(options.enable_reconnects, None);
        assert!(!options.force_drawn_decorations);
        assert_eq!(options.gl_profiles.len(), 6);
        assert_eq!(options.gl_profiles[0], GlVersion::new(GlProfileType::OpenGL, 4, 0));
        assert_eq!(options.gl_profiles[5], GlVersion::new(GlProfileType::OpenGLES, 2, 0));
        assert_eq!(options.rendering_mode, vec![WaylandRenderingMode::Egl, WaylandRenderingMode::Software]);
        assert_eq!(WaylandRenderingMode::Software as i32, 1);
        assert_eq!(WaylandRenderingMode::Egl as i32, 2);
        assert_eq!(WaylandRenderingMode::Dawn as i32, 4);
        assert_eq!(WaylandRenderingMode::parse("dawn"), Some(WaylandRenderingMode::Dawn));
        assert_eq!(WaylandRenderingMode::parse("webgpu"), Some(WaylandRenderingMode::Dawn));
        assert_eq!(WaylandRenderingMode::Dawn.to_string(), "Dawn");
        assert_eq!(options.use_dmabuf_swapchain, None);
        assert!(!options.for_worker().capture_native_keyboard);
        assert!(!options.use_g_lib_main_loop);
        assert!(options.external_g_lib_main_loop_exception_logger.is_none());
    }

    #[test]
    fn rendering_mode_discriminants_match_platform_conventions() {
        assert_eq!(WaylandRenderingMode::Software as i32, 1);
        assert_eq!(WaylandRenderingMode::Egl as i32, 2);
        assert_eq!(WaylandRenderingMode::Vulkan as i32, 3);
    }

    #[test]
    fn for_worker_propagates_rendering_mode_and_capability_defaults() {
        let mut options = WaylandPlatformOptions::default();
        options.rendering_mode =
            vec![WaylandRenderingMode::Vulkan, WaylandRenderingMode::Egl, WaylandRenderingMode::Software];
        let worker = options.for_worker();
        assert_eq!(
            worker.rendering_mode,
            vec![WaylandRenderingMode::Vulkan, WaylandRenderingMode::Egl, WaylandRenderingMode::Software]
        );
        assert!(worker.render_interface_supports_open_gl);
        assert!(worker.render_interface_supports_vulkan);
        assert!(worker.vulkan_options.is_none());
        let debug = format!("{worker:?}");
        assert!(debug.contains("Vulkan"));
        assert!(debug.contains("has_vulkan_options: false"));
    }

    #[test]
    fn resolve_rendering_mode_respects_priority_and_vulkan_to_egl_to_software_fallback() {
        let modes = [WaylandRenderingMode::Vulkan, WaylandRenderingMode::Egl, WaylandRenderingMode::Software];

        // Vulkan succeeds first: EGL is never tried.
        let mut tried = Vec::new();
        let selected = resolve_rendering_mode(&modes, true, true, |mode| {
            tried.push(mode);
            (mode == WaylandRenderingMode::Vulkan).then_some("vulkan")
        })
        .unwrap();
        assert_eq!(selected, Some("vulkan"));
        assert_eq!(tried, vec![WaylandRenderingMode::Vulkan]);

        // Vulkan fails: falls back to EGL.
        let mut tried = Vec::new();
        let selected = resolve_rendering_mode(&modes, true, true, |mode| {
            tried.push(mode);
            (mode == WaylandRenderingMode::Egl).then_some("egl")
        })
        .unwrap();
        assert_eq!(selected, Some("egl"));
        assert_eq!(tried, vec![WaylandRenderingMode::Vulkan, WaylandRenderingMode::Egl]);

        // Both GPU paths fail: falls back to Software (Ok(None)).
        let mut tried = Vec::new();
        let selected: Option<&str> = resolve_rendering_mode(&modes, true, true, |mode| {
            tried.push(mode);
            None
        })
        .unwrap();
        assert_eq!(selected, None);
        assert_eq!(tried, vec![WaylandRenderingMode::Vulkan, WaylandRenderingMode::Egl]);
    }

    #[test]
    fn resolve_rendering_mode_decouples_vulkan_from_open_gl_capability() {
        let modes = [WaylandRenderingMode::Vulkan, WaylandRenderingMode::Egl, WaylandRenderingMode::Software];

        // OpenGL unsupported, Vulkan supported: Vulkan must still be attempted and selected.
        let mut tried = Vec::new();
        let selected = resolve_rendering_mode(&modes, false, true, |mode| {
            tried.push(mode);
            (mode == WaylandRenderingMode::Vulkan).then_some("vulkan")
        })
        .unwrap();
        assert_eq!(selected, Some("vulkan"));
        assert_eq!(tried, vec![WaylandRenderingMode::Vulkan]);

        // OpenGL unsupported and Vulkan fails: EGL is skipped, Software is taken.
        let mut tried = Vec::new();
        let selected: Option<&str> = resolve_rendering_mode(&modes, false, true, |mode| {
            tried.push(mode);
            None
        })
        .unwrap();
        assert_eq!(selected, None);
        assert_eq!(tried, vec![WaylandRenderingMode::Vulkan]);

        // Vulkan unsupported, OpenGL supported: Vulkan is skipped, EGL is selected.
        let mut tried = Vec::new();
        let selected = resolve_rendering_mode(&modes, true, false, |mode| {
            tried.push(mode);
            (mode == WaylandRenderingMode::Egl).then_some("egl")
        })
        .unwrap();
        assert_eq!(selected, Some("egl"));
        assert_eq!(tried, vec![WaylandRenderingMode::Egl]);
    }

    #[test]
    fn resolve_rendering_mode_errors_on_empty_or_unmatched_modes() {
        let empty = resolve_rendering_mode::<&str, _>(&[], true, true, |_| Some("unused")).unwrap_err();
        assert!(empty.to_string().contains("must not be empty"));

        let unmatched = resolve_rendering_mode::<&str, _>(&[WaylandRenderingMode::Vulkan], true, true, |_| None)
            .unwrap_err();
        assert!(unmatched.to_string().contains("Vulkan"));
        assert!(unmatched.to_string().contains("no options were applied"));

        let software_only =
            resolve_rendering_mode::<&str, _>(&[WaylandRenderingMode::Software], false, false, |_| {
                panic!("Software does not invoke GPU factory")
            })
            .unwrap();
        assert_eq!(software_only, None);
    }

    #[test]
    fn reconnects_are_off_when_asked_and_for_a_descriptor() {
        let mut options = WaylandPlatformOptions::default();
        assert!(!options.for_worker().reconnects_disabled());
        options.enable_reconnects = Some(true);
        assert!(!options.for_worker().reconnects_disabled());
        options.enable_reconnects = Some(false);
        assert!(options.for_worker().reconnects_disabled());
        options.enable_reconnects = None;
        options.display_fd = Some(7);
        assert!(options.for_worker().reconnects_disabled());
    }

    #[test]
    fn the_application_identifier_defaults_to_the_name_of_the_executable() {
        let mut options = WaylandPlatformOptions::default();
        let default = options.app_id.clone().expect("a test has an executable");
        assert!(!default.is_empty());
        assert!(!default.contains('/'));
        assert_eq!(options.for_worker().app_id.as_deref(), Some(default.as_str()));
        options.app_id = None;
        assert_eq!(options.for_worker().app_id, None);
    }

    // WaylandAppIdTests.cs
    #[test]
    fn wayland_platform_options_can_set_app_id() {
        let options = WaylandPlatformOptions { app_id: Some("org.ferroui.test".to_string()), ..WaylandPlatformOptions::new() };

        assert_eq!(Some("org.ferroui.test"), options.app_id.as_deref());
    }
}
