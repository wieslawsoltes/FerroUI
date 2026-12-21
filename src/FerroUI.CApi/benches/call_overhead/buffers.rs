//! The data path of shared buffers (docs/c-abi.md, section 32; #2069): a lock and a release of a
//! writeable bitmap through the ABI (`ferro_buffer_lock` and `ferro_buffer_release`) against the
//! lock in Rust, and a write of 16 by 16 pixels in one copy (`ferro_buffer_write`) against the
//! lock, the copy and the release in Rust. The bitmaps live in memory (the renderer of the image
//! tests): the lines measure the ABI, not the upload of a backend.

use crate::harness::{measure, Measured};
use crate::memory_renderer::MemoryRenderer;
use ferroui_base::media::imaging::WriteableBitmap;
use ferroui_base::platform::{AlphaFormat, IPlatformRenderInterface, PixelFormats};
use ferroui_base::{FerroLocator, PixelSize, Vector};
use ferroui_capi::*;
use std::hint::black_box;
use std::rc::Rc;

const SIZE: i32 = 64;

/// A writeable bitmap in Rust and one through the ABI, of the same size and format, with the
/// renderer of the tests installed.
fn bitmaps() -> (WriteableBitmap, FerroHandle) {
    let renderer: Rc<dyn IPlatformRenderInterface> = Rc::new(MemoryRenderer);
    FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(renderer);
    let rust = WriteableBitmap::new(
        PixelSize::new(SIZE, SIZE),
        Vector::new(96.0, 96.0),
        Some(PixelFormats::BGRA8888),
        Some(AlphaFormat::Premul),
    );
    let abi = ferro_bitmap_create(SIZE, SIZE, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
    assert_ne!(abi, 0, "a bitmap through the ABI");
    (rust, abi)
}

/// A lock and a release (`registered.rs`, `buffers/lock and release`).
pub fn lock_and_release() -> Measured {
    let (rust, bitmap) = bitmaps();
    let rust_time = measure(|_| {
        let lock = rust.lock();
        black_box(lock.address());
        lock.dispose();
    });
    let abi = measure(|_| {
        let mut buffer = FerroBuffer {
            layout: 0,
            format: 0,
            alpha: 0,
            width: 0,
            height: 0,
            stride: 0,
            data: std::ptr::null_mut(),
            length: 0,
            generation: 0,
        };
        // SAFETY: a pointer to a local.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ_WRITE, &mut buffer) };
        debug_assert!(lock > 0);
        black_box(buffer.data);
        let code = ferro_buffer_release(lock);
        debug_assert_eq!(code, FERRO_OK);
    });
    assert_eq!(ferro_release(bitmap), FERRO_OK);
    Measured::Line { rust: Some(rust_time), abi }
}

/// A copy of 16 by 16 pixels into the bitmap (`buffers/write 16 x 16 pixels (one copy)`).
pub fn write_pixels() -> Measured {
    let (rust, bitmap) = bitmaps();
    let pixels: Vec<u8> = (0..16 * 16 * 4).map(|n| n as u8).collect();
    let rust_time = measure(|_| {
        let lock = rust.lock();
        let stride = lock.row_bytes() as usize;
        lock.with_data(&mut |data| {
            for row in 0..16 {
                data[row * stride..row * stride + 64].copy_from_slice(&pixels[row * 64..row * 64 + 64]);
            }
        });
        lock.dispose();
    });
    let abi = measure(|i| {
        let at = (i & 1) as i32;
        // SAFETY: 16 rows of 64 bytes.
        let code = unsafe { ferro_buffer_write(bitmap, at, at, 16, 16, 64, pixels.as_ptr(), pixels.len() as i64) };
        debug_assert_eq!(code, FERRO_OK);
    });
    assert_eq!(ferro_release(bitmap), FERRO_OK);
    Measured::Line { rust: Some(rust_time), abi }
}

const WIDTH_4K: i32 = 3840;
const HEIGHT_4K: i32 = 2160;
const STRIDE_4K: i32 = WIDTH_4K * 4;
const BYTES_4K: usize = (WIDTH_4K as usize) * (HEIGHT_4K as usize) * 4;

fn bitmaps_4k() -> (WriteableBitmap, FerroHandle) {
    let renderer: Rc<dyn IPlatformRenderInterface> = Rc::new(MemoryRenderer);
    FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(renderer);
    let rust = WriteableBitmap::new(
        PixelSize::new(WIDTH_4K, HEIGHT_4K),
        Vector::new(96.0, 96.0),
        Some(PixelFormats::BGRA8888),
        Some(AlphaFormat::Premul),
    );
    let abi = ferro_bitmap_create(WIDTH_4K, HEIGHT_4K, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
    assert_ne!(abi, 0, "a 4K bitmap through the ABI");
    (rust, abi)
}

/// Zero-copy 4K frame buffer (`3840 x 2160` BGRA8888 = 33,177,600 bytes): lock, write in place,
/// and release (`buffers/4K frame 3840x2160 zero-copy lock+write`).
pub fn frame_4k_zero_copy() -> Measured {
    let (rust, bitmap) = bitmaps_4k();
    let rust_time = crate::harness::measure_n(3, |i| {
        let fill = (i & 0xff) as u8;
        let lock = rust.lock();
        lock.with_data(&mut |data| {
            data[..BYTES_4K].fill(fill);
        });
        lock.dispose();
    });
    let abi = crate::harness::measure_n(3, |i| {
        let fill = (i & 0xff) as u8;
        let mut buffer = FerroBuffer {
            layout: 0,
            format: 0,
            alpha: 0,
            width: 0,
            height: 0,
            stride: 0,
            data: std::ptr::null_mut(),
            length: 0,
            generation: 0,
        };
        // SAFETY: `buffer` is a valid out-pointer; `buffer.data` is valid for `buffer.length` bytes
        // until `ferro_buffer_release`.
        let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, &mut buffer) };
        debug_assert!(lock > 0);
        debug_assert!(buffer.length as usize >= BYTES_4K);
        // SAFETY: `buffer.data` is exclusively locked for writing for at least `BYTES_4K` bytes.
        let slice = unsafe { std::slice::from_raw_parts_mut(buffer.data, BYTES_4K) };
        slice.fill(fill);
        black_box(slice[0]);
        let code = ferro_buffer_release(lock);
        debug_assert_eq!(code, FERRO_OK);
    });
    assert_eq!(ferro_release(bitmap), FERRO_OK);
    Measured::Line { rust: Some(rust_time), abi }
}

/// Copying 4K frame buffer (`3840 x 2160` BGRA8888 = 33,177,600 bytes): host buffer copied via
/// `ferro_buffer_write` against direct lock + copy in Rust
/// (`buffers/4K frame 3840x2160 copy via ferro_buffer_write`).
pub fn frame_4k_copy() -> Measured {
    let (rust, bitmap) = bitmaps_4k();
    let source = vec![0x5Au8; BYTES_4K];
    let rust_time = crate::harness::measure_n(3, |_| {
        let lock = rust.lock();
        lock.with_data(&mut |data| {
            data[..BYTES_4K].copy_from_slice(&source);
        });
        lock.dispose();
    });
    let abi = crate::harness::measure_n(3, |_| {
        // SAFETY: `source` holds `HEIGHT_4K` rows of `STRIDE_4K` bytes.
        let code = unsafe {
            ferro_buffer_write(
                bitmap,
                0,
                0,
                WIDTH_4K,
                HEIGHT_4K,
                STRIDE_4K,
                source.as_ptr(),
                source.len() as i64,
            )
        };
        debug_assert_eq!(code, FERRO_OK);
    });
    assert_eq!(ferro_release(bitmap), FERRO_OK);
    Measured::Line { rust: Some(rust_time), abi }
}
