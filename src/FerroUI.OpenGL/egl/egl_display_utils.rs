use super::egl_consts::*;
use super::{EglConfigProbeCallback, EglDisplayCreationOptions, EglInterface};
use crate::{GlProfileType, GlVersion, OpenGlError};
use std::rc::Rc;

/// The display of EGL, its configuration and its contexts, without an object for them.
#[doc(hidden)]
pub struct EglDisplayUtils;

/// The interface the options of a display name.
///
/// # Panics
/// Panics when the options name none: the constructor of the interface that loads the EGL
/// library of the system by name (`new EglInterface()`) is not ported, a platform resolves
/// the entry points of its library and passes the interface.
pub(crate) fn required_egl(egl: &Option<Rc<EglInterface>>) -> Rc<EglInterface> {
    match egl {
        Some(egl) => egl.clone(),
        None => panic!("The options of an EGL display must name the EGL interface"),
    }
}

/// What a version of the API asks of a configuration and of a context.
struct VersionConfig {
    attributes: Vec<i32>,
    api: i32,
    renderable_type_bit: i32,
    version: GlVersion,
}

impl EglDisplayUtils {
    /// Creates the display the options describe.
    ///
    /// # Panics
    /// Panics when the options name no interface.
    pub fn create_display(options: &EglDisplayCreationOptions) -> Result<isize, OpenGlError> {
        let egl = required_egl(&options.base.egl);
        Self::get_display(&egl, options.platform_type, options.platform_display, options.platform_display_attrs.as_deref())
    }

    /// The display of EGL for one of a platform, whose attributes are terminated with
    /// `EGL_NONE`; without a type of the platform the default display.
    pub fn get_display(
        egl: &EglInterface,
        platform_type: Option<i32>,
        platform_display: isize,
        platform_display_attrs: Option<&[i32]>,
    ) -> Result<isize, OpenGlError> {
        let display = match platform_type {
            None => egl.get_display(0),
            Some(platform_type) => {
                if !egl.is_get_platform_display_ext_available() {
                    return Err(OpenGlError::new("eglGetPlatformDisplayEXT is not supported by libegl"));
                }

                egl.get_platform_display_ext(platform_type, platform_display, platform_display_attrs)
            }
        };

        if display == 0 {
            return Err(OpenGlError::get_formatted_exception_for_egl("eglGetDisplay", egl));
        }
        Ok(display)
    }

    // Enumerates every config matching the attribute list and lets the probe callback pick one (or simply
    // takes the first one if no probe is supplied).
    fn choose_config_with_probe(
        egl: &EglInterface,
        display: isize,
        attribs: &[i32],
        probe: Option<&EglConfigProbeCallback>,
    ) -> Option<isize> {
        let mut num_configs = 0;
        if probe.is_none() {
            // Fast path: when no probe callback is supplied we only need the first matching
            // config, avoiding a second eglChooseConfig round-trip and full config Vec allocation.
            let mut single = [0isize; 1];
            if egl.choose_configs(display, attribs, Some(&mut single), 1, &mut num_configs)
                && num_configs > 0
                && single[0] != 0
            {
                return Some(single[0]);
            }
            num_configs = 0;
        }

        if !egl.choose_configs(display, attribs, None, 0, &mut num_configs) || num_configs == 0 {
            return None;
        }

        let mut configs = vec![0isize; num_configs as usize];
        let config_size = configs.len() as i32;
        if !egl.choose_configs(display, attribs, Some(configs.as_mut_slice()), config_size, &mut num_configs) || num_configs == 0 {
            return None;
        }
        if num_configs as usize != configs.len() {
            configs.resize(num_configs as usize, 0);
        }

        probe.unwrap()(egl, display, &configs)
    }

