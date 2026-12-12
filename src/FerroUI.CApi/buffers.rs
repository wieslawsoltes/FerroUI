//! Memory shared with the language (docs/c-abi.md, section 21; #2069): one pattern for every
//! buffer of pixels the ABI hands out, so a language learns it once.
//!
//! **Lock, use, release.** [`ferro_buffer_lock`] maps the memory of an object (a bitmap of
//! [`ferro_bitmap_create`](crate::ferro_bitmap_create), and what later parts of the ABI share the
//! same way, such as the frames of a headless window) and describes it in a [`FerroBuffer`]: the
//! address of the first row, the stride, the pixel and alpha formats, the size in pixels, the
//! length in bytes and the generation of the content. The language reads or writes the rows in
//! place, with no copy and no call per pixel, and gives the memory back with
//! [`ferro_buffer_release`]. A release after a write raises the generation and invalidates what
//! shows the content: the next frame draws the new pixels.
//!
//! **One kind of token.** A lock is an `int64_t` token with a generation, as a handle is: a token
//! that was released is a checked error ([`FERRO_NOT_FOUND`]), never a dangling lock. The lock
//! holds a counted reference to its object, so the memory stays valid until the release even when
//! the language releases the handle of the object in between.
//!
//! **Providers.** What can be locked is a [`BufferProvider`]: the bitmaps of `images.rs`, and what a
//! later part registers with [`register_provider`] (a function that answers for the objects of its
//! kind). The pattern, the fields and the rules stay the same for every provider.

// With the feature `buffers` alone (a part that shares memory without bitmaps) the hooks for a
// provider and the conversions of the formats wait for the part that uses them.
#![cfg_attr(not(feature = "images"), allow(dead_code))]

use crate::error::{status, status_or_value, Error, Result};
use crate::handles;
use crate::thread::UiCell;
use crate::{
    FerroHandle, FerroStatus, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_FOUND,
    FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER,
};
use ferroui_base::platform::{AlphaFormat, ILockedFramebuffer, PixelFormat, PixelFormats};
use ferroui_base::{FerroObject, Ref};
use std::rc::Rc;

/// The version of the layout of [`FerroBuffer`]: a later version only adds fields at the end.
pub const FERRO_BUFFER_LAYOUT: u32 = 1;

/// A pixel format the ABI does not name (the buffer is still mapped; its stride and length hold).
pub const FERRO_PIXEL_UNKNOWN: i32 = 0;
/// 32 bits a pixel: blue, green, red, alpha, one byte each in that order in memory.
pub const FERRO_PIXEL_BGRA8888: i32 = 1;
/// 32 bits a pixel: red, green, blue, alpha, one byte each in that order in memory.
pub const FERRO_PIXEL_RGBA8888: i32 = 2;
/// 16 bits a pixel: 5 bits of red, 6 of green, 5 of blue (little-endian).
pub const FERRO_PIXEL_RGB565: i32 = 3;
/// 8 bits a pixel: a grey level.
pub const FERRO_PIXEL_GRAY8: i32 = 4;

/// The colour components are premultiplied by the alpha.
pub const FERRO_ALPHA_PREMUL: i32 = 0;
/// The colour components are not premultiplied.
pub const FERRO_ALPHA_UNPREMUL: i32 = 1;
/// Every pixel is opaque; the alpha is ignored.
pub const FERRO_ALPHA_OPAQUE: i32 = 2;

/// [`ferro_buffer_lock`]: the memory is read.
pub const FERRO_BUFFER_READ: i32 = 1;
/// [`ferro_buffer_lock`]: the memory is written; the release raises the generation and invalidates
/// what shows the content.
pub const FERRO_BUFFER_WRITE: i32 = 2;
/// [`ferro_buffer_lock`]: the memory is read and written.
pub const FERRO_BUFFER_READ_WRITE: i32 = 3;

