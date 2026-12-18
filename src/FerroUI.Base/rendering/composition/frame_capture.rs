//! The frame a composition target shows, read back from the renderer that drew it (#2257): what a
//! test of a window on screen compares with a golden image, and what the C ABI writes as a PNG.
//!
//! The frame is never drawn again by another renderer. A target that keeps its frame in a layer
//! (every target whose surface does not keep the previous frame, such as the swapchains of the
//! GPU backends) gives the pixels of that layer, read back from the device that drew them. A target
//! that draws straight onto a surface that keeps its frame has its tree drawn again by the same
//! backend into an offscreen target: on the device when the backend has one, and only then. A
//! backend with a graphics device whose offscreen targets are not on that device cannot be read
//! back, and the capture says so ([`FrameCaptureErrorKind::NotSupported`]).
//!
//! Behind the feature `frame-capture`: an application that does not capture links none of it.

use super::server::ServerCompositionTarget;
use super::{CompositionTarget, ServerJobError, ServerJobTask};
use crate::media::imaging::Bitmap;
use crate::platform::{AlphaFormat, ILockedFramebuffer, PixelFormat, PixelFormats};
use crate::{PixelRect, Vector};
use std::sync::Arc;

/// Why a frame could not be captured or compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameCaptureErrorKind {
    /// The target has no frame to give yet: it has drawn none, it waits for its surface, it is not
    /// enabled (a minimized window) or it has not drawn its new size yet. A later frame may give
    /// one.
    NotReady,
    /// The backend cannot read or compare its frames without drawing them on another renderer.
    NotSupported,
    /// An argument to the comparison was invalid (for example, the frame and reference dimensions
    /// do not match).
    InvalidArgument,
}

/// The error of a frame capture or comparison ([`CompositionTarget::capture_frame`],
/// [`CompositionTarget::compare_frame`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameCaptureError {
    kind: FrameCaptureErrorKind,
    message: &'static str,
}

impl FrameCaptureError {
    /// A capture without a frame yet, for `message`; public for the tests of the layers above, which
    /// complete a capture task with it.
    pub const fn not_ready(message: &'static str) -> Self {
        Self { kind: FrameCaptureErrorKind::NotReady, message }
    }

    /// A capture the backend cannot make, for `message`.
    pub const fn not_supported(message: &'static str) -> Self {
        Self { kind: FrameCaptureErrorKind::NotSupported, message }
    }

    /// An invalid comparison argument, for `message`.
    pub const fn invalid_argument(message: &'static str) -> Self {
        Self { kind: FrameCaptureErrorKind::InvalidArgument, message }
    }

    /// Why the frame could not be captured or compared.
    pub fn kind(&self) -> FrameCaptureErrorKind {
        self.kind
    }

    /// The error of a failed capture task, if it is one of these.
    pub fn of(error: &ServerJobError) -> Option<&FrameCaptureError> {
        error.downcast_ref::<FrameCaptureError>()
    }
}

impl std::fmt::Display for FrameCaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FrameCaptureError {}

/// The result of comparing a window's rendered frame against a reference bitmap (#2368).
pub struct FrameComparison {
    /// Number of pixels whose premultiplied RGBA channels differed by more than `tolerance`.
    pub differing_pixels: u64,
    /// Total number of pixels compared (`width * height`).
    pub total_pixels: u64,
    /// Tight pixel bounding box of differing pixels (`0, 0, 0, 0` when `differing_pixels == 0`).
    pub diff_bounds: PixelRect,
    /// Optional diff bitmap (red highlights over a faded grey copy of the frame), allocated only
    /// when requested.
    pub diff_image: Option<Bitmap>,
}

/// The order of the red, green, blue and alpha bytes of a 32-bit pixel format.
fn channels(format: PixelFormat) -> Result<[usize; 4], FrameCaptureError> {
    if format == PixelFormats::RGBA8888 {
        Ok([0, 1, 2, 3])
    } else if format == PixelFormats::BGRA8888 {
        Ok([2, 1, 0, 3])
    } else {
        Err(FrameCaptureError::not_supported("only 32-bit RGBA8888 or BGRA8888 bitmaps can be compared"))
    }
}

/// A pixel converted to premultiplied RGBA.
#[inline]
fn premultiplied(pixel: &[u8], order: [usize; 4], alpha: AlphaFormat) -> [u8; 4] {
    let [r, g, b, a] = order.map(|index| pixel[index]);
    match alpha {
        AlphaFormat::Opaque => [r, g, b, 255],
        AlphaFormat::Premul => [r, g, b, a],
        AlphaFormat::Unpremul => {
            let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            [scale(r), scale(g), scale(b), a]
        }
    }
}

