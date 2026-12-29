//! What an application without a window system is shown on, and what it reads its input from, by the rules of [`crate::members`].
//!
//! The functions of the C ABI for this platform are in an area with a renderer, a text shaper and a theme of its own, which this library has
//! already: these are the few the classes of .NET need. An output and the description of an input belong to no thread; the input itself is made
//! with the window ([`Shown::with_window`]). A card is closed where .NET disposes of it and nowhere else: anybody may have its number.

use crate::members_lifetime::{ended, hear_said, split, Said};
use crate::store::FERRO_AVALONIA_IO;
use ferroui_base::media::Color;
use ferroui_base::platform::{ILockedFramebuffer, ISurfaceOrientation};
use ferroui_base::Matrix;
use ferroui_capi::shim::{self, FerroReleaseFn, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_ACCESS_DENIED, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED};
use ferroui_capi_base::{enums, opaque, FerroBaseFramebufferLockProperties, FerroBasePixelFormat, FerroBasePixelSize, FerroBaseSize, FerroBaseVector};
use ferroui_controls::application_lifetimes::{
    ControlledApplicationLifetimeExitEventArgs, ControlledApplicationLifetimeStartupEventArgs, IControlledApplicationLifetime, ISingleTopLevelApplicationLifetime,
    ISingleViewApplicationLifetime,
};
use ferroui_controls::{AppBuilder, Control};
use ferroui_linuxframebuffer::input::ev_dev::{EvDevBackend, EvDevDeviceDescription, EvDevTouchScreenDeviceDescription};
use ferroui_linuxframebuffer::input::lib_input::{LibInputBackend, LibInputBackendOptions};
use ferroui_linuxframebuffer::input::{null_input::NullInputBackend, IInputBackend};
use ferroui_linuxframebuffer::output::{DrmCard, DrmConnector, DrmModeInfo, DrmOutput, DrmResources, FbDevOutputOptions, FbdevFrames, FbdevOutput, IOutputBackend};
use ferroui_linuxframebuffer::{DrmConnectorType, DrmOutputOptions};
use ferroui_platform_integration::linuxframebuffer::{LinuxFramebufferLifetime, LinuxFramebufferPlatformExtensions};
use std::ffi::{c_char, c_void};
use std::io::{Error, ErrorKind};
use std::mem::ManuallyDrop;
use std::os::fd::{BorrowedFd, IntoRawFd};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

/// What the system says to an output or a card.
fn refused(error: Error) -> shim::Fault {
    let code = match error.kind() {
        ErrorKind::PermissionDenied => FERRO_ACCESS_DENIED,
        ErrorKind::Unsupported => FERRO_NOT_SUPPORTED,
        // The output is disposed of.
        ErrorKind::NotConnected => FERRO_BAD_HANDLE,
        // The frame before is still drawn.
        ErrorKind::WouldBlock => FERRO_INVALID_STATE,
        _ => FERRO_AVALONIA_IO,
    };
    shim::failed_as(code, &error)
}

/// A text that need not be there.
///
/// # Safety
/// `text` has `length` bytes of UTF-8 where there is one.
unsafe fn named(is_there: bool, text: *const c_char, length: i64) -> Outcome<Option<String>> {
    // SAFETY: the caller's.
    is_there.then(|| unsafe { shim::text(text, length) }.map(str::to_owned)).transpose()
}

/// Makes the value of a handle.
///
/// # Safety
/// `out` can be written.
unsafe fn made<T: Send + Sync + 'static>(out: *mut FerroHandle, value: impl FnOnce() -> Outcome<T>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::insert_value(value()?));
        Ok(())
    })
}

/// Reads something of the value of a handle.
///
/// # Safety
/// `out` can be written.
unsafe fn read<T: 'static, R>(this: FerroHandle, out: *mut R, value: impl FnOnce(&T) -> Outcome<R>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::with(this, value)?);
        Ok(())
    })
}

// ---- what the application is shown on -----------------------------------------------------------

/// An output of the platform.
enum Output {
    /// A frame buffer, with what its frames are drawn into for .NET.
    Framebuffer(Arc<FbdevOutput>, Mutex<FbdevFrames>),
    /// A connector of a card.
    Card(Arc<DrmOutput>),
}

