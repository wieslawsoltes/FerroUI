use crate::entry_points::{gl_entry_points, GetProcAddress};
use crate::OpenGlError;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::rc::Rc;

/// The entry points of EGL the framework itself calls.
///
/// The interface is built from a loader of entry points
/// ([`EglInterface::new`]), or from the EGL library of the system, loaded by
/// name, whose `eglGetProcAddress` resolves them
/// ([`EglInterface::from_library`], [`EglInterface::new_default`]). It is
/// their addresses, for any thread.
#[derive(Clone)]
pub struct EglInterface {
    egl: EglEntryPoints,
}

gl_entry_points! {
    table EglEntryPoints for EglInterface.egl(get, info: ());

    required safe pub fn get_error() -> i32 = get("eglGetError");

    required safe pub fn get_display(native_display: isize) -> isize = get("eglGetDisplay");

    optional unsafe pub fn get_platform_display_ext_native(platform: i32, native_display: isize, attrs: *const i32) -> isize
        = get("eglGetPlatformDisplayEXT");

    required unsafe pub fn initialize_native(display: isize, major: *mut i32, minor: *mut i32) -> u32
        = get("eglInitialize");

    required safe pub fn terminate(display: isize) = get("eglTerminate");

    required unsafe pub fn get_proc_address(proc: *const c_char) -> *const c_void = get("eglGetProcAddress");

    required safe pub(crate) fn bind_api_native(api: i32) -> u32 = get("eglBindAPI");

    required safe pub fn query_api() -> i32 = get("eglQueryAPI");

    required unsafe pub fn choose_config_native(
        display: isize,
        attribs: *const i32,
        configs: *mut isize,
        config_size: i32,
        num_configs: *mut i32
    ) -> u32 = get("eglChooseConfig");

    required unsafe pub fn create_context_native(display: isize, config: isize, share: isize, attrs: *const i32) -> isize
        = get("eglCreateContext");

    required safe pub(crate) fn destroy_context_native(display: isize, context: isize) -> u32 = get("eglDestroyContext");

    required unsafe pub fn create_pbuffer_surface_native(display: isize, config: isize, attrs: *const i32) -> isize
        = get("eglCreatePbufferSurface");

    required safe pub(crate) fn make_current_native(display: isize, draw: isize, read: isize, context: isize) -> u32
        = get("eglMakeCurrent");

    required safe pub fn get_current_context() -> isize = get("eglGetCurrentContext");

    required safe pub fn get_current_display() -> isize = get("eglGetCurrentDisplay");

    required safe pub fn get_current_surface(read_draw: i32) -> isize = get("eglGetCurrentSurface");

    required safe pub fn destroy_surface(display: isize, surface: isize) = get("eglDestroySurface");

    required safe pub fn swap_buffers(display: isize, surface: isize) = get("eglSwapBuffers");

    // The same entry point with its result: what partial presentation checks.
    required safe pub(crate) fn swap_buffers_checked_native(display: isize, surface: isize) -> u32
        = get("eglSwapBuffers");

    required unsafe pub(crate) fn query_surface_native(display: isize, surface: isize, attribute: i32, value: *mut i32)
        -> u32 = get("eglQuerySurface");

    // EGL_KHR_partial_update
    optional unsafe pub(crate) fn set_damage_region_khr_native(
        display: isize,
        surface: isize,
        rects: *const i32,
        count: i32
    ) -> u32 = get("eglSetDamageRegionKHR");

    // EGL_KHR_swap_buffers_with_damage
    optional unsafe pub(crate) fn swap_buffers_with_damage_khr_native(
        display: isize,
        surface: isize,
        rects: *const i32,
        count: i32
    ) -> u32 = get("eglSwapBuffersWithDamageKHR");

    // EGL_EXT_swap_buffers_with_damage
    optional unsafe pub(crate) fn swap_buffers_with_damage_ext_native(
        display: isize,
        surface: isize,
        rects: *const i32,
        count: i32
    ) -> u32 = get("eglSwapBuffersWithDamageEXT");

    required safe pub(crate) fn swap_interval_native(display: isize, interval: i32) -> u32 = get("eglSwapInterval");

    required unsafe pub fn create_window_surface_native(display: isize, config: isize, window: isize, attrs: *const i32) -> isize
        = get("eglCreateWindowSurface");

    required safe pub fn bind_tex_image(display: isize, surface: isize, buffer: i32) -> i32 = get("eglBindTexImage");

    required unsafe pub fn get_config_attrib_native(display: isize, config: isize, attr: i32, rv: *mut i32) -> u32
        = get("eglGetConfigAttrib");

    required safe pub(crate) fn wait_gl_native() -> u32 = get("eglWaitGL");

    required safe pub(crate) fn wait_client_native() -> u32 = get("eglWaitClient");

    required safe pub(crate) fn wait_native_native(engine: i32) -> u32 = get("eglWaitNative");

    required safe pub fn query_string_native(display: isize, i: i32) -> *const c_char = get("eglQueryString");

    required unsafe pub fn create_pbuffer_from_client_buffer_ptr(
        display: isize,
        buftype: i32,
        buffer: isize,
        config: isize,
        attrib_list: *const i32
    ) -> isize = get("eglCreatePbufferFromClientBuffer");

    optional unsafe pub fn query_display_attrib_ext_native(display: isize, attr: i32, res: *mut isize) -> u32
        = get("eglQueryDisplayAttribEXT");

    optional unsafe pub fn query_device_attrib_ext_native(display: isize, attr: i32, res: *mut isize) -> u32
        = get("eglQueryDeviceAttribEXT");

    // EGL_KHR_image_base
    optional unsafe pub fn create_image_khr_native(
        display: isize,
        context: isize,
        target: i32,
        client_buffer: isize,
        attribs: *const i32
    ) -> isize = get("eglCreateImageKHR");

    optional safe pub(crate) fn destroy_image_khr_native(display: isize, image: isize) -> u32 = get("eglDestroyImageKHR");

    // EGL_ANDROID_get_native_client_buffer
    optional unsafe pub fn get_native_client_buffer_android_native(buffer: *const c_void) -> isize
        = get("eglGetNativeClientBufferANDROID");

    // EGL_EXT_image_dma_buf_import_modifiers
    optional unsafe pub fn query_dma_buf_formats_ext_native(
        display: isize,
        max_formats: i32,
        formats: *mut i32,
        num_formats: *mut i32
    ) -> u32 = get("eglQueryDmaBufFormatsEXT");

    // The flags behind `external_only` are EGL booleans (four bytes each), which is what the
    // entry point writes; the original declares the pointer as a pointer to one-byte booleans.
    optional unsafe pub fn query_dma_buf_modifiers_ext_native(
        display: isize,
        format: i32,
        max_modifiers: i32,
        modifiers: *mut u64,
        external_only: *mut u32,
        num_modifiers: *mut i32
    ) -> u32 = get("eglQueryDmaBufModifiersEXT");
}

