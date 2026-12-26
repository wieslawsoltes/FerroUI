//! The text shaper of the backend: the OpenType shaper of the engine.

use crate::font::FontFace;
use crate::notes;
use crate::typeface::ProGpuTypeface;
use ferroui_rendering_contracts::media::fonts::OpenTypeTag;
use ferroui_rendering_contracts::media::text_formatting::unicode::Codepoint;
use ferroui_rendering_contracts::media::text_formatting::{GlyphInfo, ShapedBuffer, TextShaperOptions};
use ferroui_rendering_contracts::media::{GlyphTypeface, ITextShaperTypeface};
use ferroui_rendering_contracts::platform::ITextShaperImpl;
use ferroui_rendering_contracts::utilities::{current_locale, Locale, ReadOnlyMemory};
use ferroui_rendering_contracts::Vector;
use crate::native_abi::progpu::*;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_SHAPER_TYPEFACE_ID: AtomicU64 = AtomicU64::new(1);

const ZERO_WIDTH_SPACE: u32 = 0x200B;
const REPLACEMENT_CHARACTER: u32 = 0xFFFD;
const CONTEXT_SCALARS: usize = 5;

const SHAPE_CACHE_MASK: usize = 8191;
const SHAPE_CACHE_MAX_LEN: usize = 256;

#[derive(Default)]
struct ShapeCacheEntry {
    hash: u64,
    typeface_id: u64,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    language_tag: u32,
    text: Vec<u16>,
    glyphs: Vec<GlyphInfo>,
}

/// The buffers of a shaping call, reused between calls.
#[derive(Default)]
struct Buffers {
    input: Vec<progpu_native_text_scalar>,
    before: Vec<progpu_native_text_scalar>,
    after: Vec<progpu_native_text_scalar>,
    glyphs: Vec<progpu_native_text_shaping_glyph>,
    last_lang: String,
    last_lang_tag: u32,
    shape_cache: Vec<ShapeCacheEntry>,
    in_scalars: Vec<progpu::text::unicode::UnicodeScalar>,
    pre_scalars: Vec<progpu::text::unicode::UnicodeScalar>,
    post_scalars: Vec<progpu::text::unicode::UnicodeScalar>,
    native_features: Vec<progpu::text::native_pipeline::NativeFeature>,
    native_scratch: progpu::text::native_pipeline::NativeShapeScratch,
}

#[inline]
fn shape_cache_hash(
    typeface_id: u64,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    language_tag: u32,
    text: &[u16],
) -> u64 {
    let mut h = typeface_id
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ font_size_bits.rotate_left(13)
        ^ letter_spacing_bits.rotate_left(29)
        ^ (u64::from(language_tag) << 8)
        ^ u64::from(bidi_level as u8);
    for &unit in text {
        h = (h ^ u64::from(unit)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    }
    (h ^ (h >> 32)) | 1
}

ferroui_rendering_contracts::ferro_thread_local! {
    static BUFFERS: RefCell<Buffers> = RefCell::new(Buffers::default());
    static SHAPER_CONTEXTS: RefCell<HashMap<u64, Weak<ShaperContext>>> = RefCell::new(HashMap::new());
}

const SHAPER_PLAN_CACHE_CAPACITY: usize = 16;

#[derive(PartialEq, Eq)]
struct PlanCacheKey {
    script: u32,
    language: u32,
    rtl: bool,
    produce_concat: bool,
    coords: Vec<i16>,
    features: Vec<(u32, u32, u32, u32)>,
}

struct CachedShaperPlan {
    key: PlanCacheKey,
    shaper: progpu::text::native_pipeline::NativeShaper,
}

/// Owned pure-Rust `SfntFace` shaping context shared across glyph typefaces backed by the same
/// [`FontFace`] on the current thread, caching up to 16 compiled OpenType shaping plans
/// (matching C++ `progpu_native_text_shaping_interop.cpp`).
struct ShaperContext {
    face_id: Option<u64>,
    sfnt: progpu::font::SfntFace,
    plans: RefCell<Vec<CachedShaperPlan>>,
}

impl Drop for ShaperContext {
    fn drop(&mut self) {
        if let Some(id) = self.face_id {
            let _ = SHAPER_CONTEXTS.try_with(|cache| {
                if let Ok(mut map) = cache.try_borrow_mut() {
                    if map.get(&id).is_some_and(|w| w.strong_count() == 0) {
                        map.remove(&id);
                    }
                }
            });
        }
    }
}

struct RustShapeScratch<'a> {
    in_scalars: &'a mut Vec<progpu::text::unicode::UnicodeScalar>,
    pre_scalars: &'a mut Vec<progpu::text::unicode::UnicodeScalar>,
    post_scalars: &'a mut Vec<progpu::text::unicode::UnicodeScalar>,
    native_features: &'a mut Vec<progpu::text::native_pipeline::NativeFeature>,
    native_scratch: &'a mut progpu::text::native_pipeline::NativeShapeScratch,
}