impl Output {
    fn backend(&self) -> Arc<dyn IOutputBackend> {
        match self {
            Self::Framebuffer(output, _) => output.clone(),
            Self::Card(output) => output.clone(),
        }
    }

    fn framebuffer(&self) -> Outcome<(&Arc<FbdevOutput>, &Mutex<FbdevFrames>)> {
        match self {
            Self::Framebuffer(output, frames) => Ok((output, frames)),
            Self::Card(_) => Err(shim::fault(FERRO_INVALID_ARGUMENT, "the output is no frame buffer")),
        }
    }

    fn card(&self) -> Outcome<&Arc<DrmOutput>> {
        match self {
            Self::Card(output) => Ok(output),
            Self::Framebuffer(..) => Err(shim::fault(FERRO_INVALID_ARGUMENT, "the output is that of no card")),
        }
    }
}

/// The one window of an application and what it is shown on, for as long as .NET has the lifetime.
struct Shown {
    lifetime: Rc<LinuxFramebufferLifetime>,
    output: Arc<dyn IOutputBackend>,
    /// What the window reads its input from; none is what the environment asks for.
    input: Option<Input>,
}

impl Shown {
    /// The lifetime with its window, which is laid out and drawn from now on. An input that cannot be opened is a failure here, and the end of the
    /// program later.
    fn with_window(&self) -> Outcome<&LinuxFramebufferLifetime> {
        if !self.lifetime.has_top_level() {
            // The window has the size of the output, which may be disposed of.
            if let Some(framebuffer) = self.output.as_any().downcast_ref::<FbdevOutput>() {
                framebuffer.current_size().map_err(refused)?;
            }
            let input = self.input.clone().map_or_else(Input::of_environment, Ok)?;
            self.lifetime.set_input_backend(input.started()?);
        }
        Ok(&self.lifetime)
    }
}

/// Does something with the lifetime of a handle. UI thread only.
fn shown<R>(this: FerroHandle, work: impl FnOnce(&Shown) -> Outcome<R>) -> Outcome<R> {
    work(&*opaque::get_rc::<Shown>(this)?)
}

/// Writes something of the lifetime of a handle. UI thread only.
///
/// # Safety
/// `out` can be written.
unsafe fn told<R>(this: FerroHandle, out: *mut R, value: impl FnOnce(&Shown) -> Outcome<R>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(shown(this, value)?);
        Ok(())
    })
}

/// Has an application shown on the output of a lifetime, or on the frame buffer of the system for 0. UI thread only.
pub(crate) fn use_output(builder: AppBuilder, lifetime: FerroHandle) -> Outcome<AppBuilder> {
    let output: Arc<dyn IOutputBackend> = if lifetime == 0 {
        FbdevOutput::new(None).map_err(|_| shim::fault(FERRO_NOT_SUPPORTED, "there is no frame buffer to show the application in"))?
    } else {
        shown(lifetime, |shown| Ok(shown.output.clone()))?
    };
    // The application has the lifetime .NET has.
    let _ = builder.use_linux_framebuffer(output, None);
    Ok(builder)
}

/// What an input is made of, where there is one.
fn optional_input(input: FerroHandle) -> Outcome<Option<Input>> {
    if input == 0 { Ok(None) } else { opaque::with(input, |input: &Input| Ok(Some(input.clone()))) }
}

/// Makes the lifetime of an application that is shown on an output, with an input or the one the environment asks for: `AVALONIA_USE_EVDEV` names the
/// devices of the kernel, and it is `libinput` without that. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_new(fb: FerroHandle, input: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let (output, input) = (opaque::with(fb, |output: &Output| Ok(output.backend()))?, optional_input(input)?);
        out.set(opaque::insert_rc(Rc::new(Shown { lifetime: LinuxFramebufferLifetime::new(output.clone()), output, input })));
        Ok(())
    })
}

/// Writes what the window shows, 0 for nothing. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_main_view(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { told(this, out, |shown| shim::optional_handle(shown.lifetime.main_view().as_ref())) }
}

/// Has the window show a control, or nothing for 0. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_set_main_view(this: FerroHandle, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let view = shim::optional_object::<Control>(value)?;
        shown(this, |shown| {
            shown.with_window()?.set_main_view(view);
            Ok(())
        })
    })
}

