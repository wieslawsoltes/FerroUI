//! Color and bitmap glyph extraction for `sbix`, `CBDT`/`CBLC`, and `COLR` v0 / `CPAL` v0 tables.
//!
//! Normal monochrome outline fonts have none of these tables and never enter this module at draw
//! time. Color bitmap glyphs are decoded once per `(strike, glyph)` into cached [`ProGpuBitmap`]
//! instances whose GPU textures are reused across frames by `ProGpuDrawingContext::draw_bitmap`.

use crate::bitmap::ProGpuBitmap;
use crate::font::FontFace;
use ferroui_rendering_contracts::media::Color;
use ferroui_rendering_contracts::platform::IBitmapImpl;
use std::sync::Arc;

/// A decoded bitmap glyph strike ready to draw as an image relative to the glyph's baseline origin.
pub(crate) struct BitmapGlyph {
    pub bitmap: Arc<ProGpuBitmap>,
    /// Strike horizontal pixels-per-em.
    pub ppem_x: f32,
    /// Strike vertical pixels-per-em.
    pub ppem_y: f32,
    /// Left edge of the bitmap relative to the glyph origin, in strike pixels (X right).
    pub bearing_x: f32,
    /// Top edge of the bitmap above the baseline, in strike pixels (Y up).
    pub bearing_y: f32,
}

/// One vector layer of a `COLR` v0 glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColrLayer {
    pub glyph: u16,
    /// `None` means use the foreground brush color (palette entry `0xFFFF`).
    pub color: Option<Color>,
}

/// Color stop in a `COLR` v1 gradient (`color == None` uses the foreground color).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColrV1Stop {
    pub offset: f64,
    pub color: Option<Color>,
    pub alpha: f64,
}

/// Fill paint of a `COLR` v1 glyph layer.
#[derive(Clone, Debug)]
pub(crate) enum ColrV1Fill {
    Solid { color: Option<Color>, alpha: f64 },
    Linear { p0: (f64, f64), p1: (f64, f64), spread: u8, stops: Vec<ColrV1Stop> },
    Radial { c0: (f64, f64), r0: f64, c1: (f64, f64), r1: f64, spread: u8, stops: Vec<ColrV1Stop> },
    Sweep { center: (f64, f64), start_angle: f64, spread: u8, stops: Vec<ColrV1Stop> },
}

/// Flattened draw operation for a `COLR` v1 glyph in font design units (Y up).
#[derive(Clone, Debug)]
pub(crate) struct ColrV1Draw {
    pub glyph: u16,
    /// Transform active when `PaintGlyph` was entered (applies to glyph outline).
    pub glyph_transform: ferroui_rendering_contracts::Matrix,
    /// Transform active when the paint leaf was reached (applies to gradient coordinates).
    pub paint_transform: ferroui_rendering_contracts::Matrix,
    pub fill: ColrV1Fill,
}

const SBIX_TAG: u32 = u32::from_be_bytes(*b"sbix");
const CBLC_TAG: u32 = u32::from_be_bytes(*b"CBLC");
const CBDT_TAG: u32 = u32::from_be_bytes(*b"CBDT");
const COLR_TAG: u32 = u32::from_be_bytes(*b"COLR");
const CPAL_TAG: u32 = u32::from_be_bytes(*b"CPAL");
const GLYF_TAG: u32 = u32::from_be_bytes(*b"glyf");
const LOCA_TAG: u32 = u32::from_be_bytes(*b"loca");
const HEAD_TAG: u32 = u32::from_be_bytes(*b"head");
const HHEA_TAG: u32 = u32::from_be_bytes(*b"hhea");
const HMTX_TAG: u32 = u32::from_be_bytes(*b"hmtx");

const DUPE_TYPE: [u8; 4] = *b"dupe";
const PNG_TYPE: [u8; 4] = *b"png ";
const JPG_TYPE: [u8; 4] = *b"jpg ";

#[inline]
fn read_u8(data: &[u8], offset: usize) -> Option<u8> {
    data.get(offset).copied()
}

#[inline]
fn read_i8(data: &[u8], offset: usize) -> Option<i8> {
    data.get(offset).map(|&b| b as i8)
}

#[inline]
fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

#[inline]
fn read_i16(data: &[u8], offset: usize) -> Option<i16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(i16::from_be_bytes([bytes[0], bytes[1]]))
}

#[inline]
fn read_u24(data: &[u8], offset: usize) -> Option<usize> {
    let bytes = data.get(offset..offset + 3)?;
    Some(((bytes[0] as usize) << 16) | ((bytes[1] as usize) << 8) | (bytes[2] as usize))
}

#[inline]
fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[inline]
fn read_f2dot14(data: &[u8], offset: usize) -> Option<f64> {
    Some(f64::from(read_i16(data, offset)?) / 16384.0)
}

#[inline]
fn read_fixed(data: &[u8], offset: usize) -> Option<f64> {
    Some(f64::from(read_i32(data, offset)?) / 65536.0)
}

