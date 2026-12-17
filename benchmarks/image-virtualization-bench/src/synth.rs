//! Deterministic procedural photographic image synthesis (RGBA8888, PNG, and JPEG).
//!
//! Produces realistic gradients, horizon silhouettes, fine diagonal bands, and subtle film grain
//! so PNG, JPEG, and QOI compression ratios match real photography (~2.5x-5x) rather than
//! artificially uniform solid fills.

use jpeg_encoder::{ColorType as JpegColorType, Encoder as JpegEncoder};

/// Generates a deterministic photographic RGBA8888 premultiplied image (`width * height * 4` bytes).
pub fn generate_photo_rgba(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut out = vec![0u8; w * h * 4];

    // Seeded palette anchors so every item in a virtualized stream is visually unique.
    let sky_r = 30.0 + ((seed.wrapping_mul(53)) % 180) as f32;
    let sky_g = 40.0 + ((seed.wrapping_mul(97)) % 160) as f32;
    let sky_b = 70.0 + ((seed.wrapping_mul(131)) % 175) as f32;
    let hor_r = 180.0 + ((seed.wrapping_mul(29)) % 70) as f32;
    let hor_g = 90.0 + ((seed.wrapping_mul(71)) % 130) as f32;
    let hor_b = 50.0 + ((seed.wrapping_mul(113)) % 140) as f32;
    let phase = (seed as f32) * 0.618_034;

    let inv_w = 1.0 / (w.max(1) as f32);
    let inv_h = 1.0 / (h.max(1) as f32);

    // Precompute 1D horizon curve to keep generation fast (~1-2 ms for 1024x1024).
    let mut ridge = vec![0usize; w];
    for (x, slot) in ridge.iter_mut().enumerate() {
        let u = x as f32 * inv_w;
        let wave = 0.56
            + 0.12 * (u * 6.28318 + phase).sin()
            + 0.06 * (u * 15.70796 - phase * 1.7).cos()
            + 0.025 * (u * 37.6991 + phase * 2.3).sin();
        *slot = (wave * h as f32).clamp(0.0, h as f32) as usize;
    }

    let mut hash_state = seed.wrapping_mul(0x9E37_79B9) ^ 0xA5A5_5A5A;
    for y in 0..h {
        let v = y as f32 * inv_h;
        let row_sky_r = sky_r * (1.0 - v) + hor_r * v;
        let row_sky_g = sky_g * (1.0 - v) + hor_g * v;
        let row_sky_b = sky_b * (1.0 - v) + hor_b * v;
        let row_off = y * w * 4;

        for x in 0..w {
            // Fast xorshift32 micro-grain (+/- 5 levels) for realistic entropy.
            hash_state ^= hash_state << 13;
            hash_state ^= hash_state >> 17;
            hash_state ^= hash_state << 5;
            let grain = ((hash_state & 15) as i32) - 7;

            let (mut r, mut g, mut b) = if y < ridge[x] {
                let diag = (((x + y) >> 3) & 3) as i32 * 2;
                (row_sky_r as i32 + diag, row_sky_g as i32 + diag, row_sky_b as i32)
            } else {
                let depth = ((y - ridge[x]) as f32 * inv_h * 2.4).min(1.0);
                let mr = (24.0 + (seed % 40) as f32) * (1.0 - depth * 0.55)
                    + ((((x ^ y) >> 2) & 15) as f32) * 1.4;
                let mg = (38.0 + ((seed.wrapping_mul(7)) % 65) as f32) * (1.0 - depth * 0.45)
                    + (((x.wrapping_mul(3) + y) & 15) as f32) * 1.1;
                let mb = (32.0 + ((seed.wrapping_mul(11)) % 55) as f32) * (1.0 - depth * 0.5);
                (mr as i32, mg as i32, mb as i32)
            };

            // Add a crisp sun/badge disc for high-contrast edge fidelity checks.
            let cx = ((seed.wrapping_mul(43) % 60) + 20) as f32 * 0.01 * w as f32;
            let cy = ((seed.wrapping_mul(19) % 28) + 12) as f32 * 0.01 * h as f32;
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let rad = (w.min(h) as f32) * 0.085;
            if dx * dx + dy * dy <= rad * rad {
                r = 250;
                g = 232;
                b = 176;
            }

            let idx = row_off + x * 4;
            out[idx] = (r + grain).clamp(0, 255) as u8;
            out[idx + 1] = (g + grain).clamp(0, 255) as u8;
            out[idx + 2] = (b + grain).clamp(0, 255) as u8;
            out[idx + 3] = 255;
        }
    }
    out
}

/// Encodes an RGBA8888 buffer into a valid PNG byte stream (fast compression for quick setup).
pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((width * height) as usize);
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(rgba).expect("png data");
    }
    bytes
}

/// Encodes an RGBA8888 buffer into a realistic high-quality JPEG (quality 88).
pub fn encode_jpeg(rgba: &[u8], width: u32, height: u32, quality: u8) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for px in rgba.chunks_exact(4) {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    let mut out = Vec::with_capacity((width * height / 4) as usize);
    let encoder = JpegEncoder::new(&mut out, quality);
    encoder
        .encode(&rgb, width as u16, height as u16, JpegColorType::Rgb)
        .expect("jpeg encode");
    out
}

/// Generates a solid high-contrast RGBA8888 tile for atlas bilinear halo edge-bleed verification.
pub fn generate_solid_tile_rgba(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    rgba.repeat((width * height) as usize)
}
