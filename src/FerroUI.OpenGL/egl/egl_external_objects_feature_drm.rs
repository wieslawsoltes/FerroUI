//! The second file of the partial class `EglExternalObjectsFeature`: the import of dma-buf
//! images through `EGL_EXT_image_dma_buf_import`, and of the hardware buffers of Android
//! through `EGL_ANDROID_image_native_buffer`. What a display imports does not depend on a
//! context, nor on a thread; the textures of the images are made by `ExternalObjectImports`.

use super::egl_consts::*;
use super::EglInterface;
use crate::features::{file_descriptor, ExternalObjectImportError};
use crate::OpenGlError;
use ferroui_rendering_contracts::logging::{LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::{
    KnownPlatformGraphicsExternalImageHandleTypes, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties,
};
use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, OnceLock};

/// The images a display imports as an `EGLImageKHR`, on any thread: those of a dma-buf and
/// of an `AHardwareBuffer*`, each where the display has the extension for it.
#[doc(hidden)]
pub struct DmaBufImports {
    egl: Arc<EglInterface>,
    display: isize,
    has_dma_buf: bool,
    has_modifiers: bool,
    has_hardware_buffers: bool,
    /// The formats and modifiers, asked for once; `None` when they cannot be enumerated.
    formats: OnceLock<Option<Vec<PlatformGraphicsDrmFormat>>>,
}

/// The attributes that describe a plane: its file descriptor, offset and pitch, and the two
/// halves of its modifier.
struct PlaneAttribs {
    fd: i32,
    offset: i32,
    pitch: i32,
    modifier_lo: i32,
    modifier_hi: i32,
}

/// The attributes of the planes the extension has names for.
const PLANES: [PlaneAttribs; 4] = [
    PlaneAttribs {
        fd: EGL_DMA_BUF_PLANE0_FD_EXT,
        offset: EGL_DMA_BUF_PLANE0_OFFSET_EXT,
        pitch: EGL_DMA_BUF_PLANE0_PITCH_EXT,
        modifier_lo: EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT,
        modifier_hi: EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT,
    },
    PlaneAttribs {
        fd: EGL_DMA_BUF_PLANE1_FD_EXT,
        offset: EGL_DMA_BUF_PLANE1_OFFSET_EXT,
        pitch: EGL_DMA_BUF_PLANE1_PITCH_EXT,
        modifier_lo: EGL_DMA_BUF_PLANE1_MODIFIER_LO_EXT,
        modifier_hi: EGL_DMA_BUF_PLANE1_MODIFIER_HI_EXT,
    },
    PlaneAttribs {
        fd: EGL_DMA_BUF_PLANE2_FD_EXT,
        offset: EGL_DMA_BUF_PLANE2_OFFSET_EXT,
        pitch: EGL_DMA_BUF_PLANE2_PITCH_EXT,
        modifier_lo: EGL_DMA_BUF_PLANE2_MODIFIER_LO_EXT,
        modifier_hi: EGL_DMA_BUF_PLANE2_MODIFIER_HI_EXT,
    },
    PlaneAttribs {
        fd: EGL_DMA_BUF_PLANE3_FD_EXT,
        offset: EGL_DMA_BUF_PLANE3_OFFSET_EXT,
        pitch: EGL_DMA_BUF_PLANE3_PITCH_EXT,
        modifier_lo: EGL_DMA_BUF_PLANE3_MODIFIER_LO_EXT,
        modifier_hi: EGL_DMA_BUF_PLANE3_MODIFIER_HI_EXT,
    },
];

/// The value of a plane in a list of the properties, or `other` where there is no list.
fn of_plane<T: Copy>(
    list: &Option<Vec<T>>,
    plane: usize,
    other: impl FnOnce() -> Result<T, ExternalObjectImportError>,
) -> Result<T, ExternalObjectImportError> {
    match list {
        Some(list) => list.get(plane).copied().ok_or_else(|| {
            ExternalObjectImportError::Argument("A plane of the dma-buf has no file descriptor, stride or offset.".into())
        }),
        None => other(),
    }
}

fn log_error(message: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, "OpenGL") {
        logger.log(None, message);
    }
}

impl DmaBufImports {
    /// What a display that is initialized imports; `None` when it imports none of the images.
    // The original catches and logs an exception of the queries ("Unable to initialize EGL
    // dma-buf import feature: ..."); the queries used here answer without failing, so there
    // is nothing to catch.
    pub fn try_create(egl: &EglInterface, display: isize) -> Option<Self> {
        if !egl.is_create_image_khr_available() || !egl.is_destroy_image_khr_available() {
            return None;
        }
        let extensions = egl.query_string(display, EGL_EXTENSIONS)?;
        let has_dma_buf = extensions.contains("EGL_EXT_image_dma_buf_import");
        let has_hardware_buffers = egl.is_get_native_client_buffer_android_available()
            && extensions.contains("EGL_ANDROID_image_native_buffer");
        (has_dma_buf || has_hardware_buffers).then(|| Self {
            egl: Arc::new(egl.clone()),
            display,
            has_dma_buf,
            has_modifiers: has_dma_buf && extensions.contains("EGL_EXT_image_dma_buf_import_modifiers"),
            has_hardware_buffers,
            formats: OnceLock::new(),
        })
    }

    /// Whether an image with a handle of a type is one of a display, wherever it is imported.
    pub(crate) fn is_image_type(type_: Option<&str>) -> bool {
        matches!(
            type_,
            Some(
                KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR
                    | KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER
            )
        )
    }