#[allow(clippy::too_many_arguments)]
fn shape_with_rust(
    ctx: &ShaperContext,
    input: &[progpu_native_text_scalar],
    pre: &[progpu_native_text_scalar],
    post: &[progpu_native_text_scalar],
    features: &[progpu_native_text_feature],
    coordinates: &[i16],
    lang_tag: u32,
    rtl: bool,
    produce_concat: bool,
    glyphs: &mut Vec<progpu_native_text_shaping_glyph>,
    rs: &mut RustShapeScratch<'_>,
) -> Option<usize> {
    use progpu::font::{layout::GposDirection, Tag};
    use progpu::text::{
        native_pipeline::{
            NativeBufferFlags, NativeClusterLevel, NativeFallbackBounds, NativeFeature,
            NativeShapeRequest, NativeShaper,
        },
        unicode::{
            canonical_combining_class, itemize_scripts_into, normalization::default_plan, script,
            ScriptRun, UnicodeScalar,
        },
    };

    let mut all_ascii = true;
    let mut conv = |s: &progpu_native_text_scalar| {
        if s.code_point < 0x80 {
            return UnicodeScalar {
                code_point: s.code_point,
                input_index: s.input_index,
                input_length: s.input_length,
                canonical_combining_class: s.canonical_combining_class,
                reserved: 0,
                script: if s.script != 0 { Tag(s.script) } else { Tag::new(*b"Latn") },
            };
        }
        all_ascii = false;
        UnicodeScalar {
            code_point: s.code_point,
            input_index: s.input_index,
            input_length: s.input_length,
            canonical_combining_class: if s.canonical_combining_class != 0 {
                s.canonical_combining_class
            } else {
                canonical_combining_class(s.code_point)
            },
            reserved: 0,
            script: if s.script != 0 {
                Tag(s.script)
            } else {
                script(s.code_point)
            },
        }
    };
    rs.in_scalars.clear();
    for s in input {
        rs.in_scalars.push(conv(s));
    }
    rs.pre_scalars.clear();
    for s in pre {
        rs.pre_scalars.push(conv(s));
    }
    rs.post_scalars.clear();
    for s in post {
        rs.post_scalars.push(conv(s));
    }
    rs.native_features.clear();
    rs.native_features.extend(features.iter().map(|f| NativeFeature {
        tag: Tag(f.tag),
        value: f.value,
        start: f.start,
        end: f.end,
    }));

    // Detect primary Unicode script tag for the run (skipping Common/Inherited/Unknown!),
    // normalized to lowercase OpenType script tags (`*b"arab"`, `*b"deva"`, `*b"latn"`, ...).
    let to_ot_script = |t: Tag| -> Tag {
        let b = t.bytes().map(|c| c.to_ascii_lowercase());
        match &b {
            b"zyyy" | b"zinh" | b"zzzz" => Tag::new(*b"DFLT"),
            _ => Tag::new(b),
        }
    };
    let mut script_tag = Tag::new(*b"latn");
    if !all_ascii && !rs.in_scalars.is_empty() {
        let mut runs = vec![ScriptRun::default(); rs.in_scalars.len().max(1)];
        if let Ok(n) = itemize_scripts_into(rs.in_scalars, &mut runs) {
            let is_neutral = |t: Tag| {
                let b = t.bytes().map(|c| c.to_ascii_lowercase());
                b == *b"zyyy" || b == *b"zinh" || b == *b"zzzz"
            };
            if let Some(run) = runs[..n as usize].iter().find(|r| {
                r.script.0 != 0 && !is_neutral(r.script)
            }) {
                script_tag = to_ot_script(run.script);
            } else if n > 0 && runs[0].script.0 != 0 {
                script_tag = to_ot_script(runs[0].script);
            }
        }
    }
    let language = if lang_tag != 0 {
        Tag(lang_tag)
    } else {
        Tag::new(*b"dflt")
    };
    let flags = if produce_concat {
        NativeBufferFlags::PRODUCE_UNSAFE_TO_CONCAT
    } else {
        NativeBufferFlags::default()
    };

    let norm_plan = default_plan().ok();
    let finish_shape = |shaper: &NativeShaper,
                        in_scalars: &[UnicodeScalar],
                        native_scratch: &mut progpu::text::native_pipeline::NativeShapeScratch,
                        glyphs: &mut Vec<progpu_native_text_shaping_glyph>|
     -> Option<usize> {
        let req = shaper.requirements(in_scalars).ok()?;
        native_scratch.ensure(req).ok()?;
        let out_glyphs = shaper.shape_into(in_scalars, native_scratch).ok()?;
        let count = out_glyphs.len();
        glyphs.clear();
        glyphs.reserve(count);
        for g in out_glyphs {
            glyphs.push(progpu_native_text_shaping_glyph {
                glyph_id: g.glyph_id,
                cluster: g.cluster,
                advance_x: g.advance_x,
                advance_y: g.advance_y.saturating_neg(),
                offset_x: g.offset_x,
                offset_y: g.offset_y.saturating_neg(),
                flags: g.flags,
                code_point: g.code_point,
            });
        }
        Some(count)
    };

    // Fast cached-plan path when no pre/post joining context scalars are attached.
    if rs.pre_scalars.is_empty() && rs.post_scalars.is_empty() {
        let mut plans = ctx.plans.borrow_mut();
        let found = plans.iter().position(|entry| {
            entry.key.script == script_tag.0
                && entry.key.language == language.0
                && entry.key.rtl == rtl
                && entry.key.produce_concat == produce_concat
                && entry.key.coords.as_slice() == coordinates
                && entry.key.features.len() == features.len()
                && entry
                    .key
                    .features
                    .iter()
                    .zip(features.iter())
                    .all(|(&(t, v, s, e), f)| t == f.tag && v == f.value && s == f.start && e == f.end)
        });
        let idx = if let Some(idx) = found {
            idx
        } else {
            let request = NativeShapeRequest {
                unicode_script: script_tag,
                language,
                direction: if rtl {
                    GposDirection::RightToLeft
                } else {
                    GposDirection::LeftToRight
                },
                features: rs.native_features,
                normalized_coordinates: coordinates,
                alternate_value: 0,
                zero_mark_advances: false,
                fallback_bounds: NativeFallbackBounds::Outline,
                cluster_level: NativeClusterLevel::MonotoneGraphemes,
                flags,
                normalization: norm_plan,
                pre_context: &[],
                post_context: &[],
            };
            let shaper = NativeShaper::new(ctx.sfnt.clone(), request).ok()?;
            let key = PlanCacheKey {
                script: script_tag.0,
                language: language.0,
                rtl,
                produce_concat,
                coords: coordinates.to_vec(),
                features: features
                    .iter()
                    .map(|f| (f.tag, f.value, f.start, f.end))
                    .collect(),
            };
            if plans.len() >= SHAPER_PLAN_CACHE_CAPACITY {
                plans.remove(0);
            }
            plans.push(CachedShaperPlan { key, shaper });
            plans.len() - 1
        };
        return finish_shape(&plans[idx].shaper, rs.in_scalars, rs.native_scratch, glyphs);
    }

    let request = NativeShapeRequest {
        unicode_script: script_tag,
        language,
        direction: if rtl {
            GposDirection::RightToLeft
        } else {
            GposDirection::LeftToRight
        },
        features: rs.native_features,
        normalized_coordinates: coordinates,
        alternate_value: 0,
        zero_mark_advances: false,
        fallback_bounds: NativeFallbackBounds::Outline,
        cluster_level: NativeClusterLevel::MonotoneGraphemes,
        flags,
        normalization: norm_plan,
        pre_context: rs.pre_scalars,
        post_context: rs.post_scalars,
    };
    let shaper = NativeShaper::new(ctx.sfnt.clone(), request).ok()?;
    finish_shape(&shaper, rs.in_scalars, rs.native_scratch, glyphs)
}

fn create_native_context(bytes: &[u8], face_index: u32) -> Option<progpu::font::SfntFace> {
    if bytes.is_empty() {
        return None;
    }
    let owned: Arc<[u8]> = Arc::from(bytes);
    progpu::font::SfntFace::new(owned, face_index).ok()
}

const ASCII_FIRST: usize = 0x20;
const ASCII_LAST: usize = 0x7E;
const ASCII_COUNT: usize = ASCII_LAST - ASCII_FIRST + 1; // 95 printable ASCII characters
const PAIR_UNPROBED: i32 = i32::MIN;
const PAIR_COMPLEX: i32 = i32::MAX;

