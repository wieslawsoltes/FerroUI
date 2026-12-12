//! The data path of shared buffers (docs/c-abi.md, section 28; #2069): a lock and a release of a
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