/// Writes the window. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_top_level(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { told(this, out, |shown| shim::optional_handle(shown.with_window()?.top_level().as_ref())) }
}

/// Writes the exit code. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_exit_code(this: FerroHandle, out: *mut i32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { told(this, out, |shown| Ok(shown.lifetime.exit_code())) }
}

/// Says that the application starts, with its arguments, each with a zero after it. UI thread only.
///
/// # Safety
/// `args` has `args_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_start(this: FerroHandle, args: *const c_char, args_length: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let args = unsafe { split(args, args_length) }?;
        shown(this, |shown| {
            shown.lifetime.start(&args);
            Ok(())
        })
    })
}

/// Says that the application ends, with its exit code, which a handler may change. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_shutdown(this: FerroHandle, exit_code: i32) -> FerroStatus {
    shim::run(|| {
        shown(this, |shown| {
            shown.lifetime.shutdown(exit_code);
            Ok(())
        })
    })
}

/// Tells a function when the application starts: its arguments, each with a zero after it.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_startup(
    this: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |shown: &Shown, tell: Box<dyn Fn(i64, &str) -> i64>| {
        shown.lifetime.startup(Rc::new(move |e: &ControlledApplicationLifetimeStartupEventArgs| {
            tell(0, &ended(e.args()));
        }))
    };
    // SAFETY: the caller's.
    unsafe { hear_said(this, (handler, handler_data, handler_release), out, subscribe) }
}

/// Tells a function when the application ends: its exit code. The answer is the exit code from then on.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_lifetime_exit(
    this: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |shown: &Shown, tell: Box<dyn Fn(i64, &str) -> i64>| {
        shown.lifetime.exit(Rc::new(move |e: &ControlledApplicationLifetimeExitEventArgs| {
            e.set_application_exit_code(tell(i64::from(e.application_exit_code()), "") as i32);
        }))
    };
    // SAFETY: the caller's.
    unsafe { hear_said(this, (handler, handler_data, handler_release), out, subscribe) }
}

// ---- the frame buffer ---------------------------------------------------------------------------

/// Opens a frame buffer.
///
/// # Safety
/// `file_name` has `file_name_length` bytes of UTF-8 where there is one, and `out` can be written.
unsafe fn opened(
    has_file_name: bool, file_name: *const c_char, file_name_length: i64, out: *mut FerroHandle, options: impl FnOnce() -> Outcome<FbDevOutputOptions>,
) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe {
        made(out, || {
            let file_name = named(has_file_name, file_name, file_name_length)?;
            let output = FbdevOutput::with_options(FbDevOutputOptions { file_name, ..options()? }).map_err(refused)?;
            let frames = Mutex::new(output.frames());
            Ok(Output::Framebuffer(output, frames))
        })
    }
}

/// Opens a frame buffer; without a name the one of the environment (`FRAMEBUFFER`), or `/dev/fb0`. Any thread.
///
/// # Safety
/// `file_name` has `file_name_length` bytes of UTF-8 where there is one, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_fbdev_output_new(has_file_name: bool, file_name: *const c_char, file_name_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { opened(has_file_name, file_name, file_name_length, out, || Ok(FbDevOutputOptions::default())) }
}

/// Opens a frame buffer and asks it for a format of its pixels. Any thread.
///
/// # Safety
/// As for [`ferro_avalonia_fbdev_output_new`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_fbdev_output_new_format(
    has_file_name: bool,
    file_name: *const c_char,
    file_name_length: i64,
    has_format: bool,
    format: FerroBasePixelFormat,
    out: *mut FerroHandle,
) -> FerroStatus {
    let options = || Ok(FbDevOutputOptions { pixel_format: has_format.then(|| format.into_rust()).transpose()?, ..FbDevOutputOptions::default() });
    // SAFETY: the caller's.
    unsafe { opened(has_file_name, file_name, file_name_length, out, options) }
}