/// [`ferro_buffer_field`]: the address of the first row, as an integer.
pub const FERRO_BUFFER_FIELD_DATA: i32 = 1;
/// [`ferro_buffer_field`]: the bytes from one row to the next.
pub const FERRO_BUFFER_FIELD_STRIDE: i32 = 2;
/// [`ferro_buffer_field`]: the width in pixels.
pub const FERRO_BUFFER_FIELD_WIDTH: i32 = 3;
/// [`ferro_buffer_field`]: the height in pixels.
pub const FERRO_BUFFER_FIELD_HEIGHT: i32 = 4;
/// [`ferro_buffer_field`]: the pixel format (`FERRO_PIXEL_*`).
pub const FERRO_BUFFER_FIELD_FORMAT: i32 = 5;
/// [`ferro_buffer_field`]: the alpha format (`FERRO_ALPHA_*`).
pub const FERRO_BUFFER_FIELD_ALPHA: i32 = 6;
/// [`ferro_buffer_field`]: the length of the memory in bytes.
pub const FERRO_BUFFER_FIELD_LENGTH: i32 = 7;
/// [`ferro_buffer_field`]: the generation of the content when it was locked.
pub const FERRO_BUFFER_FIELD_GENERATION: i32 = 8;

/// The memory of a locked object ([`ferro_buffer_lock`]): valid until [`ferro_buffer_release`].
/// Rows are `stride` bytes apart; the first `width` pixels of a row are the image, what follows
/// up to the stride is padding.
#[repr(C)]
pub struct FerroBuffer {
    /// [`FERRO_BUFFER_LAYOUT`].
    pub layout: u32,
    /// The pixel format (`FERRO_PIXEL_*`).
    pub format: i32,
    /// The alpha format (`FERRO_ALPHA_*`).
    pub alpha: i32,
    /// The width in pixels.
    pub width: i32,
    /// The height in pixels.
    pub height: i32,
    /// The bytes from the start of one row to the start of the next.
    pub stride: i32,
    /// The first byte of the first row.
    pub data: *mut u8,
    /// The length of the memory in bytes: `stride * height`.
    pub length: i64,
    /// The generation of the content: raised by every release of a lock that wrote, starting at
    /// `1`. A reader that kept the generation of what it read knows whether anything changed.
    pub generation: u64,
}

/// What can be locked: the memory of an object of one kind.
pub(crate) trait BufferProvider {
    /// Maps the memory for `access` (`FERRO_BUFFER_*`): the framebuffer, valid until it is
    /// disposed.
    fn lock(&self, access: i32) -> Result<Rc<dyn ILockedFramebuffer>>;

    /// Called once after the framebuffer of a lock was disposed: `written` when the lock could
    /// write. A provider raises its generation and invalidates what shows it.
    fn unlocked(&self, written: bool);

    /// The generation of the content.
    fn generation(&self) -> u64;
}

/// Answers whether an object is a provider of a kind, and gives it.
pub(crate) type ProviderOf = fn(&Ref<FerroObject>) -> Option<Rc<dyn BufferProvider>>;

/// A lock that runs: the object it keeps alive, its provider, its memory and its access.
struct Lock {
    object: Ref<FerroObject>,
    provider: Rc<dyn BufferProvider>,
    framebuffer: Rc<dyn ILockedFramebuffer>,
    access: i32,
}

struct Slot {
    generation: u32,
    lock: Option<Lock>,
}

struct Locks {
    slots: Vec<Slot>,
    free: Vec<u32>,
    /// The kinds of providers, registered by the first call that makes an object of the kind.
    providers: Vec<ProviderOf>,
}

static LOCKS: UiCell<Locks> = UiCell::new(Locks { slots: Vec::new(), free: Vec::new(), providers: Vec::new() });

