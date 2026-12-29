//! The options of the Windows backend.

use ferroui_graphics_contracts::{IPlatformGraphics, PlatformGraphicsDeviceAdapterDescription};
use ferroui_opengl::{GlProfileType, GlVersion};
use std::rc::Rc;
use std::sync::Arc;

/// Represents the rendering mode for platform graphics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Win32RenderingMode {
    /// The toolkit is rendered into a framebuffer.
    Software = 1,
    /// Enables ANGLE EGL for Windows with GPU rendering.
    AngleEgl = 2,
    /// The toolkit would try to use native Windows OpenGL with GPU
    /// rendering.
    Wgl = 3,
    /// The toolkit would try to use native Windows Vulkan with GPU
    /// rendering.
    Vulkan = 4,
    /// A native D3D11 renderer owns its device and HWND swapchain. ANGLE is not initialized.
    Direct3D11 = 5,
    /// Dawn (WebGPU) platform graphics on Windows (D3D12 -> D3D11 -> Vulkan, #2417).
    Dawn = 6,
}

impl Win32RenderingMode {
    /// Parses a Win32 rendering mode name (case-insensitive).
    #[cfg(any(feature = "dawn", test))]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "software" | "cpu" => Some(Self::Software),
            "angle" | "angleegl" | "angle_egl" | "angle-egl" | "egl" => Some(Self::AngleEgl),
            "wgl" | "opengl" | "gl" => Some(Self::Wgl),
            "vulkan" | "vk" => Some(Self::Vulkan),
            "d3d11" | "direct3d11" | "dx11" => Some(Self::Direct3D11),
            "dawn" | "webgpu" => Some(Self::Dawn),
            _ => None,
        }
    }
}

/// Represents the DPI Awareness for the application.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Win32DpiAwareness {
    /// The application is DPI unaware.
    Unaware,
    /// The application is system DPI aware. It will query DPI once and will
    /// not adjust to new DPI changes.
    SystemDpiAware,
    /// The application is per-monitor DPI aware. It adjust its scale factor
    /// whenever DPI changes.
    #[default]
    PerMonitorDpiAware,
}

/// Represents the Win32 window composition mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Win32CompositionMode {
    /// Render to a texture inside the Windows.UI.Composition tree.
    ///
    /// Supported on Windows 10 build 17134 and above. Ignored on other
    /// versions. This is recommended option, as it allows window acrylic
    /// effects and high refresh rate rendering. Can only be applied with
    /// [`Win32RenderingMode::AngleEgl`].
    WinUIComposition = 1,
    /// Render to a texture inside the DirectComposition tree.
    ///
    /// Supported on Windows 8 and above. Ignored on other versions. Can
    /// only be applied with [`Win32RenderingMode::AngleEgl`].
    DirectComposition = 2,
    /// When [`LowLatencyDxgiSwapChain`](Self::LowLatencyDxgiSwapChain) is
    /// active, renders to a swap chain using a DXGI waitable object, which
    /// is non blocking, and gives the lowest input latency.
    ///
    /// Requires Windows 8 and above. Can only be applied with
    /// [`Win32RenderingMode::AngleEgl`].
    LowLatencyDxgiSwapChain = 3,
    /// The window renders to a redirection surface.
    ///
    /// This option is kept only for compatibility with older systems. Some
    /// features (like transparency) might not work.
    RedirectionSurface = 4,
}

/// The callback that chooses a graphics adapter: it is given the adapters
/// of the system and returns the index of the one to use.
pub type GraphicsAdapterSelectionCallback = Rc<dyn Fn(&[PlatformGraphicsDeviceAdapterDescription]) -> i32>;

/// Platform-specific options which apply to Windows.
#[derive(Clone)]
pub struct Win32PlatformOptions {
    /// Embeds popups to the window when set to true. The default value is
    /// false.
    pub overlay_popups: bool,

    /// Gets or sets Win32 rendering mode priority. The first available mode
    /// is used; the default is ANGLE EGL with a software fallback.
    pub rendering_mode: Vec<Win32RenderingMode>,

    /// Gets or sets Win32 composition mode priority. The first available
    /// mode is used.
    pub composition_mode: Vec<Win32CompositionMode>,

    /// When [`composition_mode`](Self::composition_mode) is set to
    /// [`Win32CompositionMode::WinUIComposition`], create rounded corner
    /// blur brushes. If set to `None` the brushes will be created using
    /// default settings (sharp corners).
    pub win_ui_composition_backdrop_corner_radius: Option<f32>,

    /// When [`composition_mode`](Self::composition_mode) resolves to
    /// [`Win32CompositionMode::WinUIComposition`] or
    /// [`Win32CompositionMode::DirectComposition`], render into a DXGI
    /// flip-model swap chain attached as the content of the visual of the
    /// window instead of a composition drawing surface. The desktop window
    /// manager can then use its optimized presentation modes (independent
    /// flip) for a window that fills the screen, with less latency, at the
    /// cost of two full-size buffers per window and, in the
    /// Windows.UI.Composition mode, a looser synchronization of the
    /// visual during an interactive resize. `None`, the default, lets the
    /// framework decide (currently: off).
    pub use_composition_swap_chain: Option<bool>,

    /// Render directly on the UI thread instead of using a dedicated render
    /// thread. This can be usable if your device don't have multiple cores
    /// to begin with. This setting is false by default.
    pub should_render_on_ui_thread: bool,