/// Compares two locked framebuffers in place without PNG encoding or decoding (#2368).
///
/// Returns exact `differing_pixels`, `total_pixels`, tight `diff_bounds` (`0, 0, 0, 0` when
/// `differing_pixels == 0`), and optionally a red-on-grey diff bitmap when `want_diff_image` is
/// true.
pub fn compare_framebuffers(
    actual: &dyn ILockedFramebuffer,
    expected: &dyn ILockedFramebuffer,
    tolerance: u8,
    want_diff_image: bool,
) -> Result<FrameComparison, FrameCaptureError> {
    let a_size = actual.size();
    let e_size = expected.size();
    if a_size != e_size {
        return Err(FrameCaptureError::invalid_argument("the frame and reference images differ in size"));
    }
    let (a_order, e_order) = (channels(actual.format())?, channels(expected.format())?);
    let (a_alpha, e_alpha) = (actual.alpha_format(), expected.alpha_format());
    let width = a_size.width.max(0) as usize;
    let height = a_size.height.max(0) as usize;
    let total_pixels = (width as u64).saturating_mul(height as u64);
    let a_data = actual.address().cast_const();
    let e_data = expected.address().cast_const();
    let a_stride = actual.row_bytes() as usize;
    let e_stride = expected.row_bytes() as usize;

    let same_layout = a_order == e_order && a_alpha == e_alpha && a_alpha != AlphaFormat::Opaque;
    let mut differing_pixels = 0u64;
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut out = want_diff_image.then(|| vec![0u8; width * height * 4]);

    for y in 0..height {
        // SAFETY: each locked framebuffer has `height` rows of `width` 4-byte pixels spaced by
        // `row_bytes` bytes for the duration of the lock.
        let (a_row, e_row) = unsafe {
            (
                std::slice::from_raw_parts(a_data.add(y * a_stride), width * 4),
                std::slice::from_raw_parts(e_data.add(y * e_stride), width * 4),
            )
        };
        if out.is_none() && same_layout && a_row == e_row {
            continue;
        }
        for x in 0..width {
            let a = premultiplied(&a_row[x * 4..x * 4 + 4], a_order, a_alpha);
            let e = premultiplied(&e_row[x * 4..x * 4 + 4], e_order, e_alpha);
            let differs = a.iter().zip(e.iter()).any(|(ac, ec)| ac.abs_diff(*ec) > tolerance);
            if differs {
                differing_pixels += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            if let Some(out) = out.as_mut() {
                let pixel = &mut out[(y * width + x) * 4..(y * width + x) * 4 + 4];
                if differs {
                    pixel.copy_from_slice(&[255, 0, 0, 255]);
                } else {
                    let luma = (u32::from(a[0]) * 77 + u32::from(a[1]) * 150 + u32::from(a[2]) * 29) >> 8;
                    let grey = (191 + luma / 4) as u8;
                    pixel.copy_from_slice(&[grey, grey, grey, 255]);
                }
            }
        }
    }

    let diff_bounds = if differing_pixels == 0 {
        PixelRect::new(0, 0, 0, 0)
    } else {
        PixelRect::new(min_x as i32, min_y as i32, (max_x - min_x + 1) as i32, (max_y - min_y + 1) as i32)
    };
    let diff_image = out.map(|pixels| {
        Bitmap::from_pixels(
            PixelFormats::RGBA8888,
            AlphaFormat::Premul,
            &pixels,
            a_size,
            Vector::new(96.0, 96.0),
            a_size.width * 4,
        )
    });

    Ok(FrameComparison { differing_pixels, total_pixels, diff_bounds, diff_image })
}

impl CompositionTarget {
    /// Captures the frame of the target: a bitmap of its size in device pixels, with the pixels the
    /// renderer drew. The task completes on the thread that renders, after the targets have
    /// rendered the next batch, which carries every change made before the call; its continuations
    /// run on this thread.
    ///
    /// The task is faulted with a [`FrameCaptureError`]: [`NotReady`](FrameCaptureErrorKind::NotReady)
    /// when the target has no frame for that batch (the caller may ask again for a later one), and
    /// [`NotSupported`](FrameCaptureErrorKind::NotSupported) when the backend cannot read its frames
    /// back.
    pub fn capture_frame(&self) -> ServerJobTask<Bitmap> {
        if self.is_disposed() {
            return ServerJobTask::from_exception(Arc::new(FrameCaptureError::not_ready("the target is disposed")));
        }
        let server = self.server();
        self.compositor().invoke_server_job_async(
            move |compositor| {
                let Some(target) = compositor.get::<ServerCompositionTarget>(server) else {
                    let error: ServerJobError = Arc::new(FrameCaptureError::not_ready("the target no longer exists"));
                    return Err(error);
                };
                match target.capture_frame(compositor) {
                    Ok(frame) => Ok(Bitmap::from_impl(frame)),
                    Err(error) => Err(Arc::new(error)),
                }
            },
            true,
        )
    }

    /// Compares the next rendered frame of the target against `reference` (#2368).
    ///
    /// When the target renders to a GPU layer that supports GPU comparison and `want_diff_image` is
    /// false, matching frames are detected directly on the GPU without a full-frame readback. When
    /// pixels differ (or GPU comparison is unavailable), the rendered frame is compared in memory
    /// against `reference` without PNG encoding or decoding.
    pub fn compare_frame(
        &self,
        reference: &Bitmap,
        tolerance: u8,
        want_diff_image: bool,
    ) -> ServerJobTask<FrameComparison> {
        if self.is_disposed() {
            return ServerJobTask::from_exception(Arc::new(FrameCaptureError::not_ready("the target is disposed")));
        }
        let server = self.server();
        let reference_impl = reference.platform_impl().item();
        self.compositor().invoke_server_job_async(
            move |compositor| {
                let Some(target) = compositor.get::<ServerCompositionTarget>(server) else {
                    let error: ServerJobError = Arc::new(FrameCaptureError::not_ready("the target no longer exists"));
                    return Err(error);
                };
                match target.compare_frame(compositor, &reference_impl, tolerance, want_diff_image) {
                    Ok(result) => Ok(result),
                    Err(error) => Err(Arc::new(error)),
                }
            },
            true,
        )
    }
}
