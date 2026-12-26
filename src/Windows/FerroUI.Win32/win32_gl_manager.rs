//! Chooses the platform graphics: the first rendering mode of the options
//! that can be initialized, and with ANGLE the first composition mode.

use crate::angle_options::AngleOptions;
use crate::open_gl::angle::{AnglePlatformGraphics, AngleWin32PlatformGraphicsFactory, D3D11AngleWin32PlatformGraphics};
use crate::open_gl::WglPlatformOpenGlInterface;
use crate::win32_platform_options::{Win32CompositionMode, Win32PlatformOptions, Win32RenderingMode};
use ferroui_graphics_contracts::platform::IPlatformGraphics;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_opengl::IPlatformGraphicsOpenGlContextFactory;
use ferroui_vulkan::VulkanPlatformGraphics;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// What the platform graphics the manager registered are. The reference
/// tests the type of the registered object where it needs to know (a window
/// creates the surface that fits it); the contract of the port does not
/// give the type back, so the manager remembers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Win32PlatformGraphicsKind {
    NativeDirect3D11,
    /// ANGLE on Direct3D 11: a window is rendered through an EGL window
    /// surface.
    AngleD3D11,
    /// The OpenGL of the system: a window is rendered through its device
    /// context, with a context of WGL.
    Wgl,
    /// Vulkan: a window is rendered through a swap chain on a surface of
    /// its handle, and has no surface of the platform graphics.
    Vulkan,
    /// Dawn (WebGPU): D3D12 -> D3D11 -> Vulkan via `ferroui-dawn` (#2417).
    Dawn,
}

/// The platform graphics the loop over the rendering modes chose.
pub(crate) enum Win32PlatformGraphics {
    Angle(D3D11AngleWin32PlatformGraphics),
    Wgl(WglPlatformOpenGlInterface),
    Vulkan(Arc<VulkanPlatformGraphics>),
    #[cfg(feature = "dawn")]
    Dawn(Arc<crate::dawn::Win32DawnPlatformGraphics>),
}

impl std::fmt::Debug for Win32PlatformGraphics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Angle(angle) => f.debug_tuple("Angle").field(angle).finish(),
            Self::Wgl(wgl) => f.debug_tuple("Wgl").field(wgl).finish(),
            Self::Vulkan(_) => f.write_str("Vulkan"),
            #[cfg(feature = "dawn")]
            Self::Dawn(_) => f.write_str("Dawn"),
        }
    }
}

ferroui_platform_core::ferro_thread_local! {
    static KIND: Cell<Option<Win32PlatformGraphicsKind>> = const { Cell::new(None) };
}

pub(crate) struct Win32GlManager;

