use crate::skia_platform::SkiaPlatform;
use ferroui_rendering_contracts::{FerroLocator, LocatorExtensions};

/// The default of [`SkiaOptions::max_gpu_resource_size_bytes`]: 48 MiB in browser builds, 128 MiB on native desktop and mobile.
#[cfg(target_os = "emscripten")]
pub const DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES: i64 = 48 * 1024 * 1024;
#[cfg(not(target_os = "emscripten"))]
pub const DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES: i64 = 128 * 1024 * 1024;

/// The default of [`SkiaOptions::frame_pipelining_bands`].
pub const DEFAULT_FRAME_PIPELINING_BANDS: usize = 2;

/// The most bands [`SkiaOptions::frame_pipelining_bands`] gives a frame.
pub const MAX_FRAME_PIPELINING_BANDS: usize = 16;

/// Environment variable overriding [`SkiaOptions::gpu_backend`] (`auto`, `graphite`, `ganesh`,
/// `dawn`).
#[cfg(feature = "dawn-interop")]
pub const ENV_SKIA_BACKEND: &str = "FERROUI_SKIA_BACKEND";

/// Preferred Skia GPU backend when more than one GPU backend (for example
/// Graphite, Ganesh, or Dawn) is compiled into the binary ([`SkiaOptions::gpu_backend`], #2404, #2416).
///
/// If the preferred backend is not compiled or cannot initialize on the active
/// device, FerroUI falls back to another compiled GPU backend (never CPU raster).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SkiaGpuBackendPreference {
    /// Let FerroUI pick the platform's default GPU backend (Graphite when
    /// compiled for the active graphics API, otherwise Ganesh).
    #[default]
    Auto,
    /// Prefer Skia Graphite when compiled and supported by the device.
    Graphite,
    /// Prefer Skia Ganesh when compiled and supported by the device.
    Ganesh,
    /// Prefer Skia Graphite over Google Dawn / WebGPU (`graphite-dawn` feature, #2416).
    Dawn,
}

impl SkiaGpuBackendPreference {
    /// Parses an environment-variable backend selector (`auto`, `graphite`, `ganesh`, `dawn`).
    #[doc(hidden)]
    #[inline(never)]
    pub fn from_env_str(value: &str) -> Option<Self> {
        const ENTRIES: &[(&str, SkiaGpuBackendPreference)] = &[
            ("auto", SkiaGpuBackendPreference::Auto),
            ("default", SkiaGpuBackendPreference::Auto),
            ("graphite", SkiaGpuBackendPreference::Graphite),
            ("ganesh", SkiaGpuBackendPreference::Ganesh),
            ("dawn", SkiaGpuBackendPreference::Dawn),
            ("webgpu", SkiaGpuBackendPreference::Dawn),
            ("graphite-dawn", SkiaGpuBackendPreference::Dawn),
        ];
        let trimmed = value.trim_ascii();
        for &(name, preference) in ENTRIES {
            if trimmed.eq_ignore_ascii_case(name) {
                return Some(preference);
            }
        }
        None
    }

    /// Resolves the effective preference given an explicit option value and
    /// optional `FERROUI_SKIA_BACKEND` / legacy `FERROUI_SKIA_VULKAN` env vars.
    pub(crate) fn resolve(
        preference: Self,
        backend_env: Option<&str>,
        legacy_vulkan_env: Option<&str>,
    ) -> Self {
        if let Some(parsed) = backend_env.and_then(Self::from_env_str) {
            return parsed;
        }
        if let Some(parsed) = legacy_vulkan_env.and_then(Self::from_env_str) {
            return parsed;
        }
        preference
    }
}

/// Whether the frame layer of a window draws a frame while the one before
/// it is presented ([`SkiaOptions::frame_pipelining`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkiaFramePipelining {
    /// Every frame is drawn by the render thread, as upstream draws it.
    Off,
    /// A layer whose frames are late pipelines them, and draws directly
    /// again once they are light. The default.
    #[default]
    Adaptive,
    /// Every frame of a frame layer is pipelined, whatever it costs: for
    /// tests and measurements.
    On,
}