/// Opens a frame buffer with all that can be said of it. Any thread.
///
/// # Safety
/// As for [`ferro_avalonia_fbdev_output_new`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_fbdev_output_new_options(
    has_file_name: bool,
    file_name: *const c_char,
    file_name_length: i64,
    has_pixel_format: bool,
    pixel_format: FerroBasePixelFormat,
    render_directly_to_mapped_memory: bool,
    scaling: f64,
    has_use_async_front_buffer_blit: bool,
    use_async_front_buffer_blit: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    let options = || {
        Ok(FbDevOutputOptions {
            file_name: None,
            pixel_format: has_pixel_format.then(|| pixel_format.into_rust()).transpose()?,
            render_directly_to_mapped_memory,
            scaling,
            use_async_front_buffer_blit: has_use_async_front_buffer_blit.then_some(use_async_front_buffer_blit),
        })
    };
    // SAFETY: the caller's.
    unsafe { opened(has_file_name, file_name, file_name_length, out, options) }
}

/// What the device calls itself. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_fbdev_output_id(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        opaque::with(this, |output: &Output| buffer.set(output.framebuffer()?.0.id()))
    })
}

/// The size the frame buffer has now. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_fbdev_output_pixel_size(this: FerroHandle, out: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |output: &Output| Ok(FerroBasePixelSize::from_rust(&output.framebuffer()?.0.current_size().map_err(refused)?))) }
}

/// How many pixels a unit has on the frame buffer. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_fbdev_output_scaling(this: FerroHandle, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |output: &Output| Ok(output.backend().scaling())) }
}

/// Sets how many pixels a unit has on the frame buffer. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_fbdev_output_set_scaling(this: FerroHandle, value: f64) -> FerroStatus {
    scaled(this, value)
}

fn scaled(this: FerroHandle, value: f64) -> FerroStatus {
    shim::run(|| {
        opaque::with(this, |output: &Output| {
            output.backend().set_scaling(value);
            Ok(())
        })
    })
}

/// Closes the frame buffer; the frame that is drawn is the last one. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_fbdev_output_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::with(this, |output: &Output| {
            output.framebuffer()?.0.dispose();
            Ok(())
        })
    })
}

/// A frame somebody draws, which is shown when its handle is released.
struct Frame(Rc<dyn ILockedFramebuffer>);

impl Drop for Frame {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Gives out the memory of a frame itself, until the handle `on_dispose` is released: on this thread, or on another one, which gives it back to
/// this one. Any thread.
///
/// # Safety
/// All of the results can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_fbdev_output_lock(
    this: FerroHandle,
    address: *mut isize,
    size: *mut FerroBasePixelSize,
    row_bytes: *mut i32,
    dpi: *mut FerroBaseVector,
    format: *mut FerroBasePixelFormat,
    alpha_format: *mut i32,
    on_dispose: *mut FerroHandle,
    properties: *mut FerroBaseFramebufferLockProperties,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (address, size, row_bytes, dpi) = unsafe { (shim::out(address)?, shim::out(size)?, shim::out(row_bytes)?, shim::out(dpi)?) };
        // SAFETY: as above.
        let (format, alpha_format, on_dispose, properties) = unsafe { (shim::out(format)?, shim::out(alpha_format)?, shim::out(on_dispose)?, shim::out(properties)?) };
        let (frame, said) = opaque::with(this, |output: &Output| output.framebuffer()?.1.lock().unwrap_or_else(PoisonError::into_inner).lock().map_err(refused))?;
        address.set(frame.address() as isize);
        size.set(FerroBasePixelSize::from_rust(&frame.size()));
        row_bytes.set(frame.row_bytes());
        dpi.set(FerroBaseVector::from_rust(&frame.dpi()));
        format.set(FerroBasePixelFormat::from_rust(&frame.format()));
        alpha_format.set(enums::alpha_format_to(frame.alpha_format()));
        properties.set(FerroBaseFramebufferLockProperties::from_rust(&said));
        on_dispose.set(opaque::insert(Frame(frame)));
        Ok(())
    })
}

// ---- cards --------------------------------------------------------------------------------------

/// A card of .NET.
struct Card(ManuallyDrop<DrmCard>);

impl Card {
    /// The card once more, for an output that has one of its own.
    fn another(&self) -> Outcome<DrmCard> {
        let number = self.0.fd();
        if number < 0 {
            return Err(shim::fault(FERRO_BAD_HANDLE, "the card is closed"));
        }
        // SAFETY: the number of a file that is open, which is asked for another one; the system refuses that for one that is not.
        let another = unsafe { BorrowedFd::borrow_raw(number) }.try_clone_to_owned().map_err(refused)?;
        Ok(DrmCard::from_fd(another.into_raw_fd()))
    }
}

