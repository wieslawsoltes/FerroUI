use crate::harf_buzz_typeface::HarfBuzzTypeface;
use crate::hb;
use ferroui_base::media::fonts::OpenTypeTag;
use ferroui_base::media::text_formatting::unicode::Codepoint;
use ferroui_base::media::text_formatting::{GlyphInfo, ShapedBuffer, TextShaperOptions};
use ferroui_base::media::{GlyphTypeface, ITextShaperTypeface};
use ferroui_base::platform::ITextShaperImpl;
use ferroui_base::utilities::{current_locale, Locale, ReadOnlyMemory};
use ferroui_base::Vector;
use std::cell::RefCell;
use std::rc::Rc;

const SHAPE_CACHE_MASK: usize = 2047;
const SHAPE_CACHE_MAX_LEN: usize = 128;

const ASCII_FIRST: usize = 0x20;
const ASCII_LAST: usize = 0x7E;
const ASCII_COUNT: usize = ASCII_LAST - ASCII_FIRST + 1;
const PAIR_UNPROBED: i32 = i32::MIN;
const PAIR_COMPLEX: i32 = i32::MAX;

#[derive(Default)]
struct ShapeCacheEntry {
    hash: u64,
    typeface_id: u64,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    language: LanguageKey,
    // Boxed slices made at their length when an entry is stored: no vector of the shaper grows.
    text: Box<[u16]>,
    glyphs: Box<[GlyphInfo]>,
}

struct ShaperState {
    buffer: hb::Buffer,
    shape_cache: Box<[ShapeCacheEntry]>,
}

impl Default for ShaperState {
    fn default() -> Self {
        Self {
            buffer: hb::Buffer::new(),
            shape_cache: Box::default(),
        }
    }
}

