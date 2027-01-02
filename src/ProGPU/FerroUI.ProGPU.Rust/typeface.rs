//! The platform typeface of the backend: a face of the engine at one style.

use crate::font::{FaceStyle, FontFace};
use ferroui_rendering_contracts::media::fonts::OpenTypeTag;
use ferroui_rendering_contracts::media::{
    FontSimulations, FontStretch, FontStyle, FontVariation, FontVariationAxis, FontVariationDesign,
    FontVariationInstance, FontVariationSettings, FontWeight, IFontMemory, IPlatformTypeface,
};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use std::any::Any;
use std::io::{Cursor, Read};
use std::rc::Rc;
use std::sync::Arc;

const TAG_FVAR: u32 = u32::from_be_bytes(*b"fvar");
const TAG_AVAR: u32 = u32::from_be_bytes(*b"avar");
const TAG_WGHT: u32 = u32::from_be_bytes(*b"wght");
const TAG_ITAL: u32 = u32::from_be_bytes(*b"ital");
const TAG_SLNT: u32 = u32::from_be_bytes(*b"slnt");
const TAG_WDTH: u32 = u32::from_be_bytes(*b"wdth");

#[derive(Clone, Copy, Debug)]
struct FvarAxis {
    tag: u32,
    min: f64,
    default: f64,
    max: f64,
    flags: u16,
    name_id: u16,
}

fn read_u16_be(bytes: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let slice = bytes.get(offset..end)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_i16_be(bytes: &[u8], offset: usize) -> Option<i16> {
    let end = offset.checked_add(2)?;
    let slice = bytes.get(offset..end)?;
    Some(i16::from_be_bytes([slice[0], slice[1]]))
}

fn read_u32_be(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_fixed_be(bytes: &[u8], offset: usize) -> Option<f64> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let raw = i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]);
    Some(f64::from(raw) / 65536.0)
}

fn parse_fvar_axes(fvar: &[u8]) -> Option<(Vec<FvarAxis>, usize, usize, usize)> {
    if fvar.len() < 16 {
        return None;
    }
    let major = read_u16_be(fvar, 0)?;
    let minor = read_u16_be(fvar, 2)?;
    if major != 1 || minor != 0 {
        return None;
    }
    let axes_offset = usize::from(read_u16_be(fvar, 4)?);
    let axis_count = usize::from(read_u16_be(fvar, 8)?);
    let axis_size = usize::from(read_u16_be(fvar, 10)?);
    let instance_count = usize::from(read_u16_be(fvar, 12)?);
    let instance_size = usize::from(read_u16_be(fvar, 14)?);
    if axis_count == 0 || axis_size < 20 {
        return None;
    }
    let axes_end = axes_offset.checked_add(axis_count.checked_mul(axis_size)?)?;
    if axes_end > fvar.len() {
        return None;
    }
    let mut axes = Vec::with_capacity(axis_count);
    for i in 0..axis_count {
        let off = axes_offset.checked_add(i.checked_mul(axis_size)?)?;
        let tag = read_u32_be(fvar, off)?;
        let min = read_fixed_be(fvar, off.checked_add(4)?)?;
        let default = read_fixed_be(fvar, off.checked_add(8)?)?;
        let max = read_fixed_be(fvar, off.checked_add(12)?)?;
        let flags = read_u16_be(fvar, off.checked_add(16)?)?;
        let name_id = read_u16_be(fvar, off.checked_add(18)?)?;
        axes.push(FvarAxis { tag, min, default, max, flags, name_id });
    }
    Some((axes, axes_end, instance_count, instance_size))
}