/// The pointer of an optional attribute list: null for no list.
fn attrs_ptr(attrs: Option<&[i32]>) -> *const i32 {
    attrs.map_or(ptr::null(), <[i32]>::as_ptr)
}

/// The library `EglInterface()` loads (`Load()`): the EGL library of Linux or
/// of Android; another system has none.
fn default_library() -> Result<&'static str, OpenGlError> {
    if cfg!(target_os = "linux") {
        Ok("libEGL.so.1")
    } else if cfg!(target_os = "android") {
        Ok("libEGL.so")
    } else {
        // The message of `PlatformNotSupportedException`.
        Err(OpenGlError::new("Operation is not supported on this platform."))
    }
}

/// The signature of `eglGetProcAddress`.
type EglGetProcAddress = unsafe extern "system" fn(*const c_char) -> *const c_void;

/// Loads `library` and returns a loader that resolves a name with its
/// `eglGetProcAddress` (`Load(string library)`).
fn load(library: &str) -> Result<GetProcAddress, OpenGlError> {
    let Some(handle) = native_library::load(library) else {
        // The message of the `DllNotFoundException` of `NativeLibrary.Load`.
        return Err(OpenGlError::new(format!(
            "Unable to load shared library '{library}' or one of its dependencies."
        )));
    };
    let address = native_library::export(handle, "eglGetProcAddress");
    if address.is_null() {
        return Err(OpenGlError::new(format!("{library} doesn't expose eglGetProcAddress")));
    }
    // SAFETY: the address is that of the export `eglGetProcAddress` of an EGL library,
    // whose C declaration is the signature of the type.
    let get_proc_address = unsafe { std::mem::transmute::<*const c_void, EglGetProcAddress>(address) };
    Ok(Rc::new(move |name: &str| -> *const c_void {
        let Ok(name) = CString::new(name) else {
            return ptr::null();
        };
        // SAFETY: the function is `eglGetProcAddress` of a library that stays loaded; the
        // name is a terminated string that lives for the call.
        unsafe { get_proc_address(name.as_ptr()) }
    }))
}

