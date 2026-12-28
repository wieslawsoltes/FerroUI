//! What an application has of OpenGL and EGL itself, by the rules of [`crate::members`]: the display it makes, the contexts of it, and the images and
//! semaphores of other graphics APIs its contexts import.
//!
//! A display and a context are objects of .NET here, for any thread: .NET has their locks, and what the application adds to them. What they do with EGL
//! is FerroUI's: which configuration a display has, how a context is made and what it is current after, and the imports. FerroUI gets the functions of
//! OpenGL and EGL from the tables .NET has, by their names, and calls them on the thread that calls it. A context is known by a handle that does not keep
//! it, since it keeps what is known of its imports; a context that is gone is one that is lost.

use crate::managed::for_call;
use crate::managed_media::give;
use crate::members_interop::dma_buf_of;
use crate::options;
use crate::store;
use ferroui_base::platform::PlatformGraphicsExternalImageProperties;
use ferroui_capi::shim::{self, Fault, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_ERROR, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED};
use ferroui_capi_base::memory::FerroSlice;
use ferroui_capi_base::{enums, opaque, FerroBasePlatformGraphicsDrmFormat};
use ferroui_opengl::egl::{DmaBufImports, EglConfigInfo, EglConfigProbeCallback, EglCurrent, EglDisplayUtils, EglInterface};
use ferroui_opengl::features::{ExternalObjectImportError, ExternalObjectImports, ImportedImage};
use ferroui_opengl::gl_consts::{GL_COMPILE_STATUS, GL_LINK_STATUS};
use ferroui_opengl::{log_of_failure, GetProcAddress, GlBasicInfoInterface, GlProfileType, OpenGlError};
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// A handle of .NET that keeps an object alive, null for none. Who gets one frees it.
pub type Kept = *mut c_void;

/// A handle of .NET that does not keep its object alive. Who gets one frees it.
pub type Weak = *mut c_void;

/// What .NET does for its contexts and tables of functions, each by its handle, on the thread that calls FerroUI.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GlCalls {
    /// The address of a function of OpenGL by its name, 0 for none.
    pub find: unsafe extern "C" fn(functions: *mut c_void, name: *const u8, length: i64) -> isize,
    /// The address of a function of EGL by its name, 0 for none.
    pub find_egl: unsafe extern "C" fn(functions: *mut c_void, name: *const u8, length: i64) -> isize,
    /// The configuration an application chooses among those of a display, 0 for none of them.
    pub probe: unsafe extern "C" fn(callback: *mut c_void, functions: *mut c_void, display: isize, configs: *const isize, count: i64) -> isize,
    /// Whether a context that is there is lost.
    pub is_lost: unsafe extern "C" fn(context: *mut c_void) -> bool,
    /// Makes a context current, and gives the handle of what ends that; 0 for a context that is gone.
    pub ensure_current: unsafe extern "C" fn(context: *mut c_void) -> isize,
    /// Ends that a context is current, and frees the handle.
    pub end: unsafe extern "C" fn(current: *mut c_void),
    /// Has the call that is under way throw what OpenGL or EGL did not do, with the code of the error or -1.
    pub fail: unsafe extern "C" fn(message: *const u8, length: i64, code: i32),
    /// FerroUI has no use for an object any more, whose handle goes with this. Any thread.
    pub release: unsafe extern "C" fn(object: *mut c_void),
}

static CALLS: OnceLock<GlCalls> = OnceLock::new();

/// Sets what .NET does for its contexts and tables of functions. Once, before it has any.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_gl_calls(calls: *const GlCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

fn calls() -> Outcome<&'static GlCalls> {
    for_call(CALLS.get()).ok_or_else(|| shim::fault(FERRO_INVALID_STATE, "no functions of .NET are set"))
}

/// A call of .NET that may run code of .NET, whose exception it throws.
fn call(body: impl FnOnce() -> Outcome<()>) -> FerroStatus {
    let mut status = 0;
    let thrown = store::call(|| status = shim::run(body));
    if thrown == 0 { status } else { thrown }
}

/// What OpenGL or EGL did not do, which .NET has an exception of its own for.
fn failed(error: &OpenGlError) -> Fault {
    if let Some(calls) = for_call(CALLS.get()) {
        let message = error.to_string();
        // SAFETY: the text lives until the call returns.
        unsafe { (calls.fail)(message.as_ptr(), message.len() as i64, error.error_code().unwrap_or(-1)) };
    }
    shim::failed_as(FERRO_ERROR, error)
}