    /// Initializes a display and finds a configuration for the first of the versions that has
    /// one, OpenGL ES 3.0 and 2.0 where none are given. The probe chooses among those EGL
    /// finds; without one it is the first.
    pub fn initialize_and_get_config(
        egl: &EglInterface,
        display: isize,
        versions: Option<&[GlVersion]>,
        probe_config: Option<&EglConfigProbeCallback>,
        allow_pbuffer_only_configs: bool,
    ) -> Result<EglConfigInfo, OpenGlError> {
        let (mut major, mut minor) = (0, 0);
        if !egl.initialize(display, &mut major, &mut minor) {
            return Err(OpenGlError::get_formatted_exception_for_egl("eglInitialize", egl));
        }

        let default_versions = [GlVersion::new(GlProfileType::OpenGLES, 3, 0), GlVersion::new(GlProfileType::OpenGLES, 2, 0)];
        let versions = versions.unwrap_or(&default_versions);

        let cfgs = versions.iter().map(|x| {
            if x.type_() == GlProfileType::OpenGLES {
                let type_bit = match x.major() {
                    2 => EGL_OPENGL_ES2_BIT,
                    1 => EGL_OPENGL_ES_BIT,
                    _ => EGL_OPENGL_ES3_BIT,
                };

                VersionConfig {
                    attributes: vec![
                        EGL_CONTEXT_MAJOR_VERSION,
                        x.major(),
                        EGL_CONTEXT_MINOR_VERSION,
                        x.minor(),
                        EGL_NONE,
                    ],
                    api: EGL_OPENGL_ES_API,
                    renderable_type_bit: type_bit,
                    version: *x,
                }
            } else {
                let attrs = if x.major() > 3 || (x.major() == 3 && x.minor() >= 2) {
                    vec![
                        EGL_CONTEXT_MAJOR_VERSION,
                        x.major(),
                        EGL_CONTEXT_MINOR_VERSION,
                        x.minor(),
                        EGL_CONTEXT_OPENGL_PROFILE_MASK,
                        if x.is_compatibility_profile() {
                            EGL_CONTEXT_OPENGL_COMPATIBILITY_PROFILE_BIT
                        } else {
                            EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT
                        },
                        EGL_NONE,
                    ]
                } else {
                    vec![EGL_CONTEXT_MAJOR_VERSION, x.major(), EGL_CONTEXT_MINOR_VERSION, x.minor(), EGL_NONE]
                };

                VersionConfig { attributes: attrs, api: EGL_OPENGL_API, renderable_type_bit: EGL_OPENGL_BIT, version: *x }
            }
        });

        let surface_types: &[i32] = if allow_pbuffer_only_configs {
            &[EGL_PBUFFER_BIT | EGL_WINDOW_BIT, EGL_WINDOW_BIT, EGL_PBUFFER_BIT]
        } else {
            &[EGL_PBUFFER_BIT | EGL_WINDOW_BIT, EGL_WINDOW_BIT]
        };

        for cfg in cfgs {
            if !egl.bind_api(cfg.api) {
                continue;
            }
            for &surface_type in surface_types {
                for stencil_size in [8, 1, 0] {
                    for depth_size in [8, 1, 0] {
                        let attribs = [
                            EGL_SURFACE_TYPE,
                            surface_type,
                            EGL_RENDERABLE_TYPE,
                            cfg.renderable_type_bit,
                            EGL_RED_SIZE,
                            8,
                            EGL_GREEN_SIZE,
                            8,
                            EGL_BLUE_SIZE,
                            8,
                            EGL_ALPHA_SIZE,
                            8,
                            EGL_STENCIL_SIZE,
                            stencil_size,
                            EGL_DEPTH_SIZE,
                            depth_size,
                            EGL_NONE,
                        ];
                        let Some(config) = Self::choose_config_with_probe(egl, display, &attribs, probe_config) else {
                            continue;
                        };

                        let mut sample_count = 0;
                        egl.get_config_attrib(display, config, EGL_SAMPLES, &mut sample_count);
                        let mut returned_stencil_size = 0;
                        egl.get_config_attrib(display, config, EGL_STENCIL_SIZE, &mut returned_stencil_size);
                        return Ok(EglConfigInfo::new(
                            config,
                            cfg.version,
                            surface_type,
                            cfg.attributes,
                            sample_count,
                            returned_stencil_size,
                            cfg.api,
                        ));
                    }
                }
            }
        }

        Err(OpenGlError::new("No suitable EGL config was found"))
    }

    /// The surface a context without a window is made current with: 0 where EGL takes none,
    /// and otherwise a buffer of one pixel, which the caller destroys.
    pub fn create_offscreen_surface(
        egl: &EglInterface,
        display: isize,
        config: &EglConfigInfo,
    ) -> Result<isize, OpenGlError> {
        // Check if eglMakeCurrent can work with EGL_NONE as read-write surfaces
        let extensions = egl.query_string(display, EGL_EXTENSIONS);
        if extensions.is_some_and(|extensions| extensions.contains("EGL_KHR_surfaceless_context")) {
            return Ok(0);
        }

        // Attempt to create a PBuffer as a surface for offscreen rendering. Deviation: the
        // original combines the bits with `|`, a test that never fails; the bit is tested
        // with `&`, so a config without PBUFFER surfaces gets this error before the
        // creation below fails with a less clear one.
        if (config.surface_type() & EGL_PBUFFER_BIT) == 0 {
            return Err(OpenGlError::new("Platform doesn't support EGL_KHR_surfaceless_context and PBUFFER surfaces"));
        }

        let attribs = [EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE];
        match egl.create_pbuffer_surface(display, config.config(), Some(&attribs)) {
            0 => Err(OpenGlError::get_formatted_exception_for_egl("eglCreatePBufferSurface", egl)),
            surface => Ok(surface),
        }
    }

    /// Creates a context of a configuration, which shares its objects with another one, 0 for
    /// none. The API that is bound stays the one that was.
    pub fn create_context(
        egl: &EglInterface,
        display: isize,
        config: &EglConfigInfo,
        share: isize,
    ) -> Result<isize, OpenGlError> {
        let previous_api = egl.query_api();
        egl.bind_api(config.api());
        let context = egl.create_context(display, config.config(), share, config.attributes());
        // The error is asked for before another call takes it back.
        let error = (context == 0).then(|| OpenGlError::get_formatted_exception_for_egl("eglCreateContext", egl));
        if previous_api != EGL_NONE {
            egl.bind_api(previous_api);
        }
        error.map_or(Ok(context), Err)
    }
}

/// The configuration a display has for its contexts.
#[doc(hidden)]
pub struct EglConfigInfo {
    config: isize,
    version: GlVersion,
    surface_type: i32,
    attributes: Vec<i32>,
    sample_count: i32,
    stencil_size: i32,
    api: i32,
}

impl EglConfigInfo {
    pub fn new(
        config: isize,
        version: GlVersion,
        surface_type: i32,
        attributes: Vec<i32>,
        sample_count: i32,
        stencil_size: i32,
        api: i32,
    ) -> Self {
        Self { config, version, surface_type, attributes, sample_count, stencil_size, api }
    }

    pub fn config(&self) -> isize {
        self.config
    }

    pub fn version(&self) -> GlVersion {
        self.version
    }

    pub fn surface_type(&self) -> i32 {
        self.surface_type
    }

    pub fn attributes(&self) -> &[i32] {
        &self.attributes
    }

    pub fn sample_count(&self) -> i32 {
        self.sample_count
    }

    pub fn stencil_size(&self) -> i32 {
        self.stencil_size
    }

    pub fn api(&self) -> i32 {
        self.api
    }
}
