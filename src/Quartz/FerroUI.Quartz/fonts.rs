use crate::ffi::{self, Owned};
use ferroui_rendering_contracts::media::{
    fonts::OpenTypeTag,
    text_formatting::{GlyphInfo, ShapedBuffer, TextShaperOptions},
    *,
};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, ITextShaperImpl};
use ferroui_rendering_contracts::utilities::{Locale, ReadOnlyMemory};
use ferroui_rendering_contracts::Vector;
use std::{any::Any, cell::RefCell, ffi::CString, io::Read, rc::Rc, sync::Arc};

pub struct NativeFont {
    handle: Owned,
    pub name: String,
    traits: u32,
    weight: FontWeight,
    style: FontStyle,
    stretch: FontStretch,
    data: Option<Arc<[u8]>>,
    /// The ink bounds of glyphs drawn with the font so far (fast path, no CGPath extraction).
    pub(crate) metrics: GlyphMetrics,
    /// The outline shapes of glyphs when vector outlines are explicitly requested (`GlyphShapes`).
    pub(crate) shapes: GlyphShapes,
}
// SAFETY: a CTFont is immutable and Core Text permits concurrent access to font objects.
unsafe impl Sync for NativeFont {}

/// Cached ink bounds of glyphs by `(size_bits, glyph_id)`, locked once per `GlyphRun::new`.
#[derive(Default)]
pub(crate) struct GlyphMetrics(std::sync::Mutex<std::collections::HashMap<(u64, u16), [f64; 4]>>);

impl GlyphMetrics {
    const LIMIT: usize = 32768;

    /// Looks up ink bounds for every glyph in `glyphs` at `size`, holding the mutex once for all
    /// cache hits and fetching misses via `fetch` outside the lock.
    pub(crate) fn get_batch(
        &self,
        size: f64,
        glyphs: &[u16],
        mut fetch: impl FnMut(u16) -> [f64; 4],
        mut on_bounds: impl FnMut(usize, [f64; 4]),
    ) {
        let size_bits = size.to_bits();
        let mut misses: Vec<(usize, u16)> = Vec::new();
        {
            let map = self.0.lock().unwrap_or_else(|e| e.into_inner());
            for (index, &glyph) in glyphs.iter().enumerate() {
                if let Some(&bounds) = map.get(&(size_bits, glyph)) {
                    on_bounds(index, bounds);
                } else {
                    misses.push((index, glyph));
                }
            }
        }
        if misses.is_empty() {
            return;
        }
        let mut computed = Vec::with_capacity(misses.len());
        for (index, glyph) in misses {
            let bounds = fetch(glyph);
            on_bounds(index, bounds);
            computed.push((glyph, bounds));
        }
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() + computed.len() >= Self::LIMIT {
            map.clear();
        }
        for (glyph, bounds) in computed {
            map.insert((size_bits, glyph), bounds);
        }
    }
}

/// The ink bounds and the outline of one glyph at one size and simulation, relative to its
/// origin.
#[derive(Clone)]
pub(crate) struct GlyphShape {
    /// `x`, `y`, `width`, `height`; not finite or empty for a glyph without ink.
    pub bounds: [f64; 4],
    /// The outline, simulations applied, and its bounds (`None` for an empty outline); `None`
    /// for a glyph without one (a bitmap glyph).
    pub outline: Option<(Arc<kurbo::BezPath>, Option<kurbo::Rect>)>,
}

/// The glyph shapes of a font, by size, simulations and glyph. An addition: a glyph run asked
/// Core Text for the bounds and the outline of every glyph it held, each through a copy of the
/// font at the run's size, every time it was created; text that changes every frame created its
/// runs every frame. A glyph's shape at a size does not change: it is asked for once.
#[derive(Default)]
pub(crate) struct GlyphShapes(std::sync::Mutex<std::collections::HashMap<(u64, u8, u16), GlyphShape>>);

impl GlyphShapes {
    /// The most shapes kept: past it the cache starts again (a font drawn at many sizes).
    const LIMIT: usize = 16384;