fn not_imported(error: ExternalObjectImportError) -> Fault {
    match &error {
        ExternalObjectImportError::Argument(message) => shim::failed_as(FERRO_INVALID_ARGUMENT, message),
        ExternalObjectImportError::NotSupported(message) => shim::failed_as(FERRO_NOT_SUPPORTED, message),
        ExternalObjectImportError::OpenGl(error) => failed(error),
    }
}

/// The handle of an object of .NET, which this frees. As a number it goes from one thread to another.
struct Held(usize);

impl Held {
    fn handle(&self) -> *mut c_void {
        self.0 as *mut c_void
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if crate::managed::is_process_exiting() {
            return;
        }
        if let (true, Some(calls)) = (self.0 != 0, for_call(CALLS.get())) {
            // SAFETY: .NET gave the function and the handle, which nobody uses after this.
            unsafe { (calls.release)(self.handle()) };
        }
    }
}

/// What finds a function in a table of .NET, for as long as that takes.
fn loader(table: Rc<Held>, find: unsafe extern "C" fn(*mut c_void, *const u8, i64) -> isize) -> GetProcAddress {
    // SAFETY: the name lives until the call returns, and this keeps the table.
    Rc::new(move |name: &str| unsafe { for_call(find)(table.handle(), name.as_ptr(), name.len() as i64) } as *const c_void)
}

/// The functions of EGL .NET has a table of.
fn egl_of(table: Rc<Held>) -> Outcome<EglInterface> {
    // SAFETY: the table of .NET has under each name the function of EGL of that name.
    unsafe { EglInterface::try_new(&loader(table, calls()?.find_egl)) }.map_err(|error| failed(&error))
}

// ---- texts of OpenGL ---------------------------------------------------------------------------------------------------

/// Gives the names of the extensions of the context that is current, with a zero after each, by the functions of OpenGL .NET has found for it. The thread of
/// the context.
///
/// # Safety
/// Each of the first five is the function of OpenGL it is named after, of the context that is current; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_gl_extensions(
    get_integerv: isize,
    get_floatv: isize,
    get_string: isize,
    get_stringi: isize,
    get_error: isize,
    out: *mut FerroSlice,
) -> FerroStatus {
    let mut names = Vec::new();
    let status = shim::run(|| {
        let find: GetProcAddress = Rc::new(move |name: &str| {
            let found = match name {
                "glGetIntegerv" => get_integerv,
                "glGetFloatv" => get_floatv,
                "glGetString" => get_string,
                "glGetStringi" => get_stringi,
                "glGetError" => get_error,
                _ => 0,
            };
            found as *const c_void
        });
        // SAFETY: the caller's.
        let functions = unsafe { GlBasicInfoInterface::try_new(&find) }.map_err(|error| shim::failed_as(FERRO_INVALID_ARGUMENT, &error))?;
        for name in functions.get_extensions() {
            names.extend_from_slice(name.as_bytes());
            names.push(0);
        }
        Ok(())
    });
    if status < 0 {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give(names, out) }
}