/// Registers a kind of provider: `answers` answers for the objects of the kind. Called by the
/// first call that makes such an object, so a program that makes none links none of it.
pub(crate) fn register_provider(answers: ProviderOf) -> Result<()> {
    LOCKS.with(|locks| {
        if !locks.providers.iter().any(|known| std::ptr::fn_addr_eq(*known, answers)) {
            locks.providers.push(answers);
        }
    })
}

/// The pixel format of the ABI for a format of the framework.
pub(crate) fn format_code(format: PixelFormat) -> i32 {
    match format {
        format if format == PixelFormats::BGRA8888 => FERRO_PIXEL_BGRA8888,
        format if format == PixelFormats::RGBA8888 => FERRO_PIXEL_RGBA8888,
        format if format == PixelFormats::RGB565 => FERRO_PIXEL_RGB565,
        format if format == PixelFormats::GRAY8 => FERRO_PIXEL_GRAY8,
        _ => FERRO_PIXEL_UNKNOWN,
    }
}

/// The format of the framework for a pixel format of the ABI.
pub(crate) fn pixel_format(code: i32) -> Result<PixelFormat> {
    match code {
        FERRO_PIXEL_BGRA8888 => Ok(PixelFormats::BGRA8888),
        FERRO_PIXEL_RGBA8888 => Ok(PixelFormats::RGBA8888),
        FERRO_PIXEL_RGB565 => Ok(PixelFormats::RGB565),
        FERRO_PIXEL_GRAY8 => Ok(PixelFormats::GRAY8),
        _ => Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{code} is not a pixel format"))),
    }
}

/// The alpha format of the ABI for one of the framework.
pub(crate) fn alpha_code(alpha: AlphaFormat) -> i32 {
    match alpha {
        AlphaFormat::Premul => FERRO_ALPHA_PREMUL,
        AlphaFormat::Unpremul => FERRO_ALPHA_UNPREMUL,
        AlphaFormat::Opaque => FERRO_ALPHA_OPAQUE,
    }
}

/// The alpha format of the framework for one of the ABI.
pub(crate) fn alpha_format(code: i32) -> Result<AlphaFormat> {
    match code {
        FERRO_ALPHA_PREMUL => Ok(AlphaFormat::Premul),
        FERRO_ALPHA_UNPREMUL => Ok(AlphaFormat::Unpremul),
        FERRO_ALPHA_OPAQUE => Ok(AlphaFormat::Opaque),
        _ => Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{code} is not an alpha format"))),
    }
}

/// The provider of an object, from the kinds registered so far.
fn provider_of(object: &Ref<FerroObject>) -> Result<Rc<dyn BufferProvider>> {
    let kinds = LOCKS.with(|locks| locks.providers.clone())?;
    kinds
        .iter()
        .find_map(|answers| answers(object))
        .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the object has no memory to lock"))
}

#[inline]
fn split(token: i64) -> Option<(usize, u32)> {
    let token = u64::try_from(token).ok()?;
    let index = (token & 0xFFFF_FFFF) as usize;
    (index != 0).then(|| (index - 1, (token >> 32) as u32))
}

#[cold]
fn bad_lock(token: i64) -> Error {
    Error::new(FERRO_NOT_FOUND, format!("the lock {token:#x} was released or never issued"))
}

/// Runs `read` with the lock of `token`.
fn with_lock<R>(token: i64, read: impl FnOnce(&Lock) -> R) -> Result<R> {
    LOCKS
        .with(|locks| {
            let (index, generation) = split(token)?;
            let slot = locks.slots.get(index).filter(|slot| slot.generation == generation)?;
            slot.lock.as_ref().map(read)
        })?
        .ok_or_else(|| bad_lock(token))
}

/// The description of the memory of a lock.
fn describe(lock: &Lock) -> FerroBuffer {
    let framebuffer = &*lock.framebuffer;
    let size = framebuffer.size();
    let stride = framebuffer.row_bytes();
    FerroBuffer {
        layout: FERRO_BUFFER_LAYOUT,
        format: format_code(framebuffer.format()),
        alpha: alpha_code(framebuffer.alpha_format()),
        width: size.width,
        height: size.height,
        stride,
        data: framebuffer.address(),
        length: i64::from(stride) * i64::from(size.height),
        generation: lock.provider.generation(),
    }
}

