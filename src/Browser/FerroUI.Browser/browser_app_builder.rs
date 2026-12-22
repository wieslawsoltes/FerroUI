use crate::browser_runtime_platform::BrowserRuntimePlatformServices;
use crate::browser_single_view_lifetime::BrowserSingleViewLifetime;
use crate::ferro_view::FerroView;
use crate::interop::dom_helper;
use crate::windowing_platform::BrowserWindowingPlatform;
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_controls::application_lifetimes::IApplicationLifetime;
use ferroui_controls::AppBuilder;
#[cfg(feature = "harfbuzz")]
use ferroui_harfbuzz::HarfBuzzApplicationExtensions;
#[cfg(feature = "skia")]
use ferroui_skia::SkiaApplicationExtensions;

// A module draws with Skia, Vello, ProGPU, or a combination; at least one has to be built in.
#[cfg(not(any(feature = "skia", feature = "vello", feature = "progpu")))]
compile_error!("ferroui-browser needs a render backend: the feature `skia` (a default), `vello`, or `progpu`");
use std::rc::Rc;

/// How a view is rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum BrowserRenderingMode {
    /// Rendered in memory and copied to a 2D canvas.
    Software2D = 1,
    /// Rendered with WebGL 1.
    WebGL1,
    /// Rendered with WebGL 2.
    WebGL2,
    /// Rendered with WebGPU (ProGPU JS-WebGPU binary bridge).
    WebGPU,
    /// Rendered with WebGPU via Skia Graphite Dawn (`emdawnwebgpu`), with automatic fallback to WebGL2.
    DawnWebGPU,
}

impl BrowserRenderingMode {
    /// The mode with the given name, ignoring case.
    pub fn parse(name: &str) -> Option<BrowserRenderingMode> {
        if name.eq_ignore_ascii_case("dawn-webgpu") {
            return Some(BrowserRenderingMode::DawnWebGPU);
        }
        [
            BrowserRenderingMode::Software2D,
            BrowserRenderingMode::WebGL1,
            BrowserRenderingMode::WebGL2,
            BrowserRenderingMode::WebGPU,
            BrowserRenderingMode::DawnWebGPU,
        ]
        .into_iter()
        .find(|mode| mode.name().eq_ignore_ascii_case(name))
    }

    /// The name of the mode.
    pub fn name(self) -> &'static str {
        match self {
            BrowserRenderingMode::Software2D => "Software2D",
            BrowserRenderingMode::WebGL1 => "WebGL1",
            BrowserRenderingMode::WebGL2 => "WebGL2",
            BrowserRenderingMode::WebGPU => "WebGPU",
            BrowserRenderingMode::DawnWebGPU => "DawnWebGPU",
        }
    }

    /// Canonical fallback order when opting into Skia Graphite Dawn WebGPU in the browser:
    /// tries `DawnWebGPU` first, automatically falling back to `WebGL2`, `WebGL1`, and `Software2D`
    /// when `navigator.gpu` or WebGPU adapter/device acquisition fails.
    pub fn dawn_webgpu_fallback_chain() -> Vec<BrowserRenderingMode> {
        vec![
            BrowserRenderingMode::DawnWebGPU,
            BrowserRenderingMode::WebGL2,
            BrowserRenderingMode::WebGL1,
            BrowserRenderingMode::Software2D,
        ]
    }
}

/// The render backend a module draws with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BrowserRenderer {
    /// The Skia backend.
    #[cfg_attr(feature = "skia", default)]
    Skia,
    /// The Vello backend. The module has to be built with the feature
    /// `vello` of this crate.
    #[cfg_attr(all(not(feature = "skia"), feature = "vello"), default)]
    Vello,
    /// The ProGPU WebGPU backend (JS-WebGPU binary bridge, zero `wgpu`, zero `emdawnwebgpu`).
    /// The module has to be built with the feature `progpu` of this crate.
    #[cfg_attr(all(not(feature = "skia"), not(feature = "vello")), default)]
    ProGpu,
}