/// Opens a card; without a path the first one that can show something. Any thread.
///
/// # Safety
/// `path` has `path_length` bytes of UTF-8 where there is one, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_card_new(has_path: bool, path: *const c_char, path_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe { made(out, || Ok(Card(ManuallyDrop::new(DrmCard::new(named(has_path, path, path_length)?.as_deref()).map_err(refused)?)))) }
}

/// The card of a file that is open. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_card_new_fd(fd: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || Ok(Card(ManuallyDrop::new(DrmCard::from_fd(fd))))) }
}

/// The number of the file of a card, -1 for one that is closed. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_card_fd(this: FerroHandle, out: *mut i32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |card: &Card| Ok(card.0.fd())) }
}

/// Closes a card. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_drm_card_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::with(this, |card: &Card| {
            card.0.dispose();
            Ok(())
        })
    })
}

/// What a card has to show something with, as it is now; `connectors_force_probe` has the connectors asked, which can take long. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_resources_new(fd: i32, connectors_force_probe: bool, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || DrmResources::new(fd, connectors_force_probe).map_err(refused)) }
}

/// The connectors of a card. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` handles, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_resources_connectors(this: FerroHandle, buffer: *mut FerroHandle, capacity: i64, count: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { listed(this, buffer, capacity, count, DrmResources::connectors) }
}

/// The values another one has, each with a handle of its own, which is made where there is room for all.
///
/// # Safety
/// `buffer` has room for `capacity` handles, and `count` can be written.
unsafe fn listed<T: 'static, I: Clone + Send + Sync + 'static>(
    this: FerroHandle, buffer: *mut FerroHandle, capacity: i64, count: *mut i64, items: impl FnOnce(&T) -> &[I],
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::slice_out(buffer, capacity, count) }?;
        opaque::with(this, |value: &T| buffer.set(items(value).iter().map(|item| opaque::insert_value(item.clone()))))
    })
}

/// Whether something is connected (`DRM_MODE_CONNECTED` and the others). Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_connection(this: FerroHandle, out: *mut u32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |connector: &DrmConnector| Ok(connector.connection().0)) }
}

/// The number the card has for the connector. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_id(this: FerroHandle, out: *mut u32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |connector: &DrmConnector| Ok(connector.id())) }
}

/// The kind of plug and its number. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_name(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        opaque::with(this, |connector: &DrmConnector| buffer.set(connector.name()))
    })
}

/// How large the screen is, in millimetres. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_size_mm(this: FerroHandle, out: *mut FerroBaseSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |connector: &DrmConnector| Ok(FerroBaseSize::from_rust(&connector.size_mm()))) }
}

/// The order of the colors in a pixel (`DRM_MODE_SUBPIXEL_UNKNOWN` and the others). Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_sub_pixel(this: FerroHandle, out: *mut u32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |connector: &DrmConnector| Ok(connector.sub_pixel().0)) }
}

/// The modes of the screen. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` handles, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_modes(this: FerroHandle, buffer: *mut FerroHandle, capacity: i64, count: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { listed(this, buffer, capacity, count, DrmConnector::modes) }
}

/// The kind of plug (`DRM_MODE_CONNECTOR_*`). Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_connector_type(this: FerroHandle, out: *mut u32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |connector: &DrmConnector| Ok(connector.connector_type().0)) }
}

/// The number of the connector among those with such a plug. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_connector_connector_type_id(this: FerroHandle, out: *mut u32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |connector: &DrmConnector| Ok(connector.connector_type_id())) }
}

/// The pixels of a mode. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_mode_info_resolution(this: FerroHandle, out: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |mode: &DrmModeInfo| Ok(FerroBasePixelSize::from_rust(&mode.resolution()))) }
}

/// Whether the screen would rather have this mode. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_mode_info_is_preferred(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |mode: &DrmModeInfo| Ok(mode.is_preferred())) }
}

/// The name of a mode. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_mode_info_name(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64, present: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (buffer, present) = unsafe { (shim::text_out(buffer, capacity, length)?, shim::optional_out(present)) };
        opaque::with(this, |mode: &DrmModeInfo| buffer.set_optional(mode.name(), present))
    })
}