/// Locks the memory of `object` for `access` ([`FERRO_BUFFER_READ`], [`FERRO_BUFFER_WRITE`] or
/// [`FERRO_BUFFER_READ_WRITE`]) and returns a positive lock token, or a negative status. When
/// `buffer` is not `NULL`, the memory is described there (a language that cannot read a structure
/// passes `NULL` and asks [`ferro_buffer_field`]).
///
/// The memory stays mapped and valid until [`ferro_buffer_release`]: the language reads and
/// writes it in place, from any thread, as long as it is done before the release. An object has
/// one lock at a time ([`FERRO_INVALID_STATE`] for a second one); the lock holds a counted
/// reference to it. A bitmap that is not writeable is locked for reading only
/// ([`FERRO_NOT_SUPPORTED`] for a write). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_buffer_lock(object: FerroHandle, access: i32, buffer: *mut FerroBuffer) -> i64 {
    status_or_value(|| {
        if !(FERRO_BUFFER_READ..=FERRO_BUFFER_READ_WRITE).contains(&access) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{access} is not an access to a buffer")));
        }
        let object = handles::get(object)?;
        let address = handles::address(&object);
        let locked = LOCKS.with(|locks| {
            locks.slots.iter().filter_map(|slot| slot.lock.as_ref()).any(|lock| handles::address(&lock.object) == address)
        })?;
        if locked {
            return Err(Error::new(FERRO_INVALID_STATE, "the object is locked already: release its lock first"));
        }
        let provider = provider_of(&object)?;
        let framebuffer = provider.lock(access)?;
        let lock = Lock { object, provider, framebuffer, access };
        if !buffer.is_null() {
            // SAFETY: checked for NULL; the caller passes a pointer to a `FerroBuffer`.
            unsafe { buffer.write(describe(&lock)) };
        }
        LOCKS.with(|locks| {
            let index = match locks.free.pop() {
                Some(index) => index as usize,
                None => {
                    locks.slots.push(Slot { generation: 1, lock: None });
                    locks.slots.len() - 1
                }
            };
            let slot = &mut locks.slots[index];
            slot.lock = Some(lock);
            ((i64::from(slot.generation)) << 32) | (index as i64 + 1)
        })
    })
}

/// One field of the memory of a lock (`FERRO_BUFFER_FIELD_*`): for a language that cannot read a
/// [`FerroBuffer`]. The address is returned as an integer. A negative status for a lock that was
/// released or a field that does not exist. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_buffer_field(lock: i64, field: i32) -> i64 {
    status_or_value(|| {
        let described = with_lock(lock, describe)?;
        Ok(match field {
            FERRO_BUFFER_FIELD_DATA => described.data as usize as i64,
            FERRO_BUFFER_FIELD_STRIDE => i64::from(described.stride),
            FERRO_BUFFER_FIELD_WIDTH => i64::from(described.width),
            FERRO_BUFFER_FIELD_HEIGHT => i64::from(described.height),
            FERRO_BUFFER_FIELD_FORMAT => i64::from(described.format),
            FERRO_BUFFER_FIELD_ALPHA => i64::from(described.alpha),
            FERRO_BUFFER_FIELD_LENGTH => described.length,
            FERRO_BUFFER_FIELD_GENERATION => described.generation as i64,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{field} is not a field of a buffer"))),
        })
    })
}

/// Releases a lock of [`ferro_buffer_lock`]: the memory is unmapped (the pointer is no longer
/// valid), and after a lock that could write the generation is raised and what shows the content
/// is invalidated, so the next frame draws the new pixels. The token is not valid afterwards
/// ([`FERRO_NOT_FOUND`]). UI thread only; another thread posts the release with
/// [`ferro_post`](crate::ferro_post).
#[no_mangle]
pub extern "C" fn ferro_buffer_release(lock: i64) -> FerroStatus {
    status(|| release(lock, None))
}