impl BrowserRenderer {
    /// The backend with the given name, ignoring case.
    pub fn parse(name: &str) -> Option<BrowserRenderer> {
        [BrowserRenderer::Skia, BrowserRenderer::Vello, BrowserRenderer::ProGpu]
            .into_iter()
            .find(|renderer| renderer.name().eq_ignore_ascii_case(name))
    }

    /// The name of the backend.
    pub fn name(self) -> &'static str {
        match self {
            BrowserRenderer::Skia => "Skia",
            BrowserRenderer::Vello => "Vello",
            BrowserRenderer::ProGpu => "ProGPU",
        }
    }

    /// Whether the module was built with the backend.
    pub fn is_available(self) -> bool {
        match self {
            BrowserRenderer::Skia => cfg!(feature = "skia"),
            BrowserRenderer::Vello => cfg!(feature = "vello"),
            BrowserRenderer::ProGpu => cfg!(feature = "progpu"),
        }
    }

    /// The rendering modes of `modes` the backend draws, in their order.
    pub fn rendering_modes(self, modes: &[BrowserRenderingMode]) -> Vec<BrowserRenderingMode> {
        match self {
            BrowserRenderer::Skia => modes.iter().copied().filter(|m| *m != BrowserRenderingMode::WebGPU).collect(),
            BrowserRenderer::Vello => {
                let drawn: Vec<BrowserRenderingMode> = modes
                    .iter()
                    .copied()
                    .filter(|mode| {
                        *mode != BrowserRenderingMode::WebGL1
                            && *mode != BrowserRenderingMode::WebGPU
                            && *mode != BrowserRenderingMode::DawnWebGPU
                    })
                    .collect();
                match drawn.is_empty() && !modes.is_empty() {
                    true => vec![BrowserRenderingMode::Software2D],
                    false => drawn,
                }
            }
            BrowserRenderer::ProGpu => vec![BrowserRenderingMode::WebGPU],
        }
    }
}

/// When the views of a page mirror their automation tree into the page,
/// for screen readers, the element picker of the developer tools and
/// automation by role (docs/porting/browser-accessibility.md).
///
/// Not in the original, whose browser backend has no accessibility tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrowserAccessibilityMode {
    /// Built when asked for: a visually hidden "Enable accessibility" button,
    /// which a screen reader finds first, builds it (as Flutter and Uno
    /// Platform do on the web, since a page cannot tell whether a screen
    /// reader runs). Nothing is followed until then.
    #[default]
    OnDemand,
    /// Built when the view is made and kept up to date.
    Enabled,
    /// Never built, and no enable button.
    Disabled,
}