#[inline]
fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Returns which color glyph tables are present on `face`.
pub(crate) fn detect_color_tables(face: &FontFace) -> (bool, bool, bool) {
    let has_sbix = face.table(SBIX_TAG).is_some_and(|t| t.len() >= 12 && read_u16(t, 0) == Some(1));
    let has_cbdt = face.table(CBLC_TAG).is_some_and(|t| t.len() >= 8)
        && face.table(CBDT_TAG).is_some_and(|t| t.len() >= 4);
    let has_colr = face.table(COLR_TAG).is_some_and(|t| t.len() >= 14)
        && face.table(CPAL_TAG).is_some_and(|t| t.len() >= 14);
    (has_sbix, has_cbdt, has_colr)
}

/// Picks the best strike key (`ppem`) for `target_ppem` across `sbix` or `CBLC`, used to key the
/// decoded bitmap cache on `FontFace`.
pub(crate) fn select_strike_ppem(face: &FontFace, target_ppem: f32) -> Option<u16> {
    let target = target_ppem.max(1.0);
    if let Some(sbix) = face.table(SBIX_TAG) {
        if let Some(ppem) = best_sbix_strike_ppem(sbix, target) {
            return Some(ppem);
        }
    }
    if let Some(cblc) = face.table(CBLC_TAG) {
        if let Some(ppem) = best_cblc_strike_ppem(cblc, target) {
            return Some(ppem);
        }
    }
    None
}

/// Decodes a `sbix` or `CBDT`/`CBLC` bitmap glyph for `glyph_id` at `target_ppem`.
pub(crate) fn decode_bitmap_glyph(face: &FontFace, glyph_id: u16, target_ppem: f32) -> Option<Arc<BitmapGlyph>> {
    let target = target_ppem.max(1.0);
    if face.has_sbix() {
        if let Some(glyph) = decode_sbix_glyph(face, glyph_id, target) {
            return Some(Arc::new(glyph));
        }
    }
    if face.has_cbdt() {
        if let Some(glyph) = decode_cbdt_glyph(face, glyph_id, target) {
            return Some(Arc::new(glyph));
        }
    }
    None
}

/// Extracts `COLR` v0 / `CPAL` v0 layers for `glyph_id`, if any.
pub(crate) fn colr_v0_layers(face: &FontFace, glyph_id: u16) -> Option<Vec<ColrLayer>> {
    let colr = face.table(COLR_TAG)?;
    let cpal = face.table(CPAL_TAG)?;
    let version = read_u16(colr, 0)?;
    if version > 1 {
        return None;
    }
    let num_base = usize::from(read_u16(colr, 2)?);
    if num_base == 0 {
        return None;
    }
    let base_off = read_u32(colr, 4)? as usize;
    let layer_off = read_u32(colr, 8)? as usize;
    let num_layers_total = usize::from(read_u16(colr, 12)?);

    // Binary search sorted BaseGlyphRecord array (6 bytes each: glyphID u16, firstLayerIndex u16, numLayers u16).
    let mut lo = 0usize;
    let mut hi = num_base;
    let mut found = None;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let rec = base_off.checked_add(mid * 6)?;
        let gid = read_u16(colr, rec)?;
        if gid == glyph_id {
            found = Some((usize::from(read_u16(colr, rec + 2)?), usize::from(read_u16(colr, rec + 4)?)));
            break;
        } else if gid < glyph_id {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let (first_layer, count) = found?;
    if count == 0 || first_layer.checked_add(count)? > num_layers_total {
        return None;
    }

    // CPAL v0 header: version (u16), numPaletteEntries (u16), numPalettes (u16),
    // numColorRecords (u16), colorRecordsArrayOffset (u32), colorRecordIndices[numPalettes] (u16).
    let num_palette_entries = usize::from(read_u16(cpal, 2)?);
    let num_palettes = usize::from(read_u16(cpal, 4)?);
    let num_color_records = usize::from(read_u16(cpal, 6)?);
    let color_records_off = read_u32(cpal, 8)? as usize;
    if num_palettes == 0 || num_palette_entries == 0 {
        return None;
    }
    let palette0_start = usize::from(read_u16(cpal, 12)?);

    let mut layers = Vec::with_capacity(count);
    for i in 0..count {
        let rec = layer_off.checked_add((first_layer + i) * 4)?;
        let layer_glyph = read_u16(colr, rec)?;
        let palette_index = read_u16(colr, rec + 2)?;
        let color = if palette_index == 0xFFFF {
            None
        } else {
            let entry = usize::from(palette_index);
            if entry >= num_palette_entries {
                return None;
            }
            let record_idx = palette0_start.checked_add(entry)?;
            if record_idx >= num_color_records {
                return None;
            }
            let off = color_records_off.checked_add(record_idx * 4)?;
            let b = read_u8(cpal, off)?;
            let g = read_u8(cpal, off + 1)?;
            let r = read_u8(cpal, off + 2)?;
            let a = read_u8(cpal, off + 3)?;
            Some(Color::from_argb(a, r, g, b))
        };
        layers.push(ColrLayer { glyph: layer_glyph, color });
    }
    Some(layers)
}

/// Extracts flattened draw commands for a `COLR` v1 glyph in font design units (Y up), if present.
pub(crate) fn colr_v1_draws(face: &FontFace, glyph_id: u16) -> Option<Vec<ColrV1Draw>> {
    let colr = face.table(COLR_TAG)?;
    let cpal = face.table(CPAL_TAG)?;
    if read_u16(colr, 0)? != 1 || colr.len() < 26 {
        return None;
    }
    let base_list_off = read_u32(colr, 14)? as usize;
    let layer_list_off = read_u32(colr, 18)? as usize;
    let root_paint = find_colr_v1_base_paint(colr, base_list_off, glyph_id)?;
    let ctx = ColrV1Ctx { colr, cpal, base_list_off, layer_list_off };
    let mut out = Vec::new();
    ctx.visit_paint(root_paint, ferroui_rendering_contracts::Matrix::IDENTITY, None, &mut out, 0);
    (!out.is_empty()).then_some(out)
}

struct ColrV1Ctx<'a> {
    colr: &'a [u8],
    cpal: &'a [u8],
    base_list_off: usize,
    layer_list_off: usize,
}