/// Releases `lock`: as a lock that wrote when it was locked for writing, or as `wrote` says (a
/// copy that was refused writes nothing).
fn release(lock: i64, wrote: Option<bool>) -> Result<()> {
    let taken = LOCKS.with(|locks| {
        let (index, generation) = split(lock)?;
        let slot = locks.slots.get_mut(index).filter(|slot| slot.generation == generation)?;
        let taken = slot.lock.take()?;
        slot.generation = slot.generation.wrapping_add(1).max(1);
        locks.free.push(index as u32);
        Some(taken)
    })?;
    let taken = taken.ok_or_else(|| bad_lock(lock))?;
    // Out of the table: what the release runs (an invalidation) may lock again.
    taken.framebuffer.dispose();
    taken.provider.unlocked(wrote.unwrap_or(taken.access & FERRO_BUFFER_WRITE != 0));
    drop(taken);
    Ok(())
}

/// Maps the memory of `object` for reading during one call of the library, with no token (the PNG
/// encoder and the image comparison of the headless API, #2042): the memory a lock of the language
/// mapped for reading is read as it is, else the object is locked for reading until `read`
/// returns. An object locked for writing is refused ([`FERRO_INVALID_STATE`]): its memory may be
/// written meanwhile.
#[cfg_attr(not(all(feature = "headless", not(target_os = "android"))), allow(dead_code))]
pub(crate) fn read<R>(object: &Ref<FerroObject>, read: impl FnOnce(&dyn ILockedFramebuffer) -> Result<R>) -> Result<R> {
    let address = handles::address(object);
    let held = LOCKS.with(|locks| {
        locks
            .slots
            .iter()
            .filter_map(|slot| slot.lock.as_ref())
            .find(|lock| handles::address(&lock.object) == address)
            .map(|lock| (lock.access, lock.framebuffer.clone()))
    })?;
    match held {
        Some((access, _)) if access & FERRO_BUFFER_WRITE != 0 => {
            Err(Error::new(FERRO_INVALID_STATE, "the object is locked for writing: release the lock first"))
        }
        Some((_, framebuffer)) => read(&*framebuffer),
        None => {
            let provider = provider_of(object)?;
            let framebuffer = provider.lock(FERRO_BUFFER_READ)?;
            let result = read(&*framebuffer);
            framebuffer.dispose();
            provider.unlocked(false);
            result
        }
    }
}

/// The generation of the content of `object`, without a lock: raised by every release of a lock
/// that wrote, starting at `1` (a negative status for an object without memory). A reader that
/// kept the generation of what it read knows whether anything changed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_buffer_generation(object: FerroHandle) -> i64 {
    status_or_value(|| {
        let object = handles::get(object)?;
        Ok(provider_of(&object)?.generation() as i64)
    })
}

/// The rectangle of a copy, checked against the size of the memory: the byte offset of its first
/// pixel, the bytes of a row of it, and the bytes of a pixel.
fn region(buffer: &FerroBuffer, x: i32, y: i32, width: i32, height: i32) -> Result<(usize, usize)> {
    if x < 0 || y < 0 || width <= 0 || height <= 0 || x > buffer.width - width || y > buffer.height - height {
        return Err(Error::new(
            FERRO_INVALID_ARGUMENT,
            format!("the rectangle {x},{y} {width}x{height} is not inside {}x{}", buffer.width, buffer.height),
        ));
    }
    let bits = match buffer.format {
        FERRO_PIXEL_BGRA8888 | FERRO_PIXEL_RGBA8888 => 32,
        FERRO_PIXEL_RGB565 => 16,
        FERRO_PIXEL_GRAY8 => 8,
        _ => return Err(Error::new(FERRO_NOT_SUPPORTED, "the pixel format of the memory has no copy")),
    };
    let bytes = bits / 8;
    let offset = y as usize * buffer.stride as usize + x as usize * bytes;
    Ok((offset, width as usize * bytes))
}