    /// The shape of `glyph` at `size` with `simulations`, made with `make` the first time.
    pub(crate) fn get(
        &self,
        size: f64,
        simulations: FontSimulations,
        glyph: u16,
        make: impl FnOnce() -> GlyphShape,
    ) -> GlyphShape {
        let key = (size.to_bits(), simulations.bits(), glyph);
        if let Some(shape) = self.0.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return shape.clone();
        }
        let shape = make();
        let mut shapes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if shapes.len() >= Self::LIMIT {
            shapes.clear();
        }
        shapes.insert(key, shape.clone());
        shape
    }
}
impl NativeFont {
    pub unsafe fn from_raw(p: ffi::Ptr) -> Arc<Self> {
        let handle = Owned::new(p);
        let mut name = vec![0; 4096];
        ffi::q_font_name(p, name.as_mut_ptr(), name.len());
        name.truncate(name.iter().position(|b| *b == 0).unwrap_or(name.len()));
        let mut info = [0; 3];
        ffi::q_font_info(p, info.as_mut_ptr());
        Arc::new(Self {
            handle,
            data: None,
            traits: ffi::q_font_traits(p),
            name: String::from_utf8_lossy(&name).into_owned(),
            weight: FontWeight(info[0]),
            style: if info[1] == 0 {
                FontStyle::Normal
            } else {
                FontStyle::Italic
            },
            stretch: FontStretch::from_i32(info[2]).unwrap_or(FontStretch::Normal),
            metrics: GlyphMetrics::default(),
            shapes: GlyphShapes::default(),
        })
    }
    pub fn raw(&self) -> ffi::Ptr {
        self.handle.0
    }
}
/// A native font that reads `data` and keeps a reference to it, with no copy.
///
/// # Safety
/// The result is a font the caller owns, or null.
unsafe fn shared_native_font(data: &Arc<[u8]>) -> ffi::Ptr {
    extern "C" fn release(context: *mut std::ffi::c_void, _: *const std::ffi::c_void, _: usize) {
        // SAFETY: `context` is the box made below, and it is released once.
        drop(unsafe { Box::from_raw(context.cast::<Arc<[u8]>>()) });
    }
    let context = Box::into_raw(Box::new(data.clone())).cast::<std::ffi::c_void>();
    // SAFETY: the bytes stay alive until `release`, as `context` holds a reference to them.
    unsafe { ffi::q_font_data(data.as_ptr(), data.len(), context, release) }
}

pub struct Typeface {
    pub font: Arc<NativeFont>,
    weight: FontWeight,
    style: FontStyle,
    stretch: FontStretch,
    simulations: FontSimulations,
    data: Option<Arc<[u8]>>,
}
impl Typeface {
    fn new(
        font: Arc<NativeFont>,
        weight: FontWeight,
        style: FontStyle,
        _stretch: FontStretch,
    ) -> Self {
        let mut simulations = FontSimulations::None;
        // CoreText only sets `kCTFontBoldTrait` (bit 2) at weight >= 700, not for
        // SemiBold (600) faces that already carry a heavy native weight. Only apply
        // synthetic bold when the matched face itself is lighter than SemiBold.
        if weight.0 >= 600 && font.weight.0 < 600 && font.traits & 2 == 0 {
            simulations |= FontSimulations::Bold;
        }
        if style != FontStyle::Normal && font.traits & 1 == 0 {
            simulations |= FontSimulations::Oblique;
        }
        Self {
            data: font.data.clone(),
            weight: font.weight,
            style: font.style,
            stretch: font.stretch,
            font,
            simulations,
        }
    }
}
impl IFontMemory for Typeface {
    fn try_get_table(&self, tag: OpenTypeTag) -> Option<ReadOnlyMemory<u8>> {
        unsafe {
            let p = ffi::q_font_table(self.font.raw(), tag.value());
            (!p.is_null()).then(|| ReadOnlyMemory::from_vec(Owned::new(p).bytes()))
        }
    }
    fn dispose(&self) {}
}