/// Options of the browser backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserPlatformOptions {
    /// The rendering modes with fallbacks. The first element has the
    /// highest priority.
    pub rendering_mode: Vec<BrowserRenderingMode>,

    /// The render backend. Skia by default when enabled, otherwise Vello.
    ///
    /// Not in the original. The Vello backend needs a module built with the
    /// feature `vello` of this crate; the application fails to start
    /// without it, with a message that names the feature.
    pub renderer: BrowserRenderer,

    /// Defines if the service worker used by FerroUI should be registered.
    /// If registered, service worker can work as a save file picker fallback
    /// on the browsers that don't support native implementation. For more
    /// details, see
    /// https://github.com/jimmywarting/native-file-system-adapter#a-note-when-downloading-with-the-polyfilled-version.
    ///
    /// Unstable: this property might not work reliably.
    pub register_ferro_service_worker: bool,

    /// If [`register_ferro_service_worker`](Self::register_ferro_service_worker)
    /// is enabled, it is possible to redefine scope for the worker. By
    /// default the scope is the directory of the worker script, which is the
    /// root of the site (the documentation of the original says the domain
    /// root, which differs when the site is served from a subpath).
    pub ferro_service_worker_scope: Option<String>,

    /// The file dialogs use the `native-file-system-adapter` polyfill. If
    /// the native implementation is available, by default it is used. This
    /// property forces the polyfill to be always used. For more details, see
    /// https://github.com/jimmywarting/native-file-system-adapter#a-note-when-downloading-with-the-polyfilled-version.
    pub prefer_file_dialog_polyfill: bool,

    /// Whether a module built with threads renders on a render thread: the
    /// compositor and the render backend then run in a worker that owns the
    /// canvases of the views, and the thread of the page keeps the user
    /// interface. `true` by default. With `false` such a module renders on
    /// the thread of the page, as a module built without threads always
    /// does; the option has no effect there.
    ///
    /// Not in the original, where a build with threads always renders on
    /// its render worker.
    pub render_thread: bool,

    /// When the views mirror their automation tree into the page (on demand
    /// by default). [`FerroView::set_accessibility_enabled`](crate::FerroView::set_accessibility_enabled)
    /// turns it on or off for one view at any time.
    ///
    /// Not in the original.
    pub accessibility: BrowserAccessibilityMode,

    /// Whether a WebGL context is refused when the browser reports a major performance caveat
    /// (WebGL's `failIfMajorPerformanceCaveat`), typically a software WebGL implementation on a
    /// machine whose GPU the browser blocks. `true` by default, as in the original: such a WebGL
    /// mode is skipped and the next mode of [`rendering_mode`](Self::rendering_mode) is tried,
    /// down to `Software2D`. With `false` the browser's WebGL context is used whenever it offers
    /// one, so an application that needs the WebGL path (custom shaders, 3D content) keeps it on
    /// such machines.
    ///
    /// Not in the original, which always passes `true`.
    pub fail_if_major_performance_caveat: bool,

    /// Whether the text input of a text box goes through an `EditContext` of the view where the
    /// browser has one (Chromium: Chrome and Edge 121 and later), so that the input method of the
    /// system places its window and the virtual keyboard at the caret. `true` by default; with
    /// `false`, and in every other browser, the hidden input element of the view is used. A
    /// password and a client of the exact-edit connection keep their own elements either way.
    ///
    /// Not in the original (#1871).
    pub use_edit_context: bool,

    /// Whether real multi-window browser support (`Window::new()` opening separate browser popup
    /// windows via `window.open("about:blank", ...)`, with automatic cross-realm rendering across
    /// ProGPU WebGPU, Skia WebGL2/WebGL1/Software2D, Vello, and RenderWorker) is enabled.
    ///
    /// Enabled (`true`) by default. Set to `false` to restore the legacy single-view-only panic
    /// when calling `IWindowingPlatform::create_window()`.
    pub enable_browser_windows: bool,

    /// Policy when a browser popup blocker prevents `window.open()` for a secondary window.
    /// Defaults to [`BrowserWindowFallbackPolicy::InPageOverlay`], which hosts the window in a
    /// draggable in-page overlay with a one-click button to promote it into a real browser window.
    pub browser_window_fallback: crate::BrowserWindowFallbackPolicy,

    /// Optional DOM element ID (such as `"out"`) claimed by the first primary window shown under
    /// [`ClassicDesktopStyleApplicationLifetime`](ferroui_controls::application_lifetimes::ClassicDesktopStyleApplicationLifetime).
    /// Left `None` for single-view (`start_browser_app`) apps so every `Window::new()` opens as
    /// a real browser popup window without disturbing `#out`.
    pub main_window_element_id: Option<String>,
}

impl Default for BrowserPlatformOptions {
    fn default() -> Self {
        let renderer = BrowserRenderer::default();
        let rendering_mode = match renderer {
            BrowserRenderer::ProGpu => vec![BrowserRenderingMode::WebGPU],
            _ => vec![
                BrowserRenderingMode::WebGL2,
                BrowserRenderingMode::WebGL1,
                BrowserRenderingMode::Software2D,
            ],
        };
        Self {
            rendering_mode,
            renderer,
            register_ferro_service_worker: false,
            ferro_service_worker_scope: None,
            prefer_file_dialog_polyfill: false,
            render_thread: true,
            accessibility: BrowserAccessibilityMode::default(),
            fail_if_major_performance_caveat: true,
            use_edit_context: true,
            enable_browser_windows: true,
            browser_window_fallback: crate::BrowserWindowFallbackPolicy::default(),
            main_window_element_id: None,
        }
    }
}