/// A shared library of the system loaded by name and its exports: what
/// `NativeLibrary.Load` and `NativeLibrary.TryGetExport` of the runtime of
/// the original do. A library is never unloaded.
mod native_library {
    use std::ffi::c_void;

    /// The library `name`; `None` when it cannot be loaded.
    #[cfg(all(unix, not(target_os = "emscripten")))]
    pub(super) fn load(name: &str) -> Option<usize> {
        let name = std::ffi::CString::new(name).ok()?;
        // SAFETY: the name is a terminated string; the handle is never closed.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        (!handle.is_null()).then_some(handle as usize)
    }

    /// The address of the export `name` of a library `load` returned; null
    /// when it has none.
    #[cfg(all(unix, not(target_os = "emscripten")))]
    pub(super) fn export(library: usize, name: &str) -> *const c_void {
        let Ok(name) = std::ffi::CString::new(name) else {
            return std::ptr::null();
        };
        // SAFETY: the handle is one `dlopen` returned and is never closed; the name is a
        // terminated string that lives for the call.
        unsafe { libc::dlsym(library as *mut c_void, name.as_ptr()).cast_const() }
    }

    #[cfg(windows)]
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const std::ffi::c_char) -> *mut c_void;
    }

    /// The library `name`; `None` when it cannot be loaded.
    #[cfg(windows)]
    pub(super) fn load(name: &str) -> Option<usize> {
        if name.contains('\0') {
            return None;
        }
        let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: the name is a terminated wide string; the module is never freed.
        let module = unsafe { LoadLibraryW(name.as_ptr()) };
        (!module.is_null()).then_some(module as usize)
    }

    /// The address of the export `name` of a library `load` returned; null
    /// when it has none.
    #[cfg(windows)]
    pub(super) fn export(library: usize, name: &str) -> *const c_void {
        let Ok(name) = std::ffi::CString::new(name) else {
            return std::ptr::null();
        };
        // SAFETY: the module is one `LoadLibraryW` returned and is never freed; the name is
        // a terminated string that lives for the call.
        unsafe { GetProcAddress(library as *mut c_void, name.as_ptr()).cast_const() }
    }

    /// A system without shared libraries (the browser): nothing can be
    /// loaded.
    #[cfg(not(any(all(unix, not(target_os = "emscripten")), windows)))]
    pub(super) fn load(_name: &str) -> Option<usize> {
        None
    }

    #[cfg(not(any(all(unix, not(target_os = "emscripten")), windows)))]
    pub(super) fn export(_library: usize, _name: &str) -> *const c_void {
        std::ptr::null()
    }
}