/// Compiles a shader with its source, or links a program where there is no function that takes a source, by the functions of OpenGL .NET has found for the
/// context that is current: `out` gets nothing where that succeeded, and the log with a zero after it where it failed. The thread of the context.
///
/// # Safety
/// With `shader_source`, which is `glShaderSource`, the next three are `glCompileShader`, `glGetShaderiv` and `glGetShaderInfoLog`, and without it, where it is
/// 0, `glLinkProgram`, `glGetProgramiv` and `glGetProgramInfoLog`, each of the context that is current. `source` has `source_length` bytes of UTF-8, or is
/// null; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_gl_make(
    shader_source: isize,
    make: isize,
    value_of: isize,
    log_of: isize,
    made: i32,
    source: *const c_char,
    source_length: i64,
    out: *mut FerroSlice,
) -> FerroStatus {
    let mut said = Vec::new();
    let status = shim::run(|| {
        let missing = || shim::fault(FERRO_INVALID_ARGUMENT, "a function of OpenGL is missing");
        // SAFETY: the caller's, for the four: a function of OpenGL has this signature by its specification, and no address is no function.
        let (shader_source, make, value_of, log_of) = unsafe {
            (
                std::mem::transmute::<isize, Option<unsafe extern "system" fn(i32, i32, *const *const c_char, *const i32)>>(shader_source),
                std::mem::transmute::<isize, Option<unsafe extern "system" fn(i32)>>(make).ok_or_else(missing)?,
                std::mem::transmute::<isize, Option<unsafe extern "system" fn(i32, i32, *mut i32)>>(value_of).ok_or_else(missing)?,
                std::mem::transmute::<isize, Option<unsafe extern "system" fn(i32, i32, *mut i32, *mut c_void)>>(log_of).ok_or_else(missing)?,
            )
        };
        if let Some(shader_source) = shader_source {
            let (text, length) = if source.is_null() { (c"".as_ptr(), 0) } else { (source, source_length as i32) };
            // SAFETY: one text with its length, both of which outlive the call.
            unsafe { shader_source(made, 1, &text, &length) };
        }
        // SAFETY: the caller's.
        unsafe { make(made) };
        let (status, unknown_length) = if shader_source.is_some() { (GL_COMPILE_STATUS, 4096) } else { (GL_LINK_STATUS, 0) };
        let log = log_of_failure(
            status,
            unknown_length,
            // SAFETY: there is a place for the one value written.
            |name, value| unsafe { value_of(made, name, value) },
            // SAFETY: the buffer has the length that is passed, the most OpenGL writes.
            |log, length| unsafe { log_of(made, log.len() as i32, length, log.as_mut_ptr().cast()) },
        );
        if let Some(log) = log {
            said = log.into_bytes();
            said.push(0);
        }
        Ok(())
    });
    if status < 0 {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give(said, out) }
}

/// Gives what the exception for an error of OpenGL, or of EGL, says: the function that failed, and the name and the number of the error. Any thread.
///
/// # Safety
/// `function` has `function_length` bytes of UTF-8, or is null; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_gl_error(
    function: *const c_char,
    function_length: i64,
    code: i32,
    is_egl: bool,
    out: *mut FerroSlice,
) -> FerroStatus {
    let mut message = String::new();
    let status = shim::run(|| {
        // SAFETY: the caller's.
        let function = if function.is_null() { "" } else { unsafe { shim::text(function, function_length) }? };
        let error = if is_egl { OpenGlError::get_formatted_egl_exception(function, code) } else { OpenGlError::get_formatted_exception_for_code(function, code) };
        message = error.message().to_owned();
        Ok(())
    });
    if status < 0 {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give(message.into_bytes(), out) }
}

// ---- a display ---------------------------------------------------------------------------------------------------------

/// Writes the display EGL has for one of a platform, with its attributes, or without a type of the platform (-1) its default display. Any thread.
///
/// # Safety
/// `egl` is a handle of a table of .NET, which this frees; `attributes` has `attributes_count` numbers, the last of them `EGL_NONE`, or is null for none;
/// `display` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_egl_display(
    egl: *mut c_void,
    platform_type: i32,
    platform_display: isize,
    attributes: *const i32,
    attributes_count: i32,
    display: *mut isize,
) -> FerroStatus {
    let egl = Held(egl as usize);
    call(|| {
        // SAFETY: the caller's, for both.
        let (out, attributes) = unsafe { (shim::out(display)?, options::all(attributes, attributes_count).filter(|all| !all.is_empty())) };
        if attributes.is_some_and(|attributes| attributes.last() != Some(&EGL_NONE)) {
            return Err(shim::fault(FERRO_INVALID_ARGUMENT, "The attributes of a display end with EGL_NONE."));
        }
        let egl = egl_of(Rc::new(egl))?;
        let platform_type = (platform_type >= 0).then_some(platform_type);
        out.set(EglDisplayUtils::get_display(&egl, platform_type, platform_display, attributes).map_err(|error| failed(&error))?);
        Ok(())
    })
}

/// What ends a list of attributes of EGL.
const EGL_NONE: i32 = 0x3038;