#[derive(Clone, Copy, Default)]
struct PlainAsciiGlyph {
    glyph_id: u16,
    advance_x: i32,
    offset_x: i32,
    offset_y: i32,
    /// True once `probe_native_ascii` has populated this character's exact metrics.
    probed: bool,
    /// True when this character cannot safely use the plain-ASCII fast path (e.g. participates
    /// in a default GSUB substitution/ligature, non-PairPos GPOS lookup, or produces != 1 glyph).
    complex: bool,
}

/// Verified plain printable-ASCII (`0x20..=0x7E`) fast-path shaping cache for one
/// `(ProGpuShaperTypeface, language_tag)`.
///
/// Single-character metrics and adjacent-pair kerning deltas are populated directly from the
/// face's own native OpenType shaper (`progpu_native_text_context_shape`), and any character
/// touched by a default `GSUB` or non-trivial `GPOS` lookup is marked `complex` so affected runs
/// fall back to the full native shaper. Runs accepted by this table are guaranteed bit-for-bit
/// identical to native shaping.
struct PlainAsciiTable {
    language_tag: u32,
    eligible: bool,
    singles: [PlainAsciiGlyph; ASCII_COUNT],
    /// `pair_kern[a * ASCII_COUNT + b]`:
    /// - `PAIR_UNPROBED` (`i32::MIN`): not yet probed
    /// - `PAIR_COMPLEX` (`i32::MAX`): pair modifies glyph IDs, offsets, or second advance -> fallback
    /// - otherwise: exact horizontal kerning delta (`i32` font units) added to glyph `a`'s advance
    pair_kern: Box<[i32]>,
}