fn parse_avar_segments(avar: &[u8], expected_axes: usize) -> Option<Vec<Vec<(f64, f64)>>> {
    if avar.len() < 8 {
        return None;
    }
    let major = read_u16_be(avar, 0)?;
    if major != 1 {
        return None;
    }
    let axis_count = usize::from(read_u16_be(avar, 6)?);
    if axis_count != expected_axes {
        return None;
    }
    let min_bytes = 8usize.checked_add(axis_count.checked_mul(2)?)?;
    if min_bytes > avar.len() {
        return None;
    }
    let mut offset = 8usize;
    let mut maps = Vec::with_capacity(axis_count);
    for _ in 0..axis_count {
        let pair_count = usize::from(read_u16_be(avar, offset)?);
        offset = offset.checked_add(2)?;
        let pairs_bytes = pair_count.checked_mul(4)?;
        let segment_end = offset.checked_add(pairs_bytes)?;
        if segment_end > avar.len() {
            return None;
        }
        let mut pairs = Vec::with_capacity(pair_count);
        for _ in 0..pair_count {
            let from = f64::from(read_i16_be(avar, offset)?) / 16384.0;
            let to = f64::from(read_i16_be(avar, offset.checked_add(2)?)?) / 16384.0;
            offset = offset.checked_add(4)?;
            pairs.push((from, to));
        }
        maps.push(pairs);
    }
    Some(maps)
}

fn apply_avar_segment(value: f64, pairs: &[(f64, f64)]) -> f64 {
    if pairs.len() < 2 {
        return value;
    }
    if value <= pairs[0].0 {
        return pairs[0].1;
    }
    let last = pairs[pairs.len() - 1];
    if value >= last.0 {
        return last.1;
    }
    for window in pairs.windows(2) {
        let (f0, t0) = window[0];
        let (f1, t1) = window[1];
        if value <= f1 {
            if (f1 - f0).abs() <= f64::EPSILON {
                return t1;
            }
            let t = (value - f0) / (f1 - f0);
            return t0 + t * (t1 - t0);
        }
    }
    value
}

fn unapply_avar_segment(mapped: f64, pairs: &[(f64, f64)]) -> f64 {
    if pairs.len() < 2 {
        return mapped;
    }
    if mapped <= pairs[0].1 {
        return pairs[0].0;
    }
    let last = pairs[pairs.len() - 1];
    if mapped >= last.1 {
        return last.0;
    }
    for window in pairs.windows(2) {
        let (f0, t0) = window[0];
        let (f1, t1) = window[1];
        if mapped <= t1 {
            if (t1 - t0).abs() <= f64::EPSILON {
                return f0;
            }
            let t = (mapped - t0) / (t1 - t0);
            return f0 + t * (f1 - f0);
        }
    }
    mapped
}

fn normalize_axis_value(axis: FvarAxis, user_value: f64, avar_pairs: Option<&[(f64, f64)]>) -> i16 {
    let clamped = user_value.clamp(axis.min, axis.max);
    let mut norm = if clamped < axis.default {
        if axis.default > axis.min {
            (clamped - axis.default) / (axis.default - axis.min)
        } else {
            0.0
        }
    } else if clamped > axis.default {
        if axis.max > axis.default {
            (clamped - axis.default) / (axis.max - axis.default)
        } else {
            0.0
        }
    } else {
        0.0
    };
    if let Some(pairs) = avar_pairs {
        norm = apply_avar_segment(norm, pairs);
    }
    (norm * 16384.0).round().clamp(-16384.0, 16384.0) as i16
}

fn denormalize_axis_value(
    axis: FvarAxis,
    normalized_f2dot14: i16,
    avar_pairs: Option<&[(f64, f64)]>,
) -> f64 {
    let mut norm = (f64::from(normalized_f2dot14) / 16384.0).clamp(-1.0, 1.0);
    if let Some(pairs) = avar_pairs {
        norm = unapply_avar_segment(norm, pairs).clamp(-1.0, 1.0);
    }
    if norm < 0.0 {
        axis.default + norm * (axis.default - axis.min)
    } else if norm > 0.0 {
        axis.default + norm * (axis.max - axis.default)
    } else {
        axis.default
    }
}

fn stretch_from_wdth_percent(width_percent: f64) -> FontStretch {
    let class = match width_percent {
        w if w <= 56.25 => 1,
        w if w <= 68.75 => 2,
        w if w <= 81.25 => 3,
        w if w <= 93.75 => 4,
        w if w <= 106.25 => 5,
        w if w <= 118.75 => 6,
        w if w <= 137.5 => 7,
        w if w <= 175.0 => 8,
        _ => 9,
    };
    FontStretch::from_i32(class).unwrap_or(FontStretch::Normal)
}