    /// Windows OpenGL profiles used when
    /// [`rendering_mode`](Self::rendering_mode) is set to
    /// [`Win32RenderingMode::Wgl`]. This setting is 4.0 and 3.2 by default.
    pub wgl_profiles: Vec<GlVersion>,

    /// Provides a way to use a custom-implemented graphics context such as
    /// a custom ISkiaGpu. When this property is set,
    /// [`rendering_mode`](Self::rendering_mode) is ignored and
    /// [`composition_mode`](Self::composition_mode) only accepts null or
    /// [`Win32CompositionMode::RedirectionSurface`].
    pub custom_platform_graphics: Option<Arc<dyn IPlatformGraphics>>,

    /// Gets or sets the application's DPI awareness.
    pub dpi_awareness: Win32DpiAwareness,

    /// Provides a callback to select a graphics adapter (with the DirectX
    /// and Vulkan rendering modes).
    pub graphics_adapter_selection_callback: Option<GraphicsAdapterSelectionCallback>,
}

impl Default for Win32PlatformOptions {
    fn default() -> Self {
        Self {
            overlay_popups: false,
            rendering_mode: if cfg!(feature = "native-d3d11") {
                vec![Win32RenderingMode::Direct3D11]
            } else {
                vec![Win32RenderingMode::AngleEgl, Win32RenderingMode::Software]
            },
            composition_mode: vec![
                Win32CompositionMode::WinUIComposition,
                Win32CompositionMode::DirectComposition,
                Win32CompositionMode::RedirectionSurface,
            ],
            win_ui_composition_backdrop_corner_radius: None,
            use_composition_swap_chain: None,
            should_render_on_ui_thread: false,
            wgl_profiles: vec![GlVersion::new(GlProfileType::OpenGL, 4, 0), GlVersion::new(GlProfileType::OpenGL, 3, 2)],
            custom_platform_graphics: None,
            dpi_awareness: Win32DpiAwareness::PerMonitorDpiAware,
            graphics_adapter_selection_callback: None,
        }
    }
}

impl Win32PlatformOptions {
    /// Whether the options are valid with a custom graphics context: the
    /// composition mode has to leave the redirection surface in place.
    pub(crate) fn custom_platform_graphics_is_compatible(&self) -> bool {
        self.composition_mode.contains(&Win32CompositionMode::RedirectionSurface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_those_of_the_reference() {
        let options = Win32PlatformOptions::default();
        assert!(!options.overlay_popups);
        if cfg!(feature = "native-d3d11") {
            assert_eq!(options.rendering_mode, [Win32RenderingMode::Direct3D11]);
        } else {
            assert_eq!(options.rendering_mode, [Win32RenderingMode::AngleEgl, Win32RenderingMode::Software]);
        }
        assert_eq!(
            options.composition_mode,
            [
                Win32CompositionMode::WinUIComposition,
                Win32CompositionMode::DirectComposition,
                Win32CompositionMode::RedirectionSurface
            ]
        );
        assert_eq!(options.win_ui_composition_backdrop_corner_radius, None);
        assert_eq!(options.use_composition_swap_chain, None);
        assert!(!options.should_render_on_ui_thread);
        assert_eq!(
            options.wgl_profiles,
            [GlVersion::new(GlProfileType::OpenGL, 4, 0), GlVersion::new(GlProfileType::OpenGL, 3, 2)]
        );
        assert!(options.custom_platform_graphics.is_none());
        assert_eq!(options.dpi_awareness, Win32DpiAwareness::PerMonitorDpiAware);
        assert!(options.graphics_adapter_selection_callback.is_none());
    }

    #[test]
    fn the_values_of_the_modes_are_those_of_the_reference() {
        assert_eq!(Win32RenderingMode::Software as i32, 1);
        assert_eq!(Win32RenderingMode::AngleEgl as i32, 2);
        assert_eq!(Win32RenderingMode::Wgl as i32, 3);
        assert_eq!(Win32RenderingMode::Vulkan as i32, 4);
        assert_eq!(Win32RenderingMode::Direct3D11 as i32, 5);
        assert_eq!(Win32RenderingMode::Dawn as i32, 6);
        assert_eq!(Win32RenderingMode::parse("dawn"), Some(Win32RenderingMode::Dawn));
        assert_eq!(Win32RenderingMode::parse("WebGPU"), Some(Win32RenderingMode::Dawn));
        assert_eq!(Win32RenderingMode::parse("angle-egl"), Some(Win32RenderingMode::AngleEgl));
        assert_eq!(Win32RenderingMode::parse("d3d11"), Some(Win32RenderingMode::Direct3D11));
        assert_eq!(Win32RenderingMode::parse("unknown"), None);
        assert_eq!(Win32CompositionMode::WinUIComposition as i32, 1);
        assert_eq!(Win32CompositionMode::DirectComposition as i32, 2);
        assert_eq!(Win32CompositionMode::LowLatencyDxgiSwapChain as i32, 3);
        assert_eq!(Win32CompositionMode::RedirectionSurface as i32, 4);
        assert_eq!(Win32DpiAwareness::Unaware as i32, 0);
        assert_eq!(Win32DpiAwareness::PerMonitorDpiAware as i32, 2);
    }

    #[test]
    fn a_custom_graphics_context_needs_the_redirection_surface() {
        let mut options = Win32PlatformOptions::default();
        assert!(options.custom_platform_graphics_is_compatible());
        options.composition_mode = vec![Win32CompositionMode::WinUIComposition];
        assert!(!options.custom_platform_graphics_is_compatible());
    }
}