/// What a display has for its contexts: the configuration with the version of OpenGL it is for, and what FerroUI knows of both.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EglConfigured {
    /// The configuration.
    pub config: isize,
    /// The handle of what FerroUI knows of the display, for any thread.
    pub state: FerroHandle,
    /// The API of the contexts.
    pub api: i32,
    /// Whether the version is one of OpenGL ES.
    pub is_es: i32,
    /// The version.
    pub major: i32,
    /// The rest of the version.
    pub minor: i32,
    /// Whether contexts have the compatibility profile.
    pub is_compatibility: i32,
    /// How many samples a pixel has.
    pub sample_count: i32,
    /// How many bits the stencil has.
    pub stencil_size: i32,
}

/// A display of an application: the functions of EGL, and its configuration.
struct Display {
    egl: EglInterface,
    display: isize,
    config: EglConfigInfo,
}

/// Initializes a display and finds its configuration: the first of the versions that has one, or OpenGL ES 3.0 and 2.0 where there are none, and of those
/// EGL has for it what the application chooses. Any thread.
///
/// # Safety
/// `egl` and `probe` are handles of a table and of a callback of .NET, null for no callback, which this frees; `versions` has `versions_count` numbers, four
/// for each version (`options::versions`), or that is -1 where the application does not say; `configured` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_egl_configured(
    egl: *mut c_void,
    probe: *mut c_void,
    display: isize,
    versions: *const i32,
    versions_count: i32,
    allows_pbuffer_only: bool,
    configured: *mut EglConfigured,
) -> FerroStatus {
    let (table, chooser) = (Rc::new(Held(egl as usize)), Held(probe as usize));
    call(|| {
        // SAFETY: the caller's, for both.
        let (out, versions) = unsafe { (shim::out(configured)?, options::all(versions, versions_count)) };
        let versions = (versions_count >= 0).then(|| options::versions(versions.unwrap_or_default()));
        let egl = egl_of(table.clone())?;
        let choose = calls()?.probe;
        let probe: Option<EglConfigProbeCallback> = (chooser.0 != 0).then(|| -> EglConfigProbeCallback {
            Rc::new(move |_: &EglInterface, display: isize, configs: &[isize]| {
                // What the application threw ends the search.
                if store::has_thrown() {
                    return None;
                }
                // SAFETY: the configurations live until the call returns, and so do the callback and the table.
                match unsafe { for_call(choose)(chooser.handle(), table.handle(), display, configs.as_ptr(), configs.len() as i64) } {
                    0 => None,
                    config => Some(config),
                }
            })
        });
        let config = EglDisplayUtils::initialize_and_get_config(&egl, display, versions.as_deref(), probe.as_ref(), allows_pbuffer_only)
            .map_err(|error| if store::has_thrown() { shim::failed_as(FERRO_ERROR, &error) } else { failed(&error) })?;
        let version = config.version();
        let found = EglConfigured {
            config: config.config(),
            state: 0,
            api: config.api(),
            is_es: i32::from(version.type_() == GlProfileType::OpenGLES),
            major: version.major(),
            minor: version.minor(),
            is_compatibility: i32::from(version.is_compatibility_profile()),
            sample_count: config.sample_count(),
            stencil_size: config.stencil_size(),
        };
        out.set(EglConfigured { state: opaque::insert_value(Display { egl, display, config }), ..found });
        Ok(())
    })
}

/// Makes a context of a display, which shares its objects with another one, 0 for none, and the surface it is current with where the application has none
/// for it: 0 where EGL takes none. Any thread.
///
/// # Safety
/// `context` can be written, and `surface` too where the context needs one, or it is null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_egl_context(display: FerroHandle, share: isize, surface: *mut isize, context: *mut isize) -> FerroStatus {
    call(|| {
        // SAFETY: the caller's, for both.
        let (out, surface) = unsafe { (shim::out(context)?, shim::optional_out(surface)) };
        opaque::with::<Display, _>(display, |Display { egl, display, config }| {
            let made = match surface {
                Some(_) => EglDisplayUtils::create_offscreen_surface(egl, *display, config).map_err(|error| failed(&error))?,
                None => 0,
            };
            let context = EglDisplayUtils::create_context(egl, *display, config, share).map_err(|error| {
                if made != 0 {
                    egl.destroy_surface(*display, made);
                }
                failed(&error)
            })?;
            if let Some(surface) = surface {
                surface.set(made);
            }
            out.set(context);
            Ok(())
        })
    })
}