impl EglInterface {
    /// Resolves the entry points with `get_proc_address`.
    ///
    /// # Safety
    /// For a name, the loader must return either null or the address of the
    /// EGL entry point of that name, and the entry points must stay valid
    /// for as long as the interface is used. An attribute list passed to an
    /// entry point must be terminated with `EGL_NONE`, as EGL requires.
    ///
    /// # Panics
    /// Panics when a required entry point cannot be resolved; see
    /// [`EglInterface::try_new`].
    pub unsafe fn new(get_proc_address: &GetProcAddress) -> Self {
        // SAFETY: the caller upholds the contract of the loader.
        unsafe { Self::try_new(get_proc_address) }.unwrap_or_else(|error| panic!("{error}"))
    }

    /// Resolves the entry points with `get_proc_address`; fails when a
    /// required one cannot be resolved.
    ///
    /// # Safety
    /// See [`EglInterface::new`].
    pub unsafe fn try_new(get_proc_address: &GetProcAddress) -> Result<Self, OpenGlError> {
        Ok(Self { egl: EglEntryPoints::load(get_proc_address, &())? })
    }

    /// Loads the EGL library `library` of the system by name and resolves the
    /// entry points with its `eglGetProcAddress` (`EglInterface(string library)`).
    /// Fails when the library cannot be loaded or does not export
    /// `eglGetProcAddress`, or a required entry point cannot be resolved.
    pub fn from_library(library: &str) -> Result<Self, OpenGlError> {
        let get_proc_address = load(library)?;
        // SAFETY: the loader asks `eglGetProcAddress` of the library, which returns null or
        // the address of the entry point of that name; the library is never unloaded, so
        // the entry points stay valid.
        unsafe { Self::try_new(&get_proc_address) }
    }

    /// The EGL library of the system (`EglInterface()`): `libEGL.so.1` on
    /// Linux, `libEGL.so` on Android. Fails on another system, and as
    /// [`from_library`](Self::from_library) does.
    pub fn new_default() -> Result<Self, OpenGlError> {
        Self::from_library(default_library()?)
    }

    /// `eglGetPlatformDisplayEXT`.
    pub fn get_platform_display_ext(&self, platform: i32, native_display: isize, attrs: Option<&[i32]>) -> isize {
        // SAFETY: the attribute list is null or a terminated list (see `new`).
        unsafe { self.get_platform_display_ext_native(platform, native_display, attrs_ptr(attrs)) }
    }

    /// Whether the library has `eglGetPlatformDisplayEXT`.
    pub fn is_get_platform_display_ext_available(&self) -> bool {
        self.is_get_platform_display_ext_native_available()
    }

    /// `eglInitialize`: the version of EGL is written to `major` and `minor`.
    pub fn initialize(&self, display: isize, major: &mut i32, minor: &mut i32) -> bool {
        // SAFETY: both pointers are valid for the one value written.
        unsafe { self.initialize_native(display, major, minor) != 0 }
    }

    /// `eglBindAPI`.
    pub fn bind_api(&self, api: i32) -> bool {
        self.bind_api_native(api) != 0
    }

    /// `eglChooseConfig` for one configuration: the first match is written to
    /// `surface_config` and the number of matches to `choosen_config`.
    pub fn choose_config(
        &self,
        display: isize,
        attribs: &[i32],
        surface_config: &mut isize,
        num_configs: i32,
        choosen_config: &mut i32,
    ) -> bool {
        // SAFETY: the attribute list is terminated (see `new`); EGL writes at most
        // `num_configs` configurations, and the caller passes the number `surface_config`
        // holds, which is one.
        unsafe { self.choose_config_native(display, attribs.as_ptr(), surface_config, num_configs.min(1), choosen_config) != 0 }
    }

