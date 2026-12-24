//! Visual quality metrics: PSNR (dB), SSIM, reference pre-filtered downsampling, and atlas
//! bilinear edge-bleed probing.

/// Computes Peak Signal-to-Noise Ratio (in dB) between two RGBA8888 buffers over RGB channels.
/// Returns `99.99` dB when images are bit-identical.
pub fn psnr_db(reference: &[u8], actual: &[u8]) -> f64 {
    let n = reference.len().min(actual.len()) / 4;
    if n == 0 {
        return 0.0;
    }
    let mut sse = 0.0f64;
    for i in 0..n {
        let o = i * 4;
        for c in 0..3 {
            let d = reference[o + c] as f64 - actual[o + c] as f64;
            sse += d * d;
        }
    }
    let mse = sse / (n as f64 * 3.0);
    if mse <= 1e-12 {
        99.99
    } else {
        10.0 * (255.0_f64 * 255.0_f64 / mse).log10()
    }
}

/// Computes mean luminance SSIM over non-overlapping `8x8` blocks (`[0.0, 1.0]`).
pub fn ssim_rgba(reference: &[u8], actual: &[u8], width: u32, height: u32) -> f64 {
    let w = width as usize;
    let h = height as usize;
    if w < 8 || h < 8 || reference.len() < w * h * 4 || actual.len() < w * h * 4 {
        return 0.0;
    }

    let luma = |buf: &[u8], x: usize, y: usize| -> f64 {
        let o = (y * w + x) * 4;
        0.299 * buf[o] as f64 + 0.587 * buf[o + 1] as f64 + 0.114 * buf[o + 2] as f64
    };

    const C1: f64 = (0.01 * 255.0) * (0.01 * 255.0);
    const C2: f64 = (0.03 * 255.0) * (0.03 * 255.0);

    let mut total = 0.0f64;
    let mut blocks = 0u64;
    let mut by = 0usize;
    while by + 8 <= h {
        let mut bx = 0usize;
        while bx + 8 <= w {
            let (mut mx, mut my) = (0.0, 0.0);
            for dy in 0..8 {
                for dx in 0..8 {
                    mx += luma(reference, bx + dx, by + dy);
                    my += luma(actual, bx + dx, by + dy);
                }
            }
            mx /= 64.0;
            my /= 64.0;

            let (mut vx, mut vy, mut cov) = (0.0, 0.0, 0.0);
            for dy in 0..8 {
                for dx in 0..8 {
                    let a = luma(reference, bx + dx, by + dy) - mx;
                    let b = luma(actual, bx + dx, by + dy) - my;
                    vx += a * a;
                    vy += b * b;
                    cov += a * b;
                }
            }
            vx /= 63.0;
            vy /= 63.0;
            cov /= 63.0;

            let num = (2.0 * mx * my + C1) * (2.0 * cov + C2);
            let den = (mx * mx + my * my + C1) * (vx + vy + C2);
            total += num / den;
            blocks += 1;
            bx += 8;
        }
        by += 8;
    }
    if blocks == 0 {
        0.0
    } else {
        (total / blocks as f64).clamp(0.0, 1.0)
    }
}