/// Makes a context of a display current with a surface, 0 for none, and writes what was before; what EGL says where it does not, and what was before is
/// current then. Any thread.
///
/// # Safety
/// `before` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_egl_make_current(display: FerroHandle, surface: isize, context: isize, before: *mut EglCurrent) -> i32 {
    let mut error = EGL_BAD_DISPLAY;
    let _ = shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(before) }?;
        opaque::with::<Display, _>(display, |Display { egl, display, config }| {
            match EglCurrent::switch(egl, config.api(), *display, surface, context) {
                Ok(before) => {
                    out.set(before);
                    error = 0;
                }
                Err(refused) => error = refused,
            }
            Ok(())
        })
    });
    error
}

/// What EGL says of a display that is none.
const EGL_BAD_DISPLAY: i32 = 0x3008;

/// Makes current what was before a context of a display was. The thread that made it current.
///
/// # Safety
/// `before` is what [`ferro_avalonia_egl_make_current`] wrote.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_egl_restore(display: FerroHandle, before: *const EglCurrent) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let before = *unsafe { shim::value(before) }?;
        opaque::with::<Display, _>(display, |display| {
            before.restore(&display.egl);
            Ok(())
        })
    })
}

// ---- what a context imports --------------------------------------------------------------------------------------------

/// What a context of .NET imports.
struct Feature {
    context: Held,
    imports: ExternalObjectImports,
}

impl Feature {
    /// Does something while the context is current; not where it is lost or gone.
    fn while_current(&self, work: impl FnOnce(&ExternalObjectImports)) -> bool {
        let Ok(calls) = calls() else { return false };
        // SAFETY: .NET gave the functions and the handle of the context, and what is made current ends here.
        unsafe {
            if (calls.is_lost)(self.context.handle()) {
                return false;
            }
            let current = (calls.ensure_current)(self.context.handle());
            if current == 0 {
                return false;
            }
            work(&self.imports);
            (calls.end)(current as *mut c_void);
        }
        true
    }
}

/// Reads what a context imports. Any thread.
fn feature<R>(handle: FerroHandle, read: impl FnOnce(&Arc<Feature>) -> Outcome<R>) -> Outcome<R> {
    opaque::with::<Arc<Feature>, R>(handle, read)
}

/// Writes the handle of what a context imports that is current, 0 where that is nothing: images and semaphores by the extensions of OpenGL, and for a
/// context of EGL the dma-buf images of its display. The thread of the context.
///
/// # Safety
/// The handles are of .NET, `egl_interface` is null for a context of something else than EGL, and this frees them; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_external_objects_feature_try_create(
    gl_interface: Kept,
    egl_interface: Kept,
    context: Weak,
    out: *mut FerroHandle,
) -> FerroStatus {
    let (gl, egl, context) = (Rc::new(Held(gl_interface as usize)), Held(egl_interface as usize), Held(context as usize));
    call(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let find = loader(gl, calls()?.find);
        // SAFETY: the table of the context has under each name the function of OpenGL of that name, and the context is current.
        let extensions = unsafe { GlBasicInfoInterface::try_new(&find) }.map_err(|error| failed(&error))?.get_extensions();
        let dma_buf = if egl.0 == 0 {
            None
        } else {
            let egl = egl_of(Rc::new(egl))?;
            DmaBufImports::try_create(&egl, egl.get_current_display())
        };
        // SAFETY: as above.
        let imports = unsafe { ExternalObjectImports::try_create(&find, &extensions, dma_buf) };
        out.set(imports.map_or(0, |imports| opaque::insert_value(Arc::new(Feature { context, imports }))));
        Ok(())
    })
}

/// The types of the handles a context imports or exports, which it has none of.
macro_rules! types {
    ($($name:ident $of:expr;)*) => {$(
        /// Writes the names of the types of handles, with a zero between them. Any thread.
        ///
        /// # Safety
        /// `buffer` has room for `capacity` bytes; `length` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $name(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let out = unsafe { shim::text_out(buffer, capacity, length) }?;
                let of: fn(&ExternalObjectImports) -> Vec<&'static str> = $of;
                out.set(&feature(this, |feature| Ok(of(&feature.imports)))?.join("\0"))
            })
        }
    )*};
}

