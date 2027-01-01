// This source file is adapted from the WinUI project.
// (https://github.com/microsoft/microsoft-ui-xaml)

//! The pixels of a spectrum: the task of `create_bitmaps_and_color_map`.
//!
//! The crate is built for size (docs/binary-size.md, section 4.39), and this loop still has to run fast. So what it does for each pixel is
//! little, and the conversion of the colors is that of the engine, which is built for speed.

use super::{ColorSpectrumComponents, ColorSpectrumShape};
use crate::helpers::hsv::Hsv;
use ferroui_base::media::HsvColor;

/// The ranges of the components of the spectrum, of which saturation and value are in percent.
#[derive(Clone, Copy)]
pub(super) struct SpectrumRanges {
    pub min_hue: f64,
    pub max_hue: f64,
    pub min_saturation: f64,
    pub max_saturation: f64,
    pub min_value: f64,
    pub max_value: f64,
}

/// The pixel data of the spectrum.
pub(super) struct SpectrumPixels {
    /// The width and the height of the bitmaps.
    pub dimension: i32,
    /// One bitmap of BGRA pixels for each value of the third component, the lowest first ([`third_values`]).
    pub bitmaps: Vec<Vec<u8>>,
    /// The color of each pixel in the first bitmap.
    pub hsv_values: Vec<Hsv>,
}

const HUE: usize = 0;
const SATURATION: usize = 1;
const VALUE: usize = 2;

/// The two components a spectrum shows, in the order of its name, and the third one.
fn components_of(components: ColorSpectrumComponents) -> (usize, usize, usize) {
    match components {
        ColorSpectrumComponents::HueValue => (HUE, VALUE, SATURATION),
        ColorSpectrumComponents::HueSaturation => (HUE, SATURATION, VALUE),
        ColorSpectrumComponents::ValueHue => (VALUE, HUE, SATURATION),
        ColorSpectrumComponents::ValueSaturation => (VALUE, SATURATION, HUE),
        ColorSpectrumComponents::SaturationHue => (SATURATION, HUE, VALUE),
        ColorSpectrumComponents::SaturationValue => (SATURATION, VALUE, HUE),
    }
}

/// The values of the third component there is a bitmap for: red, yellow, green, cyan, blue and purple where it is the hue, and otherwise
/// the lowest and the highest.
fn third_values(third: usize) -> &'static [f64] {
    if third == HUE { &[0.0, 60.0, 120.0, 180.0, 240.0, 300.0] } else { &[0.0, 1.0] }
}

/// Makes the bitmaps of a spectrum.
///
/// As the user perceives it, every time the third dimension not represented in the ColorSpectrum changes,
/// the ColorSpectrum will visually change to accommodate that value.  For example, if the ColorSpectrum handles hue and luminosity,
/// and the saturation externally goes from 1.0 to 0.5, then the ColorSpectrum will visually change to look more washed out
/// to represent that third dimension's new value.
/// Internally, however, we don't want to regenerate the ColorSpectrum bitmap every single time this happens, since that's very expensive.
/// In order to make it so that we don't have to, we implement an optimization where, rather than having only one bitmap,
/// we instead have multiple that we blend together using opacity to create the effect that we want.
/// In the case where the third dimension is saturation or luminosity, we only need two: one bitmap at the minimum value
/// of the third dimension, and one bitmap at the maximum.  Then we set the second's opacity at whatever the value of
/// the third dimension is - e.g., a saturation of 0.5 implies an opacity of 50%.
/// In the case where the third dimension is hue, we need six: one bitmap corresponding to red, yellow, green, cyan, blue, and purple.
/// We'll then blend between whichever colors our hue exists between - e.g., an orange color would use red and yellow with an opacity of 50%.
/// This optimization does incur slightly more startup time initially since we have to generate multiple bitmaps at once instead of only one,
/// but the running time savings after that are *huge* when we can just set an opacity instead of generating a brand new bitmap.
#[optimize(speed)]
pub(super) fn spectrum_pixels(
    shape: ColorSpectrumShape,
    components: ColorSpectrumComponents,
    ranges: SpectrumRanges,
    dimension: i32,
) -> SpectrumPixels {
    let (first, second, third) = components_of(components);
    let lowest = [ranges.min_hue, ranges.min_saturation / 100.0, ranges.min_value / 100.0];
    let highest = [ranges.max_hue, ranges.max_saturation / 100.0, ranges.max_value / 100.0];
    let third_values = third_values(third);
    // If saturation is an axis in the spectrum with hue, or value is an axis, then we want
    // that axis to go from maximum at the top to minimum at the bottom,
    // or maximum at the outside to minimum at the inside in the case of the ring configuration,
    // so we'll invert the number before assigning the HSL value to the array.
    // Otherwise, we'll have a very narrow section in the middle that actually has meaningful hue
    // in the case of the ring configuration.
    let inverted = if third == VALUE { SATURATION } else { VALUE };

    let count = (dimension * dimension) as usize;
    let mut bitmaps = vec![vec![0u8; count * 4]; third_values.len()];
    let mut hsv_values = Vec::with_capacity(count);

    // Writes the next pixel of every bitmap: the first component is at one part of its range, the second at another.
    let mut add_pixel = |first_part: f64, second_part: f64| {
        let mut hsv = [third_values[0]; 3];
        hsv[first] = lowest[first] + first_part * (highest[first] - lowest[first]);
        hsv[second] = lowest[second] + second_part * (highest[second] - lowest[second]);
        hsv[inverted] = highest[inverted] - hsv[inverted] + lowest[inverted];

        let at = hsv_values.len() * 4;
        hsv_values.push(Hsv { h: hsv[HUE], s: hsv[SATURATION], v: hsv[VALUE] });
        for (bitmap, value) in bitmaps.iter_mut().zip(third_values) {
            hsv[third] = *value;
            let color = HsvColor::hsv_to_rgb(hsv[HUE], hsv[SATURATION], hsv[VALUE], 1.0);
            bitmap[at..at + 4].copy_from_slice(&[color.b, color.g, color.r, 255]);
        }
    };

    if shape == ColorSpectrumShape::Box {
        let last = dimension as f64 - 1.0;
        for x in 0..dimension {
            let x_percent = x as f64 / last;
            for y in 0..dimension {
                add_pixel(y as f64 / last, x_percent);
            }
        }
    } else {
        let radius = dimension as f64 / 2.0;
        for y in 0..dimension {
            for x in 0..dimension {
                let (theta_percent, r) = place_in_ring(x as f64, y as f64, radius);
                add_pixel(theta_percent, r);
            }
        }
    }

    SpectrumPixels { dimension, bitmaps, hsv_values }
}