impl BrowserPlatformOptions {
    /// Configures [`rendering_mode`](Self::rendering_mode) to prefer Skia Graphite Dawn WebGPU
    /// (`emdawnwebgpu`), falling back automatically to `WebGL2`, `WebGL1`, and `Software2D` when
    /// WebGPU is unavailable.
    pub fn with_dawn_webgpu(mut self) -> Self {
        self.renderer = BrowserRenderer::Skia;
        self.rendering_mode = BrowserRenderingMode::dawn_webgpu_fallback_chain();
        self
    }
}

/// Starts an application in a web page.
pub trait BrowserAppBuilder {
    /// Configures browser backend and creates a single view lifetime from
    /// the passed `main_div_id` parameter.
    ///
    /// `main_div_id` is the ID of the html element where the content should
    /// be rendered. The function returns once the application is set up;
    /// the page drives it from then on.
    ///
    /// Secondary [`Window`](ferroui_controls::Window) instances created while
    /// running under this lifetime open as real separate browser popup windows
    /// when [`BrowserPlatformOptions::enable_browser_windows`] is `true` (the default).
    fn start_browser_app(&self, main_div_id: &str, options: Option<BrowserPlatformOptions>);

    /// Configures the browser backend and starts the application with a
    /// [`ClassicDesktopStyleApplicationLifetime`](ferroui_controls::application_lifetimes::ClassicDesktopStyleApplicationLifetime).
    ///
    /// The application's `MainWindow` is hosted inside the DOM element `main_div_id`,
    /// while every additional `Window` (tool windows, floating dock host windows, dialogs)
    /// opens as a real separate browser popup window (enabled by default). Returns
    /// immediately once the main window is shown; the browser event loop drives the app.
    fn start_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> i32;

    /// Same as [`start_browser_app_with_classic_desktop_lifetime`](Self::start_browser_app_with_classic_desktop_lifetime)
    /// with an explicit [`ShutdownMode`](ferroui_controls::ShutdownMode).
    fn start_browser_app_with_classic_desktop_lifetime_and_shutdown_mode(
        &self,
        main_div_id: &str,
        args: &[String],
        shutdown_mode: ferroui_controls::ShutdownMode,
        options: Option<BrowserPlatformOptions>,
    ) -> i32;

    /// Configures the browser backend with a
    /// [`ClassicDesktopStyleApplicationLifetime`](ferroui_controls::application_lifetimes::ClassicDesktopStyleApplicationLifetime)
    /// without starting it yet, returning the lifetime so the caller can attach
    /// `AutoSuspendHelper`, `BrowserAppState`, or navigation handlers before calling
    /// `lifetime.start(args)`.
    fn setup_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> Rc<ferroui_controls::application_lifetimes::ClassicDesktopStyleApplicationLifetime>;

    /// Configures browser backend.
    ///
    /// This method doesn't create any views to be rendered. To do so create
    /// a [`FerroView`] object. Alternatively, you can call
    /// [`start_browser_app`](Self::start_browser_app) instead.
    fn setup_browser_app(&self, options: Option<BrowserPlatformOptions>);

    /// Selects the subsystems of the browser: its runtime platform and
    /// windowing subsystem, the enabled renderer and HarfBuzz for text
    /// shaping.
    fn use_browser(&self) -> AppBuilder;

    /// Registers the Notifications API of the page as the notification service of the
    /// application once the platform services are set up, so that `AppNotificationManager`
    /// shows the application's notifications, through the service worker that controls the page
    /// where one does (#1276, #1868; `BrowserAppNotificationManager`). Without this call
    /// `AppNotificationManager::is_supported()` is `false`.
    fn use_platform_app_notifications(&self) -> AppBuilder;