    /// Returns all configs matching the attribute list. Pass no `configs` to
    /// query the available config count first. Some drivers (notably nvidia)
    /// expose multiple indistinguishable configs where only a subset is
    /// actually usable, so callers need to enumerate and probe them.
    pub fn choose_configs(
        &self,
        display: isize,
        attribs: &[i32],
        configs: Option<&mut [isize]>,
        config_size: i32,
        num_configs: &mut i32,
    ) -> bool {
        let (ptr, len) = match configs {
            Some(configs) => (configs.as_mut_ptr(), configs.len() as i32),
            None => (ptr::null_mut(), 0),
        };
        // SAFETY: the attribute list is terminated (see `new`); EGL writes no more
        // configurations than the buffer holds.
        unsafe { self.choose_config_native(display, attribs.as_ptr(), ptr, config_size.min(len), num_configs) != 0 }
    }

    /// `eglCreateContext`.
    pub fn create_context(&self, display: isize, config: isize, share: isize, attrs: &[i32]) -> isize {
        // SAFETY: the attribute list is terminated (see `new`).
        unsafe { self.create_context_native(display, config, share, attrs.as_ptr()) }
    }

    /// `eglDestroyContext`.
    pub fn destroy_context(&self, display: isize, context: isize) -> bool {
        self.destroy_context_native(display, context) != 0
    }

    /// `eglCreatePbufferSurface`.
    pub fn create_pbuffer_surface(&self, display: isize, config: isize, attrs: Option<&[i32]>) -> isize {
        // SAFETY: the attribute list is null or a terminated list (see `new`).
        unsafe { self.create_pbuffer_surface_native(display, config, attrs_ptr(attrs)) }
    }

    /// `eglMakeCurrent`.
    pub fn make_current(&self, display: isize, draw: isize, read: isize, context: isize) -> bool {
        self.make_current_native(display, draw, read, context) != 0
    }

    /// `eglSwapInterval`.
    pub fn swap_interval(&self, display: isize, interval: i32) -> bool {
        self.swap_interval_native(display, interval) != 0
    }

    /// `eglCreateWindowSurface`.
    pub fn create_window_surface(&self, display: isize, config: isize, window: isize, attrs: Option<&[i32]>) -> isize {
        // SAFETY: the attribute list is null or a terminated list (see `new`).
        unsafe { self.create_window_surface_native(display, config, window, attrs_ptr(attrs)) }
    }

    /// `eglGetConfigAttrib`: the value of the attribute is written to `rv`.
    pub fn get_config_attrib(&self, display: isize, config: isize, attr: i32, rv: &mut i32) -> bool {
        // SAFETY: the pointer is valid for the one value written.
        unsafe { self.get_config_attrib_native(display, config, attr, rv) != 0 }
    }

    /// `eglWaitGL`.
    pub fn wait_gl(&self) -> bool {
        self.wait_gl_native() != 0
    }

    /// `eglWaitClient`.
    pub fn wait_client(&self) -> bool {
        self.wait_client_native() != 0
    }

    /// `eglWaitNative`.
    pub fn wait_native(&self, engine: i32) -> bool {
        self.wait_native_native(engine) != 0
    }

    /// `eglSwapBuffers` with its result: `false` when it failed (`get_error` says why).
    pub(crate) fn swap_buffers_checked(&self, display: isize, surface: isize) -> bool {
        self.swap_buffers_checked_native(display, surface) != 0
    }

    /// `eglQuerySurface`: the value of the attribute, `None` when the query failed.
    pub(crate) fn query_surface(&self, display: isize, surface: isize, attribute: i32) -> Option<i32> {
        let mut value = 0;
        // SAFETY: the pointer is valid for the one value written.
        (unsafe { self.query_surface_native(display, surface, attribute, &mut value) } != 0).then_some(value)
    }