types! {
    ferro_avalonia_i_gl_context_external_objects_feature_supported_importable_external_image_types ExternalObjectImports::image_types;
    ferro_avalonia_i_gl_context_external_objects_feature_supported_exportable_external_image_types |_| Vec::new();
    ferro_avalonia_i_gl_context_external_objects_feature_supported_importable_external_semaphore_types ExternalObjectImports::semaphore_types;
    ferro_avalonia_i_gl_context_external_objects_feature_supported_exportable_external_semaphore_types |_| Vec::new();
}

/// Writes the formats an image can have by the type of its handle. Any thread.
///
/// # Safety
/// `image_type` has `image_type_length` bytes; `buffer` has room for `capacity` numbers; `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_external_objects_feature_get_supported_formats_for_external_memory_type(
    this: FerroHandle,
    image_type: *const c_char,
    image_type_length: i64,
    buffer: *mut i32,
    capacity: i64,
    count: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (type_, out) = unsafe { (shim::text(image_type, image_type_length)?, shim::slice_out(buffer, capacity, count)?) };
        let formats = feature(this, |feature| Ok(feature.imports.image_formats(type_)))?;
        out.set(formats.into_iter().map(enums::platform_graphics_external_image_format_to))
    })
}

/// Writes the formats of a dma-buf that can be imported, each with its layout; none are `present` where EGL does not name them. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` formats; `count` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_external_objects_feature_supported_dma_buf_formats(
    this: FerroHandle,
    buffer: *mut FerroBasePlatformGraphicsDrmFormat,
    capacity: i64,
    count: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, present) = unsafe { (shim::slice_out(buffer, capacity, count)?, shim::out(present)?) };
        let formats = feature(this, |feature| Ok(feature.imports.dma_buf_formats()))?;
        present.set(formats.is_some());
        formats.map_or(Ok(()), |formats| out.set(formats.iter().map(FerroBasePlatformGraphicsDrmFormat::from_rust)))
    })
}

/// The numbers of the graphics card.
macro_rules! devices {
    ($($name:ident $of:ident;)*) => {$(
        /// Writes the bytes of the number of the graphics card; none are `present` where the context has no such number. Any thread.
        ///
        /// # Safety
        /// `buffer` has room for `capacity` bytes; `count` and `present` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $name(this: FerroHandle, buffer: *mut u8, capacity: i64, count: *mut i64, present: *mut bool) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let (out, present) = unsafe { (shim::slice_out(buffer, capacity, count)?, shim::out(present)?) };
                feature(this, |feature| {
                    let number = feature.imports.$of();
                    present.set(number.is_some());
                    number.map_or(Ok(()), |number| out.copy(number))
                })
            })
        }
    )*};
}

devices! {
    ferro_avalonia_i_gl_context_external_objects_feature_device_luid device_luid;
    ferro_avalonia_i_gl_context_external_objects_feature_device_uuid device_uuid;
}

/// Writes how the users of an image wait for each other, by the type of its handle. Any thread.
///
/// # Safety
/// `image_handle_type` has `image_handle_type_length` bytes; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_external_objects_feature_get_synchronization_capabilities(
    this: FerroHandle,
    image_handle_type: *const c_char,
    image_handle_type_length: i64,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (type_, out) = unsafe { (shim::text(image_handle_type, image_handle_type_length)?, shim::out(out)?) };
        out.set(feature(this, |feature| Ok(feature.imports.synchronization_capabilities(type_)))?.bits());
        Ok(())
    })
}

/// The type of a handle as the application gives it.
///
/// # Safety
/// `descriptor` has `length` bytes where there is one, for as long as the result is used.
unsafe fn descriptor_of<'a>(has_descriptor: bool, descriptor: *const c_char, length: i64) -> Outcome<Option<&'a str>> {
    // SAFETY: the caller's.
    if has_descriptor { unsafe { shim::text(descriptor, length) }.map(Some) } else { Ok(None) }
}

/// An image of a context of .NET, until that disposes of it.
struct Image {
    feature: Arc<Feature>,
    image: Mutex<Option<ImportedImage>>,
    texture: AtomicI32,
}