/// Copies rows between the memory of a lock and the caller's: `to_buffer` writes into the memory.
///
/// # Safety
/// `pixels` points at `length` bytes the caller owns, as the copy functions document.
#[allow(clippy::too_many_arguments)]
unsafe fn copy(
    object: FerroHandle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    stride: i32,
    pixels: *mut u8,
    length: i64,
    to_buffer: bool,
) -> Result<()> {
    if pixels.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the pixels are NULL"));
    }
    let access = if to_buffer { FERRO_BUFFER_WRITE } else { FERRO_BUFFER_READ };
    let mut buffer = std::mem::MaybeUninit::<FerroBuffer>::uninit();
    // SAFETY: a pointer to a local the call writes.
    let lock = unsafe { ferro_buffer_lock(object, access, buffer.as_mut_ptr()) };
    if lock < 0 {
        return Err(Error::new(lock as FerroStatus, crate::error::last_message()));
    }
    // SAFETY: a successful lock wrote the description.
    let buffer = unsafe { buffer.assume_init() };
    let result = region(&buffer, x, y, width, height).and_then(|(offset, row)| {
        if (stride as i64) < row as i64 {
            return Err(Error::new(FERRO_BUFFER_TOO_SMALL, format!("a stride of {stride} is less than a row of {row}")));
        }
        let needed = stride as i64 * (height as i64 - 1) + row as i64;
        if length < needed {
            return Err(Error::new(FERRO_BUFFER_TOO_SMALL, format!("{length} bytes are less than the {needed} of the rectangle")));
        }
        for line in 0..height as usize {
            // SAFETY: the rectangle is inside the mapped memory (`region`), and the caller passes
            // `height` rows of at least `row` bytes, `stride` apart.
            unsafe {
                let mapped = buffer.data.add(offset + line * buffer.stride as usize);
                let own = pixels.add(line * stride as usize);
                if to_buffer {
                    std::ptr::copy_nonoverlapping(own, mapped, row);
                } else {
                    std::ptr::copy_nonoverlapping(mapped, own, row);
                }
            }
        }
        Ok(())
    });
    let released = release(lock, Some(to_buffer && result.is_ok()));
    result?;
    released?;
    Ok(())
}

/// Copies the pixels of the rectangle `x`, `y`, `width`, `height` of the memory of `object` into
/// `pixels` (`capacity` bytes, rows `stride` bytes apart, in the pixel format of the memory; the
/// last row needs only its pixels, fewer bytes are [`FERRO_BUFFER_TOO_SMALL`]): a lock, a copy and
/// a release in one call, for a language that cannot use the pointer of a lock. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_buffer_read(
    object: FerroHandle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    stride: i32,
    pixels: *mut u8,
    capacity: i64,
) -> FerroStatus {
    // SAFETY: the caller passes the buffer as documented.
    status(|| unsafe { copy(object, x, y, width, height, stride, pixels, capacity, false) })
}

/// Copies `pixels` (`length` bytes, rows `stride` bytes apart, in the pixel format of the memory;
/// the last row needs only its pixels, fewer bytes are [`FERRO_BUFFER_TOO_SMALL`]) into the
/// rectangle `x`, `y`, `width`, `height` of the memory of `object`, and releases it as a lock that
/// wrote does (the generation is raised, what shows it is invalidated): one copy, for a language
/// that cannot use the pointer of a lock. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_buffer_write(
    object: FerroHandle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    stride: i32,
    pixels: *const u8,
    length: i64,
) -> FerroStatus {
    // SAFETY: the caller passes the pixels as documented; they are only read.
    status(|| unsafe { copy(object, x, y, width, height, stride, pixels.cast_mut(), length, true) })
}
