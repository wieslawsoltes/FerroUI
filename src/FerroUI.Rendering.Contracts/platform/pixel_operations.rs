use crate::rendering::composition::effects::BlendEffectMode;


/// A premultiplied RGBA pixel as straight colour channels and alpha, 0 to 1.
fn unpremultiply(pixel: &[u8]) -> ([f32; 3], f32) {
    let alpha = f32::from(pixel[3]) / 255.0;
    if alpha <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    let channel = |value: u8| (f32::from(value) / 255.0 / alpha).min(1.0);
    ([channel(pixel[0]), channel(pixel[1]), channel(pixel[2])], alpha)
}

fn store(pixel: &mut [u8], color: [f32; 3], alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    for channel in 0..3 {
        pixel[channel] = (color[channel].clamp(0.0, 1.0) * alpha * 255.0).round() as u8;
    }
    pixel[3] = (alpha * 255.0).round() as u8;
}

fn luminosity(color: [f32; 3]) -> f32 {
    0.3 * color[0] + 0.59 * color[1] + 0.11 * color[2]
}

fn color_dodge(b: f32, s: f32) -> f32 {
    if b <= 0.0 {
        0.0
    } else if s >= 1.0 {
        1.0
    } else {
        (b / (1.0 - s)).min(1.0)
    }
}

fn color_burn(b: f32, s: f32) -> f32 {
    if b >= 1.0 {
        1.0
    } else if s <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - b) / s).min(1.0)
    }
}

/// A small hash of a pixel position, 0 to 1: the random choice of
/// `Dissolve`, the same for a pixel in every frame.
fn dissolve_noise(index: usize) -> f32 {
    let mut x = index as u32 ^ 0x9E37_79B9;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Blends the premultiplied pixels of `foreground` into `background` with
/// one of the modes of Direct2D's blend effect that the blend layers do not
/// have; the result is composed as a separable blend is:
/// `(1 - as) ab Cb + (1 - ab) as Cs + as ab B(Cb, Cs)`.
pub fn blend_pixels(mode: BlendEffectMode, background: &mut [u8], foreground: &[u8], width: usize) {
    let _ = width;
    for (index, (back, fore)) in background.chunks_exact_mut(4).zip(foreground.chunks_exact(4)).enumerate() {
        let (cb, ab) = unpremultiply(back);
        let (cs, as_) = unpremultiply(fore);
        if mode == BlendEffectMode::Dissolve {
            // The foreground where a random number falls under its alpha,
            // opaque; the background elsewhere.
            if as_ > 0.0 && dissolve_noise(index) < as_ {
                store(back, cs, 1.0);
            }
            continue;
        }
        let blended: [f32; 3] = match mode {
            BlendEffectMode::DarkerColor => {
                if luminosity(cs) < luminosity(cb) {
                    cs
                } else {
                    cb
                }
            }
            BlendEffectMode::LighterColor => {
                if luminosity(cs) > luminosity(cb) {
                    cs
                } else {
                    cb
                }
            }
            _ => std::array::from_fn(|channel| {
                let (b, s) = (cb[channel], cs[channel]);
                match mode {
                    BlendEffectMode::LinearBurn => (b + s - 1.0).max(0.0),
                    BlendEffectMode::VividLight => {
                        if s <= 0.5 {
                            color_burn(b, 2.0 * s)
                        } else {
                            color_dodge(b, 2.0 * (s - 0.5))
                        }
                    }
                    BlendEffectMode::LinearLight => (b + 2.0 * s - 1.0).clamp(0.0, 1.0),
                    BlendEffectMode::PinLight => {
                        if s <= 0.5 {
                            b.min(2.0 * s)
                        } else {
                            b.max(2.0 * s - 1.0)
                        }
                    }
                    BlendEffectMode::HardMix => {
                        if b + s >= 1.0 {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BlendEffectMode::Subtract => (b - s).max(0.0),
                    BlendEffectMode::Division => {
                        if s <= 0.0 {
                            if b <= 0.0 {
                                0.0
                            } else {
                                1.0
                            }
                        } else {
                            (b / s).min(1.0)
                        }
                    }
                    // The other modes are drawn by the blend layers.
                    _ => s,
                }
            }),
        };
        let alpha = as_ + ab - as_ * ab;
        if alpha <= 0.0 {
            store(back, [0.0; 3], 0.0);
            continue;
        }
        let premultiplied: [f32; 3] = std::array::from_fn(|channel| {
            (1.0 - as_) * ab * cb[channel] + (1.0 - ab) * as_ * cs[channel] + as_ * ab * blended[channel]
        });
        store(back, premultiplied.map(|value| value / alpha), alpha);
    }
}

/// `k1 * s1 * s2 + k2 * s1 + k3 * s2 + k4` of premultiplied pixels, per
/// channel, clamped to 0..1 and the colour to the alpha (Direct2D's
/// arithmetic composite).
pub fn arithmetic_pixels(k: [f32; 4], first: &mut [u8], second: &[u8]) {
    for (one, two) in first.chunks_exact_mut(4).zip(second.chunks_exact(4)) {
        let mut out = [0.0f32; 4];
        for channel in 0..4 {
            let (a, b) = (f32::from(one[channel]) / 255.0, f32::from(two[channel]) / 255.0);
            out[channel] = (k[0] * a * b + k[1] * a + k[2] * b + k[3]).clamp(0.0, 1.0);
        }
        for channel in 0..3 {
            out[channel] = out[channel].min(out[3]);
        }
        for channel in 0..4 {
            one[channel] = (out[channel] * 255.0).round() as u8;
        }
    }
}

/// The `MaskInvert` composite of the premultiplied pixels of `source` onto
/// `destination`: the colour of the destination inverted where the source
/// covers it (`as (ad - Cd) + (1 - as) Cd`), the alpha of the destination
/// kept.
pub fn mask_invert_pixels(destination: &mut [u8], source: &[u8]) {
    for (dest, src) in destination.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
        let source_alpha = f32::from(src[3]) / 255.0;
        let dest_alpha = f32::from(dest[3]) / 255.0;
        for channel in 0..3 {
            let d = f32::from(dest[channel]) / 255.0;
            let out = source_alpha * (dest_alpha - d) + (1.0 - source_alpha) * d;
            dest[channel] = (out.clamp(0.0, dest_alpha) * 255.0).round() as u8;
        }
    }
}

