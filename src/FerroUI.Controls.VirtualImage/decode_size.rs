//! Quantized target decode dimension calculation for virtualized thumbnails.

use ferroui_base::Size;

/// Default pixel quantization step used by [`DecodeSizeCalculator::compute`].
pub const DEFAULT_DECODE_SIZE_STEP: i32 = 32;

/// Maximum target pixel dimension clamped by aspect-preserving decoders.
pub const MAX_DECODE_DIMENSION: i32 = 8192;

/// Computes quantized target decode dimensions from layout bounds and display DPI scaling
/// so virtualized thumbnails decode at minimal RAM/VRAM cost without churning cache keys.
pub struct DecodeSizeCalculator;

impl DecodeSizeCalculator {
    /// Computes `(decode_width, decode_height)` in physical pixels.
    ///
    /// Rules:
    /// 1. If either `explicit_decode_width > 0` or `explicit_decode_height > 0`, explicit
    ///    dimensions win directly (with any unset/non-positive side normalized to `0`).
    /// 2. Otherwise, if `!auto_decode_size`, returns `(0, 0)` (unconstrained decode).
    /// 3. Otherwise, multiplies `layout_size` by finite positive `render_scaling` (defaulting
    ///    to `1.0`) and rounds each positive axis up to a multiple of `bucket_step_pixels.max(1)`.
    pub fn compute(
        layout_size: Size,
        render_scaling: f64,
        explicit_decode_width: Option<i32>,
        explicit_decode_height: Option<i32>,
        auto_decode_size: bool,
        bucket_step_pixels: i32,
    ) -> (i32, i32) {
        let ew = explicit_decode_width.unwrap_or(0);
        let eh = explicit_decode_height.unwrap_or(0);
        if ew > 0 || eh > 0 {
            return (ew.max(0), eh.max(0));
        }

        if !auto_decode_size {
            return (0, 0);
        }

        let scale = if render_scaling.is_finite() && render_scaling > 0.0 {
            render_scaling
        } else {
            1.0
        };
        let step = bucket_step_pixels.max(1);

        let width = quantize_pixels(layout_size.width * scale, step);
        let height = quantize_pixels(layout_size.height * scale, step);
        (width, height)
    }

    /// Computes aspect-preserving target pixel dimensions clamped to `1..=max_dimension`.
    pub fn compute_aspect_fit(
        intrinsic_width: f64,
        intrinsic_height: f64,
        target_width: i32,
        target_height: i32,
        max_dimension: i32,
    ) -> (i32, i32) {
        let max_dim = max_dimension.max(1);
        let iw = if intrinsic_width.is_finite() && intrinsic_width > 0.0 {
            intrinsic_width
        } else {
            1.0
        };
        let ih = if intrinsic_height.is_finite() && intrinsic_height > 0.0 {
            intrinsic_height
        } else {
            1.0
        };
        let aspect = iw / ih.max(1.0);

        let (w, h) = if target_width > 0 && target_height > 0 {
            let fit_by_width_h = f64::from(target_width) / aspect;
            if fit_by_width_h <= f64::from(target_height) {
                (target_width, fit_by_width_h.round().max(1.0) as i32)
            } else {
                ((f64::from(target_height) * aspect).round().max(1.0) as i32, target_height)
            }
        } else if target_width > 0 {
            (target_width, (f64::from(target_width) / aspect).round().max(1.0) as i32)
        } else if target_height > 0 {
            ((f64::from(target_height) * aspect).round().max(1.0) as i32, target_height)
        } else {
            (iw.ceil().max(1.0) as i32, ih.ceil().max(1.0) as i32)
        };

        (w.clamp(1, max_dim), h.clamp(1, max_dim))
    }
}

/// Rounds positive finite `raw_pixels` up to a multiple of `step.max(1)`, returning `0`
/// for non-positive or non-finite inputs.
pub fn quantize_pixels(raw_pixels: f64, step: i32) -> i32 {
    if !raw_pixels.is_finite() || raw_pixels <= 0.0 {
        return 0;
    }
    let step = step.max(1) as i64;
    let ceiled = raw_pixels.ceil().min(i32::MAX as f64) as i64;
    if step <= 1 {
        return ceiled.clamp(0, i32::MAX as i64) as i32;
    }
    let quantized = ((ceiled + step - 1) / step) * step;
    quantized.clamp(0, i32::MAX as i64) as i32
}