/// The simulator of a typeface of this backend, for `register_typeface_simulator`. A feature that
/// makes simulated faces registers it (the desktop feature `simulated-typefaces`), not the
/// backend: an application without one links no simulator.
pub fn typeface_simulator_of(typeface: &dyn IPlatformTypeface) -> Option<&dyn IPlatformTypefaceSimulator> {
    typeface.as_any().downcast_ref::<Typeface>().map(|typeface| typeface as &dyn IPlatformTypefaceSimulator)
}

/// The simulations of a typeface are applied by the drawing of this backend, not by Core Text, so
/// every variant can be made; it shares the native font and its data.
impl IPlatformTypefaceSimulator for Typeface {
    fn try_create_simulated_typeface(
        &self,
        font_simulations: FontSimulations,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let typeface: Rc<dyn IPlatformTypeface> = Rc::new(Self {
            font: self.font.clone(),
            weight,
            style,
            stretch,
            simulations: font_simulations,
            data: self.data.clone(),
        });
        Some(typeface)
    }
}

impl IPlatformTypeface for Typeface {
    fn family_name(&self) -> String {
        self.font.name.clone()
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
        self.simulations
    }
    fn try_get_stream(&self) -> Option<Box<dyn Read>> {
        self.data
            .clone()
            .map(|v| Box::new(std::io::Cursor::new(v)) as Box<dyn Read>)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
// CSS font selection prefers weights directionally rather than by absolute distance.
fn weight_cost(desired: i32, actual: i32) -> i32 {
    let distance = (actual - desired).abs();
    let tier = if desired < 400 {
        i32::from(actual > desired)
    } else if desired > 500 {
        i32::from(actual < desired)
    } else if actual >= desired && actual <= 500 {
        0
    } else if actual < desired {
        1
    } else {
        2
    };
    tier * 10_000 + distance
}
fn style_cost(desired: FontStyle, actual: FontStyle) -> i32 {
    match (desired, actual) {
        (a, b) if a == b => 0,
        (FontStyle::Normal, _) | (_, FontStyle::Normal) => 2,
        _ => 1, // Italic and oblique stand in for each other.
    }
}
const FONT_MANAGER_CACHE_LIMIT: usize = 4096;

#[derive(Default)]
pub struct FontManager {
    embedded: RefCell<Vec<Arc<NativeFont>>>,
    system_cache: RefCell<std::collections::HashMap<(String, i32, u8, i32), Option<Arc<NativeFont>>>>,
    char_match_cache: RefCell<std::collections::HashMap<(i32, i32, u8, i32, String, String), Option<Arc<NativeFont>>>>,
}
impl FontManager {
    /// Loads a variable font using public Core Text axis identifiers (OpenType tags).
    /// Unknown axes and values outside their declared ranges are rejected.
    pub fn create_variable_typeface_from_stream(
        &self,
        stream: &mut dyn Read,
        simulations: FontSimulations,
        variations: &[(OpenTypeTag, f64)],
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let mut data = Vec::new();
        stream.read_to_end(&mut data).ok()?;
        // The one long-lived copy of the bytes: Core Graphics reads this buffer.
        let data: Arc<[u8]> = data.into();
        let tags: Vec<_> = variations.iter().map(|(t, _)| t.value()).collect();
        let values: Vec<_> = variations.iter().map(|(_, v)| *v).collect();
        unsafe {
            let raw = shared_native_font(&data);
            if raw.is_null() {
                return None;
            }
            let original = Owned::new(raw);
            let raw =
                ffi::q_font_variations(original.0, tags.as_ptr(), values.as_ptr(), tags.len());
            if raw.is_null() {
                return None;
            }
            let mut font = NativeFont::from_raw(raw);
            if let Some(native) = Arc::get_mut(&mut font) {
                native.data = Some(data.clone());
                if let Some((_, weight)) = variations
                    .iter()
                    .find(|(tag, _)| tag.value() == u32::from_be_bytes(*b"wght"))
                {
                    native.weight = FontWeight((weight.round() as i32).clamp(1, 1000));
                }
            }
            let mut embedded = self.embedded.borrow_mut();
            if !embedded.iter().any(|f| {
                f.name.eq_ignore_ascii_case(&font.name)
                    && f.weight == font.weight
                    && f.style == font.style
                    && f.stretch == font.stretch
            }) {
                embedded.push(font.clone());
            }
            let mut face = Typeface::new(
                font,
                FontWeight::Normal,
                FontStyle::Normal,
                FontStretch::Normal,
            );
            face.simulations = simulations;
            face.data = Some(data);
            Some(Rc::new(face))
        }
    }
    fn system_cached(
        &self,
        name: &str,
        weight: FontWeight,
        style: FontStyle,
        stretch: FontStretch,
    ) -> Option<Arc<NativeFont>> {
        let key = (name.to_ascii_lowercase(), weight.0, style as u8, stretch as i32);
        if let Some(hit) = self.system_cache.borrow().get(&key) {
            return hit.clone();
        }
        let resolved = Self::system(name, weight, style, stretch);
        let mut cache = self.system_cache.borrow_mut();
        if cache.len() >= FONT_MANAGER_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, resolved.clone());
        resolved
    }

    fn system(
        name: &str,
        weight: FontWeight,
        style: FontStyle,
        stretch: FontStretch,
    ) -> Option<Arc<NativeFont>> {
        let name = CString::new(name).ok()?;
        unsafe {
            let p = ffi::q_font(
                name.as_ptr(),
                weight.0,
                i32::from(style != FontStyle::Normal),
                stretch as i32,
            );
            (!p.is_null()).then(|| NativeFont::from_raw(p))
        }
    }
}
impl IFontManagerImpl for FontManager {
    fn get_default_font_family_name(&self) -> String {
        static DEFAULT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        DEFAULT
            .get_or_init(|| {
                Self::system(
                    "",
                    FontWeight::Normal,
                    FontStyle::Normal,
                    FontStretch::Normal,
                )
                .map_or_else(|| "Helvetica".to_owned(), |font| font.name.clone())
            })
            .clone()
    }
    fn get_installed_font_family_names(&self, _: bool) -> Vec<String> {
        unsafe {
            String::from_utf8_lossy(&Owned::new(ffi::q_font_names()).bytes())
                .lines()
                .map(str::to_owned)
                .collect()
        }
    }
    fn try_create_glyph_typeface(
        &self,
        name: &str,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let font = self
            .embedded
            .borrow()
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case(name))
            .min_by_key(|f| {
                (
                    (f.stretch as i32 - stretch as i32).abs(),
                    style_cost(style, f.style),
                    weight_cost(weight.0, f.weight.0),
                )
            })
            .cloned()
            .or_else(|| self.system_cached(name, weight, style, stretch))?;
        // CTFont creation silently substitutes an unknown family. Preserve the
        // font manager contract so Ferro can try the next requested family.
        if !name.is_empty()
            && name != "Default"
            && name != "$Default"
            && !font.name.eq_ignore_ascii_case(name)
        {
            return None;
        }
        Some(Rc::new(Typeface::new(font, weight, style, stretch)))
    }
    fn try_match_character(
        &self,
        codepoint: i32,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
        name: Option<&str>,
        locale: Option<&Locale>,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let locale_str = locale.map(ToString::to_string).unwrap_or_default();
        let family_key = name.unwrap_or("").to_ascii_lowercase();
        let key = (codepoint, weight.0, style as u8, stretch as i32, family_key, locale_str.clone());
        if let Some(hit) = self.char_match_cache.borrow().get(&key) {
            return hit.clone().map(|f| Rc::new(Typeface::new(f, weight, style, stretch)) as Rc<dyn IPlatformTypeface>);
        }
        let ch = char::from_u32(codepoint as u32)?;
        let mut buf = [0; 2];
        let text = ch.encode_utf16(&mut buf);
        let font = self.system_cached(name.unwrap_or(""), weight, style, stretch)?;
        let matched = unsafe {
            let locale = CString::new(locale_str).ok()?;
            let p = ffi::q_font_match(font.raw(), text.as_ptr(), text.len(), locale.as_ptr());
            (!p.is_null()).then(|| NativeFont::from_raw(p))
        };
        let mut cache = self.char_match_cache.borrow_mut();
        if cache.len() >= FONT_MANAGER_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, matched.clone());
        matched.map(|f| Rc::new(Typeface::new(f, weight, style, stretch)) as Rc<dyn IPlatformTypeface>)
    }
    fn try_create_glyph_typeface_from_stream(
        &self,
        stream: &mut dyn Read,
        simulations: FontSimulations,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        self.create_variable_typeface_from_stream(stream, simulations, &[])
    }

    fn try_get_family_typefaces(&self, name: &str) -> Option<Vec<ferroui_rendering_contracts::media::Typeface>> {
        let family = CString::new(name).ok()?;
        let bytes = unsafe { Owned::new(ffi::q_font_family_faces(family.as_ptr())).bytes() };
        let faces: Vec<_> = String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| {
                let values: Vec<i32> = line.split(',').filter_map(|v| v.parse().ok()).collect();
                (values.len() == 3).then(|| {
                    ferroui_rendering_contracts::media::Typeface::from_name_with_style(
                        name,
                        if values[1] != 0 {
                            FontStyle::Italic
                        } else {
                            FontStyle::Normal
                        },
                        FontWeight(values[0]),
                        FontStretch::from_i32(values[2]).unwrap_or(FontStretch::Normal),
                    )
                })
            })
            .collect();
        (!faces.is_empty()).then_some(faces)
    }
}
struct ShaperTypeface;
impl ITextShaperTypeface for ShaperTypeface {
    fn dispose(&self) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
}
const QUARTZ_SHAPE_CACHE_MASK: usize = 4095;
const QUARTZ_SHAPE_CACHE_MAX_LEN: usize = 256;