/// The place of a pixel in a ring: its angle as a part of the whole one, and how far it is from the edge as a part of the radius.
#[optimize(speed)]
fn place_in_ring(x: f64, y: f64, radius: f64) -> (f64, f64) {
    let mut distance_from_radius = ((x - radius).powf(2.0) + (y - radius).powf(2.0)).sqrt();

    let mut x_to_use = x;
    let mut y_to_use = y;

    // If we're outside the ring, then we want the pixel to appear as blank.
    // However, to avoid issues with rounding errors, we'll act as though this point
    // is on the edge of the ring for the purposes of returning an HSL value.
    // That way, hit testing on the edges will always return the correct value.
    if distance_from_radius > radius {
        x_to_use = (radius / distance_from_radius) * (x - radius) + radius;
        y_to_use = (radius / distance_from_radius) * (y - radius) + radius;
        distance_from_radius = radius;
    }

    let r = 1.0 - distance_from_radius / radius;

    let mut theta = (radius - y_to_use).atan2(radius - x_to_use) * 180.0 / std::f64::consts::PI;
    theta += 180.0;
    theta = theta.floor();

    while theta > 360.0 {
        theta -= 360.0;
    }

    (theta / 360.0, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::rgb::Rgb;

    const RANGES: SpectrumRanges =
        SpectrumRanges { min_hue: 20.0, max_hue: 340.0, min_saturation: 10.0, max_saturation: 90.0, min_value: 30.0, max_value: 70.0 };

    /// The colors of a row of a bitmap, as its first and its last pixel.
    fn ends_of_row(pixels: &SpectrumPixels, row: i32) -> [Hsv; 2] {
        let first = (row * pixels.dimension) as usize;
        [pixels.hsv_values[first], pixels.hsv_values[first + pixels.dimension as usize - 1]]
    }

    fn assert_near(expected: Hsv, actual: Hsv) {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(expected.h, actual.h) && near(expected.s, actual.s) && near(expected.v, actual.v), "{expected:?} is not {actual:?}");
    }

    #[test]
    fn every_bitmap_has_the_colors_with_its_value_of_the_third_component() {
        for shape in [ColorSpectrumShape::Box, ColorSpectrumShape::Ring] {
            for components in [
                ColorSpectrumComponents::HueValue,
                ColorSpectrumComponents::ValueHue,
                ColorSpectrumComponents::HueSaturation,
                ColorSpectrumComponents::SaturationHue,
                ColorSpectrumComponents::SaturationValue,
                ColorSpectrumComponents::ValueSaturation,
            ] {
                let pixels = spectrum_pixels(shape, components, RANGES, 7);
                let (_, _, third) = components_of(components);
                assert_eq!(if third == HUE { 6 } else { 2 }, pixels.bitmaps.len());
                assert_eq!(49, pixels.hsv_values.len());
                for (bitmap, value) in pixels.bitmaps.iter().zip(third_values(third)) {
                    assert_eq!(49 * 4, bitmap.len());
                    for (pixel, hsv) in bitmap.chunks_exact(4).zip(&pixels.hsv_values) {
                        let mut hsv = *hsv;
                        *[&mut hsv.h, &mut hsv.s, &mut hsv.v][third] = *value;
                        let Rgb { r, g, b } = hsv.to_rgb();
                        let byte = |part: f64| (part * 255.0).round_ties_even() as u8;
                        assert_eq!([byte(b), byte(g), byte(r), 255], pixel);
                    }
                }
            }
        }
    }

    #[test]
    fn a_box_has_the_first_component_from_left_to_right_and_the_highest_value_above() {
        let pixels = spectrum_pixels(ColorSpectrumShape::Box, ColorSpectrumComponents::HueValue, RANGES, 5);
        let [left, right] = ends_of_row(&pixels, 0);
        assert_near(Hsv::new(20.0, 0.0, 0.7), left);
        assert_near(Hsv::new(340.0, 0.0, 0.7), right);
        let [left, right] = ends_of_row(&pixels, 4);
        assert_near(Hsv::new(20.0, 0.0, 0.3), left);
        assert_near(Hsv::new(340.0, 0.0, 0.3), right);
    }

    #[test]
    fn a_ring_ends_at_its_edge() {
        let pixels = spectrum_pixels(ColorSpectrumShape::Ring, ColorSpectrumComponents::HueSaturation, RANGES, 9);
        // A corner is outside of the ring and has the color of the edge, where the saturation is the highest.
        assert!((pixels.hsv_values[0].s - 0.9).abs() < 1e-9);
        let center = pixels.hsv_values[4 * 9 + 4];
        assert!(center.s < 0.25, "{center:?}");
    }
}