    /// Registers the Badging API of the page as the badge service of the application once the
    /// platform services are set up, so that `BadgeNotificationManager` shows the badge on the
    /// icon of the installed web application (#1276). Without this call
    /// `BadgeNotificationManager::is_supported()` is `false`.
    fn use_platform_badge_notifications(&self) -> AppBuilder;

    /// Makes the application follow the accessibility settings of the page (#1833): registers them
    /// (`IPlatformAccessibilitySettings`) once the platform services are set up, so that
    /// `contrast()` reports the contrast of the page (`forced-colors`, `prefers-contrast: more`).
    /// An application that does not call it (or [`with_text_scaling`](Self::with_text_scaling),
    /// which includes it) links none of it, and the values are the defaults.
    fn with_accessibility_settings(&self) -> AppBuilder;

    /// Makes the text of the application follow the text size and bold text settings of the
    /// platform (#1829): the accessibility settings of the page
    /// ([`with_accessibility_settings`](Self::with_accessibility_settings)), then the text scaling
    /// of the controls (`AppBuilder::with_controls_text_scaling`). A browser has no text size of
    /// its own for a page (its zoom changes the device pixel ratio), so the text scale factor
    /// stays 1. An application that does not call it links none of it.
    fn with_text_scaling(&self) -> AppBuilder;
}

/// Prepares the browser backend for an application that is set up by its host, with a lifetime of the host: what
/// [`setup_browser_app`](BrowserAppBuilder::setup_browser_app) and [`start_browser_app`](BrowserAppBuilder::start_browser_app) do first. Without
/// `options` they are those of the application, or the default ones.
///
/// `PreSetupBrowser` in the original, where it is internal: the host is a runtime of another language here.
pub fn pre_setup_browser(builder: &AppBuilder, options: Option<BrowserPlatformOptions>) -> AppBuilder {
    let options = match options {
        Some(options) => Rc::new(options),
        None => FerroLocator::current().get_service::<BrowserPlatformOptions>().unwrap_or_default(),
    };

    let renderer = options.renderer;
    let fail_if_major_performance_caveat = options.fail_if_major_performance_caveat;
    FerroLocator::current_mutable().bind_to_self(options);

    BrowserWindowingPlatform::set_global_this(dom_helper::get_global_this());
    crate::rendering::set_fail_if_major_performance_caveat(fail_if_major_performance_caveat);

    let builder = if builder.windowing_subsystem_initializer().is_none() {
        builder.use_browser()
    } else {
        builder.clone()
    };

    match renderer {
        BrowserRenderer::Skia => {
            if !BrowserRenderer::Skia.is_available() {
                panic!("The browser module was built without the `skia` feature; select BrowserRenderer::Vello or BrowserRenderer::ProGpu");
            }
            builder
        }
        BrowserRenderer::Vello => use_vello_renderer(&builder),
        BrowserRenderer::ProGpu => use_progpu_renderer(&builder),
    }
}

static PROGPU_RENDERER_HOOK: std::sync::OnceLock<fn(&AppBuilder) -> AppBuilder> = std::sync::OnceLock::new();

/// Registers the ProGPU render backend initializer (`|builder| builder.use_progpu()`) so
/// `BrowserRenderer::ProGpu` can initialize ProGPU without requiring `ferroui-browser` to hold a
/// direct Cargo dependency on `ferroui-progpu`.
pub fn register_progpu_renderer(initializer: fn(&AppBuilder) -> AppBuilder) {
    let _ = PROGPU_RENDERER_HOOK.set(initializer);
}

fn use_progpu_renderer(builder: &AppBuilder) -> AppBuilder {
    if let Some(initializer) = PROGPU_RENDERER_HOOK.get() {
        initializer(builder)
    } else {
        panic!(
            "BrowserPlatformOptions::renderer asks for the ProGPU backend, but no ProGPU initializer was registered \
             (call `ferroui_browser::register_progpu_renderer(|b| b.use_progpu())` before starting the browser app)"
        );
    }
}