impl Win32GlManager {
    /// The platform graphics of the first rendering mode that initializes,
    /// registered with the services; `None` for the software mode.
    ///
    /// # Panics
    /// Panics, as the reference throws, when the list of rendering modes is
    /// empty or none of its modes could be applied, and likewise for the
    /// composition modes once ANGLE is chosen.
    pub fn initialize(opts: &Win32PlatformOptions) -> Option<Arc<dyn IPlatformGraphics>> {
        // Render backends that manage their own GPU device over the native HWND (such as ProGPU)
        // support none of the platform's OpenGL/Vulkan/Dawn graphics providers; skipping them
        // avoids attaching an unused WinUI/DirectComposition visual tree to the HWND.
        // Each rendering mode is gated on its own capability so pure Graphite-Vulkan or Dawn
        // builds initialize without OpenGL (#2403, #2417).
        let supports_open_gl = ferroui_rendering_contracts::platform::render_interface_supports_open_gl();
        let supports_vulkan = ferroui_rendering_contracts::platform::render_interface_supports_vulkan();
        let supports_dawn = ferroui_rendering_contracts::platform::render_interface_supports_dawn();
        if !supports_open_gl
            && !supports_vulkan
            && !supports_dawn
            && !opts.rendering_mode.contains(&Win32RenderingMode::Direct3D11)
        {
            KIND.with(|kind| kind.set(None));
            return None;
        }
        let locator = FerroLocator::current();
        let angle_options = locator.get_service::<AngleOptions>().map_or_else(AngleOptions::default, |options| (*options).clone());
        let selection_callback = opts.graphics_adapter_selection_callback.clone();

        let gl = Self::initialize_core(
            opts,
            &mut || {
                if !supports_open_gl {
                    return None;
                }
                AngleWin32PlatformGraphicsFactory::try_create(Some(&angle_options), selection_callback.clone())
            },
            &mut || {
                if !supports_open_gl {
                    return None;
                }
                Self::try_create_wgl()
            },
            &mut || {
                if !supports_vulkan {
                    return None;
                }
                Self::try_create_vulkan()
            },
            &mut || {
                if !supports_dawn {
                    return None;
                }
                Self::try_create_dawn(opts)
            },
            &mut Self::try_create_and_register_composition,
        )?;

        match gl {
            Win32PlatformGraphics::Angle(gl) => {
                KIND.with(|kind| kind.set(Some(Win32PlatformGraphicsKind::AngleD3D11)));
                let open_gl_factory: Rc<dyn IPlatformGraphicsOpenGlContextFactory> = Rc::new(gl.clone());
                let gl: Arc<dyn IPlatformGraphics> = Arc::new(gl);
                FerroLocator::current_mutable()
                    .bind::<Arc<dyn IPlatformGraphics>>()
                    .to_constant(Rc::new(gl.clone()))
                    .bind::<dyn IPlatformGraphicsOpenGlContextFactory>()
                    .to_constant(open_gl_factory);
                Some(gl)
            }
            // As in the reference, the graphics of WGL are no factory of
            // OpenGL contexts for the application.
            #[cfg(windows)]
            Win32PlatformGraphics::Wgl(gl) => {
                KIND.with(|kind| kind.set(Some(Win32PlatformGraphicsKind::Wgl)));
                let gl: Arc<dyn IPlatformGraphics> = Arc::new(gl);
                FerroLocator::current_mutable().bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(gl.clone()));
                Some(gl)
            }
            #[cfg(not(windows))]
            Win32PlatformGraphics::Wgl(_) => None,
            // Neither are the graphics of Vulkan.
            Win32PlatformGraphics::Vulkan(vulkan) => {
                KIND.with(|kind| kind.set(Some(Win32PlatformGraphicsKind::Vulkan)));
                let gl: Arc<dyn IPlatformGraphics> = vulkan;
                FerroLocator::current_mutable().bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(gl.clone()));
                Some(gl)
            }
            #[cfg(feature = "dawn")]
            Win32PlatformGraphics::Dawn(dawn) => {
                KIND.with(|kind| kind.set(Some(Win32PlatformGraphicsKind::Dawn)));
                let gl: Arc<dyn IPlatformGraphics> = dawn;
                FerroLocator::current_mutable().bind::<Arc<dyn IPlatformGraphics>>().to_constant(Rc::new(gl.clone()));
                Some(gl)
            }
        }
    }

    /// The platform graphics of WGL, when the system creates a context of
    /// one of the profiles of the options.
    #[cfg(windows)]
    fn try_create_wgl() -> Option<WglPlatformOpenGlInterface> {
        WglPlatformOpenGlInterface::try_create()
    }

    #[cfg(not(windows))]
    fn try_create_wgl() -> Option<WglPlatformOpenGlInterface> {
        None
    }

    /// The platform graphics of Vulkan (`VulkanSupport`), with the options
    /// an application registered.
    #[cfg(all(windows, feature = "vulkan"))]
    fn try_create_vulkan() -> Option<Arc<VulkanPlatformGraphics>> {
        use crate::vulkan::VulkanSupport;
        use ferroui_vulkan::VulkanOptions;

        let vulkan_options = FerroLocator::current().get_service::<VulkanOptions>().map(|options| (*options).clone());
        VulkanSupport::try_initialize(vulkan_options)
    }

    /// Without the feature `vulkan` the Skia backend has no Vulkan GPU to
    /// draw on the graphics of Vulkan with (the published Skia binaries for
    /// Windows have no Vulkan beside OpenGL), so the mode is passed over,
    /// and says why.
    #[cfg(all(windows, not(feature = "vulkan")))]
    fn try_create_vulkan() -> Option<Arc<VulkanPlatformGraphics>> {
        use ferroui_platform_core::logging::{LogEventLevel, Logger};

        if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Vulkan") {
            logger.log(
                None,
                "The Vulkan rendering mode needs the feature `vulkan` of ferroui-win32 (Skia with Vulkan); the mode is passed over",
            );
        }
        None
    }

    #[cfg(not(windows))]
    fn try_create_vulkan() -> Option<Arc<VulkanPlatformGraphics>> {
        None
    }

    #[cfg(feature = "dawn")]
    fn try_create_dawn(opts: &Win32PlatformOptions) -> Option<Arc<crate::dawn::Win32DawnPlatformGraphics>> {
        if !ferroui_rendering_contracts::platform::render_interface_supports_dawn() {
            return None;
        }
        crate::dawn::Win32DawnSupport::try_initialize(opts, None, None)
    }

    #[cfg(not(feature = "dawn"))]
    fn try_create_dawn(_opts: &Win32PlatformOptions) -> Option<()> {
        use ferroui_platform_core::logging::{LogEventLevel, Logger};

        if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Dawn") {
            logger.log(
                None,
                "The Dawn rendering mode needs the feature `dawn` of ferroui-win32; the mode is passed over",
            );
        }
        None
    }

    /// What the registered platform graphics are; `None` without platform
    /// graphics of this backend (the software mode, custom graphics).
    pub fn platform_graphics_kind() -> Option<Win32PlatformGraphicsKind> {
        KIND.with(Cell::get)
    }

    /// Registers a composition mode that presents through a surface of its
    /// own, when the system supports it and it initializes.
    ///
    #[cfg(windows)]
    fn try_create_and_register_composition(composition_mode: Win32CompositionMode) -> bool {
        use crate::d_composition::DirectCompositionConnection;
        use crate::direct_x::DxgiConnection;
        use crate::win32_platform::Win32Platform;
        use crate::win_rt::composition::WinUiCompositorConnection;

        match composition_mode {
            Win32CompositionMode::WinUIComposition => {
                WinUiCompositorConnection::is_supported() && WinUiCompositorConnection::try_create_and_register()
            }
            Win32CompositionMode::DirectComposition => {
                DirectCompositionConnection::is_supported(Win32Platform::windows_version())
                    && DirectCompositionConnection::try_create_and_register()
            }
            Win32CompositionMode::LowLatencyDxgiSwapChain => DxgiConnection::try_create_and_register(),
            Win32CompositionMode::RedirectionSurface => false,
        }
    }

    #[cfg(not(windows))]
    fn try_create_and_register_composition(_composition_mode: Win32CompositionMode) -> bool {
        false
    }

    /// The loop over the rendering modes. `try_create_angle` creates the
    /// platform graphics of ANGLE; `try_register_composition` registers a
    /// composition mode other than the redirection surface.
    ///
    /// `try_create_wgl` creates the platform graphics of the OpenGL of the
    /// system, `try_create_vulkan` those of Vulkan.
    #[cfg(feature = "dawn")]
    pub(crate) fn initialize_core(
        opts: &Win32PlatformOptions,
        try_create_angle: &mut dyn FnMut() -> Option<AnglePlatformGraphics>,
        try_create_wgl: &mut dyn FnMut() -> Option<WglPlatformOpenGlInterface>,
        try_create_vulkan: &mut dyn FnMut() -> Option<Arc<VulkanPlatformGraphics>>,
        try_create_dawn: &mut dyn FnMut() -> Option<Arc<crate::dawn::Win32DawnPlatformGraphics>>,
        try_register_composition: &mut dyn FnMut(Win32CompositionMode) -> bool,
    ) -> Option<Win32PlatformGraphics> {
        KIND.with(|kind| kind.set(None));
        if opts.rendering_mode.is_empty() {
            panic!("Win32PlatformOptions.rendering_mode must not be empty or null");
        }

        for rendering_mode in &opts.rendering_mode {
            match rendering_mode {
                Win32RenderingMode::Software => return None,
                // The renderer consumes the existing HWND surface directly and creates
                // a hardware device. No EGL/OpenGL provider is registered for this mode.
                Win32RenderingMode::Direct3D11 => {
                    KIND.with(|kind| kind.set(Some(Win32PlatformGraphicsKind::NativeDirect3D11)));
                    return None;
                }
                Win32RenderingMode::AngleEgl => match try_create_angle() {
                    Some(AnglePlatformGraphics::D3D11(egl)) => {
                        Self::try_register_composition(opts, try_register_composition);
                        return Some(Win32PlatformGraphics::Angle(egl));
                    }
                    // As in the reference, the graphics of Direct3D 9 are
                    // not taken; they are released here, where the
                    // reference leaves them to the collector.
                    Some(AnglePlatformGraphics::D3D9(d3d9)) => d3d9.dispose(),
                    None => {}
                },
                Win32RenderingMode::Wgl => {
                    if let Some(wgl) = try_create_wgl() {
                        return Some(Win32PlatformGraphics::Wgl(wgl));
                    }
                }
                Win32RenderingMode::Vulkan => {
                    if let Some(vulkan) = try_create_vulkan() {
                        return Some(Win32PlatformGraphics::Vulkan(vulkan));
                    }
                }
                Win32RenderingMode::Dawn => {
                    if let Some(dawn) = try_create_dawn() {
                        return Some(Win32PlatformGraphics::Dawn(dawn));
                    }
                }
            }
        }

        panic!(
            "Win32PlatformOptions.rendering_mode has a value of \"{}\", but no options were applied.",
            opts.rendering_mode.iter().map(|mode| format!("{mode:?}")).collect::<Vec<_>>().join(", ")
        );
    }

    #[cfg(not(feature = "dawn"))]
    pub(crate) fn initialize_core(
        opts: &Win32PlatformOptions,
        try_create_angle: &mut dyn FnMut() -> Option<AnglePlatformGraphics>,
        try_create_wgl: &mut dyn FnMut() -> Option<WglPlatformOpenGlInterface>,
        try_create_vulkan: &mut dyn FnMut() -> Option<Arc<VulkanPlatformGraphics>>,
        try_create_dawn: &mut dyn FnMut() -> Option<()>,
        try_register_composition: &mut dyn FnMut(Win32CompositionMode) -> bool,
    ) -> Option<Win32PlatformGraphics> {
        KIND.with(|kind| kind.set(None));
        if opts.rendering_mode.is_empty() {
            panic!("Win32PlatformOptions.rendering_mode must not be empty or null");
        }

        for rendering_mode in &opts.rendering_mode {
            match rendering_mode {
                Win32RenderingMode::Software => return None,
                Win32RenderingMode::Direct3D11 => {
                    KIND.with(|kind| kind.set(Some(Win32PlatformGraphicsKind::NativeDirect3D11)));
                    return None;
                }
                Win32RenderingMode::AngleEgl => match try_create_angle() {
                    Some(AnglePlatformGraphics::D3D11(egl)) => {
                        Self::try_register_composition(opts, try_register_composition);
                        return Some(Win32PlatformGraphics::Angle(egl));
                    }
                    Some(AnglePlatformGraphics::D3D9(d3d9)) => d3d9.dispose(),
                    None => {}
                },
                Win32RenderingMode::Wgl => {
                    if let Some(wgl) = try_create_wgl() {
                        return Some(Win32PlatformGraphics::Wgl(wgl));
                    }
                }
                Win32RenderingMode::Vulkan => {
                    if let Some(vulkan) = try_create_vulkan() {
                        return Some(Win32PlatformGraphics::Vulkan(vulkan));
                    }
                }
                Win32RenderingMode::Dawn => {
                    let _ = try_create_dawn();
                }
            }
        }

        panic!(
            "Win32PlatformOptions.rendering_mode has a value of \"{}\", but no options were applied.",
            opts.rendering_mode.iter().map(|mode| format!("{mode:?}")).collect::<Vec<_>>().join(", ")
        );
    }

    /// The loop over the composition modes: the redirection surface needs
    /// nothing; any other mode has to register itself.
    fn try_register_composition(
        opts: &Win32PlatformOptions,
        try_register_composition: &mut dyn FnMut(Win32CompositionMode) -> bool,
    ) {
        if opts.composition_mode.is_empty() {
            panic!("Win32PlatformOptions.composition_mode must not be empty or null");
        }

        for composition_mode in &opts.composition_mode {
            if *composition_mode == Win32CompositionMode::RedirectionSurface {
                return;
            }

            if try_register_composition(*composition_mode) {
                return;
            }
        }

        panic!(
            "Win32PlatformOptions.composition_mode has a value of \"{}\", but no options were applied.",
            opts.composition_mode.iter().map(|mode| format!("{mode:?}")).collect::<Vec<_>>().join(", ")
        );
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream: the reference has no tests of the manager.
    use super::*;
    use ferroui_opengl::{GlProfileType, GlVersion};

    fn options(rendering_mode: Vec<Win32RenderingMode>) -> Win32PlatformOptions {
        Win32PlatformOptions { rendering_mode, ..Default::default() }
    }

    /// The loop on a system whose OpenGL creates no context.
    fn angle_only(
        opts: &Win32PlatformOptions,
        try_create_angle: &mut dyn FnMut() -> Option<AnglePlatformGraphics>,
        try_register_composition: &mut dyn FnMut(Win32CompositionMode) -> bool,
    ) -> Option<D3D11AngleWin32PlatformGraphics> {
        match Win32GlManager::initialize_core(
            opts,
            try_create_angle,
            &mut || None,
            &mut || None,
            &mut || None,
            try_register_composition,
        ) {
            Some(Win32PlatformGraphics::Angle(gl)) => Some(gl),
            Some(Win32PlatformGraphics::Wgl(_)) => panic!("no graphics of WGL were offered"),
            Some(Win32PlatformGraphics::Vulkan(_)) => panic!("no graphics of Vulkan were offered"),
            #[cfg(feature = "dawn")]
            Some(Win32PlatformGraphics::Dawn(_)) => panic!("no graphics of Dawn were offered"),
            None => None,
        }
    }

    fn wgl() -> Option<WglPlatformOpenGlInterface> {
        Some(WglPlatformOpenGlInterface::new(GlVersion::new(GlProfileType::OpenGL, 4, 0)))
    }

    fn d3d11() -> Option<AnglePlatformGraphics> {
        Some(AnglePlatformGraphics::D3D11(D3D11AngleWin32PlatformGraphics::new(None, Some(7))))
    }

    #[test]
    fn the_default_order_takes_angle_when_it_initializes() {
        let mut asked = 0;
        let mut composition = Vec::new();
        let gl = angle_only(
            &Win32PlatformOptions::default(),
            &mut || {
                asked += 1;
                d3d11()
            },
            &mut |mode| {
                composition.push(mode);
                false
            },
        );

        assert_eq!(Some(7), gl.expect("the graphics of ANGLE").adapter_luid());
        assert_eq!(1, asked);
        // The default order, up to the redirection surface, which needs
        // nothing registered.
        assert_eq!(vec![Win32CompositionMode::WinUIComposition, Win32CompositionMode::DirectComposition], composition);
    }

    #[test]
    fn the_default_order_falls_back_to_software_when_angle_does_not_initialize() {
        let mut asked = 0;
        let gl = angle_only(
            &Win32PlatformOptions::default(),
            &mut || {
                asked += 1;
                None
            },
            &mut |_| panic!("no composition without ANGLE"),
        );

        assert!(gl.is_none());
        assert_eq!(1, asked);
    }

    #[test]
    fn software_first_never_asks_for_angle() {
        let mut asked = 0;
        let gl = angle_only(
            &options(vec![Win32RenderingMode::Software, Win32RenderingMode::AngleEgl]),
            &mut || {
                asked += 1;
                d3d11()
            },
            &mut |_| false,
        );

        assert!(gl.is_none());
        assert_eq!(0, asked);
    }

    #[test]
    #[should_panic(expected = "has a value of \"AngleEgl, Wgl, Vulkan\", but no options were applied.")]
    fn a_list_in_which_nothing_initializes_is_an_error() {
        angle_only(
            &options(vec![Win32RenderingMode::AngleEgl, Win32RenderingMode::Wgl, Win32RenderingMode::Vulkan]),
            &mut || None,
            &mut |_| false,
        );
    }

    #[test]
    #[should_panic(expected = "rendering_mode must not be empty or null")]
    fn an_empty_list_is_an_error() {
        angle_only(&options(Vec::new()), &mut || None, &mut |_| false);
    }

    #[test]
    #[should_panic(expected = "composition_mode has a value of \"WinUIComposition, DirectComposition\", but no options were applied.")]
    fn angle_without_a_composition_mode_that_applies_is_an_error() {
        let opts = Win32PlatformOptions {
            composition_mode: vec![Win32CompositionMode::WinUIComposition, Win32CompositionMode::DirectComposition],
            ..Default::default()
        };

        angle_only(&opts, &mut d3d11, &mut |_| false);
    }

    #[test]
    fn the_first_composition_mode_that_registers_ends_the_list() {
        let opts = Win32PlatformOptions {
            composition_mode: vec![
                Win32CompositionMode::LowLatencyDxgiSwapChain,
                Win32CompositionMode::DirectComposition,
                Win32CompositionMode::WinUIComposition,
            ],
            ..Default::default()
        };
        let mut asked = Vec::new();

        let gl = angle_only(&opts, &mut d3d11, &mut |mode| {
            asked.push(mode);
            mode == Win32CompositionMode::DirectComposition
        });

        assert!(gl.is_some());
        assert_eq!(vec![Win32CompositionMode::LowLatencyDxgiSwapChain, Win32CompositionMode::DirectComposition], asked);
    }

    #[test]
    fn the_redirection_surface_ends_the_list_without_registering() {
        let opts = Win32PlatformOptions {
            composition_mode: vec![Win32CompositionMode::RedirectionSurface, Win32CompositionMode::DirectComposition],
            ..Default::default()
        };

        let gl = angle_only(&opts, &mut d3d11, &mut |_| panic!("nothing is registered"));

        assert!(gl.is_some());
    }

    #[test]
    #[should_panic(expected = "composition_mode must not be empty or null")]
    fn angle_with_an_empty_list_of_composition_modes_is_an_error() {
        let opts = Win32PlatformOptions { composition_mode: Vec::new(), ..Default::default() };

        angle_only(&opts, &mut d3d11, &mut |_| false);
    }

    #[test]
    fn wgl_is_taken_when_the_system_creates_a_context_and_registers_no_composition_mode() {
        let mut asked = 0;
        let gl = Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::Wgl, Win32RenderingMode::Software]),
            &mut || panic!("ANGLE is not in the list"),
            &mut || {
                asked += 1;
                wgl()
            },
            &mut || panic!("Vulkan is not in the list"),
            &mut || panic!("Dawn is not in the list"),
            &mut |_| panic!("no composition without ANGLE"),
        );

        match gl {
            Some(Win32PlatformGraphics::Wgl(gl)) => {
                assert_eq!(GlVersion::new(GlProfileType::OpenGL, 4, 0), gl.primary_version());
            }
            other => panic!("the graphics of WGL, not {other:?}"),
        }
        assert_eq!(1, asked);
    }

    #[test]
    fn wgl_that_does_not_initialize_is_passed_over() {
        let mut asked = 0;
        let gl = Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::Wgl, Win32RenderingMode::Software]),
            &mut || panic!("ANGLE is not in the list"),
            &mut || {
                asked += 1;
                None
            },
            &mut || panic!("Vulkan is not in the list"),
            &mut || panic!("Dawn is not in the list"),
            &mut |_| panic!("no composition without ANGLE"),
        );

        assert!(gl.is_none());
        assert_eq!(1, asked);
    }

    #[test]
    fn angle_before_wgl_is_asked_first_and_wgl_only_when_it_fails() {
        let order = std::cell::RefCell::new(Vec::new());
        let gl = Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::AngleEgl, Win32RenderingMode::Wgl]),
            &mut || {
                order.borrow_mut().push("angle");
                None
            },
            &mut || {
                order.borrow_mut().push("wgl");
                wgl()
            },
            &mut || panic!("Vulkan is not in the list"),
            &mut || panic!("Dawn is not in the list"),
            &mut |_| false,
        );

        assert!(matches!(gl, Some(Win32PlatformGraphics::Wgl(_))));
        assert_eq!(vec!["angle", "wgl"], *order.borrow());
    }

    #[test]
    #[should_panic(expected = "has a value of \"Wgl\", but no options were applied.")]
    fn wgl_alone_on_a_system_without_a_driver_is_an_error() {
        Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::Wgl]),
            &mut || None,
            &mut || None,
            &mut || None,
            &mut || None,
            &mut |_| false,
        );
    }

    /// Platform graphics of Vulkan over a device factory that is never
    /// asked: the loop only hands them on.
    fn vulkan() -> Option<Arc<VulkanPlatformGraphics>> {
        use ferroui_vulkan::{IVulkanDevice, IVulkanDeviceFactory, VulkanError, VulkanPlatformSpecificOptions};

        struct NoDevices;

        impl IVulkanDeviceFactory for NoDevices {
            fn uses_shaded_device(&self) -> bool {
                false
            }

            fn get_shared_device(&self, _platform_options: &VulkanPlatformSpecificOptions) -> Arc<dyn IVulkanDevice> {
                panic!("the loop creates no device")
            }

            fn create_device(
                &self,
                _platform_options: &VulkanPlatformSpecificOptions,
            ) -> Result<Arc<dyn IVulkanDevice>, VulkanError> {
                panic!("the loop creates no device")
            }
        }

        Some(Arc::new(VulkanPlatformGraphics::new(Arc::new(NoDevices), VulkanPlatformSpecificOptions::default())))
    }

    #[test]
    fn vulkan_is_taken_when_it_is_named_and_registers_no_composition_mode() {
        let order = std::cell::RefCell::new(Vec::new());
        let gl = Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::Vulkan, Win32RenderingMode::AngleEgl, Win32RenderingMode::Software]),
            &mut || {
                order.borrow_mut().push("angle");
                d3d11()
            },
            &mut || panic!("WGL is not in the list"),
            &mut || {
                order.borrow_mut().push("vulkan");
                vulkan()
            },
            &mut || panic!("Dawn is not in the list"),
            &mut |_| panic!("no composition without ANGLE"),
        );

        assert!(matches!(gl, Some(Win32PlatformGraphics::Vulkan(_))));
        assert_eq!(vec!["vulkan"], *order.borrow());
    }

    #[test]
    fn vulkan_that_does_not_initialize_is_passed_over() {
        let order = std::cell::RefCell::new(Vec::new());
        let gl = Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::Vulkan, Win32RenderingMode::Wgl, Win32RenderingMode::Software]),
            &mut || panic!("ANGLE is not in the list"),
            &mut || {
                order.borrow_mut().push("wgl");
                None
            },
            &mut || {
                order.borrow_mut().push("vulkan");
                None
            },
            &mut || panic!("Dawn is not in the list"),
            &mut |_| panic!("no composition without ANGLE"),
        );

        assert!(gl.is_none());
        assert_eq!(vec!["vulkan", "wgl"], *order.borrow());
    }

    #[test]
    fn the_default_order_never_asks_for_vulkan() {
        let gl = Win32GlManager::initialize_core(
            &Win32PlatformOptions::default(),
            &mut || None,
            &mut || None,
            &mut || panic!("Vulkan is only used when an application names it"),
            &mut || panic!("Dawn is only used when an application names it"),
            &mut |_| false,
        );

        assert!(gl.is_none());
    }

    #[test]
    fn pure_vulkan_initializes_without_open_gl_capability() {
        let supports_open_gl = false;
        let supports_vulkan = true;
        let order = std::cell::RefCell::new(Vec::new());
        let gl = Win32GlManager::initialize_core(
            &options(vec![
                Win32RenderingMode::AngleEgl,
                Win32RenderingMode::Wgl,
                Win32RenderingMode::Vulkan,
                Win32RenderingMode::Software,
            ]),
            &mut || {
                if !supports_open_gl {
                    return None;
                }
                order.borrow_mut().push("angle");
                d3d11()
            },
            &mut || {
                if !supports_open_gl {
                    return None;
                }
                order.borrow_mut().push("wgl");
                wgl()
            },
            &mut || {
                if !supports_vulkan {
                    return None;
                }
                order.borrow_mut().push("vulkan");
                vulkan()
            },
            &mut || panic!("Dawn is not in the list"),
            &mut |_| panic!("no composition without ANGLE"),
        );

        assert!(matches!(gl, Some(Win32PlatformGraphics::Vulkan(_))));
        assert_eq!(vec!["vulkan"], *order.borrow());
    }

    #[test]
    fn dawn_falls_back_to_angle_and_software_when_unavailable() {
        let order = std::cell::RefCell::new(Vec::new());
        let gl = Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::Dawn, Win32RenderingMode::AngleEgl, Win32RenderingMode::Software]),
            &mut || {
                order.borrow_mut().push("angle");
                None
            },
            &mut || panic!("WGL is not in the list"),
            &mut || panic!("Vulkan is not in the list"),
            &mut || {
                order.borrow_mut().push("dawn");
                None
            },
            &mut |_| false,
        );

        assert!(gl.is_none());
        assert_eq!(vec!["dawn", "angle"], *order.borrow());
    }

    #[cfg(feature = "dawn")]
    #[test]
    fn dawn_is_selected_first_when_available() {
        use ferroui_dawn::{DawnBackendType, DawnError, DawnOptions, DawnPlatformGraphics, DawnPlatformSpecificOptions, IDawnDevice, IDawnDeviceFactory};
        use ferroui_platform_core::IOptionalFeatureProvider;
        use ferroui_platform_core::{Disposable, IDisposable};
        use std::any::{Any, TypeId};
        use std::ffi::c_void;

        struct NoOpDevice;
        impl IOptionalFeatureProvider for NoOpDevice {
            fn try_get_feature(&self, _: TypeId) -> Option<Rc<dyn Any>> { None }
        }
        impl IDawnDevice for NoOpDevice {
            fn instance_handle(&self) -> *mut c_void { 0x1 as *mut c_void }
            fn adapter_handle(&self) -> *mut c_void { 0x2 as *mut c_void }
            fn device_handle(&self) -> *mut c_void { 0x3 as *mut c_void }
            fn queue_handle(&self) -> *mut c_void { 0x4 as *mut c_void }
            fn backend_type(&self) -> DawnBackendType { DawnBackendType::D3D12 }
            fn is_lost(&self) -> bool { false }
            fn lock(&self) -> Rc<dyn IDisposable> { Disposable::empty() }
            fn dispose(&self) {}
        }
        struct NoOpFactory;
        impl IDawnDeviceFactory for NoOpFactory {
            fn uses_shared_device(&self) -> bool { true }
            fn get_shared_device(&self, _: &DawnPlatformSpecificOptions) -> Arc<dyn IDawnDevice> { Arc::new(NoOpDevice) }
            fn create_device(&self, _: &DawnPlatformSpecificOptions) -> Result<Arc<dyn IDawnDevice>, DawnError> {
                Ok(Arc::new(NoOpDevice))
            }
        }

        let order = std::cell::RefCell::new(Vec::new());
        let gl = Win32GlManager::initialize_core(
            &options(vec![Win32RenderingMode::Dawn, Win32RenderingMode::AngleEgl, Win32RenderingMode::Software]),
            &mut || {
                order.borrow_mut().push("angle");
                d3d11()
            },
            &mut || panic!("WGL is not in the list"),
            &mut || panic!("Vulkan is not in the list"),
            &mut || {
                order.borrow_mut().push("dawn");
                let inner = DawnPlatformGraphics::try_create(
                    &DawnOptions::default(),
                    DawnPlatformSpecificOptions::default(),
                    Some(Arc::new(NoOpFactory)),
                )?;
                Some(Arc::new(crate::dawn::Win32DawnPlatformGraphics::new(
                    inner,
                    DawnOptions::default(),
                    Win32CompositionMode::WinUIComposition,
                )))
            },
            &mut |_| false,
        );

        assert!(matches!(gl, Some(Win32PlatformGraphics::Dawn(_))));
        assert_eq!(vec!["dawn"], *order.borrow());
    }
}