/// Options for the Skia rendering subsystem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkiaOptions {
    /// The maximum number of bytes for video memory to store textures and
    /// resources.
    ///
    /// 128 MiB by default, the budget of the image textures of Vello
    /// (upstream's 28 MiB evicted the textures of images that scrolled out
    /// of view, which were uploaded again when they came back:
    /// docs/porting/gpu-rendering.md, "The image textures of Ganesh").
    /// `None` means the Skia default.
    pub max_gpu_resource_size_bytes: Option<i64>,

    /// Use a save layer to apply opacity, so that every visual is rendered to
    /// its own layer when opacity is applied.
    pub use_opacity_save_layer: bool,

    /// Whether Skia may use stencil buffers. Only an explicit `Some(true)`
    /// enables them; see [`should_avoid_stencil_buffers`](Self::should_avoid_stencil_buffers).
    pub use_stencil_buffers: Option<bool>,

    /// Whether a GPU render target makes the GPU pipelines of the effects
    /// the themes register (`effects::register_effect_prewarm`, the acrylic
    /// of the WinUI theme) after the first frame of a window, by drawing them
    /// once offscreen, rather than when a frame first draws them (#437). On
    /// Graphite the pipelines are compiled on a thread of their own, from a
    /// recorder of their own; on Ganesh by the render thread, between two
    /// frames. `true` by default (docs/porting/gpu-rendering.md, "Pipelines
    /// made ahead of their first draw").
    pub prewarm_effect_pipelines: bool,

    /// Whether the frame layer of a window may draw a frame while the one
    /// before it is presented (Graphite on Metal; no other GPU backend has
    /// such a layer, and the option does nothing there).
    ///
    /// A frame with many draws costs the render thread more than a refresh
    /// interval, and the frame rate halves. A layer whose frames are late
    /// hands them, recorded as pictures, to threads that each draw a band
    /// of the layer with a Graphite recorder of their own
    /// ([`frame_pipelining_bands`](Self::frame_pipelining_bands)); the render thread
    /// presents the layer as the frame before left it and is free for the
    /// next frame. Such a frame reaches the screen one frame later than it
    /// was drawn. A layer whose frames are light, or need what only the
    /// render thread draws (image filters, leases of the Skia API, frames of
    /// GPU producers), draws them directly, as upstream does.
    /// [`Adaptive`](SkiaFramePipelining::Adaptive) by default
    /// (docs/porting/desktop-performance.md, section 9.33).
    pub frame_pipelining: SkiaFramePipelining,

    /// How many horizontal bands a pipelined frame is divided into
    /// ([`frame_pipelining`](Self::frame_pipelining)), each drawn by a
    /// thread of its own with a Graphite recorder of its own.
    ///
    /// [`DEFAULT_FRAME_PIPELINING_BANDS`] (two) by default; a value outside
    /// `1..=`[`MAX_FRAME_PIPELINING_BANDS`] is brought into that range. One
    /// band draws the whole frame on one thread beside the render thread.
    /// More bands spread the recording of a frame over more cores; each
    /// band has a glyph atlas of its own and draws what crosses its
    /// boundaries once more, and a band is at least 64 pixels high, so a
    /// low layer has fewer. The threads are made by the first layer of a
    /// GPU context that pipelines a frame, as many as that layer has bands
    /// (docs/porting/desktop-performance.md, section 9.33).
    ///
    /// A layer with the default number follows what its frames cost: when its slowest band
    /// works for most of the time between two frames it takes a band more, up to the
    /// performance cores of the machine less the UI thread and the render thread, and gives
    /// it back when the frames are light again. A number set here is kept as it is.
    pub frame_pipelining_bands: usize,

    /// Preferred Skia GPU backend when multiple GPU backends (Graphite,
    /// Ganesh, Dawn) are compiled into the binary (#2404, #2416).
    ///
    /// [`Auto`](SkiaGpuBackendPreference::Auto) by default; overridden at
    /// runtime by `FERROUI_SKIA_BACKEND` (`auto`, `graphite`, `ganesh`, `dawn`) or the
    /// backwards-compatible `FERROUI_SKIA_VULKAN` environment variable.
    pub gpu_backend: SkiaGpuBackendPreference,
}

impl Default for SkiaOptions {
    fn default() -> Self {
        Self {
            max_gpu_resource_size_bytes: Some(DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES),
            use_opacity_save_layer: false,
            use_stencil_buffers: None,
            prewarm_effect_pipelines: true,
            frame_pipelining: SkiaFramePipelining::Adaptive,
            frame_pipelining_bands: DEFAULT_FRAME_PIPELINING_BANDS,
            gpu_backend: SkiaGpuBackendPreference::Auto,
        }
    }
}

impl SkiaOptions {
    /// Creates the default options.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the configured GPU backend preference.
    pub fn gpu_backend(&self) -> SkiaGpuBackendPreference {
        self.gpu_backend
    }

