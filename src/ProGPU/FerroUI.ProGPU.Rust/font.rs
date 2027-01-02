//! Pure-Rust font stack powered by `progpu::font::SfntFace`, `progpu::font::outline_weight`,
//! and `progpu::text::native_font_catalog::NativeSystemFontCatalog` (zero C++ FFI).

use crate::native_abi::progpu::{
    progpu_native_glyph_outline_key, progpu_native_path_segment, progpu_native_point,
    PROGPU_NATIVE_PATH_SEGMENT_LINE, PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC,
};
use progpu::font::{embolden_outline, OutlineGrowth, SfntFace, Tag};
use progpu::native_scene::wire;
use progpu::path::Segment;
use progpu::text::{
    native_font_catalog::NativeSystemFontCatalog,
    native_font_provider::{
        NativeFontProviderSlant, NativeFontStyleRequest, NativeFontStyleVariation,
    },
};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Default)]
struct GlyphKeyHasher(u64);

impl Hasher for GlyphKeyHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h ^ u64::from(b)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        self.0 = h;
    }
    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.0 = (self.0 ^ u64::from(i)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0 ^ u64::from(i)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type FastGlyphMap<K, V> = HashMap<K, V, BuildHasherDefault<GlyphKeyHasher>>;

static NEXT_FACE_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_INSTANCE: AtomicU64 = AtomicU64::new(1);

pub(crate) const OBLIQUE_SKEW: f32 = 0.3;
pub(crate) const WEIGHT_STEPS_PER_EM: f32 = 4096.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FaceStyle {
    pub weight: i32,
    pub width: i32,
    pub italic: bool,
}

impl FaceStyle {
    fn to_request(self) -> NativeFontStyleRequest {
        NativeFontStyleRequest {
            weight: self.weight,
            width: self.width,
            slant: if self.italic {
                NativeFontProviderSlant::Italic
            } else {
                NativeFontProviderSlant::Normal
            },
            optical_size_fixed: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AppliedAxes(u32);

impl AppliedAxes {
    pub fn weight(self) -> bool {
        self.0 & 1 != 0
    }
    pub fn width(self) -> bool {
        self.0 & 2 != 0
    }
    pub fn italic(self) -> bool {
        self.0 & 4 != 0
    }
    pub fn oblique(self) -> bool {
        self.0 & 8 != 0
    }
    pub fn slant(self) -> bool {
        self.0 & (4 | 8) != 0
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GlyphOutline {
    pub segments: Vec<progpu_native_path_segment>,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

pub(crate) struct KeptOutline {
    outline: GlyphOutline,
    key: progpu_native_glyph_outline_key,
    logged: AtomicBool,
}

impl KeptOutline {
    pub fn key(&self) -> progpu_native_glyph_outline_key {
        self.key
    }
    pub fn drawable(&self) -> bool {
        !self.outline.segments.is_empty()
            && self.outline.max_x > self.outline.min_x
            && self.outline.max_y > self.outline.min_y
    }
    pub(crate) fn logged(&self) -> &AtomicBool {
        &self.logged
    }
}

impl Deref for KeptOutline {
    type Target = GlyphOutline;
    fn deref(&self) -> &GlyphOutline {
        &self.outline
    }
}

struct Instance {
    number: u64,
    glyphs: FastGlyphMap<(u16, u16), crate::cache_budget::LruEntry<Option<Arc<KeptOutline>>>>,
}

#[derive(Default)]
struct OutlineCache {
    default: Option<Instance>,
    varied: HashMap<Box<[i16]>, Instance>,
}

impl OutlineCache {
    #[inline]
    fn get(&self, coordinates: &[i16]) -> Option<&Instance> {
        if coordinates.is_empty() {
            self.default.as_ref()
        } else {
            self.varied.get(coordinates)
        }
    }

    #[inline]
    fn get_or_insert(&mut self, coordinates: &[i16]) -> &mut Instance {
        if coordinates.is_empty() {
            self.default.get_or_insert_with(|| Instance {
                number: NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed),
                glyphs: FastGlyphMap::default(),
            })
        } else {
            if !self.varied.contains_key(coordinates) {
                self.varied.insert(
                    coordinates.into(),
                    Instance {
                        number: NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed),
                        glyphs: FastGlyphMap::default(),
                    },
                );
            }
            self.varied.get_mut(coordinates).unwrap()
        }
    }

    #[inline]
    fn values(&self) -> impl Iterator<Item = &Instance> {
        self.default.iter().chain(self.varied.values())
    }
}

#[derive(Clone, Copy)]
struct FaceMetrics {
    units_per_em: u16,
    ascender: i16,
    descender: i16,
    glyph_count: u16,
    weight: u16,
    width: u16,
    italic: bool,
    variation_axis_count: u16,
}

/// Pure-Rust font face backed by `progpu::font::SfntFace`.
pub(crate) struct FontFace {
    sfnt: SfntFace,
    id: u64,
    metrics: FaceMetrics,
    design_box: [f32; 4],
    has_sbix: bool,
    has_cbdt: bool,
    has_colr: bool,
    outlines: Mutex<OutlineCache>,
    bitmap_glyphs: Mutex<BitmapGlyphCache>,
}

type BitmapGlyphCache =
    FastGlyphMap<(u16, u16), crate::cache_budget::LruEntry<Option<Arc<crate::color_glyph::BitmapGlyph>>>>;

fn seg_to_abi(s: Segment) -> progpu_native_path_segment {
    progpu_native_path_segment {
        p0: progpu_native_point {
            x: s.points[0][0],
            y: s.points[0][1],
        },
        p1: progpu_native_point {
            x: s.points[1][0],
            y: s.points[1][1],
        },
        p2: progpu_native_point {
            x: s.points[2][0],
            y: s.points[2][1],
        },
        p3: progpu_native_point {
            x: s.points[3][0],
            y: s.points[3][1],
        },
        kind: s.kind,
        pad0: s.parameters[0],
        pad1: s.parameters[1],
        pad2: s.parameters[2],
    }
}

fn abi_to_wire(s: progpu_native_path_segment) -> wire::PathSegment {
    wire::PathSegment {
        p0: wire::Point { x: s.p0.x, y: s.p0.y },
        p1: wire::Point { x: s.p1.x, y: s.p1.y },
        p2: wire::Point { x: s.p2.x, y: s.p2.y },
        p3: wire::Point { x: s.p3.x, y: s.p3.y },
        kind: s.kind,
        pad0: s.pad0,
        pad1: s.pad1,
        pad2: s.pad2,
    }
}

fn wire_to_abi(s: wire::PathSegment) -> progpu_native_path_segment {
    progpu_native_path_segment {
        p0: progpu_native_point { x: s.p0.x, y: s.p0.y },
        p1: progpu_native_point { x: s.p1.x, y: s.p1.y },
        p2: progpu_native_point { x: s.p2.x, y: s.p2.y },
        p3: progpu_native_point { x: s.p3.x, y: s.p3.y },
        kind: s.kind,
        pad0: s.pad0,
        pad1: s.pad1,
        pad2: s.pad2,
    }
}

fn compute_bounds(segments: &[progpu_native_path_segment]) -> [f32; 4] {
    if segments.is_empty() {
        return [0.0; 4];
    }
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for seg in segments {
        let used = if seg.kind == PROGPU_NATIVE_PATH_SEGMENT_LINE {
            2
        } else if seg.kind == PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC {
            3
        } else {
            4
        };
        for p in [seg.p0, seg.p1, seg.p2, seg.p3].into_iter().take(used) {
            b[0] = b[0].min(p.x);
            b[1] = b[1].min(p.y);
            b[2] = b[2].max(p.x);
            b[3] = b[3].max(p.y);
        }
    }
    b
}

impl FontFace {
    pub(crate) fn from_sfnt(sfnt: SfntFace) -> Option<Arc<FontFace>> {
        let head = sfnt.header_metrics()?;
        let hhea = sfnt.horizontal_header_metrics()?;
        let glyph_count = sfnt.glyph_count()?;
        let style = sfnt.native_face_style();
        let axis_count = sfnt.variation_axis_count().unwrap_or(0);
        let metrics = FaceMetrics {
            units_per_em: head.units_per_em,
            ascender: hhea.ascender,
            descender: hhea.descender,
            glyph_count,
            weight: style.weight,
            width: style.width,
            italic: style.italic,
            variation_axis_count: axis_count,
        };
        let mut face = FontFace {
            sfnt,
            id: NEXT_FACE_ID.fetch_add(1, Ordering::Relaxed),
            metrics,
            design_box: [0.0; 4],
            has_sbix: false,
            has_cbdt: false,
            has_colr: false,
            outlines: Mutex::new(OutlineCache::default()),
            bitmap_glyphs: Mutex::new(FastGlyphMap::default()),
        };
        face.design_box = face.read_design_box();
        let (has_sbix, has_cbdt, has_colr) = crate::color_glyph::detect_color_tables(&face);
        face.has_sbix = has_sbix;
        face.has_cbdt = has_cbdt;
        face.has_colr = has_colr;
        Some(Arc::new(face))
    }

    pub fn from_shared_bytes(bytes: Arc<[u8]>, face_index: u32) -> Option<Arc<FontFace>> {
        let sfnt = SfntFace::new(bytes, face_index).ok()?;
        Self::from_sfnt(sfnt)
    }

    pub fn from_bytes(bytes: &[u8], face_index: u32) -> Option<Arc<FontFace>> {
        Self::from_shared_bytes(Arc::from(bytes), face_index)
    }

    pub(crate) fn sfnt(&self) -> &SfntFace {
        &self.sfnt
    }

    fn read_design_box(&self) -> [f32; 4] {
        let read = |table: &[u8], offset: usize| {
            table
                .get(offset..offset + 2)
                .map(|b| f32::from(i16::from_be_bytes([b[0], b[1]])))
        };
        let stated = self
            .table(u32::from_be_bytes(*b"head"))
            .and_then(|head| Some([read(head, 36)?, read(head, 38)?, read(head, 40)?, read(head, 42)?]));
        match stated {
            Some(s) if s[2] > s[0] && s[3] > s[1] => s,
            _ => [
                0.0,
                f32::from(self.metrics.descender),
                f32::from(self.metrics.units_per_em),
                f32::from(self.metrics.ascender),
            ],
        }
    }

    pub fn design_box(&self) -> [f32; 4] {
        self.design_box
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn units_per_em(&self) -> u16 {
        self.metrics.units_per_em
    }

    pub fn ascender(&self) -> i16 {
        self.metrics.ascender
    }

    pub fn descender(&self) -> i16 {
        self.metrics.descender
    }

    #[inline]
    pub fn has_sbix(&self) -> bool {
        self.has_sbix
    }

    #[inline]
    pub fn has_cbdt(&self) -> bool {
        self.has_cbdt
    }

    #[inline]
    pub fn has_colr(&self) -> bool {
        self.has_colr
    }

    #[inline]
    pub fn has_color_tables(&self) -> bool {
        self.has_sbix || self.has_cbdt || self.has_colr
    }

    pub(crate) fn bitmap_glyph(
        &self,
        glyph: u16,
        target_ppem: f32,
    ) -> Option<Arc<crate::color_glyph::BitmapGlyph>> {
        if !(self.has_sbix || self.has_cbdt) {
            return None;
        }
        let strike_key = crate::color_glyph::select_strike_ppem(self, target_ppem)?;
        {
            let cache = self
                .bitmap_glyphs
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if let Some(entry) = cache.get(&(strike_key, glyph)) {
                entry.touch();
                return entry.value.clone();
            }
        }
        let decoded = crate::color_glyph::decode_bitmap_glyph(self, glyph, target_ppem);
        let mut cache = self
            .bitmap_glyphs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        crate::cache_budget::evict_lru_to_cap(&mut cache, crate::cache_budget::MAX_COLOR_BITMAP_GLYPH_ENTRIES);
        cache
            .entry((strike_key, glyph))
            .or_insert_with(|| crate::cache_budget::LruEntry::new(decoded.clone()))
            .value
            .clone()
    }

    pub(crate) fn colr_layers(&self, glyph: u16) -> Option<Vec<crate::color_glyph::ColrLayer>> {
        if !self.has_colr {
            return None;
        }
        crate::color_glyph::colr_v0_layers(self, glyph)
    }

    pub fn glyph_count(&self) -> u16 {
        self.metrics.glyph_count
    }

    pub fn weight(&self) -> u16 {
        self.metrics.weight
    }

    pub fn width(&self) -> u16 {
        self.metrics.width
    }

    pub fn italic(&self) -> bool {
        self.metrics.italic
    }

    pub fn axis_count(&self) -> usize {
        usize::from(self.metrics.variation_axis_count)
    }

    pub fn data(&self) -> (&[u8], u32) {
        (self.sfnt.data(), self.sfnt.face_index())
    }

    pub fn table(&self, tag: u32) -> Option<&[u8]> {
        self.sfnt.table(Tag(tag)).map(|t| t.bytes)
    }

    pub fn name(&self, name_id: u16) -> Option<String> {
        self.sfnt
            .native_name(name_id)
            .ok()
            .flatten()
            .filter(|s| !s.is_empty())
    }

    pub fn resolve_style(&self, style: FaceStyle) -> (Vec<i16>, AppliedAxes) {
        let axis_count = self.axis_count();
        if axis_count == 0 {
            return (Vec::new(), AppliedAxes::default());
        }
        let req = style.to_request();
        let Ok(n) = self.sfnt.native_style_variation_count(req) else {
            return (Vec::new(), AppliedAxes::default());
        };
        let mut vars = vec![NativeFontStyleVariation::default(); usize::from(n)];
        if self.sfnt.native_style_variations_into(req, &mut vars).is_err() {
            return (Vec::new(), AppliedAxes::default());
        }
        let mut coords = vec![0i16; axis_count];
        let mut applied = 0u32;
        for v in &vars {
            if let Some(slot) = coords.get_mut(usize::from(v.axis_index)) {
                *slot = v.normalized;
            }
            match v.tag.bytes() {
                [b'w', b'g', b'h', b't'] => applied |= 1,
                [b'w', b'd', b't', b'h'] => applied |= 2,
                [b'i', b't', b'a', b'l'] => applied |= 4,
                [b's', b'l', b'n', b't'] => applied |= 8,
                _ => {}
            }
        }
        (coords, AppliedAxes(applied))
    }

    pub fn outline(&self, glyph: u16, coordinates: &[i16]) -> Option<GlyphOutline> {
        if glyph >= self.metrics.glyph_count {
            return None;
        }
        // Try TrueType (glyf + optional gvar), then CFF2, then CFF1.
        let segments: Vec<progpu_native_path_segment> = if self.sfnt.table(Tag::new(*b"glyf")).is_some() {
            let varied = !coordinates.is_empty() && coordinates.iter().any(|&c| c != 0);
            if varied {
                let out = self.sfnt.varied_glyph_outline(glyph, coordinates).ok()?;
                out.segments().iter().copied().map(seg_to_abi).collect()
            } else {
                let out = self.sfnt.glyph_outline(glyph).ok()?;
                out.segments().iter().copied().map(seg_to_abi).collect()
            }
        } else if self.sfnt.table(Tag::new(*b"CFF2")).is_some() {
            let cff2 = self.sfnt.cff2(self.metrics.glyph_count).ok()?;
            let out = cff2.outline(u32::from(glyph), coordinates).ok()?;
            out.segments().iter().copied().map(seg_to_abi).collect()
        } else if self.sfnt.table(Tag::new(*b"CFF ")).is_some() {
            let cff1 = self.sfnt.cff1(self.metrics.glyph_count).ok()?;
            let out = cff1.outline(u32::from(glyph)).ok()?;
            out.segments().iter().copied().map(seg_to_abi).collect()
        } else {
            return None;
        };
        let b = compute_bounds(&segments);
        Some(GlyphOutline {
            segments,
            min_x: b[0],
            min_y: b[1],
            max_x: b[2],
            max_y: b[3],
        })
    }

    pub fn cached_outline(
        &self,
        glyph: u16,
        coordinates: &[i16],
        weight: u8,
        oblique: bool,
    ) -> Option<Arc<KeptOutline>> {
        let variant = u16::from(weight) | (u16::from(oblique) << 8);
        let mut outlines = self.outlines.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(found) = outlines
            .get(coordinates)
            .and_then(|instance| instance.glyphs.get(&(glyph, variant)))
        {
            found.touch();
            return found.value.clone();
        }
        let outline = self.outline(glyph, coordinates).map(|mut outline| {
            if weight != 0 && !outline.segments.is_empty() {
                let distance =
                    f32::from(weight) * f32::from(self.units_per_em().max(1)) / WEIGHT_STEPS_PER_EM;
                let growth = OutlineGrowth {
                    left: distance,
                    bottom: 0.0,
                    right: distance,
                    top: 2.0 * distance,
                };
                let wire_segs: Vec<wire::PathSegment> =
                    outline.segments.iter().copied().map(abi_to_wire).collect();
                if let Ok(Some(grown)) = embolden_outline(&wire_segs, growth) {
                    if !grown.is_empty() {
                        outline.segments = grown.into_iter().map(wire_to_abi).collect();
                        let b = compute_bounds(&outline.segments);
                        (outline.min_x, outline.min_y, outline.max_x, outline.max_y) =
                            (b[0], b[1], b[2], b[3]);
                    }
                }
            }
            if oblique && !outline.segments.is_empty() {
                shear(&mut outline, OBLIQUE_SKEW);
            }
            outline
        });
        let instance = outlines.get_or_insert(coordinates);
        crate::cache_budget::evict_lru_to_cap(&mut instance.glyphs, crate::cache_budget::MAX_GLYPH_CACHE_ENTRIES);
        let key = progpu_native_glyph_outline_key {
            face: instance.number,
            glyph: u32::from(glyph),
            variant: u32::from(variant),
        };
        let outline = outline.map(|outline| {
            Arc::new(KeptOutline {
                outline,
                key,
                logged: AtomicBool::new(false),
            })
        });
        instance
            .glyphs
            .insert((glyph, variant), crate::cache_budget::LruEntry::new(outline.clone()));
        outline
    }

    pub(crate) fn trim_cached_glyphs(&self) {
        if let Ok(mut outlines) = self.outlines.lock() {
            if let Some(default) = outlines.default.as_mut() {
                crate::cache_budget::evict_lru_to_cap(
                    &mut default.glyphs,
                    crate::cache_budget::MAX_GLYPH_CACHE_ENTRIES / 4,
                );
            }
            for instance in outlines.varied.values_mut() {
                crate::cache_budget::evict_lru_to_cap(
                    &mut instance.glyphs,
                    crate::cache_budget::MAX_GLYPH_CACHE_ENTRIES / 4,
                );
            }
        }
        if let Ok(mut bitmaps) = self.bitmap_glyphs.lock() {
            bitmaps.clear();
            bitmaps.shrink_to_fit();
        }
    }

    pub(crate) fn resolve_outline_keys(
        &self,
        glyphs: &[u16],
        coordinates: &[i16],
        weight: u8,
        oblique: bool,
        out: &mut Vec<Option<progpu_native_glyph_outline_key>>,
    ) {
        out.clear();
        out.reserve(glyphs.len());
        let variant = u16::from(weight) | (u16::from(oblique) << 8);
        let mut to_register: Vec<Arc<KeptOutline>> = Vec::new();
        {
            let outlines = self.outlines.lock().unwrap_or_else(|p| p.into_inner());
            let mut misses: Vec<usize> = Vec::new();
            if let Some(instance) = outlines.get(coordinates) {
                for (i, &g) in glyphs.iter().enumerate() {
                    if let Some(found) = instance.glyphs.get(&(g, variant)) {
                        found.touch();
                        match &found.value {
                            Some(kept) if kept.drawable() => {
                                if !kept.logged().load(Ordering::Acquire) {
                                    to_register.push(kept.clone());
                                }
                                out.push(Some(kept.key()));
                            }
                            _ => out.push(None),
                        }
                    } else {
                        out.push(None);
                        misses.push(i);
                    }
                }
            } else {
                out.resize(glyphs.len(), None);
                misses.extend(0..glyphs.len());
            }
            if !misses.is_empty() {
                drop(outlines);
                for i in misses {
                    let g = glyphs[i];
                    if let Some(kept) = self.cached_outline(g, coordinates, weight, oblique) {
                        if kept.drawable() {
                            if !kept.logged().load(Ordering::Acquire) {
                                to_register.push(kept.clone());
                            }
                            out[i] = Some(kept.key());
                        }
                    }
                }
            }
        }
        for kept in to_register {
            crate::outline_log::register(&kept);
        }
    }
}

fn shear(outline: &mut GlyphOutline, skew: f32) {
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for segment in &mut outline.segments {
        let used = if segment.kind == PROGPU_NATIVE_PATH_SEGMENT_LINE {
            2
        } else if segment.kind == PROGPU_NATIVE_PATH_SEGMENT_QUADRATIC {
            3
        } else {
            4
        };
        for (index, point) in [
            &mut segment.p0,
            &mut segment.p1,
            &mut segment.p2,
            &mut segment.p3,
        ]
        .into_iter()
        .enumerate()
        {
            point.x += point.y * skew;
            if index < used {
                bounds = [
                    bounds[0].min(point.x),
                    bounds[1].min(point.y),
                    bounds[2].max(point.x),
                    bounds[3].max(point.y),
                ];
            }
        }
    }
    [outline.min_x, outline.min_y, outline.max_x, outline.max_y] = bounds;
}

impl Drop for FontFace {
    fn drop(&mut self) {
        let outlines = self
            .outlines
            .get_mut()
            .unwrap_or_else(|p| p.into_inner());
        let instances: Vec<u64> = outlines.values().map(|i| i.number).collect();
        crate::outline_log::release(&instances);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CatalogFace {
    pub index: u32,
    pub family: String,
    #[allow(dead_code)]
    pub identity: u64,
    pub weight: u16,
    pub width: u8,
    pub italic: bool,
}

/// Pure-Rust system font catalog backed by `progpu::text::native_font_catalog::NativeSystemFontCatalog`.
pub(crate) struct FontCatalog {
    inner: NativeSystemFontCatalog,
    loaded: Mutex<HashMap<u32, Arc<FontFace>>>,
}

static SYSTEM_CATALOG: OnceLock<Option<FontCatalog>> = OnceLock::new();

impl FontCatalog {
    /// Returns the system font catalog immediately if discovery has already completed.
    pub fn try_system_if_ready() -> Option<&'static FontCatalog> {
        SYSTEM_CATALOG.get().and_then(Option::as_ref)
    }

    pub fn system() -> Option<&'static FontCatalog> {
        SYSTEM_CATALOG
            .get_or_init(|| {
                let mut catalog = NativeSystemFontCatalog::new();
                let _ = catalog.discover_system_fonts();
                (catalog.face_count() > 0).then(|| FontCatalog {
                    inner: catalog,
                    loaded: Mutex::new(HashMap::new()),
                })
            })
            .as_ref()
    }

    pub fn face_count(&self) -> u32 {
        self.inner.face_count()
    }

    pub fn face(&self, index: u32) -> Option<CatalogFace> {
        let info = self.inner.face_info(index)?;
        Some(CatalogFace {
            index,
            family: info.family_name_utf8().unwrap_or("").to_string(),
            identity: info.identity,
            weight: info.weight,
            width: info.width,
            italic: info.slant != NativeFontProviderSlant::Normal,
        })
    }

    pub fn match_family(&self, family: &str, style: FaceStyle) -> Option<CatalogFace> {
        let idx = self.inner.match_family(family, style.to_request()).ok()??;
        self.face(idx)
    }

    pub fn match_character(
        &self,
        family: &str,
        style: FaceStyle,
        language: &str,
        code_point: u32,
    ) -> Option<CatalogFace> {
        let langs: &[&str] = if language.is_empty() { &[] } else { &[language] };
        let hit = self
            .inner
            .match_character(family, style.to_request(), langs, code_point, 0)
            .ok()??;
        self.face(hit.catalog_index)
    }

    pub fn load(&self, index: u32) -> Option<Arc<FontFace>> {
        let mut loaded = self.loaded.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(face) = loaded.get(&index) {
            return Some(face.clone());
        }
        let loaded_face = self.inner.load_face(index).ok()?;
        let face = FontFace::from_sfnt(loaded_face.font().clone())?;
        loaded.insert(index, face.clone());
        Some(face)
    }

    /// Trims cached glyph outlines and color bitmaps across all loaded system faces (`#1667`).
    pub fn trim_cached_glyphs() {
        if let Some(catalog) = Self::try_system_if_ready() {
            if let Ok(loaded) = catalog.loaded.lock() {
                for face in loaded.values() {
                    face.trim_cached_glyphs();
                }
            }
        }
    }
}