#[cfg(feature = "skia")]
fn use_skia_renderer(builder: &AppBuilder) -> AppBuilder {
    builder.use_skia()
}

#[cfg(not(feature = "skia"))]
fn use_skia_renderer(_builder: &AppBuilder) -> AppBuilder {
    panic!("The browser module was built without the `skia` feature; select BrowserRenderer::Vello");
}

/// The builder with the Vello backend in the place of the render backend it
/// had: the last one chosen draws.
///
/// The modes of the backend are the hybrid mode and then the CPU mode: a
/// canvas with a WebGL2 context is drawn by the first, a 2D canvas and
/// everything that ends in memory (bitmaps, layers) by the second. Options
/// the application registered are kept.
#[cfg(feature = "vello")]
fn use_vello_renderer(builder: &AppBuilder) -> AppBuilder {
    use ferroui_vello::{VelloApplicationExtensions, VelloOptions, VelloRenderingMode};

    if FerroLocator::current().get_service::<VelloOptions>().is_none() {
        FerroLocator::current_mutable().bind_to_self(Rc::new(VelloOptions {
            rendering_modes: [Some(VelloRenderingMode::Hybrid), Some(VelloRenderingMode::Cpu), None],
            ..VelloOptions::default()
        }));
    }

    builder.use_vello()
}

/// # Panics
/// Always: the module has no Vello backend.
#[cfg(not(feature = "vello"))]
fn use_vello_renderer(_builder: &AppBuilder) -> AppBuilder {
    panic!(
        "BrowserPlatformOptions::renderer asks for the Vello backend, and the module was built without the feature \
         `vello` of ferroui-browser (scripts/build-browser.sh <application> --features vello; \
         docs/porting/vello-backend.md, section 12)"
    );
}

fn options_for_classic_desktop(main_div_id: &str, options: Option<BrowserPlatformOptions>) -> BrowserPlatformOptions {
    let mut opts = options.unwrap_or_default();
    if opts.main_window_element_id.is_none() {
        opts.main_window_element_id = Some(main_div_id.to_string());
    }
    opts
}

impl BrowserAppBuilder for AppBuilder {
    fn start_browser_app(&self, main_div_id: &str, options: Option<BrowserPlatformOptions>) {
        let builder = pre_setup_browser(self, options);

        let lifetime = BrowserSingleViewLifetime::new();
        builder.after_application_setup({
            let lifetime = lifetime.clone();
            let main_div_id = main_div_id.to_string();
            move |_| {
                lifetime.set_view(Some(FerroView::new(&main_div_id)));
            }
        });

        let lifetime: Rc<dyn IApplicationLifetime> = lifetime;
        builder.setup_with_lifetime(lifetime);
    }

    fn start_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> i32 {
        let builder = pre_setup_browser(self, Some(options_for_classic_desktop(main_div_id, options)));
        builder.start_with_classic_desktop_lifetime(args)
    }

    fn start_browser_app_with_classic_desktop_lifetime_and_shutdown_mode(
        &self,
        main_div_id: &str,
        args: &[String],
        shutdown_mode: ferroui_controls::ShutdownMode,
        options: Option<BrowserPlatformOptions>,
    ) -> i32 {
        let builder = pre_setup_browser(self, Some(options_for_classic_desktop(main_div_id, options)));
        builder.start_with_classic_desktop_lifetime_and_shutdown_mode(args, shutdown_mode)
    }

    fn setup_browser_app_with_classic_desktop_lifetime(
        &self,
        main_div_id: &str,
        args: &[String],
        options: Option<BrowserPlatformOptions>,
    ) -> Rc<ferroui_controls::application_lifetimes::ClassicDesktopStyleApplicationLifetime> {
        let builder = pre_setup_browser(self, Some(options_for_classic_desktop(main_div_id, options)));
        let lifetime = ferroui_controls::application_lifetimes::ClassicDesktopStyleApplicationLifetime::new();
        lifetime.set_args(Some(args.to_vec()));
        let lifetime_trait: Rc<dyn IApplicationLifetime> = lifetime.clone();
        builder.setup_with_lifetime(lifetime_trait);
        lifetime
    }