    /// `eglSetDamageRegionKHR` with `count` rectangles of four values each in `rects`.
    ///
    /// # Panics
    /// Panics when `rects` holds fewer than `count` rectangles.
    pub(crate) fn set_damage_region_khr(&self, display: isize, surface: isize, rects: &[i32], count: i32) -> bool {
        assert!(rects.len() >= count as usize * 4);
        // SAFETY: the slice holds the rectangles the count names (checked above).
        unsafe { self.set_damage_region_khr_native(display, surface, rects.as_ptr(), count) != 0 }
    }

    /// Whether the library has `eglSetDamageRegionKHR`.
    pub(crate) fn is_set_damage_region_khr_available(&self) -> bool {
        self.is_set_damage_region_khr_native_available()
    }

    /// `eglSwapBuffersWithDamageKHR` with `count` rectangles of four values each in `rects`.
    ///
    /// # Panics
    /// Panics when `rects` holds fewer than `count` rectangles.
    pub(crate) fn swap_buffers_with_damage_khr(
        &self,
        display: isize,
        surface: isize,
        rects: &[i32],
        count: i32,
    ) -> bool {
        assert!(rects.len() >= count as usize * 4);
        // SAFETY: the slice holds the rectangles the count names (checked above).
        unsafe { self.swap_buffers_with_damage_khr_native(display, surface, rects.as_ptr(), count) != 0 }
    }

    /// Whether the library has `eglSwapBuffersWithDamageKHR`.
    pub(crate) fn is_swap_buffers_with_damage_khr_available(&self) -> bool {
        self.is_swap_buffers_with_damage_khr_native_available()
    }

    /// `eglSwapBuffersWithDamageEXT` with `count` rectangles of four values each in `rects`.
    ///
    /// # Panics
    /// Panics when `rects` holds fewer than `count` rectangles.
    pub(crate) fn swap_buffers_with_damage_ext(
        &self,
        display: isize,
        surface: isize,
        rects: &[i32],
        count: i32,
    ) -> bool {
        assert!(rects.len() >= count as usize * 4);
        // SAFETY: the slice holds the rectangles the count names (checked above).
        unsafe { self.swap_buffers_with_damage_ext_native(display, surface, rects.as_ptr(), count) != 0 }
    }

    /// Whether the library has `eglSwapBuffersWithDamageEXT`.
    pub(crate) fn is_swap_buffers_with_damage_ext_available(&self) -> bool {
        self.is_swap_buffers_with_damage_ext_native_available()
    }

    /// `eglQueryString`, `None` when the display has no such string.
    pub fn query_string(&self, display: isize, i: i32) -> Option<String> {
        let rv = self.query_string_native(display, i);
        if rv.is_null() {
            return None;
        }
        // SAFETY: a string EGL returns is terminated and stays valid while the display is.
        Some(unsafe { CStr::from_ptr(rv) }.to_string_lossy().into_owned())
    }

    /// `eglCreatePbufferFromClientBuffer`.
    pub fn create_pbuffer_from_client_buffer(
        &self,
        display: isize,
        buftype: i32,
        buffer: isize,
        config: isize,
        attrib_list: Option<&[i32]>,
    ) -> isize {
        // SAFETY: the attribute list is null or a terminated list (see `new`).
        unsafe { self.create_pbuffer_from_client_buffer_ptr(display, buftype, buffer, config, attrs_ptr(attrib_list)) }
    }

    /// `eglQueryDisplayAttribEXT`: the value of the attribute is written to `res`.
    pub fn query_display_attrib_ext(&self, display: isize, attr: i32, res: &mut isize) -> bool {
        // SAFETY: the pointer is valid for the one value written.
        unsafe { self.query_display_attrib_ext_native(display, attr, res) != 0 }
    }

    /// Whether the library has `eglQueryDisplayAttribEXT`.
    pub fn is_query_display_attrib_ext_available(&self) -> bool {
        self.is_query_display_attrib_ext_native_available()
    }