impl Image {
    fn take(&self) -> Option<ImportedImage> {
        self.image.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl Drop for Image {
    /// A texture nobody disposed of stays with its context, as no context is current here.
    fn drop(&mut self) {
        if let Some(image) = self.take() {
            self.feature.imports.abandon_image(image);
        }
    }
}

/// Imports an image by the handle the platform has for its memory as a texture of the context, which is current. The thread of the context.
///
/// # Safety
/// The texts and lists have as many items as their lengths say where there are any; `out` can be written.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_external_objects_feature_import_image(
    this: FerroHandle,
    handle: isize,
    has_handle_descriptor: bool,
    handle_descriptor: *const c_char,
    handle_descriptor_length: i64,
    width: i32,
    height: i32,
    format: i32,
    memory_size: u64,
    memory_offset: u64,
    top_left_origin: bool,
    has_vulkan_properties_is_dedicated_allocation: bool,
    vulkan_properties_is_dedicated_allocation: bool,
    has_dma_buf_properties_drm_format: bool,
    dma_buf_properties_drm_format: u32,
    dma_buf_properties_drm_modifier: u64,
    dma_buf_properties_plane_count: i32,
    has_dma_buf_properties_plane_fds: bool,
    dma_buf_properties_plane_fds: *const i32,
    dma_buf_properties_plane_fds_count: i64,
    has_dma_buf_properties_plane_strides: bool,
    dma_buf_properties_plane_strides: *const u32,
    dma_buf_properties_plane_strides_count: i64,
    has_dma_buf_properties_plane_offsets: bool,
    dma_buf_properties_plane_offsets: *const u32,
    dma_buf_properties_plane_offsets_count: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    call(|| {
        // SAFETY: the caller's, here and below.
        let (out, descriptor) = unsafe { (shim::out(out)?, descriptor_of(has_handle_descriptor, handle_descriptor, handle_descriptor_length)?) };
        let dma_buf_properties = has_dma_buf_properties_drm_format.then(|| unsafe {
            dma_buf_of(
                (dma_buf_properties_drm_format, dma_buf_properties_drm_modifier, dma_buf_properties_plane_count),
                (has_dma_buf_properties_plane_fds, dma_buf_properties_plane_fds, dma_buf_properties_plane_fds_count),
                (has_dma_buf_properties_plane_strides, dma_buf_properties_plane_strides, dma_buf_properties_plane_strides_count),
                (has_dma_buf_properties_plane_offsets, dma_buf_properties_plane_offsets, dma_buf_properties_plane_offsets_count),
            )
        });
        let properties = PlatformGraphicsExternalImageProperties {
            width,
            height,
            format: enums::platform_graphics_external_image_format_from(format)?,
            memory_size,
            memory_offset,
            top_left_origin,
            vulkan_properties: None,
            dma_buf_properties: dma_buf_properties.transpose()?,
        };
        let is_dedicated = has_vulkan_properties_is_dedicated_allocation && vulkan_properties_is_dedicated_allocation;
        let image = feature(this, |feature| {
            let image = feature.imports.import_image(handle, descriptor, &properties, is_dedicated).map_err(not_imported)?;
            Ok(Image { feature: feature.clone(), texture: AtomicI32::new(image.texture_id()), image: Mutex::new(Some(image)) })
        })?;
        out.set(opaque::insert_value(image));
        Ok(())
    })
}

/// Ends an image, with the context current for that. Of a context that is lost or gone nothing is left but what the display has. Any thread the context can be
/// current on.
#[no_mangle]
pub extern "C" fn ferro_avalonia_i_gl_external_image_texture_dispose(this: FerroHandle) -> FerroStatus {
    call(|| {
        opaque::with::<Image, _>(this, |image| {
            let Some(ended) = image.take() else { return Ok(()) };
            image.texture.store(ended.ended_texture_id(), Ordering::Relaxed);
            if !image.feature.while_current(|imports| imports.delete_image(ended)) {
                image.feature.imports.abandon_image(ended);
            }
            Ok(())
        })
    })
}

/// What an image of OpenGL has no mutex for.
macro_rules! mutexes {
    ($($name:ident;)*) => {$(
        /// An image of OpenGL has no mutex with a key.
        #[no_mangle]
        pub extern "C" fn $name(this: FerroHandle, key: u32) -> FerroStatus {
            let _ = (this, key);
            shim::run(|| Err(shim::fault(FERRO_NOT_SUPPORTED, "Specified method is not supported.")))
        }
    )*};
}

mutexes! {
    ferro_avalonia_i_gl_external_image_texture_acquire_keyed_mutex;
    ferro_avalonia_i_gl_external_image_texture_release_keyed_mutex;
}

/// What a renderer asks of an image.
macro_rules! numbers {
    ($($name:ident $of:expr;)*) => {$(
        /// Writes the number the function is named after. Any thread.
        ///
        /// # Safety
        /// `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $name(this: FerroHandle, out: *mut i32) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let out = unsafe { shim::out(out) }?;
                let of: fn(&Image) -> i32 = $of;
                out.set(opaque::with::<Image, _>(this, |image| Ok(of(image)))?);
                Ok(())
            })
        }
    )*};
}

