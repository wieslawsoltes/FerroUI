//! Pure-Rust Direct OpenType text shaper (`cmap` + `hmtx` + `GSUB` `liga`/`clig` + `GPOS`
//! `SinglePos`/`PairPos` Format 1 & Format 2 class kerning + legacy `kern` Format 0) with
//! seamless complex-script fallback to [`ProGpuTextShaper`].
//!
//! Zero external crates and zero C++ FFI calls on the fast path: parses SFNT tables directly from
//! [`FontFace`] once per typeface and executes O(N) glyph mapping, standard ligature substitution,
//! and O(1) class-based/exact kerning entirely in Rust.

use crate::font::FontFace;
use crate::text_shaper::{ProGpuShaperTypeface, ProGpuTextShaper};
use ferroui_rendering_contracts::media::text_formatting::{GlyphInfo, ShapedBuffer, TextShaperOptions};
use ferroui_rendering_contracts::media::{GlyphTypeface, ITextShaperTypeface};
use ferroui_rendering_contracts::platform::ITextShaperImpl;
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use ferroui_rendering_contracts::Vector;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

const ASCII_FIRST: u32 = 0x20;
const ASCII_LAST: u32 = 0x7E;
const ASCII_COUNT: usize = (ASCII_LAST - ASCII_FIRST + 1) as usize;

const SHAPE_CACHE_MASK: usize = 2047;
const SHAPE_CACHE_MAX_LEN: usize = 128;

const DEFAULT_GSUB_TAGS: [[u8; 4]; 10] = [
    *b"ccmp", *b"locl", *b"liga", *b"clig", *b"rlig", *b"calt", *b"rclt", *b"rvrn", *b"ltra",
    *b"ltrm",
];
const LIGATURE_FEATURE_TAGS: [[u8; 4]; 5] = [*b"ccmp", *b"liga", *b"clig", *b"rlig", *b"calt"];
const DEFAULT_GPOS_TAGS: [[u8; 4]; 8] = [
    *b"kern", *b"dist", *b"mark", *b"mkmk", *b"abvm", *b"blwm", *b"curs", *b"locl",
];

static STAT_CACHE_HITS: AtomicU64 = AtomicU64::new(0);
static STAT_DIRECT_HITS: AtomicU64 = AtomicU64::new(0);
static STAT_FALLBACK_HITS: AtomicU64 = AtomicU64::new(0);
static STAT_LIGATURES_APPLIED: AtomicU64 = AtomicU64::new(0);
static STAT_KERNS_APPLIED: AtomicU64 = AtomicU64::new(0);

/// Telemetry counters for [`DirectOpenTypeTextShaper`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectOtStats {
    pub cache_hits: u64,
    pub direct_hits: u64,
    pub fallback_hits: u64,
    pub ligatures_applied: u64,
    pub kerns_applied: u64,
}