    /// `eglQueryDeviceAttribEXT`: the value of the attribute is written to `res`.
    pub fn query_device_attrib_ext(&self, display: isize, attr: i32, res: &mut isize) -> bool {
        // SAFETY: the pointer is valid for the one value written.
        unsafe { self.query_device_attrib_ext_native(display, attr, res) != 0 }
    }

    /// Whether the library has `eglQueryDeviceAttribEXT`.
    pub fn is_query_device_attrib_ext_available(&self) -> bool {
        self.is_query_device_attrib_ext_native_available()
    }

    /// `eglCreateImageKHR`.
    pub fn create_image_khr(&self, display: isize, context: isize, target: i32, client_buffer: isize, attribs: &[i32]) -> isize {
        // SAFETY: the attribute list is terminated (see `new`).
        unsafe { self.create_image_khr_native(display, context, target, client_buffer, attribs.as_ptr()) }
    }

    /// Whether the library has `eglCreateImageKHR`.
    pub fn is_create_image_khr_available(&self) -> bool {
        self.is_create_image_khr_native_available()
    }

    /// `eglDestroyImageKHR`.
    pub fn destroy_image_khr(&self, display: isize, image: isize) -> bool {
        self.destroy_image_khr_native(display, image) != 0
    }

    /// Whether the library has `eglDestroyImageKHR`.
    pub fn is_destroy_image_khr_available(&self) -> bool {
        self.is_destroy_image_khr_native_available()
    }

    /// `eglGetNativeClientBufferANDROID`: wraps an `AHardwareBuffer*` as an `EGLClientBuffer`.
    ///
    /// # Safety
    /// `buffer` must be a valid non-null `AHardwareBuffer*` pointer alive for the call.
    pub unsafe fn get_native_client_buffer_android(&self, buffer: *const c_void) -> isize {
        // SAFETY: caller upholds pointer validity.
        unsafe { self.get_native_client_buffer_android_native(buffer) }
    }

    /// Whether the library has `eglGetNativeClientBufferANDROID`.
    pub fn is_get_native_client_buffer_android_available(&self) -> bool {
        self.is_get_native_client_buffer_android_native_available()
    }

    /// `eglQueryDmaBufFormatsEXT`: the number of formats is written to
    /// `num_formats`.
    ///
    /// # Safety
    /// `formats` must be null or valid for `max_formats` values.
    pub unsafe fn query_dma_buf_formats_ext(
        &self,
        display: isize,
        max_formats: i32,
        formats: *mut i32,
        num_formats: &mut i32,
    ) -> bool {
        // SAFETY: the caller upholds the requirement on `formats`.
        unsafe { self.query_dma_buf_formats_ext_native(display, max_formats, formats, num_formats) != 0 }
    }

    /// Whether the library has `eglQueryDmaBufFormatsEXT`.
    pub fn is_query_dma_buf_formats_ext_available(&self) -> bool {
        self.is_query_dma_buf_formats_ext_native_available()
    }

    /// `eglQueryDmaBufModifiersEXT`: the number of modifiers is written to
    /// `num_modifiers`.
    ///
    /// # Safety
    /// `modifiers` and `external_only` must each be null or valid for
    /// `max_modifiers` values.
    pub unsafe fn query_dma_buf_modifiers_ext(
        &self,
        display: isize,
        format: i32,
        max_modifiers: i32,
        modifiers: *mut u64,
        external_only: *mut u32,
        num_modifiers: &mut i32,
    ) -> bool {
        // SAFETY: the caller upholds the requirement on the buffers.
        unsafe {
            self.query_dma_buf_modifiers_ext_native(display, format, max_modifiers, modifiers, external_only, num_modifiers)
                != 0
        }
    }

    /// Whether the library has `eglQueryDmaBufModifiersEXT`.
    pub fn is_query_dma_buf_modifiers_ext_available(&self) -> bool {
        self.is_query_dma_buf_modifiers_ext_native_available()
    }
}

#[cfg(test)]
mod tests {
    // Not ports: the upstream project has no tests of the interface.
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    unsafe extern "system" fn get_error() -> i32 {
        crate::egl::egl_consts::EGL_BAD_ALLOC
    }