    fn setup_browser_app(&self, options: Option<BrowserPlatformOptions>) {
        let builder = pre_setup_browser(self, options);

        let lifetime: Rc<dyn IApplicationLifetime> = BrowserSingleViewLifetime::new();
        builder.setup_with_lifetime(lifetime);
    }

    fn use_browser(&self) -> AppBuilder {
        let builder = BrowserRuntimePlatformServices::use_browser_runtime_platform_subsystem(self)
            .use_windowing_subsystem(BrowserWindowingPlatform::register, "");
        #[cfg(feature = "harfbuzz")]
        let builder = builder.use_harfbuzz();
        match BrowserRenderer::default() {
            BrowserRenderer::Skia => use_skia_renderer(&builder),
            BrowserRenderer::Vello => use_vello_renderer(&builder),
            BrowserRenderer::ProGpu => use_progpu_renderer(&builder),
        }
    }

    fn use_platform_app_notifications(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| crate::BrowserAppNotificationManager::register())
    }

    fn use_platform_badge_notifications(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| crate::BrowserBadgeNotificationManager::register())
    }

    fn with_accessibility_settings(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| crate::browser_platform_settings::register_accessibility_settings())
    }

    fn with_text_scaling(&self) -> AppBuilder {
        self.with_accessibility_settings().with_controls_text_scaling()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modes_have_the_values_the_script_side_uses() {
        assert_eq!(1, BrowserRenderingMode::Software2D as i32);
        assert_eq!(2, BrowserRenderingMode::WebGL1 as i32);
        assert_eq!(3, BrowserRenderingMode::WebGL2 as i32);
        assert_eq!(4, BrowserRenderingMode::WebGPU as i32);
        assert_eq!(5, BrowserRenderingMode::DawnWebGPU as i32);
    }

    #[test]
    fn the_default_modes_fall_back_from_webgl2_to_software() {
        let expected = match BrowserRenderer::default() {
            BrowserRenderer::ProGpu => vec![BrowserRenderingMode::WebGPU],
            _ => vec![BrowserRenderingMode::WebGL2, BrowserRenderingMode::WebGL1, BrowserRenderingMode::Software2D],
        };
        assert_eq!(expected, BrowserPlatformOptions::default().rendering_mode);
    }

    #[test]
    fn a_webgl_context_with_a_major_performance_caveat_is_refused_unless_allowed() {
        assert!(BrowserPlatformOptions::default().fail_if_major_performance_caveat);
    }

    #[test]
    fn a_module_with_threads_renders_on_a_render_thread_unless_told_not_to() {
        assert!(BrowserPlatformOptions::default().render_thread);
    }

    #[test]
    #[cfg(feature = "skia")]
    fn skia_is_the_default_renderer_and_draws_every_mode() {
        let options = BrowserPlatformOptions::default();

        assert_eq!(BrowserRenderer::Skia, options.renderer);
        assert!(BrowserRenderer::Skia.is_available());
        assert_eq!(options.rendering_mode, BrowserRenderer::Skia.rendering_modes(&options.rendering_mode));
    }

    #[test]
    #[cfg(all(feature = "vello", not(feature = "skia")))]
    fn a_vello_only_module_defaults_to_vello() {
        assert_eq!(BrowserRenderer::Vello, BrowserPlatformOptions::default().renderer);
        assert!(BrowserRenderer::Vello.is_available());
        assert!(!BrowserRenderer::Skia.is_available());
    }

    #[test]
    #[cfg(all(feature = "progpu", not(feature = "skia"), not(feature = "vello")))]
    fn a_progpu_only_module_defaults_to_progpu() {
        let options = BrowserPlatformOptions::default();
        assert_eq!(BrowserRenderer::ProGpu, options.renderer);
        assert_eq!(vec![BrowserRenderingMode::WebGPU], options.rendering_mode);
        assert!(BrowserRenderer::ProGpu.is_available());
        assert!(!BrowserRenderer::Skia.is_available());
        assert!(!BrowserRenderer::Vello.is_available());
    }

    #[test]
    fn renderers_are_parsed_by_name_ignoring_case() {
        assert_eq!(Some(BrowserRenderer::Vello), BrowserRenderer::parse("vello"));
        assert_eq!(Some(BrowserRenderer::Skia), BrowserRenderer::parse("SKIA"));
        assert_eq!(None, BrowserRenderer::parse("Direct2D"));
        assert_eq!(None, BrowserRenderer::parse(""));
        assert_eq!(cfg!(feature = "vello"), BrowserRenderer::Vello.is_available());
    }

    #[test]
    fn the_vello_renderer_draws_no_webgl1_canvas() {
        use BrowserRenderingMode::{Software2D, WebGL1, WebGL2};

        // The default order: the hybrid mode, then the CPU mode.
        assert_eq!(vec![WebGL2, Software2D], BrowserRenderer::Vello.rendering_modes(&[WebGL2, WebGL1, Software2D]));
        assert_eq!(vec![Software2D], BrowserRenderer::Vello.rendering_modes(&[Software2D]));
        assert_eq!(vec![WebGL2], BrowserRenderer::Vello.rendering_modes(&[WebGL2]));
        // WebGL 1 alone: in memory, which is what the script side falls
        // back to for a list it cannot serve.
        assert_eq!(vec![Software2D], BrowserRenderer::Vello.rendering_modes(&[WebGL1]));
        assert!(BrowserRenderer::Vello.rendering_modes(&[]).is_empty());
    }

    #[test]
    fn modes_are_parsed_by_name_ignoring_case() {
        assert_eq!(Some(BrowserRenderingMode::WebGL2), BrowserRenderingMode::parse("WebGL2"));
        assert_eq!(Some(BrowserRenderingMode::WebGL1), BrowserRenderingMode::parse("webgl1"));
        assert_eq!(Some(BrowserRenderingMode::Software2D), BrowserRenderingMode::parse("SOFTWARE2D"));
        assert_eq!(Some(BrowserRenderingMode::WebGPU), BrowserRenderingMode::parse("WebGPU"));
        assert_eq!(Some(BrowserRenderingMode::DawnWebGPU), BrowserRenderingMode::parse("DawnWebGPU"));
        assert_eq!(Some(BrowserRenderingMode::DawnWebGPU), BrowserRenderingMode::parse("dawn-webgpu"));
        assert_eq!(None, BrowserRenderingMode::parse(""));
    }

    #[test]
    fn skia_dawn_webgpu_falls_back_through_webgl2_to_software() {
        use BrowserRenderingMode::{DawnWebGPU, Software2D, WebGL1, WebGL2, WebGPU};

        let opts = BrowserPlatformOptions::default().with_dawn_webgpu();
        assert_eq!(BrowserRenderer::Skia, opts.renderer);
        assert_eq!(vec![DawnWebGPU, WebGL2, WebGL1, Software2D], opts.rendering_mode);
        assert_eq!(
            vec![DawnWebGPU, WebGL2, Software2D],
            BrowserRenderer::Skia.rendering_modes(&[DawnWebGPU, WebGPU, WebGL2, Software2D])
        );
        // Vello skips DawnWebGPU and falls back to WebGL2 -> Software2D.
        assert_eq!(
            vec![WebGL2, Software2D],
            BrowserRenderer::Vello.rendering_modes(&[DawnWebGPU, WebGL2, WebGL1, Software2D])
        );
        // ProGPU remains pinned to its dedicated WebGPU binary bridge mode.
        assert_eq!(
            vec![WebGPU],
            BrowserRenderer::ProGpu.rendering_modes(&[DawnWebGPU, WebGL2, Software2D])
        );
    }
}