/// High-precision separable Catmull-Rom / Mitchell-Netravali (`B=1/3, C=1/3`) pre-filtered
/// reference downscaler for measuring `decode_to_width` visual fidelity.
pub fn reference_downsample_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    fn mitchell(x: f64) -> f64 {
        let x = x.abs();
        const B: f64 = 1.0 / 3.0;
        const C: f64 = 1.0 / 3.0;
        if x < 1.0 {
            ((12.0 - 9.0 * B - 6.0 * C) * x * x * x + (-18.0 + 12.0 * B + 6.0 * C) * x * x + (6.0 - 2.0 * B)) / 6.0
        } else if x < 2.0 {
            ((-B - 6.0 * C) * x * x * x
                + (6.0 * B + 30.0 * C) * x * x
                + (-12.0 * B - 48.0 * C) * x
                + (8.0 * B + 24.0 * C))
                / 6.0
        } else {
            0.0
        }
    }

    let (sw, sh, dw, dh) = (sw as usize, sh as usize, dw as usize, dh as usize);
    let mut temp = vec![0.0f64; dw * sh * 4];
    let scale_x = sw as f64 / dw as f64;
    let support_x = 2.0 * scale_x.max(1.0);
    for dx in 0..dw {
        let center = (dx as f64 + 0.5) * scale_x - 0.5;
        let left = (center - support_x).floor().max(0.0) as usize;
        let right = (center + support_x).ceil().min((sw - 1) as f64) as usize;
        let inv_s = 1.0 / scale_x.max(1.0);
        let mut weights = Vec::with_capacity(right - left + 1);
        let mut wsum = 0.0;
        for sx in left..=right {
            let w = mitchell((sx as f64 - center) * inv_s);
            weights.push(w);
            wsum += w;
        }
        for sy in 0..sh {
            let mut acc = [0.0f64; 4];
            for (k, &w) in weights.iter().enumerate() {
                let off = (sy * sw + left + k) * 4;
                for c in 0..4 {
                    acc[c] += src[off + c] as f64 * w;
                }
            }
            let out_off = (sy * dw + dx) * 4;
            for c in 0..4 {
                temp[out_off + c] = if wsum.abs() > 1e-12 { acc[c] / wsum } else { 0.0 };
            }
        }
    }

    let mut out = vec![0u8; dw * dh * 4];
    let scale_y = sh as f64 / dh as f64;
    let support_y = 2.0 * scale_y.max(1.0);
    for dy in 0..dh {
        let center = (dy as f64 + 0.5) * scale_y - 0.5;
        let top = (center - support_y).floor().max(0.0) as usize;
        let bot = (center + support_y).ceil().min((sh - 1) as f64) as usize;
        let inv_s = 1.0 / scale_y.max(1.0);
        let mut weights = Vec::with_capacity(bot - top + 1);
        let mut wsum = 0.0;
        for sy in top..=bot {
            let w = mitchell((sy as f64 - center) * inv_s);
            weights.push(w);
            wsum += w;
        }
        for dx in 0..dw {
            let mut acc = [0.0f64; 4];
            for (k, &w) in weights.iter().enumerate() {
                let off = ((top + k) * dw + dx) * 4;
                for c in 0..4 {
                    acc[c] += temp[off + c] * w;
                }
            }
            let out_off = (dy * dw + dx) * 4;
            for c in 0..4 {
                let v = if wsum.abs() > 1e-12 { acc[c] / wsum } else { 0.0 };
                out[out_off + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Checks the interior + 1px inner border of a drawn solid-color tile `(x0, y0, w, h)` for any
/// color bleed from neighboring ShelfAtlas tiles. Returns the max channel deviation (`0` = perfect).
pub fn max_tile_border_error(
    pixels: &[u8],
    fb_w: u32,
    fb_h: u32,
    x0: u32,
    y0: u32,
    tw: u32,
    th: u32,
    expected_rgba: [u8; 4],
) -> u8 {
    let mut max_err = 0u8;
    // Skip the outermost rasterization AA seam (1px inset from destination edge) while testing
    // texels sampled near u=0, u=1, v=0, v=1 where bilinear atlas bleed manifests.
    let x_start = (x0 + 1).min(fb_w);
    let x_end = (x0 + tw.saturating_sub(1)).min(fb_w);
    let y_start = (y0 + 1).min(fb_h);
    let y_end = (y0 + th.saturating_sub(1)).min(fb_h);
    for y in y_start..y_end {
        for x in x_start..x_end {
            let off = ((y * fb_w + x) * 4) as usize;
            if off + 4 > pixels.len() {
                continue;
            }
            for c in 0..3 {
                max_err = max_err.max(pixels[off + c].abs_diff(expected_rgba[c]));
            }
        }
    }
    max_err
}