fn read_u16_be(data: &[u8], off: usize) -> Option<u16> {
    let b = data.get(off..off + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn read_u32_be(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn mark_ot_coverage(table: &[u8], cov_off: usize, ascii_glyphs: &[u16; ASCII_COUNT], complex: &mut [bool; ASCII_COUNT]) -> bool {
    let Some(format) = read_u16_be(table, cov_off) else { return false };
    match format {
        1 => {
            let Some(count) = read_u16_be(table, cov_off + 2) else { return false };
            let start = cov_off + 4;
            let count = count as usize;
            if table.len() < start.saturating_add(count.saturating_mul(2)) {
                return false;
            }
            for i in 0..count {
                let gid = u16::from_be_bytes([table[start + i * 2], table[start + i * 2 + 1]]);
                for (slot, &ag) in ascii_glyphs.iter().enumerate() {
                    if ag == gid {
                        complex[slot] = true;
                    }
                }
            }
            true
        }
        2 => {
            let Some(count) = read_u16_be(table, cov_off + 2) else { return false };
            let start = cov_off + 4;
            let count = count as usize;
            if table.len() < start.saturating_add(count.saturating_mul(6)) {
                return false;
            }
            for i in 0..count {
                let rec = start + i * 6;
                let lo = u16::from_be_bytes([table[rec], table[rec + 1]]);
                let hi = u16::from_be_bytes([table[rec + 2], table[rec + 3]]);
                for (slot, &ag) in ascii_glyphs.iter().enumerate() {
                    if ag >= lo && ag <= hi {
                        complex[slot] = true;
                    }
                }
            }
            true
        }
        _ => false,
    }
}

fn collect_active_ot_lookups(table: &[u8], default_tags: &[[u8; 4]], lookup_count: usize) -> Option<Vec<bool>> {
    let script_list_off = read_u16_be(table, 4)? as usize;
    let feature_list_off = read_u16_be(table, 6)? as usize;
    let feature_count = read_u16_be(table, feature_list_off)? as usize;
    let mut active_features = vec![false; feature_count];

    // Include every `requiredFeatureIndex` referenced by any Script / LangSys in the table.
    let script_count = read_u16_be(table, script_list_off)? as usize;
    for s in 0..script_count {
        let s_rec = script_list_off + 2 + s * 6;
        let s_off = script_list_off + read_u16_be(table, s_rec + 4)? as usize;
        let default_lang_off = read_u16_be(table, s_off)? as usize;
        if default_lang_off != 0 {
            let req = read_u16_be(table, s_off + default_lang_off + 2)?;
            if req != 0xFFFF && (req as usize) < feature_count {
                active_features[req as usize] = true;
            }
        }
        let lang_count = read_u16_be(table, s_off + 2)? as usize;
        for l in 0..lang_count {
            let l_rec = s_off + 4 + l * 6;
            let l_off = s_off + read_u16_be(table, l_rec + 4)? as usize;
            let req = read_u16_be(table, l_off + 2)?;
            if req != 0xFFFF && (req as usize) < feature_count {
                active_features[req as usize] = true;
            }
        }
    }

    // Include every feature whose tag is in the default LTR OpenType feature set.
    let mut active_lookups = vec![false; lookup_count];
    for (f, &is_active) in active_features.iter().enumerate() {
        let f_rec = feature_list_off + 2 + f * 6;
        let tag = table.get(f_rec..f_rec + 4)?;
        let is_default = is_active || default_tags.iter().any(|t| t == tag);
        if !is_default {
            continue;
        }
        let f_off = feature_list_off + read_u16_be(table, f_rec + 4)? as usize;
        let f_lookup_count = read_u16_be(table, f_off + 2)? as usize;
        for i in 0..f_lookup_count {
            let idx = read_u16_be(table, f_off + 4 + i * 2)? as usize;
            if idx < lookup_count {
                active_lookups[idx] = true;
            }
        }
    }
    Some(active_lookups)
}

fn mark_ot_context_subtable(
    table: &[u8],
    st_off: usize,
    chained: bool,
    ascii_glyphs: &[u16; ASCII_COUNT],
    complex: &mut [bool; ASCII_COUNT],
) -> bool {
    let Some(format) = read_u16_be(table, st_off) else { return false };
    match format {
        1 | 2 => {
            let Some(cov) = read_u16_be(table, st_off + 2) else { return false };
            mark_ot_coverage(table, st_off + cov as usize, ascii_glyphs, complex)
        }
        3 => {
            if !chained {
                let Some(glyph_count) = read_u16_be(table, st_off + 2) else { return false };
                if glyph_count == 0 {
                    return true;
                }
                let Some(cov0) = read_u16_be(table, st_off + 6) else { return false };
                mark_ot_coverage(table, st_off + cov0 as usize, ascii_glyphs, complex)
            } else {
                let Some(backtrack_count) = read_u16_be(table, st_off + 2) else { return false };
                let input_count_off = st_off + 4 + (backtrack_count as usize) * 2;
                let Some(input_count) = read_u16_be(table, input_count_off) else { return false };
                if input_count == 0 {
                    return true;
                }
                let Some(cov0) = read_u16_be(table, input_count_off + 2) else { return false };
                mark_ot_coverage(table, st_off + cov0 as usize, ascii_glyphs, complex)
            }
        }
        _ => false,
    }
}

fn scan_gsub_complexity(gsub: &[u8], ascii_glyphs: &[u16; ASCII_COUNT], complex: &mut [bool; ASCII_COUNT]) -> bool {
    const DEFAULT_GSUB: [[u8; 4]; 11] = [
        *b"ccmp", *b"locl", *b"rlig", *b"calt", *b"clig", *b"liga", *b"rclt", *b"rvrn", *b"ltra", *b"ltrm", *b"rand",
    ];
    let Some(major) = read_u16_be(gsub, 0) else { return false };
    if major != 1 {
        return false;
    }
    let Some(lookup_list_off) = read_u16_be(gsub, 8).map(|v| v as usize) else { return false };
    let Some(lookup_count) = read_u16_be(gsub, lookup_list_off).map(|v| v as usize) else { return false };
    let Some(active) = collect_active_ot_lookups(gsub, &DEFAULT_GSUB, lookup_count) else { return false };
    for (li, &is_active) in active.iter().enumerate() {
        if !is_active {
            continue;
        }
        let Some(rel) = read_u16_be(gsub, lookup_list_off + 2 + li * 2) else { return false };
        let l_off = lookup_list_off + rel as usize;
        let Some(l_type) = read_u16_be(gsub, l_off) else { return false };
        let Some(st_count) = read_u16_be(gsub, l_off + 4).map(|v| v as usize) else { return false };
        for s in 0..st_count {
            let Some(st_rel) = read_u16_be(gsub, l_off + 6 + s * 2) else { return false };
            let mut st_off = l_off + st_rel as usize;
            let mut eff_type = l_type;
            if eff_type == 7 {
                let Some(ext_fmt) = read_u16_be(gsub, st_off) else { return false };
                if ext_fmt != 1 {
                    return false;
                }
                let Some(ext_type) = read_u16_be(gsub, st_off + 2) else { return false };
                let Some(ext_off) = read_u32_be(gsub, st_off + 4) else { return false };
                eff_type = ext_type;
                st_off = st_off.saturating_add(ext_off as usize);
            }
            let ok = match eff_type {
                1 | 2 | 3 | 4 | 8 => {
                    let Some(cov) = read_u16_be(gsub, st_off + 2) else { return false };
                    mark_ot_coverage(gsub, st_off + cov as usize, ascii_glyphs, complex)
                }
                5 => mark_ot_context_subtable(gsub, st_off, false, ascii_glyphs, complex),
                6 => mark_ot_context_subtable(gsub, st_off, true, ascii_glyphs, complex),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
    }
    true
}

fn scan_gpos_complexity(gpos: &[u8], ascii_glyphs: &[u16; ASCII_COUNT], complex: &mut [bool; ASCII_COUNT]) -> bool {
    const DEFAULT_GPOS: [[u8; 4]; 12] = [
        *b"kern", *b"dist", *b"abvm", *b"blwm", *b"mark", *b"mkmk", *b"curs", *b"chws", *b"vchw", *b"opbd", *b"lfbd", *b"rtbd",
    ];
    let Some(major) = read_u16_be(gpos, 0) else { return false };
    if major != 1 {
        return false;
    }
    let Some(lookup_list_off) = read_u16_be(gpos, 8).map(|v| v as usize) else { return false };
    let Some(lookup_count) = read_u16_be(gpos, lookup_list_off).map(|v| v as usize) else { return false };
    let Some(active) = collect_active_ot_lookups(gpos, &DEFAULT_GPOS, lookup_count) else { return false };
    for (li, &is_active) in active.iter().enumerate() {
        if !is_active {
            continue;
        }
        let Some(rel) = read_u16_be(gpos, lookup_list_off + 2 + li * 2) else { return false };
        let l_off = lookup_list_off + rel as usize;
        let Some(l_type) = read_u16_be(gpos, l_off) else { return false };
        let Some(st_count) = read_u16_be(gpos, l_off + 4).map(|v| v as usize) else { return false };
        for s in 0..st_count {
            let Some(st_rel) = read_u16_be(gpos, l_off + 6 + s * 2) else { return false };
            let mut st_off = l_off + st_rel as usize;
            let mut eff_type = l_type;
            if eff_type == 9 {
                let Some(ext_fmt) = read_u16_be(gpos, st_off) else { return false };
                if ext_fmt != 1 {
                    return false;
                }
                let Some(ext_type) = read_u16_be(gpos, st_off + 2) else { return false };
                let Some(ext_off) = read_u32_be(gpos, st_off + 4) else { return false };
                eff_type = ext_type;
                st_off = st_off.saturating_add(ext_off as usize);
            }
            let ok = match eff_type {
                // SinglePos is captured exactly by the per-character single-glyph probe.
                1 => true,
                // PairPos with ValueFormat2 == 0 is captured exactly by the lazy 2-char probe.
                // If ValueFormat2 != 0, GPOS advances by 2 glyphs instead of 1 -> mark complex.
                2 => {
                    let Some(vf2) = read_u16_be(gpos, st_off + 6) else { return false };
                    if vf2 != 0 {
                        let Some(cov) = read_u16_be(gpos, st_off + 2) else { return false };
                        mark_ot_coverage(gpos, st_off + cov as usize, ascii_glyphs, complex)
                    } else {
                        true
                    }
                }
                3..=6 => {
                    let Some(cov) = read_u16_be(gpos, st_off + 2) else { return false };
                    mark_ot_coverage(gpos, st_off + cov as usize, ascii_glyphs, complex)
                }
                7 => mark_ot_context_subtable(gpos, st_off, false, ascii_glyphs, complex),
                8 => mark_ot_context_subtable(gpos, st_off, true, ascii_glyphs, complex),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
    }
    true
}

fn probe_native_ascii(
    context: &ShaperContext,
    coordinates: &[i16],
    lang_tag: u32,
    code_points: &[u32],
    glyphs: &mut Vec<progpu_native_text_shaping_glyph>,
    rs: &mut RustShapeScratch<'_>,
) -> Option<usize> {
    let mut scalars = [progpu_native_text_scalar {
        code_point: 0,
        input_index: 0,
        input_length: 1,
        canonical_combining_class: 0,
        reserved: 0,
        script: 0,
    }; 2];
    debug_assert!(code_points.len() <= 2);
    for (i, &cp) in code_points.iter().enumerate() {
        scalars[i].code_point = cp;
        scalars[i].input_index = i as u32;
    }
    shape_with_rust(
        context,
        &scalars[..code_points.len()],
        &[],
        &[],
        &[],
        coordinates,
        lang_tag,
        false,
        false,
        glyphs,
        rs,
    )
}

struct AsciiShapeRun<'a> {
    slice: &'a [u16],
    text: &'a ReadOnlyMemory<u16>,
    glyph_typeface: &'a Rc<GlyphTypeface>,
    font_rendering_em_size: f64,
    text_scale: f64,
    letter_spacing: f64,
    bidi_level: i8,
}

impl PlainAsciiTable {
    fn build(
        face: Option<&FontFace>,
        glyph_typeface: &GlyphTypeface,
        lang_tag: u32,
    ) -> Self {
        let mut table = Self {
            language_tag: lang_tag,
            eligible: false,
            singles: [PlainAsciiGlyph::default(); ASCII_COUNT],
            pair_kern: Vec::new().into_boxed_slice(),
        };
        let Some(face) = face else {
            return table;
        };
        // AAT morphing tables can rewrite arbitrary sequences; always delegate to native shaper.
        if face.table(u32::from_be_bytes(*b"morx")).is_some() || face.table(u32::from_be_bytes(*b"mort")).is_some() {
            return table;
        }
        // Populate ASCII glyph IDs from the font's cmap in O(1) per char instead of calling
        // `probe_native_ascii` 95 times eagerly at startup; individual char advances/offsets are
        // lazily verified on first encounter in `try_shape`.
        let cmap = glyph_typeface.character_to_glyph_map();
        let mut ascii_glyphs = [0u16; ASCII_COUNT];
        for (i, (glyph, single)) in ascii_glyphs.iter_mut().zip(table.singles.iter_mut()).enumerate() {
            let gid = cmap.get_glyph((ASCII_FIRST + i) as i32);
            *glyph = gid;
            single.glyph_id = gid;
        }
        let mut complex = [false; ASCII_COUNT];
        if let Some(gsub) = face.table(u32::from_be_bytes(*b"GSUB")) {
            if !scan_gsub_complexity(gsub, &ascii_glyphs, &mut complex) {
                return table;
            }
        }
        if let Some(gpos) = face.table(u32::from_be_bytes(*b"GPOS")) {
            if !scan_gpos_complexity(gpos, &ascii_glyphs, &mut complex) {
                return table;
            }
        }
        for (single, &is_complex) in table.singles.iter_mut().zip(complex.iter()) {
            if is_complex {
                single.complex = true;
            }
        }
        table.pair_kern = vec![PAIR_UNPROBED; ASCII_COUNT * ASCII_COUNT].into_boxed_slice();
        table.eligible = true;
        table
    }

    #[inline]
    fn try_shape(
        &mut self,
        context: &ShaperContext,
        coordinates: &[i16],
        run: &AsciiShapeRun<'_>,
        glyphs: &mut Vec<progpu_native_text_shaping_glyph>,
        rs: &mut RustShapeScratch<'_>,
    ) -> Option<Rc<ShapedBuffer>> {
        if !self.eligible {
            return None;
        }
        let slice = run.slice;
        // Quick scan: every code unit must be printable ASCII and non-complex; lazily probe any
        // unprobed single character on first encounter.
        for &unit in slice {
            let idx = (unit as usize).wrapping_sub(ASCII_FIRST);
            if idx >= ASCII_COUNT {
                return None;
            }
            let entry = &mut self.singles[idx];
            if entry.complex {
                return None;
            }
            if !entry.probed {
                let cp = (ASCII_FIRST + idx) as u32;
                match probe_native_ascii(context, coordinates, self.language_tag, &[cp], glyphs, rs) {
                    Some(1) => {
                        let g = glyphs[0];
                        entry.glyph_id = g.glyph_id as u16;
                        entry.advance_x = g.advance_x;
                        entry.offset_x = g.offset_x;
                        entry.offset_y = g.offset_y;
                        entry.probed = true;
                    }
                    _ => {
                        entry.complex = true;
                        entry.probed = true;
                        return None;
                    }
                }
            }
        }
        // Verify / lazily probe every adjacent pair for exact kerning before allocating output.
        for pair in slice.windows(2) {
            let a = (pair[0] as usize) - ASCII_FIRST;
            let b = (pair[1] as usize) - ASCII_FIRST;
            let slot = a * ASCII_COUNT + b;
            let mut kern = self.pair_kern[slot];
            if kern == PAIR_UNPROBED {
                let sa = self.singles[a];
                let sb = self.singles[b];
                kern = match probe_native_ascii(
                    context,
                    coordinates,
                    self.language_tag,
                    &[(ASCII_FIRST + a) as u32, (ASCII_FIRST + b) as u32],
                    glyphs,
                    rs,
                ) {
                    Some(2)
                        if glyphs[0].glyph_id as u16 == sa.glyph_id
                            && glyphs[1].glyph_id as u16 == sb.glyph_id
                            && glyphs[0].cluster == 0
                            && glyphs[1].cluster == 1
                            && glyphs[0].offset_x == sa.offset_x
                            && glyphs[0].offset_y == sa.offset_y
                            && glyphs[1].offset_x == sb.offset_x
                            && glyphs[1].offset_y == sb.offset_y
                            && glyphs[1].advance_x == sb.advance_x =>
                    {
                        let delta = glyphs[0].advance_x - sa.advance_x;
                        if delta == PAIR_UNPROBED || delta == PAIR_COMPLEX {
                            PAIR_COMPLEX
                        } else {
                            delta
                        }
                    }
                    _ => PAIR_COMPLEX,
                };
                self.pair_kern[slot] = kern;
            }
            if kern == PAIR_COMPLEX {
                return None;
            }
        }

        let count = slice.len();
        let shaped_buffer = ShapedBuffer::new(
            run.text.clone(),
            count,
            run.glyph_typeface.clone(),
            run.font_rendering_em_size,
            run.bidi_level,
        );
        for i in 0..count {
            let a = (slice[i] as usize) - ASCII_FIRST;
            let s = self.singles[a];
            let kern = if i + 1 < count {
                let b = (slice[i + 1] as usize) - ASCII_FIRST;
                self.pair_kern[a * ASCII_COUNT + b]
            } else {
                0
            };
            let advance = f64::from(s.advance_x + kern) * run.text_scale + run.letter_spacing;
            let offset = Vector::new(f64::from(s.offset_x) * run.text_scale, f64::from(s.offset_y) * run.text_scale);
            shaped_buffer.set(i, GlyphInfo::with_offset(s.glyph_id, i as i32, advance, offset));
        }
        Some(shaped_buffer)
    }
}

/// The shaping context of the engine for one glyph typeface: its font, parsed once, and the
/// shaping plans made on it.
pub struct ProGpuShaperTypeface {
    id: u64,
    context: RefCell<Option<Rc<ShaperContext>>>,
    face: Option<Arc<FontFace>>,
    plain_ascii: RefCell<Option<PlainAsciiTable>>,
    coordinates: Arc<[i16]>,
    units_per_em: f64,
}

impl ProGpuShaperTypeface {
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn face(&self) -> Option<&Arc<FontFace>> {
        self.face.as_ref()
    }

    pub(crate) fn coordinates(&self) -> &[i16] {
        &self.coordinates
    }

    pub(crate) fn units_per_em(&self) -> f64 {
        self.units_per_em
    }

    fn new(glyph_typeface: &GlyphTypeface) -> Self {
        let platform_typeface = glyph_typeface.platform_typeface();
        let units_per_em = f64::from(glyph_typeface.metrics().design_em_height);
        let mut coordinates: Arc<[i16]> = Arc::from(Vec::new());
        let mut saved_face: Option<Arc<FontFace>> = None;
        let shared = match ProGpuTypeface::try_get(&**platform_typeface) {
            Some(typeface) => {
                coordinates = typeface.coordinates().clone();
                let face = typeface.face();
                saved_face = Some(face.clone());
                let face_id = face.id();
                let cached = SHAPER_CONTEXTS.with(|cache| cache.borrow().get(&face_id).and_then(Weak::upgrade));
                if let Some(ctx) = cached {
                    Some(ctx)
                } else {
                    let ctx = Rc::new(ShaperContext {
                        face_id: Some(face_id),
                        sfnt: face.sfnt().clone(),
                        plans: RefCell::new(Vec::new()),
                    });
                    SHAPER_CONTEXTS.with(|cache| {
                        cache.borrow_mut().insert(face_id, Rc::downgrade(&ctx));
                    });
                    Some(ctx)
                }
            }
            None => {
                // A typeface of another font manager: the shaper reads the bytes of its font.
                let mut bytes = Vec::new();
                if let Some(mut stream) = platform_typeface.try_get_stream() {
                    if stream.read_to_end(&mut bytes).is_err() {
                        bytes.clear();
                    }
                }
                create_native_context(&bytes, 0).map(|sfnt| {
                    Rc::new(ShaperContext {
                        face_id: None,
                        sfnt,
                        plans: RefCell::new(Vec::new()),
                    })
                })
            }
        };
        if shared.is_none() {
            notes::failure("the text shaper of ProGPU cannot read the font of a typeface: its text is shaped to nothing");
        }
        ProGpuShaperTypeface {
            id: NEXT_SHAPER_TYPEFACE_ID.fetch_add(1, Ordering::Relaxed),
            context: RefCell::new(shared),
            face: saved_face,
            plain_ascii: RefCell::new(None),
            coordinates,
            units_per_em,
        }
    }
}

impl ITextShaperTypeface for ProGpuShaperTypeface {
    fn dispose(&self) {
        self.context.borrow_mut().take();
        self.plain_ascii.borrow_mut().take();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Drop for ProGpuShaperTypeface {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// The scalar at `index` of UTF-16 `text` and its length in code units; an unpaired surrogate
/// reads as the replacement character.
fn scalar_at(text: &[u16], index: usize) -> (u32, usize) {
    let unit = u32::from(text[index]);
    if (0xD800..0xDC00).contains(&unit) {
        if let Some(&low) = text.get(index + 1) {
            let low = u32::from(low);
            if (0xDC00..0xE000).contains(&low) {
                return (0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00), 2);
            }
        }
        return (REPLACEMENT_CHARACTER, 1);
    }
    if (0xDC00..0xE000).contains(&unit) {
        return (REPLACEMENT_CHARACTER, 1);
    }
    (unit, 1)
}

fn scalar(code_point: u32, input_index: usize, input_length: usize) -> progpu_native_text_scalar {
    progpu_native_text_scalar {
        code_point,
        input_index: input_index as u32,
        input_length: input_length as u16,
        canonical_combining_class: 0,
        reserved: 0,
        script: 0,
    }
}

/// The scalars of `text[start..end]`, their input indices counted from `origin`.
fn push_scalars(scalars: &mut Vec<progpu_native_text_scalar>, text: &[u16], start: usize, end: usize, origin: usize) {
    let mut index = start;
    while index < end {
        let (code_point, length) = scalar_at(&text[..end], index);
        scalars.push(scalar(code_point, index - origin, length));
        index += length;
    }
}

/// Replaces a trailing line break by a zero width space so that it shapes to nothing; a `\r\n`
/// pair becomes one scalar, one cluster.
fn merge_break_pair(scalars: &mut Vec<progpu_native_text_scalar>) {
    let Some(last) = scalars.last().copied() else {
        return;
    };
    if !Codepoint::new(last.code_point).is_break_char() {
        return;
    }
    let length = scalars.len();
    if length > 1 && scalars[length - 2].code_point == '\r' as u32 && last.code_point == '\n' as u32 {
        scalars.pop();
        let first = &mut scalars[length - 2];
        first.code_point = ZERO_WIDTH_SPACE;
        first.input_length += last.input_length;
    } else {
        scalars[length - 1].code_point = ZERO_WIDTH_SPACE;
    }
}

/// The OpenType language tag of a culture: its primary language, resolved by `ProGPU.Rust`.
fn language_tag(culture: &Locale) -> u32 {
    if *culture == Locale::UNKNOWN {
        return 0;
    }
    progpu::text::native_pipeline::resolve_native_language_tag(culture.id.language.as_str()).0
}

fn features(options: &TextShaperOptions) -> Vec<progpu_native_text_feature> {
    let Some(font_features) = options.font_features() else {
        return Vec::new();
    };
    font_features
        .iter()
        .map(|feature| progpu_native_text_feature {
            tag: OpenTypeTag::parse(&feature.tag).value(),
            value: feature.value as u32,
            start: feature.start as u32,
            end: feature.end as u32,
        })
        .collect()
}

/// The engine's glyph flags unsafe-to-break (0x01) and unsafe-to-concat (0x02), HarfBuzz's values,
/// as the framework's concatenation flags of a glyph.
fn concat_flags(flags: u32) -> u8 {
    const UNSAFE_TO_BREAK: u32 = 0x01;
    const UNSAFE_TO_CONCAT: u32 = 0x02;
    let mut byte = 0;
    if flags & UNSAFE_TO_BREAK != 0 {
        byte |= ShapedBuffer::UNSAFE_TO_BREAK;
    }
    if flags & UNSAFE_TO_CONCAT != 0 {
        byte |= ShapedBuffer::UNSAFE_TO_CONCAT;
    }
    byte
}

/// A text shaper on the OpenType shaper of the engine.
#[derive(Default)]
pub struct ProGpuTextShaper;

impl ProGpuTextShaper {
    /// Creates the text shaper.
    pub fn new() -> Self {
        Self
    }
}

/// Simple `cmap` + `hmtx` shaping fallback used only if the pure-Rust OpenType shaper fails on a
/// malformed font table, so visible text never silently disappears.
fn shape_fallback_cmap(
    text: &ReadOnlyMemory<u16>,
    containing_text: &[u16],
    start: usize,
    end: usize,
    options: &TextShaperOptions,
    units_per_em: f64,
) -> Rc<ShapedBuffer> {
    let glyph_typeface = options.glyph_typeface();
    let font_rendering_em_size = options.font_rendering_em_size();
    let bidi_level = options.bidi_level();
    if units_per_em <= 0.0 || start >= end {
        return ShapedBuffer::new(text.clone(), 0, glyph_typeface.clone(), font_rendering_em_size, bidi_level);
    }
    let text_scale = font_rendering_em_size / units_per_em;
    let cmap = glyph_typeface.character_to_glyph_map();
    let mut out = Vec::with_capacity(end - start);
    let mut index = start;
    while index < end {
        let (code_point, len) = scalar_at(&containing_text[..end], index);
        let cluster = (index - start) as i32;
        if code_point == '\t' as u32 {
            let space_glyph = cmap.get_glyph(' ' as i32);
            let advance = if options.incremental_tab_width() > 0.0 {
                options.incremental_tab_width()
            } else {
                let space_adv = glyph_typeface.try_get_horizontal_glyph_advance(space_glyph).unwrap_or(0);
                4.0 * f64::from(space_adv) * text_scale
            };
            out.push(GlyphInfo::with_offset(space_glyph, cluster, advance, Vector::ZERO));
        } else if Codepoint::new(code_point).is_break_char() {
            if code_point == '\r' as u32 && index + len < end && containing_text[index + len] == '\n' as u16 {
                index += len + 1;
                out.push(GlyphInfo::with_offset(0, cluster, 0.0, Vector::ZERO));
                continue;
            }
            out.push(GlyphInfo::with_offset(0, cluster, 0.0, Vector::ZERO));
        } else {
            let glyph_index = cmap.get_glyph(code_point as i32);
            let raw_adv = glyph_typeface.try_get_horizontal_glyph_advance(glyph_index).unwrap_or(0);
            let advance = f64::from(raw_adv) * text_scale + options.letter_spacing();
            out.push(GlyphInfo::with_offset(glyph_index, cluster, advance, Vector::ZERO));
        }
        index += len;
    }
    if (bidi_level & 1) != 0 {
        out.reverse();
    }
    let shaped_buffer = ShapedBuffer::new(text.clone(), out.len(), glyph_typeface.clone(), font_rendering_em_size, bidi_level);
    for (i, info) in out.into_iter().enumerate() {
        shaped_buffer.set(i, info);
    }
    shaped_buffer
}

impl ITextShaperImpl for ProGpuTextShaper {
    fn shape_text(&self, text: &ReadOnlyMemory<u16>, options: &TextShaperOptions) -> Rc<ShapedBuffer> {
        let glyph_typeface = options.glyph_typeface();
        let font_rendering_em_size = options.font_rendering_em_size();
        let bidi_level = options.bidi_level();
        let empty = || ShapedBuffer::new(text.clone(), 0, glyph_typeface.clone(), font_rendering_em_size, bidi_level);

        if text.is_empty() {
            return empty();
        }

        // The shaper needs the surrounding characters to shape joining scripts.
        let (containing_text, start): (&[u16], usize) = match text.owner() {
            Some(owner) => (owner, text.offset_in_owner()),
            None => (text.span(), 0),
        };
        let end = start + text.len();

        let text_shaper_typeface = glyph_typeface.text_shaper_typeface();
        let typeface = text_shaper_typeface
            .as_any()
            .downcast_ref::<ProGpuShaperTypeface>()
            .unwrap_or_else(|| panic!("The provided GlyphTypeface is not supported by this text shaper."));
        if typeface.units_per_em <= 0.0 {
            return empty();
        }
        let context_guard = typeface.context.borrow();
        let Some(context_rc) = context_guard.as_ref() else {
            return shape_fallback_cmap(text, containing_text, start, end, options, typeface.units_per_em);
        };
        let context: &ShaperContext = context_rc;

        let current_culture;
        let culture = match options.culture() {
            Some(culture) => culture,
            None => {
                current_culture = current_locale();
                &current_culture
            }
        };
        let features = features(options);

        BUFFERS.with(|buffers| {
            let mut buffers = buffers.borrow_mut();
            let Buffers {
                input,
                before,
                after,
                glyphs,
                last_lang,
                last_lang_tag,
                shape_cache,
                in_scalars,
                pre_scalars,
                post_scalars,
                native_features,
                native_scratch,
            } = &mut *buffers;
            let mut rs = RustShapeScratch {
                in_scalars,
                pre_scalars,
                post_scalars,
                native_features,
                native_scratch,
            };

            let lang_tag = if *culture == Locale::UNKNOWN {
                0
            } else {
                let lang = culture.id.language.as_str();
                if last_lang.as_str() == lang {
                    *last_lang_tag
                } else {
                    let tag = language_tag(culture);
                    last_lang.clear();
                    last_lang.push_str(lang);
                    *last_lang_tag = tag;
                    tag
                }
            };

            let slice = &containing_text[start..end];
            let full_text = start == 0 && end == containing_text.len();
            let isolated_ascii = !full_text
                && (start == 0 || containing_text[start - 1] == 0x20)
                && (end == containing_text.len() || containing_text[end] == 0x20)
                && slice.iter().all(|&u| (0x20..0x7F).contains(&u));
            if (full_text || isolated_ascii)
                && (bidi_level & 1) == 0
                && features.is_empty()
                && !options.produce_concat_flags()
                && typeface.face.is_some()
            {
                let mut plain_slot = typeface.plain_ascii.borrow_mut();
                let needs_build = match plain_slot.as_ref() {
                    Some(t) => t.language_tag != lang_tag,
                    None => true,
                };
                if needs_build {
                    *plain_slot = Some(PlainAsciiTable::build(
                        typeface.face.as_deref(),
                        glyph_typeface,
                        lang_tag,
                    ));
                }
                if let Some(table) = plain_slot.as_mut() {
                    let run = AsciiShapeRun {
                        slice,
                        text,
                        glyph_typeface,
                        font_rendering_em_size,
                        text_scale: font_rendering_em_size / typeface.units_per_em,
                        letter_spacing: options.letter_spacing(),
                        bidi_level,
                    };
                    if let Some(fast) = table.try_shape(context, &typeface.coordinates, &run, glyphs, &mut rs) {
                        return fast;
                    }
                }
            }

            let cacheable = (full_text || isolated_ascii)
                && features.is_empty()
                && !options.produce_concat_flags()
                && slice.len() <= SHAPE_CACHE_MAX_LEN
                && !slice.contains(&('\t' as u16));
            let font_size_bits = font_rendering_em_size.to_bits();
            let letter_spacing_bits = options.letter_spacing().to_bits();
            let cache_slot = if cacheable {
                let hash = shape_cache_hash(typeface.id, font_size_bits, letter_spacing_bits, bidi_level, lang_tag, slice);
                if shape_cache.is_empty() {
                    shape_cache.resize_with(SHAPE_CACHE_MASK + 1, ShapeCacheEntry::default);
                }
                let slot = (hash as usize) & SHAPE_CACHE_MASK;
                let entry = &shape_cache[slot];
                if entry.hash == hash
                    && entry.typeface_id == typeface.id
                    && entry.font_size_bits == font_size_bits
                    && entry.letter_spacing_bits == letter_spacing_bits
                    && entry.bidi_level == bidi_level
                    && entry.language_tag == lang_tag
                    && entry.text.as_slice() == slice
                {
                    let shaped_buffer = ShapedBuffer::new(text.clone(), entry.glyphs.len(), glyph_typeface.clone(), font_rendering_em_size, bidi_level);
                    for (index, &info) in entry.glyphs.iter().enumerate() {
                        shaped_buffer.set(index, info);
                    }
                    return shaped_buffer;
                }
                Some((slot, hash))
            } else {
                None
            };

            let morx_shaped = typeface
                .face
                .as_deref()
                .filter(|face| face.table(u32::from_be_bytes(*b"GSUB")).is_none())
                .and_then(|face| face.table(u32::from_be_bytes(*b"morx")))
                .and_then(|morx| {
                    crate::aat_morx::shape_morx_run(morx, text, containing_text, start, end, options, typeface.units_per_em)
                });
            if let Some(shaped_buffer) = morx_shaped {
                if !options.produce_concat_flags() {
                    if let Some((slot, hash)) = cache_slot {
                        let count = shaped_buffer.length();
                        let entry = &mut shape_cache[slot];
                        entry.hash = hash;
                        entry.typeface_id = typeface.id;
                        entry.font_size_bits = font_size_bits;
                        entry.letter_spacing_bits = letter_spacing_bits;
                        entry.bidi_level = bidi_level;
                        entry.language_tag = lang_tag;
                        entry.text.clear();
                        entry.text.extend_from_slice(slice);
                        entry.glyphs.clear();
                        entry.glyphs.reserve(count);
                        for index in 0..count {
                            entry.glyphs.push(shaped_buffer.get(index));
                        }
                    }
                }
                return shaped_buffer;
            }

            input.clear();
            push_scalars(input, containing_text, start, end, start);
            merge_break_pair(input);

            // The characters before the text, from the nearest: a few are enough.
            before.clear();
            let mut context_start = start;
            for _ in 0..CONTEXT_SCALARS {
                if context_start == 0 {
                    break;
                }
                context_start -= 1;
                if context_start > 0 && (0xDC00..0xE000).contains(&containing_text[context_start]) && (0xD800..0xDC00).contains(&containing_text[context_start - 1]) {
                    context_start -= 1;
                }
            }
            push_scalars(before, containing_text, context_start, start, context_start);

            after.clear();
            let mut context_end = end;
            for _ in 0..CONTEXT_SCALARS {
                if context_end >= containing_text.len() {
                    break;
                }
                context_end += scalar_at(containing_text, context_end).1;
            }
            push_scalars(after, containing_text, end, context_end, end);

            let Some(count) = shape_with_rust(
                context,
                input,
                before,
                after,
                &features,
                &typeface.coordinates,
                lang_tag,
                (bidi_level & 1) != 0,
                options.produce_concat_flags(),
                glyphs,
                &mut rs,
            ) else {
                notes::failure("the pure-Rust ProGPU text shaper failed on a text");
                return shape_fallback_cmap(text, containing_text, start, end, options, typeface.units_per_em);
            };
            let text_scale = font_rendering_em_size / typeface.units_per_em;
            let shaped_buffer = ShapedBuffer::new(text.clone(), count, glyph_typeface.clone(), font_rendering_em_size, bidi_level);

            for (index, glyph) in glyphs[..count].iter().enumerate() {
                let mut glyph_index = glyph.glyph_id as u16;
                // The cluster is the input index of its first character: an offset in `text`.
                let glyph_cluster = glyph.cluster;
                let mut glyph_advance = f64::from(glyph.advance_x) * text_scale + options.letter_spacing();
                // The shaper gives its offsets with Y down already.
                let glyph_offset = Vector::new(f64::from(glyph.offset_x) * text_scale, f64::from(glyph.offset_y) * text_scale);

                let original = start + glyph_cluster.max(0) as usize;
                if original < containing_text.len() && containing_text[original] == '\t' as u16 {
                    glyph_index = glyph_typeface.character_to_glyph_map().get_glyph(' ' as i32);

                    if options.incremental_tab_width() > 0.0 {
                        glyph_advance = options.incremental_tab_width();
                    } else {
                        let advance = glyph_typeface.try_get_horizontal_glyph_advance(glyph_index).unwrap_or(0);
                        glyph_advance = 4.0 * f64::from(advance) * text_scale;
                    }
                }

                shaped_buffer.set(index, GlyphInfo::with_offset(glyph_index, glyph_cluster, glyph_advance, glyph_offset));
            }

            if options.produce_concat_flags() {
                shaped_buffer.set_concat_flags(glyphs[..count].iter().map(|glyph| concat_flags(glyph.flags)).collect());
            } else if let Some((slot, hash)) = cache_slot {
                let entry = &mut shape_cache[slot];
                entry.hash = hash;
                entry.typeface_id = typeface.id;
                entry.font_size_bits = font_size_bits;
                entry.letter_spacing_bits = letter_spacing_bits;
                entry.bidi_level = bidi_level;
                entry.language_tag = lang_tag;
                entry.text.clear();
                entry.text.extend_from_slice(slice);
                entry.glyphs.clear();
                entry.glyphs.reserve(count);
                for index in 0..count {
                    entry.glyphs.push(shaped_buffer.get(index));
                }
            }

            shaped_buffer
        })
    }

    fn create_typeface(&self, glyph_typeface: &GlyphTypeface) -> Rc<dyn ITextShaperTypeface> {
        Rc::new(ProGpuShaperTypeface::new(glyph_typeface))
    }
}