    /// Returns a copy of these options with [`gpu_backend`](Self::gpu_backend) set.
    pub fn with_gpu_backend(mut self, gpu_backend: SkiaGpuBackendPreference) -> Self {
        self.gpu_backend = gpu_backend;
        self
    }

    /// Returns the effective GPU backend preference after applying
    /// `FERROUI_SKIA_BACKEND` (or the legacy `FERROUI_SKIA_VULKAN`) override.
    pub fn effective_gpu_backend(&self) -> SkiaGpuBackendPreference {
        let backend_env = std::env::var("FERROUI_SKIA_BACKEND").ok();
        let vulkan_env = std::env::var("FERROUI_SKIA_VULKAN").ok();
        SkiaGpuBackendPreference::resolve(
            self.gpu_backend,
            backend_env.as_deref(),
            vulkan_env.as_deref(),
        )
    }

    /// The options in force on this thread: the ones registered with its
    /// services, else the ones the backend was initialized with (the render
    /// thread has no services), else the defaults.
    pub(crate) fn current() -> Self {
        FerroLocator::current()
            .get_service::<SkiaOptions>()
            .map(|options| *options)
            .or_else(SkiaPlatform::options)
            .unwrap_or_default()
    }

    /// The number of bands of a pipelined frame the options ask for:
    /// [`frame_pipelining_bands`](Self::frame_pipelining_bands) within
    /// `1..=`[`MAX_FRAME_PIPELINING_BANDS`].
    pub fn effective_frame_pipelining_bands(&self) -> usize {
        self.frame_pipelining_bands.clamp(1, MAX_FRAME_PIPELINING_BANDS)
    }

    /// Stencil buffers let Skia choose multisample-based path rendering,
    /// which quantizes edge coverage and visibly degrades vector geometry
    /// anti-aliasing on GPU backends. They are a performance opt-in, so
    /// anything other than an explicit `true` avoids them.
    pub fn should_avoid_stencil_buffers(use_stencil_buffers: Option<bool>) -> bool {
        use_stencil_buffers != Some(true)
    }

    /// Resolves the effective GPU backend preference, letting `env_override` (typically
    /// `FERROUI_SKIA_BACKEND`) take precedence over [`gpu_backend`](Self::gpu_backend).
    #[cfg(feature = "dawn-interop")]
    pub fn resolve_gpu_backend(&self, env_override: Option<&str>) -> SkiaGpuBackendPreference {
        SkiaGpuBackendPreference::resolve(self.gpu_backend, env_override, None)
    }

    /// Whether the effective options explicitly ask for Skia Graphite on Dawn / WebGPU.
    #[cfg(feature = "dawn-interop")]
    pub fn selects_dawn_backend(&self) -> bool {
        self.effective_gpu_backend() == SkiaGpuBackendPreference::Dawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_backend_preference_defaults_to_auto_and_builder_sets_it() {
        let defaults = SkiaOptions::new();
        assert_eq!(defaults.gpu_backend(), SkiaGpuBackendPreference::Auto);
        let ganesh = defaults.with_gpu_backend(SkiaGpuBackendPreference::Ganesh);
        assert_eq!(ganesh.gpu_backend(), SkiaGpuBackendPreference::Ganesh);
        let graphite = defaults.with_gpu_backend(SkiaGpuBackendPreference::Graphite);
        assert_eq!(graphite.gpu_backend(), SkiaGpuBackendPreference::Graphite);
    }

    #[test]
    fn env_resolution_prefers_ferroui_skia_backend_then_legacy_vulkan_then_option() {
        assert_eq!(
            SkiaGpuBackendPreference::resolve(SkiaGpuBackendPreference::Ganesh, None, None),
            SkiaGpuBackendPreference::Ganesh
        );
        assert_eq!(
            SkiaGpuBackendPreference::resolve(SkiaGpuBackendPreference::Graphite, None, Some(" ganesh ")),
            SkiaGpuBackendPreference::Ganesh
        );
        assert_eq!(
            SkiaGpuBackendPreference::resolve(
                SkiaGpuBackendPreference::Ganesh,
                Some("Graphite"),
                Some("ganesh"),
            ),
            SkiaGpuBackendPreference::Graphite
        );
        assert_eq!(
            SkiaGpuBackendPreference::resolve(SkiaGpuBackendPreference::Graphite, Some("auto"), Some("ganesh")),
            SkiaGpuBackendPreference::Auto
        );
        // Unknown env values fall through cleanly.
        assert_eq!(
            SkiaGpuBackendPreference::resolve(SkiaGpuBackendPreference::Ganesh, Some("unknown"), Some("")),
            SkiaGpuBackendPreference::Ganesh
        );
    }
}