#[inline]
fn read_u16(data: &[u8], off: usize) -> Option<u16> {
    let b = data.get(off..off + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

#[inline]
fn read_i16(data: &[u8], off: usize) -> Option<i16> {
    let b = data.get(off..off + 2)?;
    Some(i16::from_be_bytes([b[0], b[1]]))
}

#[inline]
fn read_u32(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

#[inline]
fn tag_u32(bytes: [u8; 4]) -> u32 {
    u32::from_be_bytes(bytes)
}

#[derive(Clone)]
struct CmapFormat4Seg {
    start: u16,
    end: u16,
    id_delta: i16,
    id_range_offset: u16,
    range_offset_pos: usize,
}

#[derive(Clone)]
struct CmapFormat12Group {
    start: u32,
    end: u32,
    start_glyph_id: u32,
}

enum DirectCmap {
    Format4 {
        segs: Vec<CmapFormat4Seg>,
        raw: Vec<u8>,
    },
    Format12 {
        groups: Vec<CmapFormat12Group>,
    },
}

impl DirectCmap {
    fn parse(cmap: &[u8]) -> Option<Self> {
        let num_tables = read_u16(cmap, 2)? as usize;
        let mut best_priority = 0u8;
        let mut best_off = 0usize;
        for i in 0..num_tables {
            let rec = 4 + i * 8;
            let platform = read_u16(cmap, rec)?;
            let encoding = read_u16(cmap, rec + 2)?;
            let sub_off = read_u32(cmap, rec + 4)? as usize;
            let fmt = read_u16(cmap, sub_off).unwrap_or(0);
            let prio = match (platform, encoding, fmt) {
                (3, 10, 12) => 5,
                (0, 4, 12) => 4,
                (3, 1, 4) => 3,
                (0, 3, 4) => 2,
                (0, _, 4) => 1,
                _ => 0,
            };
            if prio > best_priority {
                best_priority = prio;
                best_off = sub_off;
            }
        }
        if best_priority == 0 {
            return None;
        }
        let fmt = read_u16(cmap, best_off)?;
        match fmt {
            12 => {
                let num_groups = read_u32(cmap, best_off + 12)? as usize;
                let mut groups = Vec::with_capacity(num_groups);
                for i in 0..num_groups {
                    let pos = best_off + 16 + i * 12;
                    let start = read_u32(cmap, pos)?;
                    let end = read_u32(cmap, pos + 4)?;
                    let start_glyph_id = read_u32(cmap, pos + 8)?;
                    groups.push(CmapFormat12Group { start, end, start_glyph_id });
                }
                Some(Self::Format12 { groups })
            }
            4 => {
                let length = read_u16(cmap, best_off + 2)? as usize;
                let sub = cmap.get(best_off..best_off + length)?;
                let seg_count = (read_u16(sub, 6)? / 2) as usize;
                let end_base = 14usize;
                let start_base = end_base + seg_count * 2 + 2;
                let delta_base = start_base + seg_count * 2;
                let range_base = delta_base + seg_count * 2;
                if sub.len() < range_base + seg_count * 2 {
                    return None;
                }
                let mut segs = Vec::with_capacity(seg_count);
                for i in 0..seg_count {
                    let end = read_u16(sub, end_base + i * 2)?;
                    let start = read_u16(sub, start_base + i * 2)?;
                    let id_delta = read_i16(sub, delta_base + i * 2)?;
                    let range_offset_pos = range_base + i * 2;
                    let id_range_offset = read_u16(sub, range_offset_pos)?;
                    segs.push(CmapFormat4Seg { start, end, id_delta, id_range_offset, range_offset_pos });
                }
                Some(Self::Format4 { segs, raw: sub.to_vec() })
            }
            _ => None,
        }
    }

    #[inline]
    fn map_codepoint(&self, cp: u32) -> u16 {
        match self {
            Self::Format12 { groups } => {
                let idx = groups.partition_point(|g| g.end < cp);
                if let Some(g) = groups.get(idx) {
                    if cp >= g.start && cp <= g.end {
                        return (g.start_glyph_id.wrapping_add(cp - g.start)) as u16;
                    }
                }
                0
            }
            Self::Format4 { segs, raw } => {
                if cp > 0xFFFF {
                    return 0;
                }
                let code = cp as u16;
                let idx = segs.partition_point(|s| s.end < code);
                let Some(seg) = segs.get(idx) else {
                    return 0;
                };
                if code < seg.start || code > seg.end {
                    return 0;
                }
                if seg.id_range_offset == 0 {
                    (code as i32 + i32::from(seg.id_delta)) as u16
                } else {
                    let glyph_pos = seg.range_offset_pos
                        + usize::from(seg.id_range_offset)
                        + usize::from(code - seg.start) * 2;
                    let raw_gid = read_u16(raw, glyph_pos).unwrap_or(0);
                    if raw_gid == 0 {
                        0
                    } else {
                        (i32::from(raw_gid) + i32::from(seg.id_delta)) as u16
                    }
                }
            }
        }
    }
}

enum Coverage {
    Format1(Vec<u16>),
    Format2(Vec<(u16, u16, u16)>),
}

impl Coverage {
    fn parse(table: &[u8], off: usize) -> Option<Self> {
        let fmt = read_u16(table, off)?;
        match fmt {
            1 => {
                let count = read_u16(table, off + 2)? as usize;
                let mut glyphs = Vec::with_capacity(count);
                for i in 0..count {
                    glyphs.push(read_u16(table, off + 4 + i * 2)?);
                }
                Some(Self::Format1(glyphs))
            }
            2 => {
                let count = read_u16(table, off + 2)? as usize;
                let mut ranges = Vec::with_capacity(count);
                for i in 0..count {
                    let rec = off + 4 + i * 6;
                    ranges.push((read_u16(table, rec)?, read_u16(table, rec + 2)?, read_u16(table, rec + 4)?));
                }
                Some(Self::Format2(ranges))
            }
            _ => None,
        }
    }

    #[inline]
    fn get(&self, gid: u16) -> Option<u16> {
        match self {
            Self::Format1(glyphs) => glyphs.binary_search(&gid).ok().map(|i| i as u16),
            Self::Format2(ranges) => {
                let idx = ranges.partition_point(|r| r.1 < gid);
                let &(lo, hi, start_cov) = ranges.get(idx)?;
                if gid >= lo && gid <= hi {
                    Some(start_cov + (gid - lo))
                } else {
                    None
                }
            }
        }
    }

    fn for_each_glyph(&self, mut f: impl FnMut(u16, u16)) {
        match self {
            Self::Format1(glyphs) => {
                for (i, &g) in glyphs.iter().enumerate() {
                    f(g, i as u16);
                }
            }
            Self::Format2(ranges) => {
                for &(lo, hi, start_cov) in ranges {
                    let mut cov = start_cov;
                    for g in lo..=hi {
                        f(g, cov);
                        cov = cov.wrapping_add(1);
                    }
                }
            }
        }
    }
}

enum ClassDef {
    Format1 { start_gid: u16, classes: Vec<u16> },
    Format2 { ranges: Vec<(u16, u16, u16)> },
}

impl ClassDef {
    fn parse(table: &[u8], off: usize) -> Option<Self> {
        let fmt = read_u16(table, off)?;
        match fmt {
            1 => {
                let start_gid = read_u16(table, off + 2)?;
                let count = read_u16(table, off + 4)? as usize;
                let mut classes = Vec::with_capacity(count);
                for i in 0..count {
                    classes.push(read_u16(table, off + 6 + i * 2)?);
                }
                Some(Self::Format1 { start_gid, classes })
            }
            2 => {
                let count = read_u16(table, off + 2)? as usize;
                let mut ranges = Vec::with_capacity(count);
                for i in 0..count {
                    let rec = off + 4 + i * 6;
                    ranges.push((read_u16(table, rec)?, read_u16(table, rec + 2)?, read_u16(table, rec + 4)?));
                }
                Some(Self::Format2 { ranges })
            }
            _ => None,
        }
    }

    #[inline]
    fn get(&self, gid: u16) -> u16 {
        match self {
            Self::Format1 { start_gid, classes } => {
                if gid >= *start_gid {
                    classes.get((gid - *start_gid) as usize).copied().unwrap_or(0)
                } else {
                    0
                }
            }
            Self::Format2 { ranges } => {
                let idx = ranges.partition_point(|r| r.1 < gid);
                if let Some(&(lo, hi, cls)) = ranges.get(idx) {
                    if gid >= lo && gid <= hi {
                        return cls;
                    }
                }
                0
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct ValueRecord {
    x_placement: i16,
    y_placement: i16,
    x_advance: i16,
    y_advance: i16,
}

impl ValueRecord {
    #[inline]
    fn byte_len(format: u16) -> usize {
        (format.count_ones() as usize) * 2
    }

    #[inline]
    fn has_unsupported_bits(format: u16) -> bool {
        // Bits 4..7 are device/variation tables.
        (format & 0x00F0) != 0
    }

    fn read(table: &[u8], mut off: usize, format: u16) -> Option<Self> {
        let mut r = Self::default();
        if format & 0x0001 != 0 {
            r.x_placement = read_i16(table, off)?;
            off += 2;
        }
        if format & 0x0002 != 0 {
            r.y_placement = read_i16(table, off)?;
            off += 2;
        }
        if format & 0x0004 != 0 {
            r.x_advance = read_i16(table, off)?;
            off += 2;
        }
        if format & 0x0008 != 0 {
            r.y_advance = read_i16(table, off)?;
        }
        Some(r)
    }

    #[inline]
    fn is_zero(self) -> bool {
        self.x_placement == 0 && self.y_placement == 0 && self.x_advance == 0 && self.y_advance == 0
    }
}

#[derive(Clone, Copy, Default)]
struct PairValue {
    v1: ValueRecord,
    v2: ValueRecord,
}

enum PairPosSubtable {
    Format1 {
        pairs: HashMap<u32, PairValue>,
    },
    Format2 {
        coverage: Coverage,
        class_def1: ClassDef,
        class_def2: ClassDef,
        class2_count: usize,
        /// Flat `class1 * class2_count + class2` table for O(1) kerning.
        matrix: Vec<PairValue>,
    },
}

impl PairPosSubtable {
    #[inline]
    fn lookup(&self, g1: u16, g2: u16) -> Option<PairValue> {
        match self {
            Self::Format1 { pairs } => {
                let key = (u32::from(g1) << 16) | u32::from(g2);
                pairs.get(&key).copied()
            }
            Self::Format2 { coverage, class_def1, class_def2, class2_count, matrix } => {
                coverage.get(g1)?;
                let c1 = class_def1.get(g1) as usize;
                let c2 = class_def2.get(g2) as usize;
                if c2 >= *class2_count {
                    return None;
                }
                matrix.get(c1 * *class2_count + c2).copied()
            }
        }
    }
}

enum GposLookup {
    Single(HashMap<u16, ValueRecord>),
    Pair(Vec<PairPosSubtable>),
}

struct LigatureEntry {
    components: Vec<u16>,
    ligature_gid: u16,
}

struct LigatureLookup {
    /// `first_gid -> list of (remaining components, ligature_gid)` in OpenType priority order.
    by_first: HashMap<u16, Vec<LigatureEntry>>,
}

/// Compiled pure-Rust OpenType tables for a single [`FontFace`].
pub(crate) struct DirectOtFace {
    eligible: bool,
    cmap: DirectCmap,
    ascii_gids: [u16; ASCII_COUNT],
    ascii_advances: [i32; ASCII_COUNT],
    /// `ascii_advances` with any GPOS `SinglePos` horizontal advance baked in (used with `ascii_kern_matrix`).
    ascii_fast_advances: [i32; ASCII_COUNT],
    /// Bit 0 = safe for direct path (`gid != 0 && !complex`), bit 1 = starts a GSUB ligature.
    ascii_fast_flags: [u8; ASCII_COUNT],
    /// Precomputed 95x95 flat ASCII pair-kerning delta table (`a * 95 + b`), present whenever
    /// all GPOS/kern adjustments on ASCII glyphs are pure horizontal `v1.x_advance` deltas.
    ascii_kern_matrix: Option<Box<[i16]>>,
    /// Non-default OpenType `LangSys` tags present in `GSUB`/`GPOS` (e.g. `CAT `, `TRK `, `ROM `).
    custom_lang_tags: HashSet<u32>,
    advances: Vec<u16>,
    complex_gids: HashSet<u16>,
    ligature_lookups: Vec<LigatureLookup>,
    gpos_lookups: Vec<GposLookup>,
    legacy_kern: HashMap<u32, i16>,
}

fn collect_custom_lang_tags(table: &[u8], only_scripts: &[[u8; 4]], out: &mut HashSet<u32>) {
    let Some(script_list_off) = read_u16(table, 4).map(usize::from) else {
        return;
    };
    let Some(script_count) = read_u16(table, script_list_off).map(usize::from) else {
        return;
    };
    for s in 0..script_count {
        let s_rec = script_list_off + 2 + s * 6;
        let Some(stag_bytes) = table.get(s_rec..s_rec + 4) else {
            return;
        };
        let stag = [stag_bytes[0], stag_bytes[1], stag_bytes[2], stag_bytes[3]];
        if !only_scripts.contains(&stag) {
            continue;
        }
        let Some(s_rel) = read_u16(table, s_rec + 4).map(usize::from) else {
            return;
        };
        let s_off = script_list_off + s_rel;
        let Some(ls_count) = read_u16(table, s_off + 2).map(usize::from) else {
            return;
        };
        for l in 0..ls_count {
            let ls_rec = s_off + 4 + l * 6;
            if let Some(tag) = read_u32(table, ls_rec) {
                out.insert(tag);
            }
        }
    }
}

fn bcp47_to_ot_lang_tag(culture_name: &str) -> Option<u32> {
    let primary = culture_name.split(['-', '_']).next().unwrap_or("");
    let tag: [u8; 4] = match primary.to_ascii_lowercase().as_str() {
        "az" => *b"AZE ",
        "bg" => *b"BGR ",
        "ca" => *b"CAT ",
        "cs" => *b"CSY ",
        "de" => *b"DEU ",
        "el" => *b"ELL ",
        "es" => *b"ESP ",
        "fr" => *b"FRA ",
        "hr" => *b"HRV ",
        "hu" => *b"HUN ",
        "lt" => *b"LTH ",
        "lv" => *b"LVI ",
        "mk" => *b"MKD ",
        "mo" => *b"MOL ",
        "nl" => *b"NLD ",
        "pl" => *b"PLK ",
        "ro" => *b"ROM ",
        "ru" => *b"RUS ",
        "sk" => *b"SKY ",
        "sr" => *b"SRB ",
        "tr" => *b"TRK ",
        "uk" => *b"UKR ",
        "vi" => *b"VIT ",
        _ => return None,
    };
    Some(tag_u32(tag))
}

fn collect_feature_lookups(
    table: &[u8],
    tags: &[[u8; 4]],
    include_non_default_langsys: bool,
    only_scripts: Option<&[[u8; 4]]>,
    lookup_count: usize,
) -> Option<Vec<bool>> {
    let script_list_off = read_u16(table, 4)? as usize;
    let feature_list_off = read_u16(table, 6)? as usize;
    let feature_count = read_u16(table, feature_list_off)? as usize;
    let mut active_features = vec![false; feature_count];
    let script_count = read_u16(table, script_list_off)? as usize;

    let mut mark_lang_sys = |ls_off: usize| -> Option<()> {
        let req = read_u16(table, ls_off + 2)?;
        if req != 0xFFFF && (req as usize) < feature_count {
            active_features[req as usize] = true;
        }
        let idx_count = read_u16(table, ls_off + 4)? as usize;
        for i in 0..idx_count {
            let fi = read_u16(table, ls_off + 6 + i * 2)? as usize;
            if fi < feature_count {
                let rec = feature_list_off + 2 + fi * 6;
                let tag = [table[rec], table[rec + 1], table[rec + 2], table[rec + 3]];
                if tags.contains(&tag) {
                    active_features[fi] = true;
                }
            }
        }
        Some(())
    };

    for s in 0..script_count {
        let s_rec = script_list_off + 2 + s * 6;
        let stag = [table[s_rec], table[s_rec + 1], table[s_rec + 2], table[s_rec + 3]];
        if let Some(allowed) = only_scripts {
            if !allowed.contains(&stag) {
                continue;
            }
        }
        let s_off = script_list_off + read_u16(table, s_rec + 4)? as usize;
        let def_ls_rel = read_u16(table, s_off)? as usize;
        if def_ls_rel != 0 {
            mark_lang_sys(s_off + def_ls_rel)?;
        }
        if include_non_default_langsys {
            let ls_count = read_u16(table, s_off + 2)? as usize;
            for l in 0..ls_count {
                let ls_rel = read_u16(table, s_off + 4 + l * 6 + 4)? as usize;
                mark_lang_sys(s_off + ls_rel)?;
            }
        }
    }

    let mut active_lookups = vec![false; lookup_count];
    for (fi, &is_active) in active_features.iter().enumerate() {
        if !is_active {
            continue;
        }
        let f_off = feature_list_off + read_u16(table, feature_list_off + 2 + fi * 6 + 4)? as usize;
        let idx_count = read_u16(table, f_off + 2)? as usize;
        for i in 0..idx_count {
            let li = read_u16(table, f_off + 4 + i * 2)? as usize;
            if li < lookup_count {
                active_lookups[li] = true;
            }
        }
    }
    Some(active_lookups)
}

fn mark_coverage_complex(table: &[u8], cov_off: usize, complex: &mut HashSet<u16>) -> bool {
    let Some(cov) = Coverage::parse(table, cov_off) else {
        return false;
    };
    cov.for_each_glyph(|gid, _| {
        complex.insert(gid);
    });
    true
}

fn coverage_size(cov: &Coverage) -> usize {
    match cov {
        Coverage::Format1(g) => g.len(),
        Coverage::Format2(ranges) => ranges.iter().map(|&(lo, hi, _)| usize::from(hi - lo) + 1).sum(),
    }
}

fn mark_context_subtable_complex(
    table: &[u8],
    st_off: usize,
    is_chaining: bool,
    ascii_gid_set: &HashSet<u16>,
    complex: &mut HashSet<u16>,
) -> bool {
    let Some(fmt) = read_u16(table, st_off) else {
        return false;
    };
    match fmt {
        1 => {
            let Some(cov_rel) = read_u16(table, st_off + 2) else {
                return false;
            };
            mark_coverage_complex(table, st_off + usize::from(cov_rel), complex)
        }
        2 => {
            // For ChainingContext Format 2 (e.g. `ccmp` i/j + combining mark), if EVERY
            // rule requires a non-zero lookahead class, marking the lookahead glyphs instead
            // of the input coverage is 100% sound and keeps base letters like 'i'/'j' fast.
            if is_chaining {
                if let (Some(lcd_rel), Some(set_count)) =
                    (read_u16(table, st_off + 8), read_u16(table, st_off + 10))
                {
                    let mut la_classes: HashSet<u16> = HashSet::new();
                    let mut all_have_nonzero_la = true;
                    let mut any_rule = false;
                    for i in 0..usize::from(set_count) {
                        let Some(set_rel) = read_u16(table, st_off + 12 + i * 2) else {
                            all_have_nonzero_la = false;
                            break;
                        };
                        if set_rel == 0 {
                            continue;
                        }
                        let cset_off = st_off + usize::from(set_rel);
                        let Some(rule_count) = read_u16(table, cset_off) else {
                            all_have_nonzero_la = false;
                            break;
                        };
                        for r in 0..usize::from(rule_count) {
                            let Some(r_rel) = read_u16(table, cset_off + 2 + r * 2) else {
                                all_have_nonzero_la = false;
                                break;
                            };
                            let ro = cset_off + usize::from(r_rel);
                            let Some(bc) = read_u16(table, ro).map(usize::from) else {
                                all_have_nonzero_la = false;
                                break;
                            };
                            let Some(ic) = read_u16(table, ro + 2 + bc * 2).map(usize::from) else {
                                all_have_nonzero_la = false;
                                break;
                            };
                            if ic == 0 {
                                all_have_nonzero_la = false;
                                break;
                            }
                            let lc_off = ro + 4 + (bc + ic - 1) * 2;
                            let Some(lc) = read_u16(table, lc_off).map(usize::from) else {
                                all_have_nonzero_la = false;
                                break;
                            };
                            any_rule = true;
                            if lc == 0 {
                                all_have_nonzero_la = false;
                                break;
                            }
                            let Some(first_la_cls) = read_u16(table, lc_off + 2) else {
                                all_have_nonzero_la = false;
                                break;
                            };
                            if first_la_cls == 0 {
                                all_have_nonzero_la = false;
                                break;
                            }
                            la_classes.insert(first_la_cls);
                        }
                        if !all_have_nonzero_la {
                            break;
                        }
                    }
                    if any_rule && all_have_nonzero_la && lcd_rel != 0 {
                        if let Some(lcd) = ClassDef::parse(table, st_off + usize::from(lcd_rel)) {
                            match lcd {
                                ClassDef::Format1 { start_gid, classes } => {
                                    for (idx, cls) in classes.into_iter().enumerate() {
                                        if la_classes.contains(&cls) {
                                            complex.insert(start_gid + idx as u16);
                                        }
                                    }
                                    return true;
                                }
                                ClassDef::Format2 { ranges } => {
                                    for (lo, hi, cls) in ranges {
                                        if la_classes.contains(&cls) {
                                            for gid in lo..=hi {
                                                complex.insert(gid);
                                            }
                                        }
                                    }
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
            let Some(cov_rel) = read_u16(table, st_off + 2) else {
                return false;
            };
            mark_coverage_complex(table, st_off + usize::from(cov_rel), complex)
        }
        3 => {
            // For Format 3 Context / ChainingContext, EVERY listed backtrack, input, and
            // lookahead coverage MUST match for the rule to fire. Check INPUT coverages first
            // so ties prefer the actual target glyph (e.g. '-') over context whitespace (' ').
            let mut cov_offs: Vec<usize> = Vec::new();
            let mut input_count = 0usize;
            if is_chaining {
                let Some(bc) = read_u16(table, st_off + 2).map(usize::from) else {
                    return false;
                };
                let ic_off = st_off + 4 + bc * 2;
                let Some(ic) = read_u16(table, ic_off).map(usize::from) else {
                    return false;
                };
                if ic == 0 {
                    return false;
                }
                input_count = ic;
                for i in 0..ic {
                    let Some(rel) = read_u16(table, ic_off + 2 + i * 2) else {
                        return false;
                    };
                    cov_offs.push(st_off + usize::from(rel));
                }
                for i in 0..bc {
                    let Some(rel) = read_u16(table, st_off + 4 + i * 2) else {
                        return false;
                    };
                    cov_offs.push(st_off + usize::from(rel));
                }
                let lc_off = ic_off + 2 + ic * 2;
                let Some(lc) = read_u16(table, lc_off).map(usize::from) else {
                    return false;
                };
                for i in 0..lc {
                    let Some(rel) = read_u16(table, lc_off + 2 + i * 2) else {
                        return false;
                    };
                    cov_offs.push(st_off + usize::from(rel));
                }
            } else {
                let Some(gc) = read_u16(table, st_off + 2).map(usize::from) else {
                    return false;
                };
                if gc == 0 {
                    return false;
                }
                for i in 0..gc {
                    let Some(rel) = read_u16(table, st_off + 6 + i * 2) else {
                        return false;
                    };
                    cov_offs.push(st_off + usize::from(rel));
                }
            }
            let mut best_cov: Option<(usize, usize, usize, Coverage)> = None;
            for (idx, off) in cov_offs.into_iter().enumerate() {
                let Some(cov) = Coverage::parse(table, off) else {
                    return false;
                };
                let mut ascii_hits = 0usize;
                cov.for_each_glyph(|gid, _| {
                    if ascii_gid_set.contains(&gid) {
                        ascii_hits += 1;
                    }
                });
                let total = coverage_size(&cov);
                // Priority tier: 0 = zero ASCII hits (e.g. combining marks), 1 = input coverage
                // (actual target punctuation, never context space), 2 = backtrack/lookahead with ASCII.
                let is_input = if is_chaining { idx < input_count } else { true };
                let tier = if ascii_hits == 0 {
                    0
                } else if is_input {
                    1
                } else {
                    2
                };
                let better = match &best_cov {
                    None => true,
                    Some((best_tier, best_ascii, best_total, _)) => {
                        (tier, ascii_hits, total) < (*best_tier, *best_ascii, *best_total)
                    }
                };
                if better {
                    best_cov = Some((tier, ascii_hits, total, cov));
                }
            }
            let Some((_, _, _, chosen)) = best_cov else {
                return false;
            };
            chosen.for_each_glyph(|gid, _| {
                complex.insert(gid);
            });
            true
        }
        _ => false,
    }
}

fn parse_gsub(
    gsub: &[u8],
    ascii_gid_set: &HashSet<u16>,
    complex_gids: &mut HashSet<u16>,
    ligature_lookups: &mut Vec<LigatureLookup>,
) -> bool {
    let Some(lookup_list_off) = read_u16(gsub, 8).map(usize::from) else {
        return false;
    };
    let Some(lookup_count) = read_u16(gsub, lookup_list_off).map(usize::from) else {
        return false;
    };
    // Only inspect default LangSys of Latin/DFLT/Greek/Cyrillic scripts for direct shaping;
    // when a caller's locale matches a custom non-default LangSys in GSUB/GPOS, `shape_inner`
    // delegates to the fallback shaper.
    let supported_scripts = [*b"DFLT", *b"latn", *b"grek", *b"cyrl"];
    let Some(all_active) =
        collect_feature_lookups(gsub, &DEFAULT_GSUB_TAGS, false, Some(&supported_scripts), lookup_count)
    else {
        return false;
    };
    // Only execute standard `liga`/`clig` lookups active in default DFLT/latn LangSys.
    let latin_scripts = [*b"DFLT", *b"latn"];
    let Some(liga_active) = collect_feature_lookups(
        gsub,
        &LIGATURE_FEATURE_TAGS,
        false,
        Some(&latin_scripts),
        lookup_count,
    ) else {
        return false;
    };

    for li in 0..lookup_count {
        if !all_active[li] {
            continue;
        }
        let Some(l_rel) = read_u16(gsub, lookup_list_off + 2 + li * 2) else {
            return false;
        };
        let l_off = lookup_list_off + usize::from(l_rel);
        let (Some(l_type), Some(l_flag), Some(sub_count)) =
            (read_u16(gsub, l_off), read_u16(gsub, l_off + 2), read_u16(gsub, l_off + 4))
        else {
            return false;
        };
        // Direct path runs only on mark-free runs, so IGNORE_MARKS (0x0008) is exact.
        let can_compile_lig = liga_active[li] && (l_flag & !0x0008) == 0;
        let mut lig_map: HashMap<u16, Vec<LigatureEntry>> = HashMap::new();
        let mut compiled_lig = false;

        for si in 0..usize::from(sub_count) {
            let Some(st_rel) = read_u16(gsub, l_off + 6 + si * 2) else {
                return false;
            };
            let mut st_off = l_off + usize::from(st_rel);
            let mut eff_type = l_type;
            if eff_type == 7 {
                let (Some(fmt), Some(ext_type), Some(ext_off)) =
                    (read_u16(gsub, st_off), read_u16(gsub, st_off + 2), read_u32(gsub, st_off + 4))
                else {
                    return false;
                };
                if fmt != 1 {
                    return false;
                }
                eff_type = ext_type;
                st_off += ext_off as usize;
            }
            if eff_type == 4 && can_compile_lig {
                let (Some(fmt), Some(cov_rel), Some(set_count)) =
                    (read_u16(gsub, st_off), read_u16(gsub, st_off + 2), read_u16(gsub, st_off + 4))
                else {
                    return false;
                };
                if fmt != 1 {
                    return false;
                }
                let Some(cov) = Coverage::parse(gsub, st_off + usize::from(cov_rel)) else {
                    return false;
                };
                let mut ok = true;
                cov.for_each_glyph(|first_gid, cov_idx| {
                    if !ok || usize::from(cov_idx) >= usize::from(set_count) {
                        ok = false;
                        return;
                    }
                    let Some(set_rel) = read_u16(gsub, st_off + 6 + usize::from(cov_idx) * 2) else {
                        ok = false;
                        return;
                    };
                    let set_off = st_off + usize::from(set_rel);
                    let Some(lig_count) = read_u16(gsub, set_off) else {
                        ok = false;
                        return;
                    };
                    let entries = lig_map.entry(first_gid).or_default();
                    for k in 0..usize::from(lig_count) {
                        let Some(lig_rel) = read_u16(gsub, set_off + 2 + k * 2) else {
                            ok = false;
                            return;
                        };
                        let lig_off = set_off + usize::from(lig_rel);
                        let (Some(lig_gid), Some(comp_count)) =
                            (read_u16(gsub, lig_off), read_u16(gsub, lig_off + 2))
                        else {
                            ok = false;
                            return;
                        };
                        if comp_count < 2 {
                            continue;
                        }
                        let mut components = Vec::with_capacity(usize::from(comp_count - 1));
                        for c in 0..usize::from(comp_count - 1) {
                            let Some(cgid) = read_u16(gsub, lig_off + 4 + c * 2) else {
                                ok = false;
                                return;
                            };
                            components.push(cgid);
                        }
                        entries.push(LigatureEntry { components, ligature_gid: lig_gid });
                    }
                });
                if !ok {
                    return false;
                }
                compiled_lig = true;
            } else {
                let ok = match eff_type {
                    1 | 2 | 3 | 4 | 8 => read_u16(gsub, st_off + 2)
                        .is_some_and(|cov_rel| mark_coverage_complex(gsub, st_off + usize::from(cov_rel), complex_gids)),
                    5 => mark_context_subtable_complex(gsub, st_off, false, ascii_gid_set, complex_gids),
                    6 => mark_context_subtable_complex(gsub, st_off, true, ascii_gid_set, complex_gids),
                    _ => false,
                };
                if !ok {
                    return false;
                }
            }
        }
        if compiled_lig && !lig_map.is_empty() {
            ligature_lookups.push(LigatureLookup { by_first: lig_map });
        }
    }
    true
}

fn parse_gpos(
    gpos: &[u8],
    ascii_gid_set: &HashSet<u16>,
    complex_gids: &mut HashSet<u16>,
    gpos_lookups: &mut Vec<GposLookup>,
    has_gpos_kern: &mut bool,
) -> bool {
    let Some(lookup_list_off) = read_u16(gpos, 8).map(usize::from) else {
        return false;
    };
    let Some(lookup_count) = read_u16(gpos, lookup_list_off).map(usize::from) else {
        return false;
    };
    let supported_scripts = [*b"DFLT", *b"latn", *b"grek", *b"cyrl"];
    let Some(all_active) =
        collect_feature_lookups(gpos, &DEFAULT_GPOS_TAGS, false, Some(&supported_scripts), lookup_count)
    else {
        return false;
    };
    let latin_scripts = [*b"DFLT", *b"latn"];
    let kern_dist = [*b"kern", *b"dist"];
    let Some(kern_active) =
        collect_feature_lookups(gpos, &kern_dist, false, Some(&latin_scripts), lookup_count)
    else {
        return false;
    };
    *has_gpos_kern = kern_active.iter().any(|&b| b);

    for li in 0..lookup_count {
        if !all_active[li] {
            continue;
        }
        let Some(l_rel) = read_u16(gpos, lookup_list_off + 2 + li * 2) else {
            return false;
        };
        let l_off = lookup_list_off + usize::from(l_rel);
        let (Some(l_type), Some(l_flag), Some(sub_count)) =
            (read_u16(gpos, l_off), read_u16(gpos, l_off + 2), read_u16(gpos, l_off + 4))
        else {
            return false;
        };
        // Direct path runs only on mark-free runs, so IGNORE_MARKS (0x0008) is exact.
        let can_compile = kern_active[li] && (l_flag & !0x0008) == 0;
        let mut single_map: HashMap<u16, ValueRecord> = HashMap::new();
        let mut pair_subtables: Vec<PairPosSubtable> = Vec::new();

        for si in 0..usize::from(sub_count) {
            let Some(st_rel) = read_u16(gpos, l_off + 6 + si * 2) else {
                return false;
            };
            let mut st_off = l_off + usize::from(st_rel);
            let mut eff_type = l_type;
            if eff_type == 9 {
                let (Some(fmt), Some(ext_type), Some(ext_off)) =
                    (read_u16(gpos, st_off), read_u16(gpos, st_off + 2), read_u32(gpos, st_off + 4))
                else {
                    return false;
                };
                if fmt != 1 {
                    return false;
                }
                eff_type = ext_type;
                st_off += ext_off as usize;
            }
            if eff_type == 1 && can_compile {
                let (Some(fmt), Some(cov_rel), Some(val_fmt)) =
                    (read_u16(gpos, st_off), read_u16(gpos, st_off + 2), read_u16(gpos, st_off + 4))
                else {
                    return false;
                };
                if ValueRecord::has_unsupported_bits(val_fmt) {
                    if !mark_coverage_complex(gpos, st_off + usize::from(cov_rel), complex_gids) {
                        return false;
                    }
                    continue;
                }
                let Some(cov) = Coverage::parse(gpos, st_off + usize::from(cov_rel)) else {
                    return false;
                };
                match fmt {
                    1 => {
                        let Some(val) = ValueRecord::read(gpos, st_off + 6, val_fmt) else {
                            return false;
                        };
                        if !val.is_zero() {
                            cov.for_each_glyph(|gid, _| {
                                single_map.entry(gid).or_insert(val);
                            });
                        }
                    }
                    2 => {
                        let Some(val_count) = read_u16(gpos, st_off + 6) else {
                            return false;
                        };
                        let rec_size = ValueRecord::byte_len(val_fmt);
                        let mut ok = true;
                        cov.for_each_glyph(|gid, cov_idx| {
                            if !ok || usize::from(cov_idx) >= usize::from(val_count) {
                                ok = false;
                                return;
                            }
                            let Some(val) = ValueRecord::read(gpos, st_off + 8 + usize::from(cov_idx) * rec_size, val_fmt) else {
                                ok = false;
                                return;
                            };
                            if !val.is_zero() {
                                single_map.entry(gid).or_insert(val);
                            }
                        });
                        if !ok {
                            return false;
                        }
                    }
                    _ => return false,
                }
            } else if eff_type == 2 && can_compile {
                let (Some(fmt), Some(cov_rel), Some(vf1), Some(vf2)) = (
                    read_u16(gpos, st_off),
                    read_u16(gpos, st_off + 2),
                    read_u16(gpos, st_off + 4),
                    read_u16(gpos, st_off + 6),
                ) else {
                    return false;
                };
                if ValueRecord::has_unsupported_bits(vf1) || ValueRecord::has_unsupported_bits(vf2) {
                    if !mark_coverage_complex(gpos, st_off + usize::from(cov_rel), complex_gids) {
                        return false;
                    }
                    continue;
                }
                let Some(cov) = Coverage::parse(gpos, st_off + usize::from(cov_rel)) else {
                    return false;
                };
                let sz1 = ValueRecord::byte_len(vf1);
                let sz2 = ValueRecord::byte_len(vf2);
                match fmt {
                    1 => {
                        let Some(set_count) = read_u16(gpos, st_off + 8) else {
                            return false;
                        };
                        let mut pairs: HashMap<u32, PairValue> = HashMap::new();
                        let mut ok = true;
                        cov.for_each_glyph(|g1, cov_idx| {
                            if !ok || usize::from(cov_idx) >= usize::from(set_count) {
                                ok = false;
                                return;
                            }
                            let Some(set_rel) = read_u16(gpos, st_off + 10 + usize::from(cov_idx) * 2) else {
                                ok = false;
                                return;
                            };
                            let set_off = st_off + usize::from(set_rel);
                            let Some(pair_count) = read_u16(gpos, set_off) else {
                                ok = false;
                                return;
                            };
                            let rec_len = 2 + sz1 + sz2;
                            for p in 0..usize::from(pair_count) {
                                let rec = set_off + 2 + p * rec_len;
                                let (Some(g2), Some(v1), Some(v2)) = (
                                    read_u16(gpos, rec),
                                    ValueRecord::read(gpos, rec + 2, vf1),
                                    ValueRecord::read(gpos, rec + 2 + sz1, vf2),
                                ) else {
                                    ok = false;
                                    return;
                                };
                                let key = (u32::from(g1) << 16) | u32::from(g2);
                                pairs.entry(key).or_insert(PairValue { v1, v2 });
                            }
                        });
                        if !ok {
                            return false;
                        }
                        if !pairs.is_empty() {
                            pair_subtables.push(PairPosSubtable::Format1 { pairs });
                        }
                    }
                    2 => {
                        let (Some(cd1_rel), Some(cd2_rel), Some(c1_count), Some(c2_count)) = (
                            read_u16(gpos, st_off + 8),
                            read_u16(gpos, st_off + 10),
                            read_u16(gpos, st_off + 12),
                            read_u16(gpos, st_off + 14),
                        ) else {
                            return false;
                        };
                        let (Some(class_def1), Some(class_def2)) = (
                            ClassDef::parse(gpos, st_off + usize::from(cd1_rel)),
                            ClassDef::parse(gpos, st_off + usize::from(cd2_rel)),
                        ) else {
                            return false;
                        };
                        let c1_n = usize::from(c1_count);
                        let c2_n = usize::from(c2_count);
                        let total = c1_n.saturating_mul(c2_n);
                        if total > 1_000_000 {
                            return false;
                        }
                        let mut matrix = Vec::with_capacity(total);
                        let rec_len = sz1 + sz2;
                        let mut pos = st_off + 16;
                        for _ in 0..total {
                            let (Some(v1), Some(v2)) = (
                                ValueRecord::read(gpos, pos, vf1),
                                ValueRecord::read(gpos, pos + sz1, vf2),
                            ) else {
                                return false;
                            };
                            matrix.push(PairValue { v1, v2 });
                            pos += rec_len;
                        }
                        pair_subtables.push(PairPosSubtable::Format2 {
                            coverage: cov,
                            class_def1,
                            class_def2,
                            class2_count: c2_n,
                            matrix,
                        });
                    }
                    _ => return false,
                }
            } else {
                let ok = match eff_type {
                    1..=6 => read_u16(gpos, st_off + 2)
                        .is_some_and(|cov_rel| mark_coverage_complex(gpos, st_off + usize::from(cov_rel), complex_gids)),
                    7 => mark_context_subtable_complex(gpos, st_off, false, ascii_gid_set, complex_gids),
                    8 => mark_context_subtable_complex(gpos, st_off, true, ascii_gid_set, complex_gids),
                    _ => false,
                };
                if !ok {
                    return false;
                }
            }
        }
        if !single_map.is_empty() {
            gpos_lookups.push(GposLookup::Single(single_map));
        }
        if !pair_subtables.is_empty() {
            gpos_lookups.push(GposLookup::Pair(pair_subtables));
        }
    }
    true
}

fn parse_legacy_kern(kern: &[u8], out: &mut HashMap<u32, i16>) {
    let Some(version_hi) = read_u16(kern, 0) else {
        return;
    };
    let (mut pos, n_tables, is_apple) = if version_hi == 0 {
        let Some(n) = read_u16(kern, 2) else { return };
        (4usize, usize::from(n), false)
    } else if version_hi == 1 {
        let Some(n) = read_u32(kern, 4) else { return };
        (8usize, n as usize, true)
    } else {
        return;
    };
    for _ in 0..n_tables {
        let (length, is_horizontal_fmt0, pairs_off) = if !is_apple {
            let (Some(len), Some(cov)) = (read_u16(kern, pos + 2), read_u16(kern, pos + 4)) else {
                break;
            };
            let format = cov >> 8;
            let horizontal = (cov & 0x0001) != 0;
            let minimum = (cov & 0x0002) != 0;
            let cross = (cov & 0x0004) != 0;
            (usize::from(len), format == 0 && horizontal && !minimum && !cross, pos + 6)
        } else {
            let (Some(len), Some(cov)) = (read_u32(kern, pos), read_u16(kern, pos + 4)) else {
                break;
            };
            let format = cov & 0x00FF;
            let vertical = (cov & 0x8000) != 0;
            let cross = (cov & 0x4000) != 0;
            let variation = (cov & 0x2000) != 0;
            (len as usize, format == 0 && !vertical && !cross && !variation, pos + 8)
        };
        if length == 0 || pos + length > kern.len() {
            break;
        }
        if is_horizontal_fmt0 {
            if let Some(n_pairs) = read_u16(kern, pairs_off) {
                let base = pairs_off + 8;
                for i in 0..usize::from(n_pairs) {
                    let rec = base + i * 6;
                    if let (Some(left), Some(right), Some(val)) =
                        (read_u16(kern, rec), read_u16(kern, rec + 2), read_i16(kern, rec + 4))
                    {
                        let key = (u32::from(left) << 16) | u32::from(right);
                        *out.entry(key).or_insert(0) = out.get(&key).copied().unwrap_or(0).saturating_add(val);
                    }
                }
            }
        }
        pos += length;
    }
}

impl DirectOtFace {
    pub(crate) fn build(face: &FontFace) -> Option<Self> {
        // Reject AAT morphing/tracking fonts and variable fonts (delegated to ProGpuTextShaper).
        if face.table(tag_u32(*b"morx")).is_some()
            || face.table(tag_u32(*b"mort")).is_some()
            || face.table(tag_u32(*b"trak")).is_some()
            || face.table(tag_u32(*b"fvar")).is_some()
        {
            return None;
        }
        let cmap_bytes = face.table(tag_u32(*b"cmap"))?;
        let hhea_bytes = face.table(tag_u32(*b"hhea"))?;
        let hmtx_bytes = face.table(tag_u32(*b"hmtx"))?;
        let maxp_bytes = face.table(tag_u32(*b"maxp"))?;

        let cmap = DirectCmap::parse(cmap_bytes)?;
        let num_hmetrics = usize::from(read_u16(hhea_bytes, 34)?);
        let num_glyphs = usize::from(read_u16(maxp_bytes, 4)?);
        if num_hmetrics == 0 || num_glyphs == 0 || hmtx_bytes.len() < num_hmetrics * 4 {
            return None;
        }
        let mut advances = Vec::with_capacity(num_glyphs);
        let mut last_adv = 0u16;
        for i in 0..num_hmetrics.min(num_glyphs) {
            last_adv = read_u16(hmtx_bytes, i * 4)?;
            advances.push(last_adv);
        }
        while advances.len() < num_glyphs {
            advances.push(last_adv);
        }

        let mut ascii_gids = [0u16; ASCII_COUNT];
        let mut ascii_advances = [0i32; ASCII_COUNT];
        for i in 0..ASCII_COUNT {
            let gid = cmap.map_codepoint(ASCII_FIRST + i as u32);
            ascii_gids[i] = gid;
            ascii_advances[i] = i32::from(advances.get(usize::from(gid)).copied().unwrap_or(0));
        }

        let ascii_gid_set: HashSet<u16> = ascii_gids.iter().copied().filter(|&g| g != 0).collect();
        let mut complex_gids = HashSet::new();
        let mut ligature_lookups = Vec::new();
        let mut gpos_lookups = Vec::new();
        let mut custom_lang_tags = HashSet::new();
        let mut has_gpos_kern = false;
        let mut eligible = true;
        let supported_scripts = [*b"DFLT", *b"latn", *b"grek", *b"cyrl"];

        if let Some(gsub_bytes) = face.table(tag_u32(*b"GSUB")) {
            collect_custom_lang_tags(gsub_bytes, &supported_scripts, &mut custom_lang_tags);
            if !parse_gsub(gsub_bytes, &ascii_gid_set, &mut complex_gids, &mut ligature_lookups) {
                eligible = false;
            }
        }
        if eligible {
            if let Some(gpos_bytes) = face.table(tag_u32(*b"GPOS")) {
                collect_custom_lang_tags(gpos_bytes, &supported_scripts, &mut custom_lang_tags);
                if !parse_gpos(gpos_bytes, &ascii_gid_set, &mut complex_gids, &mut gpos_lookups, &mut has_gpos_kern) {
                    eligible = false;
                }
            }
        }
        let mut legacy_kern = HashMap::new();
        if eligible && !has_gpos_kern {
            if let Some(kern_bytes) = face.table(tag_u32(*b"kern")) {
                parse_legacy_kern(kern_bytes, &mut legacy_kern);
            }
        }

        // Precompute ASCII fast flags + flat 95x95 ASCII kerning matrix for O(1) L1-resident shaping.
        let mut ascii_fast_flags = [0u8; ASCII_COUNT];
        let mut ascii_fast_advances = ascii_advances;
        let mut can_use_ascii_matrix = eligible;
        for i in 0..ASCII_COUNT {
            let gid = ascii_gids[i];
            if gid != 0 && !complex_gids.contains(&gid) {
                let mut flags = 1u8;
                // Only mark as a pure-ASCII ligature starter when at least one ligature rule
                // starting at `gid` has ALL remaining components in ASCII (so `ccmp` rules like
                // `a + U+0301 -> á` do not prevent pure-ASCII runs from taking the O(1) path).
                let has_ascii_lig = ligature_lookups.iter().any(|l| {
                    l.by_first.get(&gid).is_some_and(|entries| {
                        entries.iter().any(|e| e.components.iter().all(|c| ascii_gid_set.contains(c)))
                    })
                });
                if has_ascii_lig {
                    flags |= 2;
                }
                ascii_fast_flags[i] = flags;
            }
        }
        if can_use_ascii_matrix {
            for lookup in &gpos_lookups {
                if let GposLookup::Single(map) = lookup {
                    for i in 0..ASCII_COUNT {
                        if (ascii_fast_flags[i] & 1) == 0 {
                            continue;
                        }
                        if let Some(&v) = map.get(&ascii_gids[i]) {
                            if v.x_placement != 0 || v.y_placement != 0 || v.y_advance != 0 {
                                can_use_ascii_matrix = false;
                                break;
                            }
                            ascii_fast_advances[i] += i32::from(v.x_advance);
                        }
                    }
                }
                if !can_use_ascii_matrix {
                    break;
                }
            }
        }
        let ascii_kern_matrix = if can_use_ascii_matrix {
            let mut mat = vec![0i16; ASCII_COUNT * ASCII_COUNT];
            let mut ok = true;
            'outer: for a in 0..ASCII_COUNT {
                if (ascii_fast_flags[a] & 1) == 0 {
                    continue;
                }
                let g1 = ascii_gids[a];
                for b in 0..ASCII_COUNT {
                    if (ascii_fast_flags[b] & 1) == 0 {
                        continue;
                    }
                    let g2 = ascii_gids[b];
                    let mut delta: i32 = 0;
                    for lookup in &gpos_lookups {
                        if let GposLookup::Pair(subtables) = lookup {
                            for st in subtables {
                                if let Some(pv) = st.lookup(g1, g2) {
                                    if pv.v1.x_placement != 0
                                        || pv.v1.y_placement != 0
                                        || pv.v1.y_advance != 0
                                        || !pv.v2.is_zero()
                                    {
                                        ok = false;
                                        break 'outer;
                                    }
                                    delta += i32::from(pv.v1.x_advance);
                                    break;
                                }
                            }
                        }
                    }
                    if !legacy_kern.is_empty() {
                        let key = (u32::from(g1) << 16) | u32::from(g2);
                        if let Some(&k) = legacy_kern.get(&key) {
                            delta += i32::from(k);
                        }
                    }
                    if delta < i32::from(i16::MIN) || delta > i32::from(i16::MAX) {
                        ok = false;
                        break 'outer;
                    }
                    mat[a * ASCII_COUNT + b] = delta as i16;
                }
            }
            if ok { Some(mat.into_boxed_slice()) } else { None }
        } else {
            None
        };

        Some(Self {
            eligible,
            cmap,
            ascii_gids,
            ascii_advances,
            ascii_fast_advances,
            ascii_fast_flags,
            ascii_kern_matrix,
            custom_lang_tags,
            advances,
            complex_gids,
            ligature_lookups,
            gpos_lookups,
            legacy_kern,
        })
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn is_eligible(&self) -> bool {
        self.eligible
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn complex_count(&self) -> usize {
        self.complex_gids.len()
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn ligature_lookup_count(&self) -> usize {
        self.ligature_lookups.len()
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn gpos_lookup_count(&self) -> usize {
        self.gpos_lookups.len()
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn complex_ascii_chars(&self) -> String {
        let mut s = String::new();
        for i in 0..ASCII_COUNT {
            let gid = self.ascii_gids[i];
            if gid == 0 || self.complex_gids.contains(&gid) {
                s.push(char::from_u32(ASCII_FIRST + i as u32).unwrap_or('?'));
            }
        }
        s
    }

    #[inline]
    fn map_codepoint(&self, cp: u32) -> u16 {
        if (ASCII_FIRST..=ASCII_LAST).contains(&cp) {
            self.ascii_gids[(cp - ASCII_FIRST) as usize]
        } else {
            self.cmap.map_codepoint(cp)
        }
    }

    #[inline]
    fn advance(&self, gid: u16) -> i32 {
        i32::from(self.advances.get(usize::from(gid)).copied().unwrap_or(0))
    }
}

#[inline]
fn is_safe_direct_bmp(unit: u16) -> bool {
    matches!(
        unit,
        0x0020..=0x007E
            | 0x00A0..=0x00AC
            | 0x00AE..=0x024F
            | 0x0370..=0x03FF
            | 0x0400..=0x04FF
            | 0x2010..=0x2027
            | 0x2030..=0x205E
            | 0x20A0..=0x20CF
            | 0x2190..=0x22FF
    )
}

#[derive(Default)]
struct ShapeCacheEntry {
    hash: u64,
    typeface_id: u64,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    text: Vec<u16>,
    glyphs: Vec<GlyphInfo>,
}

#[derive(Clone, Copy)]
struct WorkingGlyph {
    gid: u16,
    cluster: i32,
    advance_x: i32,
    offset_x: i32,
    offset_y: i32,
}

#[derive(Default)]
struct DirectBuffers {
    work: Vec<WorkingGlyph>,
    next_work: Vec<WorkingGlyph>,
    shape_cache: Vec<ShapeCacheEntry>,
    faces: HashMap<u64, Option<Rc<DirectOtFace>>>,
}

#[inline]
fn direct_cache_hash(
    typeface_id: u64,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    text: &[u16],
) -> u64 {
    let mut h = typeface_id
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ font_size_bits.rotate_left(13)
        ^ letter_spacing_bits.rotate_left(29)
        ^ u64::from(bidi_level as u8);
    for &unit in text {
        h = (h ^ u64::from(unit)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    }
    (h ^ (h >> 32)) | 1
}

ferroui_rendering_contracts::ferro_thread_local! {
    static DIRECT_BUFFERS: RefCell<DirectBuffers> = RefCell::new(DirectBuffers::default());
}

/// Pure-Rust Direct OpenType text shaper using SFNT `cmap`/`hmtx`/`GSUB`/`GPOS`/`kern` directly,
/// with automatic complex-script fallback to [`ProGpuTextShaper`].
#[derive(Default)]
pub struct DirectOpenTypeTextShaper {
    fallback: ProGpuTextShaper,
}

impl DirectOpenTypeTextShaper {
    /// Creates a new pure-Rust Direct OpenType text shaper.
    pub fn new() -> Self {
        Self { fallback: ProGpuTextShaper::new() }
    }

    /// Returns cumulative shaping telemetry counters.
    pub fn stats() -> DirectOtStats {
        DirectOtStats {
            cache_hits: STAT_CACHE_HITS.load(Ordering::Relaxed),
            direct_hits: STAT_DIRECT_HITS.load(Ordering::Relaxed),
            fallback_hits: STAT_FALLBACK_HITS.load(Ordering::Relaxed),
            ligatures_applied: STAT_LIGATURES_APPLIED.load(Ordering::Relaxed),
            kerns_applied: STAT_KERNS_APPLIED.load(Ordering::Relaxed),
        }
    }

    /// Resets telemetry counters.
    pub fn reset_stats() {
        STAT_CACHE_HITS.store(0, Ordering::Relaxed);
        STAT_DIRECT_HITS.store(0, Ordering::Relaxed);
        STAT_FALLBACK_HITS.store(0, Ordering::Relaxed);
        STAT_LIGATURES_APPLIED.store(0, Ordering::Relaxed);
        STAT_KERNS_APPLIED.store(0, Ordering::Relaxed);
    }

    /// Shapes text bypassing the 2048-slot run cache (for pure-engine microbenchmarking).
    pub fn shape_text_uncached(&self, text: &ReadOnlyMemory<u16>, options: &TextShaperOptions) -> Rc<ShapedBuffer> {
        self.shape_inner(text, options, false)
    }

    fn shape_inner(&self, text: &ReadOnlyMemory<u16>, options: &TextShaperOptions, use_cache: bool) -> Rc<ShapedBuffer> {
        let glyph_typeface = options.glyph_typeface();
        let font_rendering_em_size = options.font_rendering_em_size();
        let bidi_level = options.bidi_level();
        if text.is_empty() {
            return ShapedBuffer::new(text.clone(), 0, glyph_typeface.clone(), font_rendering_em_size, bidi_level);
        }

        let text_shaper_typeface = glyph_typeface.text_shaper_typeface();
        let Some(typeface) = text_shaper_typeface.as_any().downcast_ref::<ProGpuShaperTypeface>() else {
            STAT_FALLBACK_HITS.fetch_add(1, Ordering::Relaxed);
            return self.fallback.shape_text(text, options);
        };
        let units_per_em = typeface.units_per_em();
        if units_per_em <= 0.0 || !typeface.coordinates().is_empty() {
            STAT_FALLBACK_HITS.fetch_add(1, Ordering::Relaxed);
            return self.fallback.shape_text(text, options);
        }

        let (containing_text, start): (&[u16], usize) = match text.owner() {
            Some(owner) => (owner, text.offset_in_owner()),
            None => (text.span(), 0),
        };
        let end = start + text.len();
        let has_features = options.font_features().is_some_and(|f| !f.is_empty());

        // Only take the direct pure-Rust path for uncontextualized LTR runs with default features.
        if start != 0
            || end != containing_text.len()
            || (bidi_level & 1) != 0
            || has_features
            || options.produce_concat_flags()
        {
            STAT_FALLBACK_HITS.fetch_add(1, Ordering::Relaxed);
            return self.fallback.shape_text(text, options);
        }

        // Any glyph covered by a language-specific `locl` lookup (in any LangSys) is already
        // marked in `complex_gids`, so locale-sensitive glyphs fall back automatically while
        // non-locale-sensitive characters run directly for all locales.
        let Some(face_arc) = typeface.face() else {
            STAT_FALLBACK_HITS.fetch_add(1, Ordering::Relaxed);
            return self.fallback.shape_text(text, options);
        };

        let slice = &containing_text[start..end];
        let font_size_bits = font_rendering_em_size.to_bits();
        let letter_spacing = options.letter_spacing();
        let letter_spacing_bits = letter_spacing.to_bits();
        let typeface_id = typeface.id();
        let face_id = face_arc.id();
        let explicit_lang_tag = options
            .culture()
            .and_then(|c| bcp47_to_ot_lang_tag(c.id.language.as_str()));
        let can_cache_this =
            use_cache && slice.len() <= SHAPE_CACHE_MAX_LEN && options.culture().is_none() && !slice.contains(&0x0009);
        let mut fallback_cache_slot: Option<(usize, u64)> = None;

        let direct_result = DIRECT_BUFFERS.with(|cell| -> Option<Rc<ShapedBuffer>> {
            let mut bufs = cell.borrow_mut();

            // 1. Optional 2048-slot run cache.
            let cache_slot = if can_cache_this {
                let hash = direct_cache_hash(typeface_id, font_size_bits, letter_spacing_bits, bidi_level, slice);
                if bufs.shape_cache.is_empty() {
                    bufs.shape_cache.resize_with(SHAPE_CACHE_MASK + 1, ShapeCacheEntry::default);
                }
                let slot = (hash as usize) & SHAPE_CACHE_MASK;
                let entry = &bufs.shape_cache[slot];
                if entry.hash == hash
                    && entry.typeface_id == typeface_id
                    && entry.font_size_bits == font_size_bits
                    && entry.letter_spacing_bits == letter_spacing_bits
                    && entry.bidi_level == bidi_level
                    && entry.text.as_slice() == slice
                {
                    let shaped = ShapedBuffer::new(
                        text.clone(),
                        entry.glyphs.len(),
                        glyph_typeface.clone(),
                        font_rendering_em_size,
                        bidi_level,
                    );
                    for (i, &info) in entry.glyphs.iter().enumerate() {
                        shaped.set(i, info);
                    }
                    STAT_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
                    return Some(shaped);
                }
                fallback_cache_slot = Some((slot, hash));
                Some((slot, hash))
            } else {
                None
            };

            // 2. Get or compile DirectOtFace once per FontFace.
            let ot_face = bufs
                .faces
                .entry(face_id)
                .or_insert_with(|| DirectOtFace::build(face_arc).map(Rc::new))
                .clone()?;
            if !ot_face.eligible {
                return None;
            }
            if let Some(tag) = explicit_lang_tag {
                if ot_face.custom_lang_tags.contains(&tag) {
                    return None;
                }
            }

            // 2b. Ultra-fast single-pass pure-ASCII path using precomputed L1-resident 95x95
            //     GPOS/kern delta matrix (zero `work` buffer, zero HashMap/binary-search lookups).
            if let Some(ref kern_matrix) = ot_face.ascii_kern_matrix {
                let mut pure_ascii_no_lig = true;
                for &unit in slice {
                    if unit < ASCII_FIRST as u16 || unit > ASCII_LAST as u16 {
                        pure_ascii_no_lig = false;
                        break;
                    }
                    if ot_face.ascii_fast_flags[(unit - ASCII_FIRST as u16) as usize] != 1 {
                        pure_ascii_no_lig = false;
                        break;
                    }
                }
                if pure_ascii_no_lig {
                    let len = slice.len();
                    let text_scale = font_rendering_em_size / units_per_em;
                    let shaped = ShapedBuffer::new(
                        text.clone(),
                        len,
                        glyph_typeface.clone(),
                        font_rendering_em_size,
                        bidi_level,
                    );
                    let mut kerns_applied = 0u64;
                    let mut cur = (slice[0] - ASCII_FIRST as u16) as usize;
                    for i in 0..len {
                        let mut adv = ot_face.ascii_fast_advances[cur];
                        if i + 1 < len {
                            let next = (slice[i + 1] - ASCII_FIRST as u16) as usize;
                            let k = kern_matrix[cur * ASCII_COUNT + next];
                            if k != 0 {
                                adv += i32::from(k);
                                kerns_applied += 1;
                            }
                            shaped.set(
                                i,
                                GlyphInfo::new(
                                    ot_face.ascii_gids[cur],
                                    i as i32,
                                    f64::from(adv) * text_scale + letter_spacing,
                                ),
                            );
                            cur = next;
                        } else {
                            shaped.set(
                                i,
                                GlyphInfo::new(
                                    ot_face.ascii_gids[cur],
                                    i as i32,
                                    f64::from(adv) * text_scale + letter_spacing,
                                ),
                            );
                        }
                    }
                    if kerns_applied != 0 {
                        STAT_KERNS_APPLIED.fetch_add(kerns_applied, Ordering::Relaxed);
                    }
                    if let Some((slot, hash)) = cache_slot {
                        let entry = &mut bufs.shape_cache[slot];
                        entry.hash = hash;
                        entry.typeface_id = typeface_id;
                        entry.font_size_bits = font_size_bits;
                        entry.letter_spacing_bits = letter_spacing_bits;
                        entry.bidi_level = bidi_level;
                        entry.text.clear();
                        entry.text.extend_from_slice(slice);
                        entry.glyphs.clear();
                        entry.glyphs.reserve(len);
                        for i in 0..len {
                            entry.glyphs.push(shaped.get(i));
                        }
                    }
                    STAT_DIRECT_HITS.fetch_add(1, Ordering::Relaxed);
                    return Some(shaped);
                }
            }

            // 3. Map UTF-16 -> glyphs and check safety.
            let DirectBuffers { work, next_work, shape_cache, .. } = &mut *bufs;
            work.clear();
            work.reserve(slice.len());
            let has_complex = !ot_face.complex_gids.is_empty();
            for (idx, &unit) in slice.iter().enumerate() {
                let cp = u32::from(unit);
                let (gid, adv) = if (ASCII_FIRST..=ASCII_LAST).contains(&cp) {
                    let ai = (cp - ASCII_FIRST) as usize;
                    (ot_face.ascii_gids[ai], ot_face.ascii_advances[ai])
                } else {
                    if !is_safe_direct_bmp(unit) {
                        return None;
                    }
                    let gid = ot_face.map_codepoint(cp);
                    (gid, ot_face.advance(gid))
                };
                if gid == 0 || (has_complex && ot_face.complex_gids.contains(&gid)) {
                    return None;
                }
                work.push(WorkingGlyph {
                    gid,
                    cluster: idx as i32,
                    advance_x: adv,
                    offset_x: 0,
                    offset_y: 0,
                });
            }

            // 4. Apply GSUB Lookup Type 4 ligatures (`liga`/`clig`) in lookup order.
            let mut lig_applied = 0u64;
            for lookup in &ot_face.ligature_lookups {
                let mut i = 0usize;
                let mut any_matched = false;
                while i < work.len() {
                    if let Some(cands) = lookup.by_first.get(&work[i].gid) {
                        let mut matched: Option<(usize, u16)> = None;
                        for cand in cands {
                            let need = cand.components.len();
                            if i + 1 + need <= work.len() {
                                let mut all_eq = true;
                                for (k, &comp_gid) in cand.components.iter().enumerate() {
                                    if work[i + 1 + k].gid != comp_gid {
                                        all_eq = false;
                                        break;
                                    }
                                }
                                if all_eq {
                                    matched = Some((need, cand.ligature_gid));
                                    break;
                                }
                            }
                        }
                        if let Some((need, lig_gid)) = matched {
                            if !any_matched {
                                next_work.clear();
                                next_work.extend_from_slice(&work[..i]);
                                any_matched = true;
                            }
                            if has_complex && ot_face.complex_gids.contains(&lig_gid) {
                                return None;
                            }
                            next_work.push(WorkingGlyph {
                                gid: lig_gid,
                                cluster: work[i].cluster,
                                advance_x: ot_face.advance(lig_gid),
                                offset_x: 0,
                                offset_y: 0,
                            });
                            lig_applied += 1;
                            i += 1 + need;
                            continue;
                        }
                    }
                    if any_matched {
                        next_work.push(work[i]);
                    }
                    i += 1;
                }
                if any_matched {
                    std::mem::swap(work, next_work);
                }
            }
            if lig_applied != 0 {
                STAT_LIGATURES_APPLIED.fetch_add(lig_applied, Ordering::Relaxed);
            }

            // 5. Apply GPOS SinglePos & PairPos (Format 1 exact pairs & Format 2 class kerning)
            //    or legacy `kern` Format 0.
            let mut kerns_applied = 0u64;
            let len = work.len();
            for lookup in &ot_face.gpos_lookups {
                match lookup {
                    GposLookup::Single(map) => {
                        for g in work.iter_mut() {
                            if let Some(&v) = map.get(&g.gid) {
                                if v.y_advance != 0 {
                                    return None;
                                }
                                g.advance_x += i32::from(v.x_advance);
                                g.offset_x += i32::from(v.x_placement);
                                g.offset_y -= i32::from(v.y_placement);
                            }
                        }
                    }
                    GposLookup::Pair(subtables) => {
                        let mut i = 0usize;
                        while i + 1 < len {
                            let g1 = work[i].gid;
                            let g2 = work[i + 1].gid;
                            let mut applied_v2 = false;
                            for st in subtables {
                                if let Some(pv) = st.lookup(g1, g2) {
                                    if pv.v1.y_advance != 0 || pv.v2.y_advance != 0 {
                                        return None;
                                    }
                                    if !pv.v1.is_zero() {
                                        work[i].advance_x += i32::from(pv.v1.x_advance);
                                        work[i].offset_x += i32::from(pv.v1.x_placement);
                                        work[i].offset_y -= i32::from(pv.v1.y_placement);
                                        kerns_applied += 1;
                                    }
                                    if !pv.v2.is_zero() {
                                        work[i + 1].advance_x += i32::from(pv.v2.x_advance);
                                        work[i + 1].offset_x += i32::from(pv.v2.x_placement);
                                        work[i + 1].offset_y -= i32::from(pv.v2.y_placement);
                                        applied_v2 = true;
                                        kerns_applied += 1;
                                    }
                                    break;
                                }
                            }
                            // Per OpenType spec, PairPos advances by 2 when valueRecord2 is non-zero.
                            i += if applied_v2 { 2 } else { 1 };
                        }
                    }
                }
            }
            if !ot_face.legacy_kern.is_empty() && len > 1 {
                for i in 0..len - 1 {
                    let key = (u32::from(work[i].gid) << 16) | u32::from(work[i + 1].gid);
                    if let Some(&delta) = ot_face.legacy_kern.get(&key) {
                        if delta != 0 {
                            work[i].advance_x += i32::from(delta);
                            kerns_applied += 1;
                        }
                    }
                }
            }
            if kerns_applied != 0 {
                STAT_KERNS_APPLIED.fetch_add(kerns_applied, Ordering::Relaxed);
            }

            // 6. Emit ShapedBuffer.
            let text_scale = font_rendering_em_size / units_per_em;
            let shaped = ShapedBuffer::new(
                text.clone(),
                len,
                glyph_typeface.clone(),
                font_rendering_em_size,
                bidi_level,
            );
            for (i, g) in work.iter().enumerate() {
                let advance = f64::from(g.advance_x) * text_scale + letter_spacing;
                let offset = Vector::new(f64::from(g.offset_x) * text_scale, f64::from(g.offset_y) * text_scale);
                shaped.set(i, GlyphInfo::with_offset(g.gid, g.cluster, advance, offset));
            }

            if let Some((slot, hash)) = cache_slot {
                let entry = &mut shape_cache[slot];
                entry.hash = hash;
                entry.typeface_id = typeface_id;
                entry.font_size_bits = font_size_bits;
                entry.letter_spacing_bits = letter_spacing_bits;
                entry.bidi_level = bidi_level;
                entry.text.clear();
                entry.text.extend_from_slice(slice);
                entry.glyphs.clear();
                entry.glyphs.reserve(len);
                for i in 0..len {
                    entry.glyphs.push(shaped.get(i));
                }
            }
            STAT_DIRECT_HITS.fetch_add(1, Ordering::Relaxed);
            Some(shaped)
        });

        match direct_result {
            Some(buf) => buf,
            None => {
                STAT_FALLBACK_HITS.fetch_add(1, Ordering::Relaxed);
                let buf = self.fallback.shape_text(text, options);
                if let Some((slot, hash)) = fallback_cache_slot {
                    DIRECT_BUFFERS.with(|cell| {
                        let mut bufs = cell.borrow_mut();
                        if slot < bufs.shape_cache.len() {
                            let entry = &mut bufs.shape_cache[slot];
                            entry.hash = hash;
                            entry.typeface_id = typeface_id;
                            entry.font_size_bits = font_size_bits;
                            entry.letter_spacing_bits = letter_spacing_bits;
                            entry.bidi_level = bidi_level;
                            entry.text.clear();
                            entry.text.extend_from_slice(slice);
                            entry.glyphs.clear();
                            let infos = buf.glyph_infos();
                            entry.glyphs.extend_from_slice(&infos);
                        }
                    });
                }
                buf
            }
        }
    }
}

impl ITextShaperImpl for DirectOpenTypeTextShaper {
    fn shape_text(&self, text: &ReadOnlyMemory<u16>, options: &TextShaperOptions) -> Rc<ShapedBuffer> {
        self.shape_inner(text, options, true)
    }

    fn create_typeface(&self, glyph_typeface: &GlyphTypeface) -> Rc<dyn ITextShaperTypeface> {
        self.fallback.create_typeface(glyph_typeface)
    }
}