    unsafe extern "system" fn bind_api(api: i32) -> u32 {
        (api == 7) as u32
    }

    unsafe extern "system" fn initialize(_display: isize, major: *mut i32, minor: *mut i32) -> u32 {
        // SAFETY: the interface passes valid pointers.
        unsafe {
            *major = 1;
            *minor = 5;
        }
        1
    }

    unsafe extern "system" fn other() {}

    /// A loader that resolves three entry points to functions of this module and every other
    /// required one to a function that is never called; the optional ones are missing.
    fn loader(asked: Rc<RefCell<Vec<String>>>) -> GetProcAddress {
        Rc::new(move |name: &str| {
            asked.borrow_mut().push(name.to_string());
            match name {
                "eglGetError" => get_error as *const c_void,
                "eglBindAPI" => bind_api as *const c_void,
                "eglInitialize" => initialize as *const c_void,
                name if name.ends_with("EXT") || name.ends_with("KHR") => ptr::null(),
                _ => other as *const c_void,
            }
        })
    }

    #[test]
    fn the_entry_points_are_resolved_by_their_names_and_called() {
        let asked = Rc::new(RefCell::new(Vec::new()));
        // SAFETY: the loader returns functions of the declared signatures for the entry
        // points this test calls.
        let egl = unsafe { EglInterface::new(&loader(asked.clone())) };

        assert!(asked.borrow().iter().any(|name| name == "eglChooseConfig"));
        assert_eq!(crate::egl::egl_consts::EGL_BAD_ALLOC, egl.get_error());
        assert!(egl.bind_api(7));
        assert!(!egl.bind_api(8));

        let (mut major, mut minor) = (0, 0);
        assert!(egl.initialize(0, &mut major, &mut minor));
        assert_eq!((1, 5), (major, minor));
    }

    #[test]
    fn missing_optional_entry_points_are_reported() {
        let asked = Rc::new(RefCell::new(Vec::new()));
        // SAFETY: as above.
        let egl = unsafe { EglInterface::new(&loader(asked)) };

        assert!(!egl.is_get_platform_display_ext_available());
        assert!(!egl.is_create_image_khr_available());
        assert!(!egl.is_destroy_image_khr_available());
        assert!(!egl.is_query_dma_buf_formats_ext_available());
    }

    /// The library of `EglInterface()` is the one of Linux or of Android, and
    /// another system has none.
    #[test]
    fn the_default_library_is_the_one_of_the_system() {
        let library = default_library();
        if cfg!(target_os = "linux") {
            assert_eq!(library.unwrap(), "libEGL.so.1");
        } else if cfg!(target_os = "android") {
            assert_eq!(library.unwrap(), "libEGL.so");
        } else {
            assert_eq!(library.err().unwrap().to_string(), "Operation is not supported on this platform.");
        }
    }

    #[test]
    fn a_library_that_does_not_exist_is_an_error_with_its_name() {
        let error = EglInterface::from_library("libferroui-there-is-no-such-library.so.0").err().unwrap();
        assert_eq!(
            error.to_string(),
            "Unable to load shared library 'libferroui-there-is-no-such-library.so.0' or one of its dependencies."
        );
    }

    /// A library that loads but is not an EGL library.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    #[test]
    fn a_library_without_the_loader_of_egl_is_an_error() {
        #[cfg(target_os = "linux")]
        const LIBRARY: &str = "libc.so.6";
        #[cfg(target_os = "macos")]
        const LIBRARY: &str = "libSystem.B.dylib";
        #[cfg(windows)]
        const LIBRARY: &str = "kernel32.dll";

        let error = EglInterface::from_library(LIBRARY).err().unwrap();
        assert_eq!(error.to_string(), format!("{LIBRARY} doesn't expose eglGetProcAddress"));
    }
}
