//! Standalone configuration options and rendering mode enums for `ferroui-browser`.

/// How a browser view is rendered.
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

    /// Canonical fallback order when opting into Skia Graphite Dawn WebGPU in the browser.
    pub fn dawn_webgpu_fallback_chain() -> Vec<BrowserRenderingMode> {
        vec![
            BrowserRenderingMode::DawnWebGPU,
            BrowserRenderingMode::WebGL2,
            BrowserRenderingMode::WebGL1,
            BrowserRenderingMode::Software2D,
        ]
    }
}

/// The render backend a browser module draws with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BrowserRenderer {
    /// The Skia backend.
    #[default]
    Skia,
    /// The Vello backend.
    Vello,
    /// The ProGPU WebGPU backend (JS-WebGPU binary bridge).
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

/// When the views of a page mirror their accessibility tree into the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrowserAccessibilityMode {
    /// Built when asked for via a visually hidden "Enable accessibility" button.
    #[default]
    OnDemand,
    /// Built when the view is made and kept up to date.
    Enabled,
    /// Never built, and no enable button.
    Disabled,
}

/// Options of the standalone browser backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserPlatformOptions {
    /// The rendering modes with fallbacks. The first element has the highest priority.
    pub rendering_mode: Vec<BrowserRenderingMode>,

    /// The render backend hint used to filter compatible rendering modes.
    pub renderer: BrowserRenderer,

    /// Defines if the service worker used by FerroUI should be registered.
    pub register_ferro_service_worker: bool,

    /// Optional service worker scope override.
    pub ferro_service_worker_scope: Option<String>,

    /// Forces the `native-file-system-adapter` polyfill for file dialogs.
    pub prefer_file_dialog_polyfill: bool,

    /// Whether a module built with threads renders on a dedicated render worker thread.
    pub render_thread: bool,

    /// When views mirror their accessibility tree into the DOM.
    pub accessibility: BrowserAccessibilityMode,

    /// Whether WebGL contexts reporting `failIfMajorPerformanceCaveat` are skipped.
    pub fail_if_major_performance_caveat: bool,

    /// Whether text input uses Chromium's `EditContext` when available.
    pub use_edit_context: bool,

    /// Whether multi-window browser support (`window.open`) is enabled.
    pub enable_browser_windows: bool,

    /// Policy when a browser popup blocker prevents `window.open()`.
    pub browser_window_fallback: crate::BrowserWindowFallbackPolicy,

    /// Optional DOM element ID claimed by the primary window.
    pub main_window_element_id: Option<String>,
}

impl Default for BrowserPlatformOptions {
    fn default() -> Self {
        Self {
            rendering_mode: vec![
                BrowserRenderingMode::WebGL2,
                BrowserRenderingMode::WebGL1,
                BrowserRenderingMode::Software2D,
            ],
            renderer: BrowserRenderer::default(),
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
    /// (`emdawnwebgpu`), falling back automatically to `WebGL2`, `WebGL1`, and `Software2D`.
    pub fn with_dawn_webgpu(mut self) -> Self {
        self.renderer = BrowserRenderer::Skia;
        self.rendering_mode = BrowserRenderingMode::dawn_webgpu_fallback_chain();
        self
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
        assert_eq!(
            vec![BrowserRenderingMode::WebGL2, BrowserRenderingMode::WebGL1, BrowserRenderingMode::Software2D],
            BrowserPlatformOptions::default().rendering_mode
        );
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
    fn renderers_are_parsed_by_name_ignoring_case() {
        assert_eq!(Some(BrowserRenderer::Vello), BrowserRenderer::parse("vello"));
        assert_eq!(Some(BrowserRenderer::Skia), BrowserRenderer::parse("SKIA"));
        assert_eq!(Some(BrowserRenderer::ProGpu), BrowserRenderer::parse("progpu"));
        assert_eq!(None, BrowserRenderer::parse("Direct2D"));
        assert_eq!(None, BrowserRenderer::parse(""));
    }

    #[test]
    fn the_vello_renderer_draws_no_webgl1_canvas() {
        use BrowserRenderingMode::{Software2D, WebGL1, WebGL2};
        assert_eq!(vec![WebGL2, Software2D], BrowserRenderer::Vello.rendering_modes(&[WebGL2, WebGL1, Software2D]));
        assert_eq!(vec![Software2D], BrowserRenderer::Vello.rendering_modes(&[Software2D]));
        assert_eq!(vec![WebGL2], BrowserRenderer::Vello.rendering_modes(&[WebGL2]));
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
        assert_eq!(
            vec![WebGL2, Software2D],
            BrowserRenderer::Vello.rendering_modes(&[DawnWebGPU, WebGL2, WebGL1, Software2D])
        );
        assert_eq!(
            vec![WebGPU],
            BrowserRenderer::ProGpu.rendering_modes(&[DawnWebGPU, WebGL2, Software2D])
        );
    }
}