// ---- the connector of a card --------------------------------------------------------------------

/// What can be said of the output of a card, as an object for the call that makes one. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_output_options_new(
    scaling: f64,
    orientation: i32,
    enable_initial_buffer_swapping: bool,
    initial_buffer_swapping_color: u32,
    has_video_mode: bool,
    video_mode: FerroBasePixelSize,
    has_connector_type: bool,
    connector_type: u32,
    has_connector_type_id: bool,
    connector_type_id: u32,
    has_use_partial_presentation: bool,
    use_partial_presentation: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    let options = || {
        Ok(DrmOutputOptions {
            scaling,
            orientation: enums::surface_orientation_from(orientation)?,
            enable_initial_buffer_swapping,
            initial_buffer_swapping_color: Color::from_uint32(initial_buffer_swapping_color),
            video_mode: has_video_mode.then(|| video_mode.into_rust()).transpose()?,
            connector_type: has_connector_type.then_some(DrmConnectorType(connector_type)),
            connector_type_id: has_connector_type_id.then_some(connector_type_id),
            use_partial_presentation: has_use_partial_presentation.then_some(use_partial_presentation),
        })
    };
    // SAFETY: the caller's.
    unsafe { made(out, options) }
}

/// The options behind a handle.
fn chosen(has_options: bool, options: FerroHandle) -> Outcome<Option<DrmOutputOptions>> {
    has_options.then(|| opaque::clone_value(options)).transpose()
}

/// The output of a card, which may have no screen, or none with such a mode.
fn connected(output: std::io::Result<Arc<DrmOutput>>) -> Outcome<Output> {
    output.map(Output::Card).map_err(|error| if error.kind() == ErrorKind::NotFound { shim::failed_as(FERRO_INVALID_STATE, &error) } else { refused(error) })
}

/// The first screen of a card that fits the options. Any thread.
///
/// # Safety
/// As for [`ferro_avalonia_drm_card_new`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_output_new(
    has_path: bool,
    path: *const c_char,
    path_length: i64,
    connectors_force_probe: bool,
    has_options: bool,
    options: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe {
        made(out, || {
            let card = DrmCard::new(named(has_path, path, path_length)?.as_deref()).map_err(refused)?;
            connected(DrmOutput::from_card(card, connectors_force_probe, chosen(has_options, options)?))
        })
    }
}

/// As [`ferro_avalonia_drm_output_new`], on a card that is open. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_output_new_card(
    card: FerroHandle,
    connectors_force_probe: bool,
    has_options: bool,
    options: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || connected(DrmOutput::from_card(opaque::with(card, Card::another)?, connectors_force_probe, chosen(has_options, options)?))) }
}

/// A screen of a card in one of its modes. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_output_new_mode(
    card: FerroHandle,
    resources: FerroHandle,
    connector: FerroHandle,
    mode_info: FerroHandle,
    has_options: bool,
    options: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    let output = || {
        let (card, options) = (opaque::with(card, Card::another)?, chosen(has_options, options)?);
        let (connector, mode) = (opaque::clone_value::<DrmConnector>(connector)?, opaque::clone_value::<DrmModeInfo>(mode_info)?);
        opaque::with(resources, |resources: &DrmResources| connected(DrmOutput::new_with_mode_and_options(card, resources, &connector, &mode, options)))
    };
    // SAFETY: the caller's.
    unsafe { made(out, output) }
}

/// The pixels of the screen, as the application sees them. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_output_pixel_size(this: FerroHandle, out: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |output: &Output| Ok(FerroBasePixelSize::from_rust(&output.card()?.pixel_size()))) }
}

/// How many pixels a unit has on the screen. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_output_scaling(this: FerroHandle, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |output: &Output| Ok(output.backend().scaling())) }
}

/// Sets how many pixels a unit has on the screen. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_drm_output_set_scaling(this: FerroHandle, value: f64) -> FerroStatus {
    scaled(this, value)
}

/// How the screen is turned, in quarter turns. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drm_output_orientation(this: FerroHandle, out: *mut i32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |output: &Output| Ok(enums::surface_orientation_to(output.card()?.orientation()))) }
}