fn find_colr_v1_base_paint(colr: &[u8], base_list_off: usize, glyph_id: u16) -> Option<usize> {
    if base_list_off == 0 {
        return None;
    }
    let num_records = read_u32(colr, base_list_off)? as usize;
    let mut lo = 0usize;
    let mut hi = num_records;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let rec = base_list_off.checked_add(4)?.checked_add(mid.checked_mul(6)?)?;
        let gid = read_u16(colr, rec)?;
        if gid == glyph_id {
            let rel = read_u32(colr, rec + 2)? as usize;
            return base_list_off.checked_add(rel);
        } else if gid < glyph_id {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    None
}

impl ColrV1Ctx<'_> {
    fn palette_color(&self, palette_index: u16) -> Option<Option<Color>> {
        if palette_index == 0xFFFF {
            return Some(None);
        }
        let num_entries = usize::from(read_u16(self.cpal, 2)?);
        let num_palettes = usize::from(read_u16(self.cpal, 4)?);
        let num_records = usize::from(read_u16(self.cpal, 6)?);
        let records_off = read_u32(self.cpal, 8)? as usize;
        if num_palettes == 0 || usize::from(palette_index) >= num_entries {
            return None;
        }
        let pal0 = usize::from(read_u16(self.cpal, 12)?);
        let idx = pal0.checked_add(usize::from(palette_index))?;
        if idx >= num_records {
            return None;
        }
        let off = records_off.checked_add(idx * 4)?;
        let b = read_u8(self.cpal, off)?;
        let g = read_u8(self.cpal, off + 1)?;
        let r = read_u8(self.cpal, off + 2)?;
        let a = read_u8(self.cpal, off + 3)?;
        Some(Some(Color::from_argb(a, r, g, b)))
    }

    fn read_color_line(&self, offset: usize) -> Option<(u8, Vec<ColrV1Stop>)> {
        let spread = read_u8(self.colr, offset)?;
        let count = usize::from(read_u16(self.colr, offset + 1)?);
        let mut stops = Vec::with_capacity(count);
        for i in 0..count {
            let rec = offset.checked_add(3 + i * 6)?;
            let stop_offset = read_f2dot14(self.colr, rec)?;
            let pal = read_u16(self.colr, rec + 2)?;
            let alpha = read_f2dot14(self.colr, rec + 4)?.clamp(0.0, 1.0);
            let color = self.palette_color(pal)?;
            stops.push(ColrV1Stop { offset: stop_offset, color, alpha });
        }
        (!stops.is_empty()).then_some((spread, stops))
    }

    fn read_fill(&self, offset: usize) -> Option<ColrV1Fill> {
        let fmt = read_u8(self.colr, offset)?;
        match fmt {
            2 | 3 => {
                let pal = read_u16(self.colr, offset + 1)?;
                let alpha = read_f2dot14(self.colr, offset + 3)?.clamp(0.0, 1.0);
                Some(ColrV1Fill::Solid { color: self.palette_color(pal)?, alpha })
            }
            4 | 5 => {
                let cl_off = offset.checked_add(read_u24(self.colr, offset + 1)?)?;
                let (spread, stops) = self.read_color_line(cl_off)?;
                let (x0, y0) = (f64::from(read_i16(self.colr, offset + 4)?), f64::from(read_i16(self.colr, offset + 6)?));
                let (x1, y1) = (f64::from(read_i16(self.colr, offset + 8)?), f64::from(read_i16(self.colr, offset + 10)?));
                let (x2, y2) = (f64::from(read_i16(self.colr, offset + 12)?), f64::from(read_i16(self.colr, offset + 14)?));
                // Project p1 onto the line through p0 perpendicular to (p2 - p0).
                let (nx, ny) = (-(y2 - y0), x2 - x0);
                let n2 = nx * nx + ny * ny;
                let (ex, ey) = if n2 > 1e-9 {
                    let scale = ((x1 - x0) * nx + (y1 - y0) * ny) / n2;
                    (x0 + nx * scale, y0 + ny * scale)
                } else {
                    (x1, y1)
                };
                Some(ColrV1Fill::Linear { p0: (x0, y0), p1: (ex, ey), spread, stops })
            }
            6 | 7 => {
                let cl_off = offset.checked_add(read_u24(self.colr, offset + 1)?)?;
                let (spread, stops) = self.read_color_line(cl_off)?;
                let x0 = f64::from(read_i16(self.colr, offset + 4)?);
                let y0 = f64::from(read_i16(self.colr, offset + 6)?);
                let r0 = f64::from(read_u16(self.colr, offset + 8)?);
                let x1 = f64::from(read_i16(self.colr, offset + 10)?);
                let y1 = f64::from(read_i16(self.colr, offset + 12)?);
                let r1 = f64::from(read_u16(self.colr, offset + 14)?);
                Some(ColrV1Fill::Radial { c0: (x0, y0), r0, c1: (x1, y1), r1, spread, stops })
            }
            8 | 9 => {
                let cl_off = offset.checked_add(read_u24(self.colr, offset + 1)?)?;
                let (spread, stops) = self.read_color_line(cl_off)?;
                let cx = f64::from(read_i16(self.colr, offset + 4)?);
                let cy = f64::from(read_i16(self.colr, offset + 6)?);
                let start_angle = read_f2dot14(self.colr, offset + 8)? * 180.0;
                Some(ColrV1Fill::Sweep { center: (cx, cy), start_angle, spread, stops })
            }
            _ => None,
        }
    }

    fn read_child_transform(&self, offset: usize) -> Option<(usize, ferroui_rendering_contracts::Matrix)> {
        use ferroui_rendering_contracts::Matrix;
        let fmt = read_u8(self.colr, offset)?;
        let child = offset.checked_add(read_u24(self.colr, offset + 1)?)?;
        let m = match fmt {
            12 | 13 => {
                let t_off = offset.checked_add(read_u24(self.colr, offset + 4)?)?;
                Matrix::new(
                    read_fixed(self.colr, t_off)?,
                    read_fixed(self.colr, t_off + 4)?,
                    read_fixed(self.colr, t_off + 8)?,
                    read_fixed(self.colr, t_off + 12)?,
                    read_fixed(self.colr, t_off + 16)?,
                    read_fixed(self.colr, t_off + 20)?,
                )
            }
            14 | 15 => Matrix::create_translation(
                f64::from(read_i16(self.colr, offset + 4)?),
                f64::from(read_i16(self.colr, offset + 6)?),
            ),
            16 | 17 => Matrix::create_scale(read_f2dot14(self.colr, offset + 4)?, read_f2dot14(self.colr, offset + 6)?),
            18 | 19 => {
                let (sx, sy) = (read_f2dot14(self.colr, offset + 4)?, read_f2dot14(self.colr, offset + 6)?);
                let (cx, cy) = (f64::from(read_i16(self.colr, offset + 8)?), f64::from(read_i16(self.colr, offset + 10)?));
                Matrix::create_translation(-cx, -cy) * Matrix::create_scale(sx, sy) * Matrix::create_translation(cx, cy)
            }
            20 | 21 => {
                let s = read_f2dot14(self.colr, offset + 4)?;
                Matrix::create_scale(s, s)
            }
            22 | 23 => {
                let s = read_f2dot14(self.colr, offset + 4)?;
                let (cx, cy) = (f64::from(read_i16(self.colr, offset + 6)?), f64::from(read_i16(self.colr, offset + 8)?));
                Matrix::create_translation(-cx, -cy) * Matrix::create_scale(s, s) * Matrix::create_translation(cx, cy)
            }
            24 | 25 => Matrix::create_rotation((read_f2dot14(self.colr, offset + 4)? * 180.0).to_radians()),
            26 | 27 => {
                let rad = (read_f2dot14(self.colr, offset + 4)? * 180.0).to_radians();
                let (cx, cy) = (f64::from(read_i16(self.colr, offset + 6)?), f64::from(read_i16(self.colr, offset + 8)?));
                Matrix::create_translation(-cx, -cy) * Matrix::create_rotation(rad) * Matrix::create_translation(cx, cy)
            }
            28 | 29 => {
                let tx = (read_f2dot14(self.colr, offset + 4)? * 180.0).to_radians().tan();
                let ty = (read_f2dot14(self.colr, offset + 6)? * 180.0).to_radians().tan();
                Matrix::new(1.0, ty, -tx, 1.0, 0.0, 0.0)
            }
            30 | 31 => {
                let tx = (read_f2dot14(self.colr, offset + 4)? * 180.0).to_radians().tan();
                let ty = (read_f2dot14(self.colr, offset + 6)? * 180.0).to_radians().tan();
                let (cx, cy) = (f64::from(read_i16(self.colr, offset + 8)?), f64::from(read_i16(self.colr, offset + 10)?));
                Matrix::create_translation(-cx, -cy) * Matrix::new(1.0, ty, -tx, 1.0, 0.0, 0.0) * Matrix::create_translation(cx, cy)
            }
            _ => return None,
        };
        Some((child, m))
    }

    fn visit_paint(
        &self,
        offset: usize,
        transform: ferroui_rendering_contracts::Matrix,
        glyph_clip: Option<(u16, ferroui_rendering_contracts::Matrix)>,
        out: &mut Vec<ColrV1Draw>,
        depth: u8,
    ) {
        if depth >= 64 || out.len() >= 2048 {
            return;
        }
        let Some(fmt) = read_u8(self.colr, offset) else { return };
        match fmt {
            1 => {
                let Some(count) = read_u8(self.colr, offset + 1).map(usize::from) else { return };
                let Some(first) = read_u32(self.colr, offset + 2).map(|v| v as usize) else { return };
                if self.layer_list_off == 0 {
                    return;
                }
                let Some(total) = read_u32(self.colr, self.layer_list_off).map(|v| v as usize) else { return };
                for i in 0..count {
                    let idx = first.saturating_add(i);
                    if idx >= total {
                        break;
                    }
                    let Some(slot) = self.layer_list_off.checked_add(4 + idx * 4) else { break };
                    let Some(rel) = read_u32(self.colr, slot).map(|v| v as usize) else { break };
                    if let Some(child) = self.layer_list_off.checked_add(rel) {
                        self.visit_paint(child, transform, glyph_clip, out, depth + 1);
                    }
                }
            }
            2..=9 => {
                if let (Some((glyph, glyph_transform)), Some(fill)) = (glyph_clip, self.read_fill(offset)) {
                    out.push(ColrV1Draw { glyph, glyph_transform, paint_transform: transform, fill });
                }
            }
            10 => {
                let Some(rel) = read_u24(self.colr, offset + 1) else { return };
                let Some(gid) = read_u16(self.colr, offset + 4) else { return };
                if let Some(child) = offset.checked_add(rel) {
                    self.visit_paint(child, transform, Some((gid, transform)), out, depth + 1);
                }
            }
            11 => {
                let Some(gid) = read_u16(self.colr, offset + 1) else { return };
                if let Some(child) = find_colr_v1_base_paint(self.colr, self.base_list_off, gid) {
                    self.visit_paint(child, transform, glyph_clip, out, depth + 1);
                }
            }
            12..=31 => {
                if let Some((child, m)) = self.read_child_transform(offset) {
                    self.visit_paint(child, m * transform, glyph_clip, out, depth + 1);
                }
            }
            32 => {
                let Some(src_rel) = read_u24(self.colr, offset + 1) else { return };
                let Some(dst_rel) = read_u24(self.colr, offset + 5) else { return };
                if let Some(dst) = offset.checked_add(dst_rel) {
                    self.visit_paint(dst, transform, glyph_clip, out, depth + 1);
                }
                if let Some(src) = offset.checked_add(src_rel) {
                    self.visit_paint(src, transform, glyph_clip, out, depth + 1);
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// sbix (Apple Standard Bitmap Graphics)
// ---------------------------------------------------------------------------

fn best_sbix_strike_ppem(sbix: &[u8], target: f32) -> Option<u16> {
    if read_u16(sbix, 0)? != 1 {
        return None;
    }
    let strike_count = read_u32(sbix, 4)? as usize;
    if strike_count == 0 || 8usize.checked_add(strike_count * 4)? > sbix.len() {
        return None;
    }
    let mut best_ge: Option<u16> = None;
    let mut best_lt: Option<u16> = None;
    for i in 0..strike_count {
        let off = read_u32(sbix, 8 + i * 4)? as usize;
        let Some(ppem) = read_u16(sbix, off) else { continue };
        if ppem == 0 {
            continue;
        }
        if f32::from(ppem) >= target {
            best_ge = Some(best_ge.map_or(ppem, |prev| prev.min(ppem)));
        } else {
            best_lt = Some(best_lt.map_or(ppem, |prev| prev.max(ppem)));
        }
    }
    best_ge.or(best_lt)
}

struct SbixGlyphSlice<'a> {
    bytes: &'a [u8],
    ppem: u16,
    origin_x: i16,
    origin_y: i16,
}

#[derive(Clone, Copy)]
struct SbixStrike {
    off: usize,
    end: usize,
    ppem: u16,
    glyph_count: u16,
}

fn resolve_sbix_in_strike<'a>(
    sbix: &'a [u8],
    strike: SbixStrike,
    glyph_id: u16,
    original_glyph_id: u16,
    depth: u32,
) -> Option<SbixGlyphSlice<'a>> {
    if depth > 16 || glyph_id >= strike.glyph_count {
        return None;
    }
    let offsets = strike.off.checked_add(4)?;
    let entry_off = offsets.checked_add(usize::from(glyph_id) * 4)?;
    let start_rel = read_u32(sbix, entry_off)? as usize;
    let end_rel = read_u32(sbix, entry_off + 4)? as usize;
    if start_rel >= end_rel {
        return None;
    }
    let start = strike.off.checked_add(start_rel)?;
    let end = strike.off.checked_add(end_rel)?;
    if start < offsets || end > strike.end || end - start < 8 {
        return None;
    }
    let origin_x = read_i16(sbix, start)?;
    let origin_y = read_i16(sbix, start + 2)?;
    let graphic_type: [u8; 4] = sbix.get(start + 4..start + 8)?.try_into().ok()?;
    if graphic_type == DUPE_TYPE {
        if end - start < 10 {
            return None;
        }
        let dup = read_u16(sbix, start + 8)?;
        if dup == original_glyph_id {
            return None;
        }
        let inner = resolve_sbix_in_strike(sbix, strike, dup, original_glyph_id, depth + 1)?;
        return Some(SbixGlyphSlice { bytes: inner.bytes, ppem: strike.ppem, origin_x, origin_y });
    }
    if graphic_type != PNG_TYPE && graphic_type != JPG_TYPE {
        return None;
    }
    Some(SbixGlyphSlice { bytes: sbix.get(start + 8..end)?, ppem: strike.ppem, origin_x, origin_y })
}

fn read_glyf_ymin(face: &FontFace, glyph_id: u16) -> Option<i16> {
    let head = face.table(HEAD_TAG)?;
    let loca = face.table(LOCA_TAG)?;
    let glyf = face.table(GLYF_TAG)?;
    let idx_to_loc = read_i16(head, 50)?;
    let gid = usize::from(glyph_id);
    let (start, end) = if idx_to_loc == 0 {
        let a = usize::from(read_u16(loca, gid * 2)?) * 2;
        let b = usize::from(read_u16(loca, (gid + 1) * 2)?) * 2;
        (a, b)
    } else if idx_to_loc == 1 {
        let a = read_u32(loca, gid * 4)? as usize;
        let b = read_u32(loca, (gid + 1) * 4)? as usize;
        (a, b)
    } else {
        return None;
    };
    if end <= start || end - start < 10 || end > glyf.len() {
        return None;
    }
    read_i16(glyf, start + 4)
}

fn read_hmtx_lsb(face: &FontFace, glyph_id: u16) -> i16 {
    let Some(hhea) = face.table(HHEA_TAG) else { return 0 };
    let Some(hmtx) = face.table(HMTX_TAG) else { return 0 };
    let Some(num_hmetrics) = read_u16(hhea, 34).map(usize::from) else { return 0 };
    if num_hmetrics == 0 {
        return 0;
    }
    let gid = usize::from(glyph_id);
    if gid < num_hmetrics {
        read_i16(hmtx, gid * 4 + 2).unwrap_or(0)
    } else {
        let offset = num_hmetrics * 4 + (gid - num_hmetrics) * 2;
        read_i16(hmtx, offset).unwrap_or(0)
    }
}

fn decode_sbix_glyph(face: &FontFace, glyph_id: u16, target: f32) -> Option<BitmapGlyph> {
    let sbix = face.table(SBIX_TAG)?;
    if read_u16(sbix, 0)? != 1 {
        return None;
    }
    let glyph_count = face.glyph_count();
    if glyph_id >= glyph_count {
        return None;
    }
    let strike_count = read_u32(sbix, 4)? as usize;
    if strike_count == 0 || 8usize.checked_add(strike_count * 4)? > sbix.len() {
        return None;
    }

    let mut best_ge: Option<SbixGlyphSlice<'_>> = None;
    let mut best_lt: Option<SbixGlyphSlice<'_>> = None;
    let offset_table_bytes = (usize::from(glyph_count) + 1) * 4;
    for i in 0..strike_count {
        let strike_off = read_u32(sbix, 8 + i * 4)? as usize;
        let strike_end = if i + 1 < strike_count {
            read_u32(sbix, 8 + (i + 1) * 4)? as usize
        } else {
            sbix.len()
        };
        if strike_off >= strike_end || strike_end > sbix.len() || strike_end - strike_off < 4 + offset_table_bytes {
            continue;
        }
        let Some(ppem) = read_u16(sbix, strike_off) else { continue };
        if ppem == 0 {
            continue;
        }
        let strike = SbixStrike { off: strike_off, end: strike_end, ppem, glyph_count };
        let Some(slice) = resolve_sbix_in_strike(sbix, strike, glyph_id, glyph_id, 0) else {
            continue;
        };
        if f32::from(ppem) >= target {
            if best_ge.as_ref().is_none_or(|prev| ppem < prev.ppem) {
                best_ge = Some(slice);
            }
        } else if best_lt.as_ref().is_none_or(|prev| ppem > prev.ppem) {
            best_lt = Some(slice);
        }
    }

    let chosen = best_ge.or(best_lt)?;
    let bitmap = ProGpuBitmap::decode(chosen.bytes).ok()?;
    let size = bitmap.pixel_size();
    if size.width <= 0 || size.height <= 0 {
        return None;
    }
    let ppem = f32::from(chosen.ppem);
    let upem = f32::from(face.units_per_em().max(1));
    let lsb_px = f32::from(read_hmtx_lsb(face, glyph_id)) * ppem / upem;
    let glyf_ymin = read_glyf_ymin(face, glyph_id).unwrap_or(0);
    let ymin_px = f32::from(glyf_ymin) * ppem / upem;

    // Apple Color Emoji places a full-em square PNG with `origin_y = 0` and `glyf.yMin = 0` while
    // CoreText shifts the emoji slightly below the baseline (half the descender, matching Skia).
    let descender = face.descender();
    let baseline_shift_px = if chosen.origin_y == 0 && glyf_ymin == 0 && descender < 0 && size.height == i32::from(chosen.ppem) {
        f32::from(-descender) * 0.5 * ppem / upem
    } else {
        0.0
    };

    Some(BitmapGlyph {
        bitmap: Arc::new(bitmap),
        ppem_x: ppem,
        ppem_y: ppem,
        bearing_x: f32::from(chosen.origin_x) + lsb_px,
        bearing_y: f32::from(chosen.origin_y) + size.height as f32 + ymin_px - baseline_shift_px,
    })
}

// ---------------------------------------------------------------------------
// CBDT / CBLC (Color Bitmap Data & Location — Noto Color Emoji, etc.)
// ---------------------------------------------------------------------------

const CBLC_SIZE_RECORD_LEN: usize = 48;

fn best_cblc_strike_ppem(cblc: &[u8], target: f32) -> Option<u16> {
    let major = read_u16(cblc, 0)?;
    if major != 3 {
        return None;
    }
    let num_sizes = read_u32(cblc, 4)? as usize;
    if num_sizes == 0 || 8usize.checked_add(num_sizes * CBLC_SIZE_RECORD_LEN)? > cblc.len() {
        return None;
    }
    let mut best_ge: Option<u16> = None;
    let mut best_lt: Option<u16> = None;
    for i in 0..num_sizes {
        let rec = 8 + i * CBLC_SIZE_RECORD_LEN;
        let ppem_y = u16::from(read_u8(cblc, rec + 45)?);
        if ppem_y == 0 {
            continue;
        }
        if f32::from(ppem_y) >= target {
            best_ge = Some(best_ge.map_or(ppem_y, |prev| prev.min(ppem_y)));
        } else {
            best_lt = Some(best_lt.map_or(ppem_y, |prev| prev.max(ppem_y)));
        }
    }
    best_ge.or(best_lt)
}

#[derive(Clone, Copy)]
struct CbdtMetrics {
    bearing_x: i8,
    bearing_y: i8,
}

fn find_cbdt_glyph_in_strike<'a>(
    cblc: &[u8],
    cbdt: &'a [u8],
    size_record_off: usize,
    glyph_id: u16,
) -> Option<(&'a [u8], CbdtMetrics)> {
    let index_array_off = read_u32(cblc, size_record_off)? as usize;
    let num_subtables = read_u32(cblc, size_record_off + 8)? as usize;
    for s in 0..num_subtables {
        let elem = index_array_off.checked_add(s * 8)?;
        let first_gid = read_u16(cblc, elem)?;
        let last_gid = read_u16(cblc, elem + 2)?;
        if glyph_id < first_gid || glyph_id > last_gid {
            continue;
        }
        let add_off = read_u32(cblc, elem + 4)? as usize;
        let sub = index_array_off.checked_add(add_off)?;
        let index_format = read_u16(cblc, sub)?;
        let image_format = read_u16(cblc, sub + 2)?;
        let image_data_off = read_u32(cblc, sub + 4)? as usize;
        let rel_gid = usize::from(glyph_id - first_gid);

        let (glyph_off, glyph_len, shared_metrics) = match index_format {
            1 => {
                let o0 = read_u32(cblc, sub + 8 + rel_gid * 4)? as usize;
                let o1 = read_u32(cblc, sub + 8 + (rel_gid + 1) * 4)? as usize;
                if o1 <= o0 {
                    continue;
                }
                (image_data_off.checked_add(o0)?, o1 - o0, None)
            }
            2 => {
                let image_size = read_u32(cblc, sub + 8)? as usize;
                let bearing_x = read_i8(cblc, sub + 14)?;
                let bearing_y = read_i8(cblc, sub + 15)?;
                let off = image_data_off.checked_add(rel_gid.checked_mul(image_size)?)?;
                (off, image_size, Some(CbdtMetrics { bearing_x, bearing_y }))
            }
            3 => {
                let o0 = usize::from(read_u16(cblc, sub + 8 + rel_gid * 2)?);
                let o1 = usize::from(read_u16(cblc, sub + 8 + (rel_gid + 1) * 2)?);
                if o1 <= o0 {
                    continue;
                }
                (image_data_off.checked_add(o0)?, o1 - o0, None)
            }
            4 => {
                let num_glyphs = read_u32(cblc, sub + 8)? as usize;
                let mut found = None;
                for i in 0..num_glyphs {
                    let pair = sub + 12 + i * 4;
                    if read_u16(cblc, pair)? == glyph_id {
                        let o0 = usize::from(read_u16(cblc, pair + 2)?);
                        let o1 = usize::from(read_u16(cblc, pair + 6)?);
                        if o1 > o0 {
                            found = Some((image_data_off.checked_add(o0)?, o1 - o0));
                        }
                        break;
                    }
                }
                let (off, len) = found?;
                (off, len, None)
            }
            5 => {
                let image_size = read_u32(cblc, sub + 8)? as usize;
                let bearing_x = read_i8(cblc, sub + 14)?;
                let bearing_y = read_i8(cblc, sub + 15)?;
                let num_glyphs = read_u32(cblc, sub + 20)? as usize;
                let mut found = None;
                for i in 0..num_glyphs {
                    if read_u16(cblc, sub + 24 + i * 2)? == glyph_id {
                        found = Some(i);
                        break;
                    }
                }
                let idx = found?;
                let off = image_data_off.checked_add(idx.checked_mul(image_size)?)?;
                (off, image_size, Some(CbdtMetrics { bearing_x, bearing_y }))
            }
            _ => continue,
        };

        let slice = cbdt.get(glyph_off..glyph_off.checked_add(glyph_len)?)?;
        return match image_format {
            17 => {
                // SmallGlyphMetrics (5 bytes: height, width, bearingX, bearingY, advance) + dataLen (u32) + PNG
                let bearing_x = read_i8(slice, 2)?;
                let bearing_y = read_i8(slice, 3)?;
                let data_len = read_u32(slice, 5)? as usize;
                let png = slice.get(9..9usize.checked_add(data_len)?)?;
                Some((png, CbdtMetrics { bearing_x, bearing_y }))
            }
            18 => {
                // BigGlyphMetrics (8 bytes: height, width, horiBearingX, horiBearingY, ...) + dataLen (u32) + PNG
                let bearing_x = read_i8(slice, 2)?;
                let bearing_y = read_i8(slice, 3)?;
                let data_len = read_u32(slice, 8)? as usize;
                let png = slice.get(12..12usize.checked_add(data_len)?)?;
                Some((png, CbdtMetrics { bearing_x, bearing_y }))
            }
            19 => {
                // Shared BigGlyphMetrics from CBLC format 2/5 + dataLen (u32) + PNG
                let metrics = shared_metrics?;
                let data_len = read_u32(slice, 0)? as usize;
                let png = slice.get(4..4usize.checked_add(data_len)?)?;
                Some((png, metrics))
            }
            _ => None,
        };
    }
    None
}

fn decode_cbdt_glyph(face: &FontFace, glyph_id: u16, target: f32) -> Option<BitmapGlyph> {
    let cblc = face.table(CBLC_TAG)?;
    let cbdt = face.table(CBDT_TAG)?;
    if read_u16(cblc, 0)? != 3 {
        return None;
    }
    let num_sizes = read_u32(cblc, 4)? as usize;
    if num_sizes == 0 || 8usize.checked_add(num_sizes * CBLC_SIZE_RECORD_LEN)? > cblc.len() {
        return None;
    }

    let mut best_ge: Option<(u16, u16, &[u8], CbdtMetrics)> = None;
    let mut best_lt: Option<(u16, u16, &[u8], CbdtMetrics)> = None;
    for i in 0..num_sizes {
        let rec = 8 + i * CBLC_SIZE_RECORD_LEN;
        let ppem_x = u16::from(read_u8(cblc, rec + 44)?);
        let ppem_y = u16::from(read_u8(cblc, rec + 45)?);
        if ppem_x == 0 || ppem_y == 0 {
            continue;
        }
        let Some((png, metrics)) = find_cbdt_glyph_in_strike(cblc, cbdt, rec, glyph_id) else {
            continue;
        };
        if f32::from(ppem_y) >= target {
            if best_ge.as_ref().is_none_or(|prev| ppem_y < prev.1) {
                best_ge = Some((ppem_x, ppem_y, png, metrics));
            }
        } else if best_lt.as_ref().is_none_or(|prev| ppem_y > prev.1) {
            best_lt = Some((ppem_x, ppem_y, png, metrics));
        }
    }

    let (ppem_x, ppem_y, png, metrics) = best_ge.or(best_lt)?;
    let bitmap = ProGpuBitmap::decode(png).ok()?;
    let size = bitmap.pixel_size();
    if size.width <= 0 || size.height <= 0 {
        return None;
    }
    Some(BitmapGlyph {
        bitmap: Arc::new(bitmap),
        ppem_x: f32::from(ppem_x),
        ppem_y: f32::from(ppem_y),
        bearing_x: f32::from(metrics.bearing_x),
        bearing_y: f32::from(metrics.bearing_y),
    })
}