numbers! {
    ferro_avalonia_i_gl_external_image_texture_texture_id |image| image.texture.load(Ordering::Relaxed);
    ferro_avalonia_i_gl_external_image_texture_internal_format |_| ImportedImage::INTERNAL_FORMAT;
    ferro_avalonia_i_gl_external_image_texture_texture_type |_| ImportedImage::TEXTURE_TYPE;
}

/// A semaphore of a context of .NET, 0 once that disposed of it.
struct Semaphore {
    feature: Arc<Feature>,
    semaphore: Mutex<u32>,
}

impl Semaphore {
    fn name(&self) -> u32 {
        *self.semaphore.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Imports a semaphore by the handle the platform has for it into the context, which is current. The thread of the context.
///
/// # Safety
/// `handle_descriptor` has `handle_descriptor_length` bytes where there is one; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_external_objects_feature_import_semaphore(
    this: FerroHandle,
    handle: isize,
    has_handle_descriptor: bool,
    handle_descriptor: *const c_char,
    handle_descriptor_length: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    call(|| {
        // SAFETY: the caller's, for both.
        let (out, descriptor) = unsafe { (shim::out(out)?, descriptor_of(has_handle_descriptor, handle_descriptor, handle_descriptor_length)?) };
        let semaphore = feature(this, |feature| {
            let semaphore = feature.imports.import_semaphore(handle, descriptor).map_err(not_imported)?;
            Ok(Semaphore { feature: feature.clone(), semaphore: Mutex::new(semaphore) })
        })?;
        out.set(opaque::insert_value(semaphore));
        Ok(())
    })
}

/// Ends a semaphore, with the context current for that. Any thread the context can be current on.
#[no_mangle]
pub extern "C" fn ferro_avalonia_i_gl_external_semaphore_dispose(this: FerroHandle) -> FerroStatus {
    call(|| {
        opaque::with::<Semaphore, _>(this, |semaphore| {
            let ended = std::mem::take(&mut *semaphore.semaphore.lock().unwrap_or_else(PoisonError::into_inner));
            if ended != 0 {
                semaphore.feature.while_current(|imports| imports.delete_semaphore(ended));
            }
            Ok(())
        })
    })
}

/// What a semaphore does with a texture.
macro_rules! signals {
    ($($name:ident $does:ident;)*) => {$(
        /// Has the context, which is current, wait for a semaphore before it uses a texture, or signal it after that. The thread of the context.
        #[no_mangle]
        pub extern "C" fn $name(this: FerroHandle, texture: FerroHandle) -> FerroStatus {
            shim::run(|| {
                let texture = opaque::with::<Image, _>(texture, |image| Ok(image.texture.load(Ordering::Relaxed)))?;
                opaque::with::<Semaphore, _>(this, |semaphore| {
                    semaphore.feature.imports.$does(semaphore.name(), texture);
                    Ok(())
                })
            })
        }
    )*};
}

signals! {
    ferro_avalonia_i_gl_external_semaphore_wait_semaphore wait_semaphore;
    ferro_avalonia_i_gl_external_semaphore_signal_semaphore signal_semaphore;
}

/// What a semaphore of OpenGL has no values for.
macro_rules! timelines {
    ($($name:ident $what:ident;)*) => {$(
        /// A semaphore of OpenGL has no values.
        #[no_mangle]
        pub extern "C" fn $name(this: FerroHandle, texture: FerroHandle, value: u64) -> FerroStatus {
            let _ = (this, texture, value);
            shim::run(|| Err(shim::fault(FERRO_NOT_SUPPORTED, concat!("This semaphore type doesn't support value-based ", stringify!($what)))))
        }
    )*};
}

timelines! {
    ferro_avalonia_i_gl_external_semaphore_wait_timeline_semaphore wait;
    ferro_avalonia_i_gl_external_semaphore_signal_timeline_semaphore signaling;
}