/// Turns the screen. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_drm_output_set_orientation(this: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let orientation = enums::surface_orientation_from(value)?;
        opaque::with(this, |output: &Output| {
            output.card()?.set_orientation(orientation);
            Ok(())
        })
    })
}

// ---- the input ----------------------------------------------------------------------------------

/// What an application reads its input from, before its window is there.
#[derive(Clone)]
enum Input {
    /// The devices .NET or the environment names.
    EvDev(Vec<EvDevDeviceDescription>),
    /// `libinput`.
    LibInput(Option<LibInputBackendOptions>),
    /// Nothing.
    Null,
}

impl Input {
    /// The input the environment asks for, under the names .NET has for it.
    fn of_environment() -> Outcome<Self> {
        if std::env::var("AVALONIA_USE_EVDEV").is_ok_and(|value| value == "1") { Self::named_devices() } else { Ok(Self::LibInput(None)) }
    }

    /// The devices the environment names, under the names .NET has for them.
    fn named_devices() -> Outcome<Self> {
        EvDevDeviceDescription::from_environment("AVALONIA_EVDEV_DEVICE_").map(Self::EvDev).map_err(|error| shim::failed_as(FERRO_INVALID_ARGUMENT, &error))
    }

    /// The input for a window, with its devices open: one that cannot be opened is a failure here, and the end of the program later.
    fn started(&self) -> Outcome<Rc<dyn IInputBackend>> {
        let failed = |error: String| shim::failed_as(FERRO_AVALONIA_IO, &error);
        Ok(match self {
            Self::EvDev(devices) => {
                let backend = EvDevBackend::new(devices.clone());
                backend.open().map_err(failed)?;
                Rc::new(backend)
            }
            Self::LibInput(options) => {
                let backend = options.clone().map_or_else(LibInputBackend::new, LibInputBackend::with_options);
                backend.open().map_err(failed)?;
                Rc::new(backend)
            }
            Self::Null => Rc::new(NullInputBackend::new()),
        })
    }
}

/// A touch screen: the nine numbers of the matrix its positions are multiplied with, and its path.
fn device(text: &str) -> Outcome<EvDevDeviceDescription> {
    let malformed = || shim::fault(FERRO_INVALID_ARGUMENT, "a device is nine numbers and a path");
    let mut parts = text.splitn(10, ' ');
    let mut numbers = [0.0; 9];
    for number in &mut numbers {
        *number = parts.next().and_then(|text| text.parse().ok()).ok_or_else(malformed)?;
    }
    let [m11, m12, m13, m21, m22, m23, m31, m32, m33] = numbers;
    Ok(EvDevDeviceDescription::TouchScreen(EvDevTouchScreenDeviceDescription {
        path: Some(parts.next().ok_or_else(malformed)?.to_owned()),
        calibration_matrix: Matrix::new_3x3(m11, m12, m13, m21, m22, m23, m31, m32, m33),
    }))
}

/// The input of devices of the kernel: each of them a text with a NUL after it ([`device`]). Any thread.
///
/// # Safety
/// `devices` has `devices_length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ev_dev_backend_new(devices: *const c_char, devices_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe { made(out, || shim::text(devices, devices_length)?.split_terminator('\0').map(device).collect::<Outcome<_>>().map(Input::EvDev)) }
}

/// The input of the devices the environment names, under the names .NET has for them. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ev_dev_backend_create_from_environment(out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, Input::named_devices) }
}

/// The input `libinput` finds. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_lib_input_backend_new(out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || Ok(Input::LibInput(None))) }
}

/// The input of the devices `libinput` is told of: a list begins with a NUL, and has one between its paths. Any thread.
///
/// # Safety
/// `options` has `options_length` bytes of UTF-8 where there are some, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_lib_input_backend_new_options(has_options: bool, options: *const c_char, options_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe {
        made(out, || {
            let options = named(has_options, options, options_length)?;
            let events = |text: String| text.strip_prefix('\0').map(|paths| paths.split('\0').filter(|path| !path.is_empty()).map(str::to_owned).collect());
            Ok(Input::LibInput(options.map(|text| LibInputBackendOptions { events: events(text) })))
        })
    }
}

/// No input. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_null_input_backend_new(out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || Ok(Input::Null)) }
}