/// A face of the engine at one style: the variation instance of a variable face, and the style
/// simulations the face cannot give by itself.
pub struct ProGpuTypeface {
    face: Arc<FontFace>,
    coordinates: Arc<[i16]>,
    variations: Arc<[FontVariation]>,
    family_name: String,
    weight: FontWeight,
    style: FontStyle,
    stretch: FontStretch,
    font_simulations: FontSimulations,
}

impl ProGpuTypeface {
    /// The typeface of `face` asked for at `requested` (or as the face is designed, for `None`),
    /// with `font_simulations` on top.
    pub(crate) fn new(face: Arc<FontFace>, family_name: Option<String>, requested: Option<FaceStyle>, font_simulations: FontSimulations) -> Rc<Self> {
        let designed = FaceStyle { weight: i32::from(face.weight()), width: i32::from(face.width()), italic: face.italic() };
        let (coordinates, applied) = match requested {
            Some(style) => face.resolve_style(style),
            None => Default::default(),
        };
        let variations = if coordinates.iter().any(|&coord| coord != 0) {
            face.table(TAG_FVAR)
                .and_then(parse_fvar_axes)
                .map(|(axes, _, _, _)| {
                    let avar_maps = face.table(TAG_AVAR).and_then(|avar| parse_avar_segments(avar, axes.len()));
                    axes.iter()
                        .zip(coordinates.iter())
                        .enumerate()
                        .map(|(index, (&axis, &coord))| {
                            let pairs = avar_maps.as_ref().and_then(|maps| maps.get(index).map(Vec::as_slice));
                            FontVariation::new(
                                OpenTypeTag::new(axis.tag),
                                denormalize_axis_value(axis, coord, pairs),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let requested = requested.unwrap_or(designed);
        let weight = if applied.weight() { requested.weight } else { designed.weight };
        let width = if applied.width() { requested.width } else { designed.width };
        let style = if designed.italic || (applied.italic() && requested.italic) {
            FontStyle::Italic
        } else if applied.oblique() && requested.italic {
            FontStyle::Oblique
        } else {
            FontStyle::Normal
        };
        let family_name = family_name.or_else(|| face.name(16)).or_else(|| face.name(1)).unwrap_or_default();
        Rc::new(ProGpuTypeface {
            face,
            coordinates: coordinates.into(),
            variations: variations.into(),
            family_name,
            weight: FontWeight(weight),
            style,
            stretch: FontStretch::from_i32(width).unwrap_or(FontStretch::Normal),
            font_simulations,
        })
    }

    /// Creates a simulated variant sharing the same [`FontFace`] and preserving any existing
    /// variable-font `coordinates` and `variations`, while reflecting the requested simulated
    /// `style`, `weight`, `stretch`, and `font_simulations`.
    pub(crate) fn with_simulations(
        &self,
        font_simulations: FontSimulations,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Rc<Self> {
        Rc::new(ProGpuTypeface {
            face: self.face.clone(),
            coordinates: self.coordinates.clone(),
            variations: self.variations.clone(),
            family_name: self.family_name.clone(),
            weight,
            style,
            stretch,
            font_simulations,
        })
    }

    /// The typeface behind a platform typeface, when it is one of this backend.
    pub fn try_get(typeface: &dyn IPlatformTypeface) -> Option<&ProGpuTypeface> {
        typeface.as_any().downcast_ref::<ProGpuTypeface>()
    }

    /// The face of the engine.
    pub(crate) fn face(&self) -> &Arc<FontFace> {
        &self.face
    }

    /// The normalized variation coordinates of the instance (empty for a static face).
    pub(crate) fn coordinates(&self) -> &Arc<[i16]> {
        &self.coordinates
    }
}

impl IFontMemory for ProGpuTypeface {
    fn try_get_table(&self, tag: OpenTypeTag) -> Option<ReadOnlyMemory<u8>> {
        // The table is copied: the readers of the base library own what they keep.
        self.face.table(tag.value()).map(ReadOnlyMemory::from_slice)
    }

    fn dispose(&self) {
        // The face is shared and released with its last holder.
    }
}

impl IPlatformTypeface for ProGpuTypeface {
    fn family_name(&self) -> String {
        self.family_name.clone()
    }

    fn weight(&self) -> FontWeight {
        self.weight
    }

    fn style(&self) -> FontStyle {
        self.style
    }

    fn stretch(&self) -> FontStretch {
        self.stretch
    }

    fn font_simulations(&self) -> FontSimulations {
        self.font_simulations
    }

    fn variation_settings(&self) -> FontVariationSettings {
        if self.variations.is_empty() {
            FontVariationSettings::empty()
        } else {
            FontVariationSettings::new(self.variations.iter().copied())
        }
    }

    fn variation_design(&self) -> FontVariationDesign {
        let Some(fvar) = self.face.table(TAG_FVAR) else {
            return FontVariationDesign::default();
        };
        let Some((axes, instances_offset, instance_count, instance_size)) = parse_fvar_axes(fvar) else {
            return FontVariationDesign::default();
        };
        let design_axes: Vec<FontVariationAxis> = axes
            .iter()
            .map(|axis| FontVariationAxis {
                tag: OpenTypeTag::new(axis.tag),
                name: self.face.name(axis.name_id),
                min_value: axis.min,
                default_value: axis.default,
                max_value: axis.max,
                is_hidden: (axis.flags & 0x0001) != 0,
            })
            .collect();
        let Some(min_instance_size) = axes.len().checked_mul(4).and_then(|n| n.checked_add(4)) else {
            return FontVariationDesign { axes: design_axes, named_instances: Vec::new() };
        };
        let has_postscript_id = min_instance_size
            .checked_add(2)
            .is_some_and(|needed| instance_size >= needed);
        let mut named_instances = Vec::new();
        if instance_size >= min_instance_size {
            for i in 0..instance_count {
                let Some(off) = i.checked_mul(instance_size).and_then(|d| instances_offset.checked_add(d)) else {
                    break;
                };
                let Some(inst_end) = off.checked_add(min_instance_size) else {
                    break;
                };
                if inst_end > fvar.len() {
                    break;
                }
                let Some(subfamily_id) = read_u16_be(fvar, off) else {
                    break;
                };
                let mut coords = Vec::with_capacity(axes.len());
                let mut valid = true;
                for (axis_idx, axis) in axes.iter().enumerate() {
                    let Some(val_off) = axis_idx
                        .checked_mul(4)
                        .and_then(|d| d.checked_add(4))
                        .and_then(|d| off.checked_add(d))
                    else {
                        valid = false;
                        break;
                    };
                    let Some(val) = read_fixed_be(fvar, val_off) else {
                        valid = false;
                        break;
                    };
                    coords.push(FontVariation::new(OpenTypeTag::new(axis.tag), val));
                }
                if !valid {
                    break;
                }
                let postscript_name = if has_postscript_id {
                    read_u16_be(fvar, inst_end)
                        .filter(|&id| id != 0 && id != 0xFFFF)
                        .and_then(|id| self.face.name(id))
                } else {
                    None
                };
                named_instances.push(FontVariationInstance {
                    name: self.face.name(subfamily_id),
                    postscript_name,
                    coordinates: FontVariationSettings::new(coords),
                });
            }
        }
        FontVariationDesign { axes: design_axes, named_instances }
    }

    fn with_variation_settings(&self, settings: &FontVariationSettings) -> Option<Rc<dyn IPlatformTypeface>> {
        let fvar = self.face.table(TAG_FVAR)?;
        let (axes, _, _, _) = parse_fvar_axes(fvar)?;
        let avar_maps = self.face.table(TAG_AVAR).and_then(|avar| parse_avar_segments(avar, axes.len()));

        let mut merged: Vec<FontVariation> = Vec::with_capacity(axes.len());
        let mut normalized: Vec<i16> = Vec::with_capacity(axes.len());
        let mut weight = self.weight;
        let mut style = self.style;
        let mut stretch = self.stretch;

        for (index, &axis) in axes.iter().enumerate() {
            let tag = OpenTypeTag::new(axis.tag);
            let pairs = avar_maps.as_ref().and_then(|maps| maps.get(index).map(Vec::as_slice));
            let value = if let Some(requested) = settings.try_get_value(tag) {
                requested
            } else if let Some(existing) = self.variations.iter().find(|v| v.tag == tag) {
                existing.value
            } else if let Some(&coord) = self.coordinates.get(index) {
                denormalize_axis_value(axis, coord, pairs)
            } else {
                axis.default
            };
            let clamped = if value.is_finite() { value.clamp(axis.min, axis.max) } else { axis.default };
            normalized.push(normalize_axis_value(axis, clamped, pairs));
            merged.push(FontVariation::new(tag, clamped));

            match axis.tag {
                TAG_WGHT => weight = FontWeight(clamped.round().clamp(1.0, 1000.0) as i32),
                TAG_ITAL => {
                    if clamped >= 0.5 {
                        style = FontStyle::Italic;
                    } else if settings.try_get_value(tag).is_some() && style == FontStyle::Italic {
                        style = FontStyle::Normal;
                    }
                }
                TAG_SLNT => {
                    if clamped.abs() > f64::EPSILON {
                        style = FontStyle::Oblique;
                    } else if settings.try_get_value(tag).is_some() && style == FontStyle::Oblique {
                        style = FontStyle::Normal;
                    }
                }
                TAG_WDTH => stretch = stretch_from_wdth_percent(clamped),
                _ => {}
            }
        }

        let typeface: Rc<dyn IPlatformTypeface> = Rc::new(ProGpuTypeface {
            face: self.face.clone(),
            coordinates: normalized.into(),
            variations: merged.into(),
            family_name: self.family_name.clone(),
            weight,
            style,
            stretch,
            font_simulations: self.font_simulations,
        });
        Some(typeface)
    }

    fn try_get_stream(&self) -> Option<Box<dyn Read>> {
        let (bytes, _) = self.face.data();
        (!bytes.is_empty()).then(|| Box::new(Cursor::new(bytes.to_vec())) as Box<dyn Read>)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_avar_segments_rejects_truncated_and_oversized_pair_counts() {
        // major=1, minor=0, reserved=0, axisCount=1, pairCount=0xFFFF with no pair bytes following.
        let crafted = [0, 1, 0, 0, 0, 0, 0, 1, 0xFF, 0xFF];
        assert!(parse_avar_segments(&crafted, 1).is_none());

        // axisCount=100 exceeds remaining table bytes (min_bytes check before allocation).
        let huge_axes = [0, 1, 0, 0, 0, 0, 0, 100];
        assert!(parse_avar_segments(&huge_axes, 100).is_none());

        // Valid 1-axis avar with 3 pairs (-1->-1, 0->0, 1->1).
        let mut valid = vec![0, 1, 0, 0, 0, 0, 0, 1, 0, 3];
        for (f, t) in [(-16384i16, -16384i16), (0, 0), (16384, 16384)] {
            valid.extend_from_slice(&f.to_be_bytes());
            valid.extend_from_slice(&t.to_be_bytes());
        }
        let parsed = parse_avar_segments(&valid, 1).expect("valid avar parses");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0], vec![(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)]);
    }

    #[test]
    fn avar_inverse_prevents_double_application_in_round_trip() {
        let axis = FvarAxis {
            tag: TAG_WGHT,
            min: 100.0,
            default: 400.0,
            max: 900.0,
            flags: 0,
            name_id: 0,
        };
        let pairs = [(-1.0, -1.0), (0.0, 0.0), (0.4, 0.2), (1.0, 1.0)];
        let encoded = normalize_axis_value(axis, 600.0, Some(&pairs));
        assert_eq!(encoded, (0.2 * 16384.0f64).round() as i16);

        let decoded = denormalize_axis_value(axis, encoded, Some(&pairs));
        assert!(
            (decoded - 600.0).abs() < 0.2,
            "expected round-tripped user value near 600.0, got {decoded}"
        );

        let reencoded = normalize_axis_value(axis, decoded, Some(&pairs));
        assert_eq!(
            reencoded, encoded,
            "re-normalizing denormalized value must not double-apply avar"
        );
    }
}