    /// The types of the handles whose images the display imports.
    pub(crate) fn image_types(&self) -> impl Iterator<Item = &'static str> {
        let dma_buf = self.has_dma_buf.then_some(KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR);
        let hardware_buffers =
            self.has_hardware_buffers.then_some(KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER);
        dma_buf.into_iter().chain(hardware_buffers)
    }

    /// Whether the display imports an image by a handle of a type.
    pub(crate) fn imports(&self, type_: Option<&str>) -> bool {
        type_.is_some_and(|type_| self.image_types().any(|known| known == type_))
    }

    /// The formats an image can have.
    pub fn image_formats() -> Vec<PlatformGraphicsExternalImageFormat> {
        vec![PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm]
    }

    /// The DRM formats and modifiers the display imports (`SupportedDmaBufFormats`), asked
    /// for once; `None` when they cannot be enumerated.
    pub fn formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
        self.formats.get_or_init(|| self.query_formats()).clone()
    }

    fn query_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
        let (egl, display) = (&*self.egl, self.display);
        if !self.has_modifiers
            || !egl.is_query_dma_buf_formats_ext_available()
            || !egl.is_query_dma_buf_modifiers_ext_available()
        {
            return None;
        }

        // The original reads the arrays at the counts the second query of each kind
        // returns, and catches and logs the exception of an index beyond them.
        let index_out_of_range = || {
            log_error("Unable to enumerate EGL dma-buf import formats: Index was outside the bounds of the array.");
            None
        };

        let mut format_count = 0;
        // SAFETY: no formats are asked for, so the null buffer is not written to.
        if !unsafe { egl.query_dma_buf_formats_ext(display, 0, ptr::null_mut(), &mut format_count) } || format_count <= 0 {
            return None;
        }

        let mut formats = vec![0i32; format_count as usize];
        // SAFETY: the buffer holds `format_count` values.
        if !unsafe { egl.query_dma_buf_formats_ext(display, format_count, formats.as_mut_ptr(), &mut format_count) } {
            return None;
        }

        let mut result = Vec::new();
        for f in 0..format_count.max(0) as usize {
            let Some(&format) = formats.get(f) else {
                return index_out_of_range();
            };
            let mut modifier_count = 0;
            // SAFETY: no modifiers are asked for, so the null buffers are not written to.
            if !unsafe {
                egl.query_dma_buf_modifiers_ext(display, format, 0, ptr::null_mut(), ptr::null_mut(), &mut modifier_count)
            } {
                continue;
            }
            if modifier_count <= 0 {
                // No explicit modifiers reported: the format imports with the implicit layout.
                result.push(PlatformGraphicsDrmFormat::new(
                    format as u32,
                    PlatformGraphicsExternalImageDmaBufProperties::DRM_MODIFIER_INVALID,
                ));
                continue;
            }

            let mut modifiers = vec![0u64; modifier_count as usize];
            // EGLBoolean is 4 bytes; back the external-only buffer with ints.
            let mut external_only = vec![0u32; modifier_count as usize];
            // SAFETY: both buffers hold `modifier_count` values.
            if !unsafe {
                egl.query_dma_buf_modifiers_ext(
                    display,
                    format,
                    modifier_count,
                    modifiers.as_mut_ptr(),
                    external_only.as_mut_ptr(),
                    &mut modifier_count,
                )
            } {
                continue;
            }

            for m in 0..modifier_count.max(0) as usize {
                let (Some(&modifier), Some(&external)) = (modifiers.get(m), external_only.get(m)) else {
                    return index_out_of_range();
                };
                // External-only modifiers can only be sampled via GL_TEXTURE_EXTERNAL_OES;
                // the import path binds GL_TEXTURE_2D, so they are not usable here.
                if external == 0 {
                    result.push(PlatformGraphicsDrmFormat::new(format as u32, modifier));
                }
            }
        }

        Some(result)
    }

    /// Creates the `EGLImageKHR` of a handle whose type the display
    /// [`imports`](Self::imports), which [`destroy_image`](Self::destroy_image) destroys.
    pub(crate) fn create_image(
        &self,
        handle: isize,
        descriptor: Option<&str>,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Result<isize, ExternalObjectImportError> {
        if descriptor == Some(KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER) {
            self.create_hardware_buffer_image(handle, properties)
        } else {
            self.create_dma_buf_image(handle, properties)
        }
    }

    fn create_hardware_buffer_image(
        &self,
        handle: isize,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Result<isize, ExternalObjectImportError> {
        if handle == 0 {
            return Err(ExternalObjectImportError::Argument("AHardwareBuffer handle must not be null".into()));
        }
        if properties.width <= 0 || properties.height <= 0 {
            return Err(ExternalObjectImportError::Argument("AHardwareBuffer image dimensions must be positive".into()));
        }
        // SAFETY: who imports the image gives a handle of this type, which is an `AHardwareBuffer*`
        // it keeps for the call; the entry point is there, or the type were not imported.
        let client_buffer = unsafe { self.egl.get_native_client_buffer_android(handle as *const c_void) };
        if client_buffer == 0 {
            return Err(OpenGlError::new("eglGetNativeClientBufferANDROID returned null").into());
        }
        let attribs = [EGL_IMAGE_PRESERVED_KHR, EGL_TRUE, EGL_NONE];
        match self.egl.create_image_khr(self.display, 0, EGL_NATIVE_BUFFER_ANDROID, client_buffer, &attribs) {
            0 => Err(OpenGlError::new("eglCreateImageKHR failed to import the AHardwareBuffer").into()),
            image => Ok(image),
        }
    }

    fn create_dma_buf_image(
        &self,
        handle: isize,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Result<isize, ExternalObjectImportError> {
        let Some(dma_buf) = &properties.dma_buf_properties else {
            return Err(ExternalObjectImportError::Argument("DmaBufProperties must be set for dma-buf imports".into()));
        };

        let plane_count = if dma_buf.plane_count > 0 { dma_buf.plane_count as usize } else { 1 };
        let Some(planes) = PLANES.get(..plane_count) else {
            // `ArgumentOutOfRangeException(nameof(plane))`: the extension has no name for it.
            return Err(ExternalObjectImportError::Argument(
                "Specified argument was out of the range of valid values. (Parameter 'plane')".into(),
            ));
        };

        let mut attribs = vec![
            EGL_WIDTH,
            properties.width,
            EGL_HEIGHT,
            properties.height,
            EGL_LINUX_DRM_FOURCC_EXT,
            dma_buf.drm_format as i32,
        ];
        for (p, plane) in planes.iter().enumerate() {
            let fd = of_plane(&dma_buf.plane_fds, p, || file_descriptor(handle))?;
            let offset = of_plane(&dma_buf.plane_offsets, p, || Ok(properties.memory_offset as u32))?;
            let pitch = of_plane(&dma_buf.plane_strides, p, || Ok(0))?;
            attribs.extend([plane.fd, fd, plane.offset, offset as i32, plane.pitch, pitch as i32]);

            let modifier = dma_buf.drm_modifier;
            if self.has_modifiers && modifier != PlatformGraphicsExternalImageDmaBufProperties::DRM_MODIFIER_INVALID {
                attribs.extend([plane.modifier_lo, modifier as i32, plane.modifier_hi, (modifier >> 32) as i32]);
            }
        }
        attribs.push(EGL_NONE);

        match self.egl.create_image_khr(self.display, 0, EGL_LINUX_DMA_BUF_EXT, 0, &attribs) {
            0 => Err(OpenGlError::new("eglCreateImageKHR failed to import the dma-buf").into()),
            image => Ok(image),
        }
    }

    /// Destroys an image of the display.
    pub fn destroy_image(&self, image: isize) {
        self.egl.destroy_image_khr(self.display, image);
    }
}

#[cfg(test)]
mod tests {
    // Not ports: the upstream project has no tests of the feature. They cover both files of
    // the class, on an EGL library and an OpenGL implementation that are scripted.
    use super::*;
    use crate::egl::{EglContext, EglDisplay, EglDisplayOptions, EglInterface};
    use crate::gl_consts::*;
    use crate::testing::FakeGl;
    use crate::{GetProcAddress, GlProfileType, GlVersion, IGlContext, IGlContextExternalObjectsFeature};
    use ferroui_rendering_contracts::platform::{
        IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformHandle, KnownPlatformGraphicsExternalImageHandleTypes,
        PlatformHandle,
    };
    use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
    use ferroui_rendering_contracts::PixelSize;
    use std::any::TypeId;
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::rc::Rc;

    const DISPLAY: isize = 5;
    const CONTEXT: isize = 99;
    const DMA_BUF: &str = KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR;
    const AHB: &str = KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER;
    const SURFACELESS: &str = "EGL_KHR_surfaceless_context";
    const IMPORT: &str = "EGL_KHR_surfaceless_context EGL_EXT_image_dma_buf_import";
    const IMPORT_AHB: &str = "EGL_KHR_surfaceless_context EGL_ANDROID_image_native_buffer";
    const IMPORT_WITH_MODIFIERS: &str =
        "EGL_KHR_surfaceless_context EGL_EXT_image_dma_buf_import EGL_EXT_image_dma_buf_import_modifiers";

    /// The script and the record of the EGL library of the test thread.
    #[derive(Default)]
    struct FakeEgl {
        extensions: Option<CString>,
        /// The optional entry points the library lacks.
        missing: HashSet<&'static str>,
        gl_loader: Option<GetProcAddress>,
        /// What `eglCreateImageKHR` returns.
        image_handle: isize,
        /// The targets `eglCreateImageKHR` was called with.
        image_targets: Vec<i32>,
        /// The attribute lists `eglCreateImageKHR` was called with, without the terminator.
        image_attribs: Vec<Vec<i32>>,
        /// The `AHardwareBuffer*` handles passed to `eglGetNativeClientBufferANDROID`.
        ahb_buffers: Vec<isize>,
        destroyed_images: Vec<isize>,
        formats: Vec<i32>,
        /// The modifiers of a format with their external-only flags; a format without an
        /// entry fails the query.
        modifiers: HashMap<i32, Vec<(u64, u32)>>,
        format_queries: i32,
    }

    ferroui_rendering_contracts::ferro_thread_local! {
        static EGL: RefCell<FakeEgl> = RefCell::new(FakeEgl::default());
    }

    fn with<R>(f: impl FnOnce(&mut FakeEgl) -> R) -> R {
        EGL.with(|egl| f(&mut egl.borrow_mut()))
    }

    unsafe extern "system" fn get_error() -> i32 {
        EGL_SUCCESS
    }

    unsafe extern "system" fn initialize(_display: isize, major: *mut i32, minor: *mut i32) -> u32 {
        // SAFETY: the interface passes valid pointers.
        unsafe {
            *major = 1;
            *minor = 5;
        }
        1
    }

    unsafe extern "system" fn bind_api(_api: i32) -> u32 {
        1
    }

    unsafe extern "system" fn query_api() -> i32 {
        EGL_OPENGL_ES_API
    }

    unsafe extern "system" fn choose_config(
        _display: isize,
        _attribs: *const i32,
        configs: *mut isize,
        config_size: i32,
        num_configs: *mut i32,
    ) -> u32 {
        // SAFETY: the interface passes a valid count pointer and a buffer of `config_size`
        // configurations or null.
        unsafe {
            *num_configs = 1;
            if !configs.is_null() && config_size >= 1 {
                *configs = 11;
            }
        }
        1
    }

    unsafe extern "system" fn get_config_attrib(_display: isize, _config: isize, _attr: i32, rv: *mut i32) -> u32 {
        // SAFETY: the interface passes a valid pointer.
        unsafe { *rv = 8 };
        1
    }

    unsafe extern "system" fn query_string(_display: isize, _name: i32) -> *const c_char {
        // The string is owned by the script of the thread, which outlives the call.
        with(|egl| egl.extensions.as_ref().map_or(ptr::null(), |extensions| extensions.as_ptr()))
    }

    unsafe extern "system" fn create_context(_display: isize, _config: isize, _share: isize, _attrs: *const i32) -> isize {
        CONTEXT
    }

    unsafe extern "system" fn destroy_context(_display: isize, _context: isize) -> u32 {
        1
    }

    unsafe extern "system" fn make_current(_display: isize, _draw: isize, _read: isize, _context: isize) -> u32 {
        1
    }

    unsafe extern "system" fn get_current_context() -> isize {
        0
    }

    unsafe extern "system" fn get_current_display() -> isize {
        0
    }

    unsafe extern "system" fn get_current_surface(_read_draw: i32) -> isize {
        0
    }

    unsafe extern "system" fn terminate(_display: isize) {}

    unsafe extern "system" fn get_proc_address(name: *const c_char) -> *const c_void {
        // SAFETY: the context passes a terminated name.
        let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
        let loader = with(|egl| egl.gl_loader.clone());
        loader.map_or(ptr::null(), |loader| loader(&name))
    }

    unsafe extern "system" fn create_image_khr(
        _display: isize,
        _context: isize,
        target: i32,
        _client_buffer: isize,
        attribs: *const i32,
    ) -> isize {
        let mut list = Vec::new();
        // SAFETY: the feature passes a list that is terminated with `EGL_NONE`.
        unsafe {
            let mut i = 0;
            while *attribs.add(i) != EGL_NONE {
                list.push(*attribs.add(i));
                i += 1;
            }
        }
        with(|egl| {
            egl.image_targets.push(target);
            egl.image_attribs.push(list);
            egl.image_handle
        })
    }

    unsafe extern "system" fn get_native_client_buffer_android(buffer: *const c_void) -> isize {
        with(|egl| egl.ahb_buffers.push(buffer as isize));
        buffer as isize
    }

    unsafe extern "system" fn destroy_image_khr(_display: isize, image: isize) -> u32 {
        with(|egl| egl.destroyed_images.push(image));
        1
    }

    unsafe extern "system" fn query_dma_buf_formats_ext(
        _display: isize,
        max_formats: i32,
        formats: *mut i32,
        num_formats: *mut i32,
    ) -> u32 {
        with(|egl| {
            egl.format_queries += 1;
            // SAFETY: the feature passes a valid count pointer and a buffer of `max_formats`
            // values or null.
            unsafe {
                *num_formats = egl.formats.len() as i32;
                if !formats.is_null() {
                    for (i, format) in egl.formats.iter().take(max_formats.max(0) as usize).enumerate() {
                        *formats.add(i) = *format;
                    }
                }
            }
            1
        })
    }

    unsafe extern "system" fn query_dma_buf_modifiers_ext(
        _display: isize,
        format: i32,
        max_modifiers: i32,
        modifiers: *mut u64,
        external_only: *mut u32,
        num_modifiers: *mut i32,
    ) -> u32 {
        with(|egl| {
            let Some(list) = egl.modifiers.get(&format) else {
                return 0;
            };
            // SAFETY: the feature passes a valid count pointer and buffers of `max_modifiers`
            // values or null.
            unsafe {
                *num_modifiers = list.len() as i32;
                if !modifiers.is_null() && !external_only.is_null() {
                    for (i, (modifier, external)) in list.iter().take(max_modifiers.max(0) as usize).enumerate() {
                        *modifiers.add(i) = *modifier;
                        *external_only.add(i) = *external;
                    }
                }
            }
            1
        })
    }

    unsafe extern "system" fn other() {}

    fn egl() -> Rc<EglInterface> {
        let loader: GetProcAddress = Rc::new(|name: &str| {
            if with(|egl| egl.missing.contains(name)) {
                return ptr::null();
            }
            match name {
                "eglGetError" => get_error as *const c_void,
                "eglInitialize" => initialize as *const c_void,
                "eglBindAPI" => bind_api as *const c_void,
                "eglQueryAPI" => query_api as *const c_void,
                "eglChooseConfig" => choose_config as *const c_void,
                "eglGetConfigAttrib" => get_config_attrib as *const c_void,
                "eglQueryString" => query_string as *const c_void,
                "eglCreateContext" => create_context as *const c_void,
                "eglDestroyContext" => destroy_context as *const c_void,
                "eglMakeCurrent" => make_current as *const c_void,
                "eglGetCurrentContext" => get_current_context as *const c_void,
                "eglGetCurrentDisplay" => get_current_display as *const c_void,
                "eglGetCurrentSurface" => get_current_surface as *const c_void,
                "eglTerminate" => terminate as *const c_void,
                "eglGetProcAddress" => get_proc_address as *const c_void,
                "eglCreateImageKHR" => create_image_khr as *const c_void,
                "eglDestroyImageKHR" => destroy_image_khr as *const c_void,
                "eglGetNativeClientBufferANDROID" => get_native_client_buffer_android as *const c_void,
                "eglQueryDmaBufFormatsEXT" => query_dma_buf_formats_ext as *const c_void,
                "eglQueryDmaBufModifiersEXT" => query_dma_buf_modifiers_ext as *const c_void,
                name if name.ends_with("EXT") || name.ends_with("KHR") || name.ends_with("ANDROID") => ptr::null(),
                _ => other as *const c_void,
            }
        });
        // SAFETY: the loader returns functions of the declared signatures for the entry
        // points the tests call.
        Rc::new(unsafe { EglInterface::new(&loader) })
    }

    /// A context of a scripted display with the given extensions of EGL and of OpenGL. The
    /// script of the EGL library is reset first, except for the entry points in `missing`.
    struct Setup {
        gl: FakeGl,
        // Kept alive for the context, which the display owns.
        _display: Rc<EglDisplay>,
        context: Rc<EglContext>,
    }

    fn setup_without(egl_extensions: &str, gl_extensions: &str, missing: &[&'static str]) -> Setup {
        let gl = FakeGl::install(GlVersion::new(GlProfileType::OpenGLES, 3, 0));
        gl.set_string(GL_EXTENSIONS, Some(gl_extensions));
        let gl_loader = gl.loader();
        with(|egl| {
            *egl = FakeEgl {
                extensions: Some(CString::new(egl_extensions).unwrap()),
                missing: missing.iter().copied().collect(),
                gl_loader: Some(gl_loader),
                image_handle: 77,
                ..Default::default()
            }
        });

        let display =
            EglDisplay::new(DISPLAY, EglDisplayOptions { egl: Some(egl()), ..Default::default() }).expect("a display");
        let context = display.create_context(None).expect("a context");
        gl.clear_calls();
        Setup { gl, _display: display, context }
    }

    fn setup(egl_extensions: &str, gl_extensions: &str) -> Setup {
        setup_without(egl_extensions, gl_extensions, &[])
    }

    impl Setup {
        /// The feature as the context offers it.
        fn feature(&self) -> Option<Rc<dyn IGlContextExternalObjectsFeature>> {
            let feature = self.context.try_get_feature(TypeId::of::<dyn IGlContextExternalObjectsFeature>())?;
            Some(feature.downcast_ref::<Rc<dyn IGlContextExternalObjectsFeature>>().expect("the contract").clone())
        }
    }

    fn dma_buf_handle(fd: isize) -> Rc<dyn IPlatformHandle> {
        Rc::new(PlatformHandle::new(fd, Some(DMA_BUF)))
    }

    fn properties(dma_buf: Option<PlatformGraphicsExternalImageDmaBufProperties>) -> PlatformGraphicsExternalImageProperties {
        PlatformGraphicsExternalImageProperties {
            width: 640,
            height: 480,
            memory_offset: 16,
            dma_buf_properties: dma_buf,
            ..Default::default()
        }
    }

    fn message<T>(result: Result<T, OpenGlError>) -> String {
        match result {
            Ok(_) => panic!("the call was expected to fail"),
            Err(error) => error.message().to_string(),
        }
    }

    #[test]
    fn a_context_without_the_extensions_has_no_feature() {
        assert!(setup(SURFACELESS, "GL_OES_EGL_image").feature().is_none());
        // The extension of OpenGL that binds the image to a texture is needed as well.
        assert!(setup(IMPORT, "GL_OES_vertex_array_object").feature().is_none());
    }

    #[test]
    fn a_context_without_the_image_entry_points_has_no_feature() {
        assert!(setup_without(IMPORT, "GL_OES_EGL_image", &["eglCreateImageKHR"]).feature().is_none());
        assert!(setup_without(IMPORT, "GL_OES_EGL_image", &["eglDestroyImageKHR"]).feature().is_none());
    }

    #[test]
    fn a_context_with_the_extensions_offers_the_import_of_dma_buf_images() {
        let setup = setup(IMPORT, "GL_OES_EGL_image");
        let feature = setup.feature().expect("the feature");

        assert_eq!(vec![DMA_BUF.to_string()], feature.supported_importable_external_image_types());
        assert!(feature.supported_exportable_external_image_types().is_empty());
        assert!(feature.supported_importable_external_semaphore_types().is_empty());
        assert!(feature.supported_exportable_external_semaphore_types().is_empty());
        assert_eq!(
            vec![PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm],
            feature.get_supported_formats_for_external_memory_type(DMA_BUF)
        );
        assert!(feature.get_supported_formats_for_external_memory_type("Other").is_empty());
        assert_eq!(
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC,
            feature.get_synchronization_capabilities(DMA_BUF)
        );
        assert_eq!(
            CompositionGpuImportedImageSynchronizationCapabilities::default(),
            feature.get_synchronization_capabilities("Other")
        );
        assert_eq!(None, feature.device_luid());
        assert_eq!(None, feature.device_uuid());
    }

    #[test]
    fn what_only_the_extensions_of_open_gl_offer_is_refused_without_them() {
        let setup = setup(IMPORT, "GL_OES_EGL_image");
        let feature = setup.feature().expect("the feature");
        let format = PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm;

        assert_eq!("Specified method is not supported.", message(feature.create_image(DMA_BUF, PixelSize::new(1, 1), format)));
        assert_eq!("Specified method is not supported.", message(feature.create_image("Other", PixelSize::new(1, 1), format)));
        assert_eq!("Specified method is not supported.", message(feature.create_semaphore("Other")));

        let other: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(3, Some("Other")));
        assert_eq!("Other is not supported", message(feature.import_image(other.clone(), properties(None))));
        assert_eq!("Other is not supported", message(feature.import_semaphore(other)));
        let unnamed: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(3, None));
        assert_eq!(" is not supported", message(feature.import_semaphore(unnamed)));
    }

    #[test]
    fn the_formats_are_not_enumerated_without_the_modifiers_extension() {
        let setup = setup(IMPORT, "GL_OES_EGL_image");
        with(|egl| egl.formats = vec![1]);

        assert_eq!(None, setup.feature().expect("the feature").supported_dma_buf_formats());
        assert_eq!(0, with(|egl| egl.format_queries));
    }

    #[test]
    fn the_formats_are_not_enumerated_without_the_query_entry_points() {
        for missing in ["eglQueryDmaBufFormatsEXT", "eglQueryDmaBufModifiersEXT"] {
            let setup = setup_without(IMPORT_WITH_MODIFIERS, "GL_OES_EGL_image", &[missing]);
            with(|egl| egl.formats = vec![1]);

            assert_eq!(None, setup.feature().expect("the feature").supported_dma_buf_formats());
        }
    }

    #[test]
    fn a_display_without_formats_enumerates_none() {
        let setup = setup(IMPORT_WITH_MODIFIERS, "GL_OES_EGL_image");

        assert_eq!(None, setup.feature().expect("the feature").supported_dma_buf_formats());
    }

    #[test]
    fn the_formats_are_enumerated_once_with_the_modifiers_a_texture_can_sample() {
        let setup = setup(IMPORT_WITH_MODIFIERS, "GL_OES_EGL_image");
        with(|egl| {
            // The format 3 has no entry: the query of its modifiers fails.
            egl.formats = vec![1, 2, 3, 4];
            // The second modifier is external only.
            egl.modifiers.insert(1, vec![(10, 0), (11, 1), (0x1_0000_0002, 0)]);
            egl.modifiers.insert(2, Vec::new());
            egl.modifiers.insert(4, vec![(40, 1)]);
        });
        let feature = setup.feature().expect("the feature");

        let expected = vec![
            PlatformGraphicsDrmFormat::new(1, 10),
            PlatformGraphicsDrmFormat::new(1, 0x1_0000_0002),
            PlatformGraphicsDrmFormat::new(2, PlatformGraphicsExternalImageDmaBufProperties::DRM_MODIFIER_INVALID),
        ];
        assert_eq!(Some(expected.clone()), feature.supported_dma_buf_formats());
        // The count and the formats: two queries, which are not repeated.
        assert_eq!(2, with(|egl| egl.format_queries));
        assert_eq!(Some(expected), feature.supported_dma_buf_formats());
        assert_eq!(2, with(|egl| egl.format_queries));
    }

    #[test]
    fn an_import_without_dma_buf_properties_or_with_too_many_planes_is_refused() {
        let setup = setup(IMPORT, "GL_OES_EGL_image");
        let feature = setup.feature().expect("the feature");

        assert_eq!(
            "DmaBufProperties must be set for dma-buf imports",
            message(feature.import_image(dma_buf_handle(7), properties(None)))
        );

        let five_planes = PlatformGraphicsExternalImageDmaBufProperties { plane_count: 5, ..Default::default() };
        assert_eq!(
            "Specified argument was out of the range of valid values. (Parameter 'plane')",
            message(feature.import_image(dma_buf_handle(7), properties(Some(five_planes))))
        );
        assert!(with(|egl| egl.image_attribs.is_empty()));
        assert!(setup.gl.calls().is_empty());
    }

    #[test]
    fn an_image_egl_does_not_create_is_refused() {
        let setup = setup(IMPORT, "GL_OES_EGL_image");
        with(|egl| egl.image_handle = 0);
        let dma_buf = PlatformGraphicsExternalImageDmaBufProperties::default();

        assert_eq!(
            "eglCreateImageKHR failed to import the dma-buf",
            message(setup.feature().expect("the feature").import_image(dma_buf_handle(7), properties(Some(dma_buf))))
        );
        assert!(setup.gl.calls().is_empty());
    }

    #[test]
    fn a_single_plane_is_described_by_the_handle_and_bound_to_a_texture() {
        let setup = setup(IMPORT_WITH_MODIFIERS, "GL_OES_EGL_image");
        setup.gl.set_integer(GL_TEXTURE_BINDING_2D, 5);
        let dma_buf = PlatformGraphicsExternalImageDmaBufProperties {
            drm_format: 0x3432_5241,
            drm_modifier: PlatformGraphicsExternalImageDmaBufProperties::DRM_MODIFIER_INVALID,
            ..Default::default()
        };
        let properties = properties(Some(dma_buf));

        let texture =
            setup.feature().expect("the feature").import_image(dma_buf_handle(7), properties.clone()).expect("a texture");

        // The invalid modifier stands for the implicit layout: no modifier attributes.
        let expected = vec![
            EGL_WIDTH,
            640,
            EGL_HEIGHT,
            480,
            EGL_LINUX_DRM_FOURCC_EXT,
            0x3432_5241,
            EGL_DMA_BUF_PLANE0_FD_EXT,
            7,
            EGL_DMA_BUF_PLANE0_OFFSET_EXT,
            16,
            EGL_DMA_BUF_PLANE0_PITCH_EXT,
            0,
        ];
        assert_eq!(vec![expected], with(|egl| egl.image_attribs.clone()));

        let id = texture.texture_id();
        assert_ne!(0, id);
        assert_eq!(
            vec![
                "glGenTextures(1)".to_string(),
                format!("glBindTexture({GL_TEXTURE_2D},{id})"),
                format!("glEGLImageTargetTexture2DOES({GL_TEXTURE_2D},77)"),
                format!("glTexParameteri({GL_TEXTURE_2D},{GL_TEXTURE_MIN_FILTER},{GL_LINEAR})"),
                format!("glTexParameteri({GL_TEXTURE_2D},{GL_TEXTURE_MAG_FILTER},{GL_LINEAR})"),
                format!("glBindTexture({GL_TEXTURE_2D},5)"),
            ],
            setup.gl.calls()
        );
        assert_eq!(GL_RGBA8, texture.internal_format());
        assert_eq!(GL_TEXTURE_2D, texture.texture_type());
        assert_eq!(properties, texture.properties());

        // Disposing deletes the texture and destroys the image, once.
        setup.gl.clear_calls();
        texture.dispose();
        texture.dispose();
        assert_eq!(vec![format!("glDeleteTextures({id})")], setup.gl.calls());
        assert_eq!(vec![77], with(|egl| egl.destroyed_images.clone()));
        assert_eq!(0, texture.texture_id());
    }

    #[test]
    fn the_planes_are_described_by_the_properties_with_the_modifier_in_two_halves() {
        let setup = setup(IMPORT_WITH_MODIFIERS, "GL_OES_EGL_image");
        let dma_buf = PlatformGraphicsExternalImageDmaBufProperties {
            drm_format: 0x3231_564E,
            drm_modifier: 0x0100_0000_0000_0002,
            plane_count: 2,
            plane_fds: Some(vec![8, 9]),
            plane_strides: Some(vec![640, 320]),
            plane_offsets: Some(vec![0, 4096]),
        };

        setup.feature().expect("the feature").import_image(dma_buf_handle(7), properties(Some(dma_buf))).expect("a texture");

        let expected = vec![
            EGL_WIDTH,
            640,
            EGL_HEIGHT,
            480,
            EGL_LINUX_DRM_FOURCC_EXT,
            0x3231_564E,
            EGL_DMA_BUF_PLANE0_FD_EXT,
            8,
            EGL_DMA_BUF_PLANE0_OFFSET_EXT,
            0,
            EGL_DMA_BUF_PLANE0_PITCH_EXT,
            640,
            EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT,
            2,
            EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT,
            0x0100_0000,
            EGL_DMA_BUF_PLANE1_FD_EXT,
            9,
            EGL_DMA_BUF_PLANE1_OFFSET_EXT,
            4096,
            EGL_DMA_BUF_PLANE1_PITCH_EXT,
            320,
            EGL_DMA_BUF_PLANE1_MODIFIER_LO_EXT,
            2,
            EGL_DMA_BUF_PLANE1_MODIFIER_HI_EXT,
            0x0100_0000,
        ];
        assert_eq!(vec![expected], with(|egl| egl.image_attribs.clone()));
    }

    #[test]
    fn a_modifier_is_not_passed_without_the_modifiers_extension() {
        let setup = setup(IMPORT, "GL_OES_EGL_image");
        let dma_buf = PlatformGraphicsExternalImageDmaBufProperties { drm_modifier: 2, ..Default::default() };

        setup.feature().expect("the feature").import_image(dma_buf_handle(7), properties(Some(dma_buf))).expect("a texture");

        let attribs = with(|egl| egl.image_attribs[0].clone());
        assert!(!attribs.contains(&EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT));
        assert!(!attribs.contains(&EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT));
    }

    #[test]
    fn an_image_open_gl_does_not_bind_is_destroyed_with_its_texture() {
        let setup = setup(IMPORT, "GL_OES_EGL_image");
        setup.gl.set_integer(GL_TEXTURE_BINDING_2D, 5);
        setup.gl.set_error(GL_INVALID_OPERATION);
        let dma_buf = PlatformGraphicsExternalImageDmaBufProperties::default();

        let error = setup
            .feature()
            .expect("the feature")
            .import_image(dma_buf_handle(7), properties(Some(dma_buf)))
            .err()
            .expect("an error");

        assert_eq!(Some(GL_INVALID_OPERATION), error.error_code());
        assert!(error.message().starts_with("glEGLImageTargetTexture2DOES failed with error"));
        let calls = setup.gl.calls();
        assert_eq!(Some(&format!("glBindTexture({GL_TEXTURE_2D},5)")), calls.iter().rev().nth(1));
        assert!(calls.last().expect("a call").starts_with("glDeleteTextures("));
        assert!(!calls.iter().any(|call| call.starts_with("glTexParameteri")));
        assert_eq!(vec![77], with(|egl| egl.destroyed_images.clone()));
    }

    #[test]
    fn leased_dma_buf_texture_retires_after_dispose_through_queue() {
        use ferroui_rendering_contracts::platform::LeasedPlatformHandle;
        use ferroui_rendering_contracts::rendering::composition::frames::*;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use std::time::Duration;

        struct DropFlag(Arc<AtomicUsize>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let setup = setup(IMPORT, "GL_OES_EGL_image");
        let drops = Arc::new(AtomicUsize::new(0));
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let frame = budget
            .lease(
                FrameMetadata {
                    identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
                    width: 640,
                    height: 480,
                    visible: FrameRegion { x: 0, y: 0, width: 640, height: 480 },
                    format: FrameFormat::Bgra8,
                    color: FrameColor::Srgb,
                    alpha: FrameAlpha::Opaque,
                    rotation: FrameRotation::None,
                    mirrored: false,
                    top_left_origin: true,
                    timestamp: Duration::ZERO,
                    device: None,
                    device_generation: setup.context.shared_frame_context_generation(),
                    planes: vec![FramePlane { offset: 0, stride: 640 * 4, length: 640 * 480 * 4 }],
                    retained_bytes: 640 * 480 * 4,
                },
                DropFlag(drops.clone()),
            )
            .unwrap();
        let handle: Rc<dyn IPlatformHandle> = Rc::new(LeasedPlatformHandle::new(
            7,
            Some(KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR),
            frame.clone(),
        ));
        let dma_buf = PlatformGraphicsExternalImageDmaBufProperties::default();
        let texture = setup
            .feature()
            .expect("the feature")
            .import_image(handle, properties(Some(dma_buf)))
            .expect("leased dma-buf texture");

        let kept = texture.acquire_frame_lease(frame).expect("acquire_frame_lease succeeds");
        texture.dispose();
        drop(texture);

        // Must stay alive while the acquired frame lease is still held.
        assert_eq!(0, drops.load(Ordering::SeqCst));
        assert!(with(|egl| egl.destroyed_images.is_empty()));

        drop(kept);
        // Retirement is queued on the owning GL context until poll_pending_gpu_work runs.
        assert_eq!(0, drops.load(Ordering::SeqCst));
        setup.context.poll_pending_gpu_work();
        assert_eq!(1, drops.load(Ordering::SeqCst));
        assert_eq!(vec![77], with(|egl| egl.destroyed_images.clone()));
    }

    #[test]
    fn android_hardware_buffer_is_advertised_when_extensions_and_entry_points_present() {
        let env = setup(IMPORT_AHB, "GL_OES_EGL_image");
        let feature = env.feature().expect("AHB external objects feature");
        assert!(feature.supported_importable_external_image_types().contains(&AHB.to_owned()));
        assert_eq!(
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC,
            feature.get_synchronization_capabilities(AHB)
        );

        // Missing entry point disables AHB advertisement.
        let without_proc = setup_without(IMPORT_AHB, "GL_OES_EGL_image", &["eglGetNativeClientBufferANDROID"]);
        assert!(without_proc.feature().is_none());

        // Missing GL_OES_EGL_image disables AHB advertisement.
        let without_gl_ext = setup(IMPORT_AHB, "");
        assert!(without_gl_ext.feature().is_none());
    }

    #[test]
    fn android_hardware_buffer_rejects_null_handle_and_non_positive_dimensions() {
        let setup = setup(IMPORT_AHB, "GL_OES_EGL_image");
        let feature = setup.feature().expect("AHB feature");

        let null_err = message(feature.import_image(Rc::new(PlatformHandle::new(0, Some(AHB))), properties(None)));
        assert!(null_err.contains("must not be null"), "got: {null_err}");

        let zero_props = PlatformGraphicsExternalImageProperties { width: 0, height: 100, ..Default::default() };
        let dim_err = message(feature.import_image(Rc::new(PlatformHandle::new(0x1234, Some(AHB))), zero_props));
        assert!(dim_err.contains("must be positive"), "got: {dim_err}");
    }

    #[test]
    fn leased_android_hardware_buffer_imports_binds_and_retires_through_queue() {
        use ferroui_rendering_contracts::platform::LeasedPlatformHandle;
        use ferroui_rendering_contracts::rendering::composition::frames::*;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use std::time::Duration;

        struct DropFlag(Arc<AtomicUsize>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let setup = setup(IMPORT_AHB, "GL_OES_EGL_image");
        let drops = Arc::new(AtomicUsize::new(0));
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let frame = budget
            .lease(
                FrameMetadata {
                    identity: FrameIdentity { source: 2, generation: 1, sequence: 1 },
                    width: 320,
                    height: 240,
                    visible: FrameRegion { x: 0, y: 0, width: 320, height: 240 },
                    format: FrameFormat::Rgba8,
                    color: FrameColor::Srgb,
                    alpha: FrameAlpha::Premultiplied,
                    rotation: FrameRotation::None,
                    mirrored: false,
                    top_left_origin: true,
                    timestamp: Duration::ZERO,
                    device: None,
                    device_generation: setup.context.shared_frame_context_generation(),
                    planes: vec![FramePlane { offset: 0, stride: 320 * 4, length: 320 * 240 * 4 }],
                    retained_bytes: 320 * 240 * 4,
                },
                DropFlag(drops.clone()),
            )
            .unwrap();
        let fake_ahb: isize = 0x1000_2000;
        let handle: Rc<dyn IPlatformHandle> =
            Rc::new(LeasedPlatformHandle::new(fake_ahb, Some(AHB), frame.clone()));
        let props = PlatformGraphicsExternalImageProperties {
            width: 320,
            height: 240,
            format: PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
            top_left_origin: true,
            ..Default::default()
        };

        let texture = setup
            .feature()
            .expect("AHB feature")
            .import_image(handle, props)
            .expect("leased AHB texture");

        assert_eq!(vec![fake_ahb], with(|egl| egl.ahb_buffers.clone()));
        assert_eq!(vec![EGL_NATIVE_BUFFER_ANDROID], with(|egl| egl.image_targets.clone()));
        assert_eq!(vec![vec![EGL_IMAGE_PRESERVED_KHR, EGL_TRUE]], with(|egl| egl.image_attribs.clone()));

        let kept = texture.acquire_frame_lease(frame).expect("acquire_frame_lease succeeds");
        texture.dispose();
        drop(texture);

        // Must stay alive while the acquired frame lease is still held.
        assert_eq!(0, drops.load(Ordering::SeqCst));
        assert!(with(|egl| egl.destroyed_images.is_empty()));

        drop(kept);
        // Retirement is deferred until poll_pending_gpu_work runs on the owning GL context.
        assert_eq!(0, drops.load(Ordering::SeqCst));
        setup.context.poll_pending_gpu_work();
        assert_eq!(1, drops.load(Ordering::SeqCst));
        assert_eq!(vec![77], with(|egl| egl.destroyed_images.clone()));
    }
}