#[inline]
fn shape_cache_hash(
    typeface_id: u64,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    language: LanguageKey,
    text: &[u16],
) -> u64 {
    let mut h = typeface_id
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ font_size_bits.rotate_left(13)
        ^ letter_spacing_bits.rotate_left(29)
        ^ u64::from(bidi_level as u8);
    h = (h ^ language.hash()).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    for &unit in text {
        h = (h ^ u64::from(unit)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    }
    (h ^ (h >> 32)) | 1
}

#[derive(Clone, Copy, Default)]
struct PlainAsciiGlyph {
    glyph_id: u16,
    x_advance: i32,
    x_offset: i32,
    y_offset: i32,
    complex: bool,
}

/// Verified plain printable-ASCII (`0x20..=0x7E`) fast-path shaping cache for one
/// `(HarfBuzzTypeface, language)`.
///
/// Single-character metrics and adjacent-pair kerning deltas are probed directly through
/// HarfBuzz, and any character covered by a default OpenType `GSUB` or non-trivial `GPOS`
/// lookup (or fonts with AAT `morx`/`mort` or `trak` tables) falls back to full HarfBuzz.
pub(crate) struct PlainAsciiTable {
    key: LanguageKey,
    language: hb::Language,
    eligible: bool,
    scale_x: i32,
    singles: [PlainAsciiGlyph; ASCII_COUNT],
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

    let mut active_lookups = vec![false; lookup_count];
    for f in 0..feature_count {
        let f_rec = feature_list_off + 2 + f * 6;
        let tag = table.get(f_rec..f_rec + 4)?;
        let is_default = active_features[f] || default_tags.iter().any(|t| t == tag);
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
                1 => true,
                2 => {
                    let Some(vf2) = read_u16_be(gpos, st_off + 6) else { return false };
                    if vf2 != 0 {
                        let Some(cov) = read_u16_be(gpos, st_off + 2) else { return false };
                        mark_ot_coverage(gpos, st_off + cov as usize, ascii_glyphs, complex)
                    } else {
                        true
                    }
                }
                3 | 4 | 5 | 6 => {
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

impl PlainAsciiTable {
    fn build(typeface: &HarfBuzzTypeface, key: LanguageKey, buffer: &mut hb::Buffer) -> Self {
        let language = key.hb_language();
        let mut table = Self {
            key,
            language,
            eligible: false,
            scale_x: 0,
            singles: [PlainAsciiGlyph::default(); ASCII_COUNT],
            pair_kern: Vec::new().into_boxed_slice(),
        };
        // FerroLean: plain_ascii_rejects_kerx_and_trak — AAT morphing, tracking, or kerx always use full HarfBuzz.
        if typeface.try_get_table(*b"morx").is_some()
            || typeface.try_get_table(*b"mort").is_some()
            || typeface.try_get_table(*b"trak").is_some()
            || typeface.try_get_table(*b"kerx").is_some()
        {
            return table;
        }
        let mut ascii_glyphs = [0u16; ASCII_COUNT];
        let scale_x = typeface.with_font(|font| {
            font.set_ptem(0.0);
            for i in 0..ASCII_COUNT {
                let unit = [(ASCII_FIRST + i) as u16];
                buffer.reset();
                buffer.add_utf16(&unit, 0, 1);
                buffer.guess_segment_properties();
                buffer.set_direction(hb::Direction::LeftToRight);
                buffer.set_language(language);
                font.shape(buffer, &[]);
                if buffer.len() == 1 {
                    let info = buffer.glyph_infos()[0];
                    let pos = buffer.glyph_positions()[0];
                    let gid = info.codepoint as u16;
                    ascii_glyphs[i] = gid;
                    table.singles[i] = PlainAsciiGlyph {
                        glyph_id: gid,
                        x_advance: pos.x_advance,
                        x_offset: pos.x_offset,
                        y_offset: pos.y_offset,
                        complex: false,
                    };
                } else {
                    table.singles[i].complex = true;
                }
            }
            font.scale().0
        });
        if scale_x <= 0 {
            return table;
        }
        let mut complex = [false; ASCII_COUNT];
        if let Some(gsub) = typeface.try_get_table(*b"GSUB") {
            if !scan_gsub_complexity(gsub.span(), &ascii_glyphs, &mut complex) {
                return table;
            }
        }
        if let Some(gpos) = typeface.try_get_table(*b"GPOS") {
            if !scan_gpos_complexity(gpos.span(), &ascii_glyphs, &mut complex) {
                return table;
            }
        }
        for i in 0..ASCII_COUNT {
            if complex[i] {
                table.singles[i].complex = true;
            }
        }
        table.scale_x = scale_x;
        table.pair_kern = vec![PAIR_UNPROBED; ASCII_COUNT * ASCII_COUNT].into_boxed_slice();
        table.eligible = true;
        table
    }

    /// Writes the glyphs of `slice` into `glyphs`, which is empty. `false`, and nothing written,
    /// for a text HarfBuzz has to shape.
    #[inline]
    fn try_shape(
        &mut self,
        typeface: &HarfBuzzTypeface,
        slice: &[u16],
        font_rendering_em_size: f64,
        letter_spacing: f64,
        buffer: &mut hb::Buffer,
        glyphs: &mut Vec<GlyphInfo>,
    ) -> bool {
        if !self.eligible {
            return false;
        }
        for &unit in slice {
            let idx = (unit as usize).wrapping_sub(ASCII_FIRST);
            if idx >= ASCII_COUNT || self.singles[idx].complex {
                return false;
            }
        }
        for pair in slice.windows(2) {
            let a = (pair[0] as usize) - ASCII_FIRST;
            let b = (pair[1] as usize) - ASCII_FIRST;
            let slot = a * ASCII_COUNT + b;
            let mut kern = self.pair_kern[slot];
            if kern == PAIR_UNPROBED {
                let sa = self.singles[a];
                let sb = self.singles[b];
                let units = [pair[0], pair[1]];
                let language = self.language;
                kern = typeface.with_font(|font| {
                    font.set_ptem(0.0);
                    buffer.reset();
                    buffer.add_utf16(&units, 0, 2);
                    buffer.guess_segment_properties();
                    buffer.set_direction(hb::Direction::LeftToRight);
                    buffer.set_language(language);
                    font.shape(buffer, &[]);
                    if buffer.len() == 2 {
                        let infos = buffer.glyph_infos();
                        let pos = buffer.glyph_positions();
                        if infos[0].codepoint as u16 == sa.glyph_id
                            && infos[1].codepoint as u16 == sb.glyph_id
                            && infos[0].cluster == 0
                            && infos[1].cluster == 1
                            && pos[0].x_offset == sa.x_offset
                            && pos[0].y_offset == sa.y_offset
                            && pos[1].x_offset == sb.x_offset
                            && pos[1].y_offset == sb.y_offset
                            && pos[1].x_advance == sb.x_advance
                        {
                            let delta = pos[0].x_advance - sa.x_advance;
                            if delta == PAIR_UNPROBED || delta == PAIR_COMPLEX {
                                PAIR_COMPLEX
                            } else {
                                delta
                            }
                        } else {
                            PAIR_COMPLEX
                        }
                    } else {
                        PAIR_COMPLEX
                    }
                });
                self.pair_kern[slot] = kern;
            }
            if kern == PAIR_COMPLEX {
                return false;
            }
        }

        let text_scale = font_rendering_em_size / self.scale_x as f64;
        let count = slice.len();
        let glyph = |i: usize| {
            let a = (slice[i] as usize) - ASCII_FIRST;
            let s = self.singles[a];
            let kern = if i + 1 < count {
                let b = (slice[i + 1] as usize) - ASCII_FIRST;
                self.pair_kern[a * ASCII_COUNT + b]
            } else {
                0
            };
            let advance = whole_steps((s.x_advance + kern) as f64 * text_scale + letter_spacing);
            let offset = Vector::new(s.x_offset as f64 * text_scale, -(s.y_offset as f64) * text_scale);
            GlyphInfo::with_offset(s.glyph_id, i as i32, advance, offset)
        };
        glyphs.extend((0..count).map(glyph));
        true
    }
}

ferroui_base::ferro_thread_local! {
    /// The shaping buffer and direct-mapped cache, reused between calls.
    static STATE: RefCell<ShaperState> = RefCell::new(ShaperState::default());
}

const ZERO_WIDTH_NON_JOINER: u32 = 0x200C;

/// The advance of a glyph as a multiple of 2 to the power of -32 of a pixel. (Not from upstream;
/// docs/porting/desktop-performance.md, section 9.151.)
///
/// Sums of such numbers are exact, up to two million pixels: a text is as wide as its parts, wherever it is split
/// and in whichever order they are added up. Without that, two layouts of one text can differ in the last bit of a
/// width, and a line could not keep its width when the text before it changes.
///
/// Numbers of the size of `STEPS` lie that far from each other, so adding it rounds to such a multiple.
fn whole_steps(advance: f64) -> f64 {
    const STEPS: f64 = 1.5 * (1u32 << (f64::MANTISSA_DIGITS - 1 - 32)) as f64;
    advance + STEPS - STEPS
}

/// The language, script and region of a culture, packed into two numbers (the subtags' ASCII
/// bytes, a missing one as zeros; two `u64` rather than a `u128`, so the shaping cache keeps the
/// alignment of its other entries): what the shaping caches are kept by, compared and hashed in
/// place. The HarfBuzz language is made from it only where HarfBuzz shapes, on a miss of the
/// caches. The variants and extensions of a culture do not reach HarfBuzz; the unknown language
/// (`und`, the invariant culture) is `iv`, as the invariant culture's two-letter name.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct LanguageKey(u64, u64);

impl LanguageKey {
    /// The key of a culture.
    pub(crate) fn of(culture: &Locale) -> Self {
        let id = &culture.id;
        let language = if id.language.is_unknown() { *b"iv\0" } else { id.language.into_raw() };
        let mut bytes = [0u8; 16];
        bytes[..3].copy_from_slice(&language);
        if let Some(script) = id.script {
            bytes[3..7].copy_from_slice(&script.into_raw());
        }
        if let Some(region) = id.region {
            bytes[7..10].copy_from_slice(&region.into_raw());
        }
        let [low, high] = [&bytes[..8], &bytes[8..]].map(|half| u64::from_le_bytes(half.try_into().unwrap()));
        Self(low, high)
    }

    /// The key folded to a number for the hash of the shaping cache.
    fn hash(self) -> u64 {
        self.0 ^ self.1
    }

    /// The HarfBuzz language: the subtags joined with hyphens (`zh-Hant-TW`), so that `zh-Hant`
    /// selects another OpenType language system than `zh`. Out of line: only a miss of the
    /// caches asks for it.
    #[inline(never)]
    pub(crate) fn hb_language(self) -> hb::Language {
        // The subtags as numbers of their ASCII bytes (little endian, the first letter lowest): a
        // two-letter language or region ends in a zero byte, a missing script or region is 0.
        let language = self.0 & 0xFF_FFFF;
        let script = (self.0 >> 24) & 0xFFFF_FFFF;
        let region = (self.0 >> 56) | ((self.1 & 0xFFFF) << 8);
        // The language and a script after a hyphen fill at most 3 + 1 + 4 = 8 bytes, one number;
        // a region after a hyphen follows them (at most 12 bytes in all).
        let mut length = if language >> 16 == 0 { 2 } else { 3 };
        let mut head = language;
        if script != 0 {
            head |= (script << 8 | u64::from(b'-')) << (8 * length);
            length += 5;
        }
        let mut tag = [0u8; 12];
        tag[..8].copy_from_slice(&head.to_le_bytes());
        if region != 0 {
            let at = length.min(8);
            tag[at..at + 4].copy_from_slice(&((region << 8 | u64::from(b'-')) as u32).to_le_bytes());
            length = at + if region >> 16 == 0 { 3 } else { 4 };
        }
        hb::Language::from_bytes(&tag[..length.min(tag.len())])
    }
}

/// A text shaper backed by HarfBuzz.
#[derive(Default)]
pub struct HarfBuzzTextShaper;

impl HarfBuzzTextShaper {
    /// Creates the text shaper.
    pub fn new() -> Self {
        Self
    }

    /// Replaces a trailing line break by zero width non joiners so that it
    /// shapes to nothing; a `\r\n` pair becomes one cluster.
    fn merge_break_pair(buffer: &mut hb::Buffer) {
        let glyph_infos = buffer.glyph_infos_mut();
        let length = glyph_infos.len();

        if length == 0 {
            return;
        }

        let second = glyph_infos[length - 1];

        if !Codepoint::new(second.codepoint).is_break_char() {
            return;
        }

        if length > 1 && glyph_infos[length - 2].codepoint == '\r' as u32 && second.codepoint == '\n' as u32 {
            let first_cluster = glyph_infos[length - 2].cluster;

            glyph_infos[length - 2].codepoint = ZERO_WIDTH_NON_JOINER;

            glyph_infos[length - 1].codepoint = ZERO_WIDTH_NON_JOINER;
            glyph_infos[length - 1].cluster = first_cluster;
        } else {
            glyph_infos[length - 1].codepoint = ZERO_WIDTH_NON_JOINER;
        }
    }

    fn get_glyph_offset(position: &hb::GlyphPosition, text_scale: f64) -> Vector {
        let offset_x = position.x_offset as f64 * text_scale;

        let offset_y = -(position.y_offset as f64) * text_scale;

        Vector::new(offset_x, offset_y)
    }

    fn get_glyph_advance(position: &hb::GlyphPosition, text_scale: f64) -> f64 {
        // Depends on the direction of the layout: vertical layout would use
        // the y advance.
        position.x_advance as f64 * text_scale
    }

    fn get_features(options: &TextShaperOptions) -> Vec<hb::Feature> {
        let Some(font_features) = options.font_features() else {
            return Vec::new();
        };

        font_features
            .iter()
            .map(|font_feature| hb::Feature {
                tag: OpenTypeTag::parse(&font_feature.tag).value(),
                value: font_feature.value as u32,
                start: font_feature.start as u32,
                end: font_feature.end as u32,
            })
            .collect()
    }

    /// Shapes the `length` code units of `containing_text` from `start` on, at least one, into
    /// `glyphs`, which is empty, and returns the concatenation flags of the glyphs when the
    /// options ask for them.
    fn shape(
        harf_buzz_typeface: &HarfBuzzTypeface,
        containing_text: &[u16],
        start: usize,
        length: usize,
        options: &TextShaperOptions,
        glyphs: &mut Vec<GlyphInfo>,
    ) -> Option<Rc<[u8]>> {
        let glyph_typeface = options.glyph_typeface();
        let font_rendering_em_size = options.font_rendering_em_size();
        let bidi_level = options.bidi_level();
        let culture = options.culture();

        STATE.with(|state| {
            let mut state = state.borrow_mut();
            let ShaperState { buffer, shape_cache } = &mut *state;

            let current_culture;
            let used_culture = match culture {
                Some(culture) => culture,
                None => {
                    current_culture = current_locale();
                    &current_culture
                }
            };
            // The language, script and region of the culture (`iv` for the invariant culture): they
            // select the OpenType language system, so the caches below are kept by them.
            let language = LanguageKey::of(used_culture);
            let features = Self::get_features(options);
            let slice = &containing_text[start..start + length];

            if start == 0
                && length == containing_text.len()
                && (bidi_level & 1) == 0
                && features.is_empty()
                && !options.produce_concat_flags()
            {
                let mut plain_slot = harf_buzz_typeface.plain_ascii.borrow_mut();
                let needs_build = match plain_slot.as_ref() {
                    Some(t) => t.key != language,
                    None => true,
                };
                if needs_build {
                    *plain_slot = Some(PlainAsciiTable::build(harf_buzz_typeface, language, buffer));
                }
                if let Some(table) = plain_slot.as_mut() {
                    if table.try_shape(
                        harf_buzz_typeface,
                        slice,
                        font_rendering_em_size,
                        options.letter_spacing(),
                        buffer,
                        glyphs,
                    ) {
                        return None;
                    }
                }
            }

            let cacheable = start == 0
                && length == containing_text.len()
                && features.is_empty()
                && !options.produce_concat_flags()
                && slice.len() <= SHAPE_CACHE_MAX_LEN
                && !slice.contains(&('\t' as u16));
            let font_size_bits = font_rendering_em_size.to_bits();
            let letter_spacing_bits = options.letter_spacing().to_bits();
            let typeface_id = harf_buzz_typeface.id();
            let cache_slot = if cacheable {
                let hash = shape_cache_hash(typeface_id, font_size_bits, letter_spacing_bits, bidi_level, language, slice);
                if shape_cache.is_empty() {
                    // Allocated once at its size and each entry written in place.
                    let mut cache = Box::new_uninit_slice(SHAPE_CACHE_MASK + 1);
                    for entry in cache.iter_mut() {
                        entry.write(ShapeCacheEntry::default());
                    }
                    // SAFETY: every entry of the cache was written above.
                    *shape_cache = unsafe { cache.assume_init() };
                }
                let slot = (hash as usize) & SHAPE_CACHE_MASK;
                let entry = &shape_cache[slot];
                if entry.hash == hash
                    && entry.typeface_id == typeface_id
                    && entry.font_size_bits == font_size_bits
                    && entry.letter_spacing_bits == letter_spacing_bits
                    && entry.bidi_level == bidi_level
                    && entry.language == language
                    && *entry.text == *slice
                {
                    glyphs.extend_from_slice(&entry.glyphs);
                    return None;
                }
                Some((slot, hash))
            } else {
                None
            };

            buffer.reset();

            buffer.add_utf16(containing_text, start, length);

            if options.produce_concat_flags() {
                buffer.produce_unsafe_to_concat();
            }

            Self::merge_break_pair(buffer);

            buffer.guess_segment_properties();

            buffer.set_direction(if (bidi_level & 1) == 0 {
                hb::Direction::LeftToRight
            } else {
                hb::Direction::RightToLeft
            });

            buffer.set_language(language.hb_language());

            // The font of the typeface is shared by every size: the point size, which selects
            // the tracking of a `trak` table (that of the system font of macOS), is set to the
            // em size of this run, as the point size of a Core Text font is its em size.
            let point_size =
                if font_rendering_em_size.is_finite() { font_rendering_em_size.max(0.0) as f32 } else { 0.0 };

            // HarfBuzz produces glyphs in visual order for RTL by default:
            // the first glyph in the buffer is the leftmost visual glyph
            // (highest cluster value). LTR output already has clusters in
            // ascending (logical = visual) order. That order is preserved in
            // the shaped buffer so downstream rendering and hit-testing can
            // operate on visual-order glyphs without an extra bidi reversal
            // step.
            let scale_x = harf_buzz_typeface.with_font(|font| {
                font.set_ptem(point_size);
                font.shape(buffer, &features);
                font.scale().0
            });

            let text_scale = font_rendering_em_size / scale_x as f64;

            let buffer_length = buffer.len();

            glyphs.reserve_exact(buffer_length);
            let glyph_infos = buffer.glyph_infos();
            let glyph_positions = buffer.glyph_positions();

            for i in 0..buffer_length {
                let source_info = &glyph_infos[i];

                let mut glyph_index = source_info.codepoint as u16;

                let original_cluster = source_info.cluster as usize;

                let glyph_cluster = original_cluster as i32 - start as i32;

                let mut glyph_advance =
                    Self::get_glyph_advance(&glyph_positions[i], text_scale) + options.letter_spacing();

                let glyph_offset = Self::get_glyph_offset(&glyph_positions[i], text_scale);

                if original_cluster < containing_text.len() && containing_text[original_cluster] == '\t' as u16 {
                    glyph_index = glyph_typeface.character_to_glyph_map().get_glyph(' ' as i32);

                    if options.incremental_tab_width() > 0.0 {
                        glyph_advance = options.incremental_tab_width();
                    } else {
                        let advance = glyph_typeface.try_get_horizontal_glyph_advance(glyph_index).unwrap_or(0);
                        glyph_advance = 4.0 * advance as f64 * text_scale;
                    }
                }

                let glyph_advance = whole_steps(glyph_advance);
                glyphs.push(GlyphInfo::with_offset(glyph_index, glyph_cluster, glyph_advance, glyph_offset));
            }

            if options.produce_concat_flags() {
                let flags = glyph_infos
                    .iter()
                    .map(|info| {
                        let flags = hb::glyph_flags(info);
                        let mut byte = 0;
                        if flags & hb::GLYPH_FLAG_UNSAFE_TO_BREAK != 0 {
                            byte |= ShapedBuffer::UNSAFE_TO_BREAK;
                        }
                        if flags & hb::GLYPH_FLAG_UNSAFE_TO_CONCAT != 0 {
                            byte |= ShapedBuffer::UNSAFE_TO_CONCAT;
                        }
                        byte
                    })
                    .collect();
                return Some(flags);
            }
            if let Some((slot, hash)) = cache_slot {
                let entry = &mut shape_cache[slot];
                entry.hash = hash;
                entry.typeface_id = typeface_id;
                entry.font_size_bits = font_size_bits;
                entry.letter_spacing_bits = letter_spacing_bits;
                entry.bidi_level = bidi_level;
                entry.language = language;
                // Each a copy at its length, in one allocation.
                entry.text = slice.into();
                entry.glyphs = Box::from(&**glyphs);
            }
            None
        })
    }
}

impl ITextShaperImpl for HarfBuzzTextShaper {
    fn shape_text(&self, text: &ReadOnlyMemory<u16>, options: &TextShaperOptions) -> Rc<ShapedBuffer> {
        let glyph_typeface = options.glyph_typeface();
        let font_rendering_em_size = options.font_rendering_em_size();
        let bidi_level = options.bidi_level();

        if text.is_empty() {
            return ShapedBuffer::new(text.clone(), 0, glyph_typeface.clone(), font_rendering_em_size, bidi_level);
        }

        let text_shaper_typeface = glyph_typeface.text_shaper_typeface();
        let Some(harf_buzz_typeface) = text_shaper_typeface.as_any().downcast_ref::<HarfBuzzTypeface>() else {
            ferroui_base::refuse!(
                NotSupported,
                return ShapedBuffer::new(text.clone(), 0, glyph_typeface.clone(), font_rendering_em_size, bidi_level),
                "The provided GlyphTypeface is not supported by this text shaper."
            );
        };

        // HarfBuzz needs the surrounding characters to correctly shape the
        // text.
        let (containing_text, start): (&[u16], usize) = match text.owner() {
            Some(owner) => (owner, text.offset_in_owner()),
            None => (text.span(), 0),
        };

        let mut glyphs = Vec::new();
        let flags = Self::shape(harf_buzz_typeface, containing_text, start, text.len(), options, &mut glyphs);
        let shaped_buffer =
            ShapedBuffer::from_glyphs(text.clone(), glyphs, glyph_typeface.clone(), font_rendering_em_size, bidi_level);
        if let Some(flags) = flags {
            shaped_buffer.set_concat_flags(flags);
        }
        shaped_buffer
    }

    fn shape_ascii(&self, text: &[u8], options: &TextShaperOptions, glyphs: &mut Vec<GlyphInfo>) {
        let text_shaper_typeface = options.glyph_typeface().text_shaper_typeface();
        let Some(harf_buzz_typeface) = text_shaper_typeface.as_any().downcast_ref::<HarfBuzzTypeface>() else {
            ferroui_base::refuse!(
                NotSupported,
                return,
                "The provided GlyphTypeface is not supported by this text shaper."
            );
        };
        let (mut short, long);
        let units = if text.len() <= 128 {
            short = [0u16; 128];
            for (unit, &byte) in short.iter_mut().zip(text) {
                *unit = u16::from(byte);
            }
            &short[..text.len()]
        } else {
            long = text.iter().map(|&byte| u16::from(byte)).collect::<Vec<u16>>();
            &long
        };
        Self::shape(harf_buzz_typeface, units, 0, units.len(), options, glyphs);
    }

    fn create_typeface(&self, glyph_typeface: &GlyphTypeface) -> Rc<dyn ITextShaperTypeface> {
        Rc::new(HarfBuzzTypeface::new(glyph_typeface))
    }
}