#[derive(Default)]
struct QuartzShapeCacheEntry {
    hash: u64,
    font_raw: usize,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    text: Vec<u16>,
    glyphs: Vec<GlyphInfo>,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static QUARTZ_SHAPE_CACHE: RefCell<Vec<QuartzShapeCacheEntry>> = RefCell::new(Vec::new());
}

/// Clears the thread-local Core Text shaping cache on critical memory pressure.
#[cfg_attr(not(feature = "metal"), allow(dead_code))]
pub(crate) fn trim_shape_cache() {
    QUARTZ_SHAPE_CACHE.with(|cache| {
        let mut c = cache.borrow_mut();
        c.clear();
        c.shrink_to_fit();
    });
}

fn quartz_shape_hash(
    font_raw: usize,
    font_size_bits: u64,
    letter_spacing_bits: u64,
    bidi_level: i8,
    slice: &[u16],
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0100_0000_01b3);
    };
    mix(&mut h, font_raw as u64);
    mix(&mut h, font_size_bits);
    mix(&mut h, letter_spacing_bits);
    mix(&mut h, bidi_level as u64);
    for &u in slice {
        mix(&mut h, u as u64);
    }
    h
}

pub struct TextShaper;
impl ITextShaperImpl for TextShaper {
    fn create_typeface(&self, _: &GlyphTypeface) -> Rc<dyn ITextShaperTypeface> {
        Rc::new(ShaperTypeface)
    }
    fn shape_text(
        &self,
        text: &ReadOnlyMemory<u16>,
        options: &TextShaperOptions,
    ) -> Rc<ShapedBuffer> {
        let face = options.glyph_typeface();
        let native = face
            .platform_typeface()
            .as_any()
            .downcast_ref::<Typeface>()
            .expect("Core Text requires a Quartz typeface");
        let features = options.font_features();
        let has_features = features.is_some_and(|f| !f.is_empty());
        let owner = text.owner().map(|v| &v[..]).unwrap_or_default();
        let start = text.offset_in_owner();
        let len = text.len();
        let slice = text.span();
        let full_text = start == 0 && len == owner.len();
        let isolated_ascii = !full_text
            && (start == 0 || owner.get(start - 1) == Some(&0x20))
            && (start + len >= owner.len() || owner.get(start + len) == Some(&0x20))
            && slice.iter().all(|&u| (0x20..0x7F).contains(&u));
        let cacheable = (full_text || isolated_ascii)
            && !has_features
            && options.culture().is_none()
            && len <= QUARTZ_SHAPE_CACHE_MAX_LEN
            && !slice.contains(&9)
            && !slice.contains(&10)
            && !slice.contains(&13);
        let font_raw = native.font.raw() as usize;
        let font_size_bits = options.font_rendering_em_size().to_bits();
        let letter_spacing_bits = options.letter_spacing().to_bits();
        let bidi_level = options.bidi_level();
        let cache_key = if cacheable {
            let hash = quartz_shape_hash(font_raw, font_size_bits, letter_spacing_bits, bidi_level, slice);
            let slot = (hash as usize) & QUARTZ_SHAPE_CACHE_MASK;
            let hit = QUARTZ_SHAPE_CACHE.with(|cache| {
                let cache = cache.borrow();
                cache.get(slot).and_then(|entry| {
                    if entry.hash == hash
                        && entry.font_raw == font_raw
                        && entry.font_size_bits == font_size_bits
                        && entry.letter_spacing_bits == letter_spacing_bits
                        && entry.bidi_level == bidi_level
                        && entry.text.as_slice() == slice
                    {
                        let shaped = ShapedBuffer::new(
                            text.clone(),
                            entry.glyphs.len(),
                            face.clone(),
                            options.font_rendering_em_size(),
                            bidi_level,
                        );
                        for (i, &g) in entry.glyphs.iter().enumerate() {
                            shaped.set(i, g);
                        }
                        Some(shaped)
                    } else {
                        None
                    }
                })
            });
            if let Some(shaped) = hit {
                return shaped;
            }
            Some((slot, hash))
        } else {
            None
        };

        let mut glyphs: Vec<ffi::Glyph> = Vec::with_capacity(len);
        extern "C" fn emit(p: ffi::Ptr, g: ffi::Glyph) {
            unsafe { (&mut *(p as *mut Vec<ffi::Glyph>)).push(g) }
        }
        let mut tags = Vec::new();
        let mut values = Vec::new();
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        if let Some(features) = features {
            for f in features.iter() {
                tags.push(OpenTypeTag::parse(&f.tag).value());
                values.push(f.value as i32);
                starts.push(f.start as u32);
                ends.push(f.end as u32);
            }
        }
        // CR/LF are layout delimiters, not visible glyphs. Core Text consumes ZWNJ without an advance.
        // Preserve surrounding UTF-16 context for joining scripts across styled
        // runs. Core Text emits only the requested line range; clusters stay local.
        let mut normalized;
        let units = if owner.iter().any(|u| *u == 10 || *u == 13) {
            normalized = owner.to_vec();
            for u in &mut normalized {
                if *u == 10 || *u == 13 {
                    *u = 0x200c;
                }
            }
            &normalized[..]
        } else {
            owner
        };
        let language_owned = options.culture().map(|c| CString::new(c.to_string()).unwrap());
        let language_ptr = language_owned.as_ref().map_or(c"".as_ptr(), |s| s.as_ptr());
        unsafe {
            ffi::q_shape(
                native.font.raw(),
                units.as_ptr(),
                units.len(),
                start,
                len,
                language_ptr,
                options.font_rendering_em_size(),
                i32::from(bidi_level & 1 != 0),
                tags.as_ptr(),
                values.as_ptr(),
                starts.as_ptr(),
                ends.as_ptr(),
                tags.len(),
                &mut glyphs as *mut _ as ffi::Ptr,
                emit,
            );
        }
        let shaped = ShapedBuffer::new(
            text.clone(),
            glyphs.len(),
            face.clone(),
            options.font_rendering_em_size(),
            bidi_level,
        );
        for (i, g) in glyphs.iter().enumerate() {
            let mut id = g.glyph;
            let mut advance = g.advance + options.letter_spacing();
            let mut offset = Vector::new(g.x, g.y);
            match slice.get(g.cluster as usize) {
                Some(&9) => {
                    id = face.character_to_glyph_map().get_glyph(32);
                    advance = if options.incremental_tab_width() > 0.0 {
                        options.incremental_tab_width()
                    } else {
                        4.0 * face.try_get_horizontal_glyph_advance(id).unwrap_or(0) as f64
                            * options.font_rendering_em_size()
                            / face.metrics().design_em_height as f64
                    };
                }
                // CR/LF are layout delimiters. Replacing them with U+200C (ZWNJ) above keeps
                // Core Text from breaking the run, but monospace faces without a U+200C cmap
                // entry emit glyph 0 (`.notdef` tofu box). Rewrite CR/LF to the invisible
                // zero-advance space glyph so no `.notdef` box is ever drawn (#2322).
                Some(&10 | &13) => {
                    id = face.character_to_glyph_map().get_glyph(32);
                    advance = 0.0;
                    offset = Vector::default();
                }
                _ => {}
            }
            shaped.set(i, GlyphInfo::with_offset(id, g.cluster, advance, offset));
        }
        if let Some((slot, hash)) = cache_key {
            QUARTZ_SHAPE_CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                if cache.is_empty() {
                    cache.resize_with(QUARTZ_SHAPE_CACHE_MASK + 1, QuartzShapeCacheEntry::default);
                }
                let entry = &mut cache[slot];
                entry.hash = hash;
                entry.font_raw = font_raw;
                entry.font_size_bits = font_size_bits;
                entry.letter_spacing_bits = letter_spacing_bits;
                entry.bidi_level = bidi_level;
                entry.text.clear();
                entry.text.extend_from_slice(slice);
                entry.glyphs.clear();
                entry.glyphs.reserve(shaped.length());
                for i in 0..shaped.length() {
                    entry.glyphs.push(shaped.get(i));
                }
            });
        }
        shaped
    }
}

#[cfg(test)]
mod font_data_tests {
    use super::*;

    /// Hands its buffer over instead of copying it, as a decoded web font is passed in.
    struct MovingReader(Vec<u8>);

    impl Read for MovingReader {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("the stream path reads a font with read_to_end");
        }

        fn read_to_end(&mut self, buffer: &mut Vec<u8>) -> std::io::Result<usize> {
            assert!(buffer.is_empty());
            std::mem::swap(buffer, &mut self.0);
            Ok(buffer.len())
        }
    }

    #[test]
    fn the_stream_path_shares_one_buffer_with_core_graphics() {
        let bytes = include_bytes!("../../FerroUI.Rendering.Contracts/test_assets/fonts/Inter-Regular.ttf").to_vec();
        let mut reader = MovingReader(bytes);
        let typeface = FontManager::default()
            .try_create_glyph_typeface_from_stream(&mut reader, FontSimulations::None)
            .expect("a typeface");
        assert_eq!(reader.0.capacity(), 0);
        let face = typeface.as_any().downcast_ref::<Typeface>().expect("a Quartz typeface");
        let data = face.data.as_ref().expect("the bytes");
        // The typeface, its native font and the data provider of Core Graphics.
        assert_eq!(Arc::strong_count(data), 3, "they all hold the same buffer");
    }

    #[test]
    fn bytes_that_are_not_a_font_are_released() {
        let data: Arc<[u8]> = Arc::from(&b"not a font"[..]);
        // SAFETY: the call owns nothing but the reference it was given.
        let raw = unsafe { shared_native_font(&data) };
        assert!(raw.is_null());
        assert_eq!(Arc::strong_count(&data), 1);
    }
}
