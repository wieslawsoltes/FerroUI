use crate::ffi::{self, Owned};
use ferroui_rendering_contracts::media::{
    fonts::OpenTypeTag,
    text_formatting::{GlyphInfo, ShapedBuffer, TextShaperOptions},
    *,
};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, ITextShaperImpl};
use ferroui_rendering_contracts::utilities::{Locale, ReadOnlyMemory};
use ferroui_rendering_contracts::Vector;
use std::{
    any::Any,
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ffi::CString,
    io::Read,
    rc::{Rc, Weak},
    sync::{Arc, OnceLock},
};

pub struct NativeFont {
    handle: Owned,
    pub name: String,
}
// SAFETY: an IDWriteFontFace is immutable and DirectWrite permits concurrent access to font objects.
unsafe impl Sync for NativeFont {}
impl NativeFont {
    pub unsafe fn from_raw(p: ffi::Ptr) -> Arc<Self> {
        let handle = Owned::new(p);
        let mut name = vec![0; 4096];
        ffi::d2_font_name(p, name.as_mut_ptr(), name.len());
        name.truncate(name.iter().position(|b| *b == 0).unwrap_or(name.len()));
        Arc::new(Self {
            handle,
            name: String::from_utf8_lossy(&name).into_owned(),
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
    extern "C" fn release(context: *mut std::ffi::c_void) {
        // SAFETY: `context` is the box made below, and the owner object releases it once.
        drop(unsafe { Box::from_raw(context.cast::<Arc<[u8]>>()) });
    }
    let context = Box::into_raw(Box::new(data.clone())).cast::<std::ffi::c_void>();
    // SAFETY: the bytes stay alive until `release`, as `context` holds a reference to them.
    unsafe { ffi::d2_font_data(data.as_ptr(), data.len(), context, release) }
}

pub struct Typeface {
    pub font: Arc<NativeFont>,
    weight: FontWeight,
    style: FontStyle,
    stretch: FontStretch,
    simulations: FontSimulations,
    /// The simulations DirectWrite applies inside the face: reported, not applied again.
    platform_simulations: FontSimulations,
    data: Option<Arc<[u8]>>,
}
impl Typeface {
    fn new(
        font: Arc<NativeFont>,
        weight: FontWeight,
        style: FontStyle,
        stretch: FontStretch,
    ) -> Self {
        Self {
            font,
            weight,
            style,
            stretch,
            simulations: FontSimulations::None,
            platform_simulations: FontSimulations::None,
            data: None,
        }
    }
}
impl Typeface {
    /// A face the system matched to a request (upstream 80659c4c3e): it reports the
    /// simulations DirectWrite applies inside it, which DirectWrite draws itself, with the
    /// attributes of the request, as before.
    fn matched(font: Arc<NativeFont>, weight: FontWeight, style: FontStyle, stretch: FontStretch) -> Self {
        let simulations = FontSimulations::from_bits_truncate(unsafe { ffi::d2_font_simulations(font.raw()) } as _);
        let mut face = Self::new(font, weight, style, stretch);
        // Reported, not applied again: the face is drawn as DirectWrite simulates it.
        face.platform_simulations = simulations;
        face
    }

    /// The simulations applied when the face is drawn.
    pub fn applied_simulations(&self) -> FontSimulations {
        self.simulations
    }
}
/// One axis of a variable face, as DirectWrite reports it.
struct Axis {
    tag: OpenTypeTag,
    value: f64,
    min: f64,
    default: f64,
    max: f64,
    hidden: bool,
}
impl Typeface {
    /// The axes of the face, with the values of this instance: empty for a face without
    /// variations.
    fn axes(&self) -> Vec<Axis> {
        // More axes than any font in use has (the registered ones are five).
        const CAPACITY: usize = 64;
        let (mut tags, mut values, mut mins) =
            ([0u32; CAPACITY], [0f64; CAPACITY], [0f64; CAPACITY]);
        let (mut defaults, mut maxes, mut hidden) =
            ([0f64; CAPACITY], [0f64; CAPACITY], [0u8; CAPACITY]);
        // SAFETY: each array holds `CAPACITY` values, and the call writes at most that many.
        let count = unsafe {
            ffi::d2_font_axes(
                self.font.raw(),
                tags.as_mut_ptr(),
                values.as_mut_ptr(),
                mins.as_mut_ptr(),
                defaults.as_mut_ptr(),
                maxes.as_mut_ptr(),
                hidden.as_mut_ptr(),
                CAPACITY,
            )
        };
        (0..count.min(CAPACITY))
            .map(|i| Axis {
                tag: OpenTypeTag::new(tags[i]),
                value: values[i],
                min: mins[i],
                default: defaults[i],
                max: maxes[i],
                hidden: hidden[i] != 0,
            })
            .collect()
    }
}
impl IFontMemory for Typeface {
    fn try_get_table(&self, tag: OpenTypeTag) -> Option<ReadOnlyMemory<u8>> {
        unsafe {
            let p = ffi::d2_font_table(self.font.raw(), tag.value());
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

/// The simulations of a typeface are applied by the drawing of this backend, not by DirectWrite, so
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
            // The face is the same: DirectWrite still simulates what it did inside it.
            platform_simulations: self.platform_simulations,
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
        self.simulations | self.platform_simulations
    }
    fn variation_settings(&self) -> FontVariationSettings {
        let axes = self.axes();
        if axes.is_empty() {
            return FontVariationSettings::empty();
        }
        FontVariationSettings::new(
            axes.iter()
                .map(|axis| FontVariation::new(axis.tag, axis.value)),
        )
    }
    /// The axes DirectWrite reports (`IDWriteFontResource`). Their names and the named
    /// instances are not read: those are empty here, as on Skia.
    fn variation_design(&self) -> FontVariationDesign {
        FontVariationDesign {
            axes: self
                .axes()
                .into_iter()
                .map(|axis| FontVariationAxis {
                    tag: axis.tag,
                    name: None,
                    min_value: axis.min,
                    default_value: axis.default,
                    max_value: axis.max,
                    is_hidden: axis.hidden,
                })
                .collect(),
            named_instances: Vec::new(),
        }
    }
    /// The face at another position of its variation space, for any variable face: one loaded
    /// from data or one of the system. The axes of `settings` take their values, clamped to the
    /// ranges of the face; an axis the face does not have is left out, and the other axes keep
    /// the values of this face. `None` for a face without variations.
    fn with_variation_settings(
        &self,
        settings: &FontVariationSettings,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let axes = self.axes();
        let (tags, values): (Vec<u32>, Vec<f64>) = settings
            .variations()
            .iter()
            .filter_map(|variation| {
                let axis = axes
                    .iter()
                    .find(|axis| axis.tag.value() == variation.tag.value())?;
                variation.value.is_finite().then(|| {
                    (
                        variation.tag.value(),
                        variation.value.clamp(axis.min, axis.max),
                    )
                })
            })
            .unzip();
        if tags.is_empty() {
            return None;
        }
        // SAFETY: `tags` and `values` have the same length; the result is a font this side owns.
        let font = unsafe {
            let raw = ffi::d2_font_variations(
                self.font.raw(),
                tags.as_ptr(),
                values.as_ptr(),
                tags.len(),
            );
            if raw.is_null() {
                return None;
            }
            NativeFont::from_raw(raw)
        };
        // The weight of the instance is the value of its weight axis.
        let weight = tags
            .iter()
            .position(|tag| *tag == u32::from_be_bytes(*b"wght"))
            .map_or(self.weight, |i| {
                FontWeight((values[i].round() as i32).clamp(1, 1000))
            });
        Some(Rc::new(Typeface {
            font,
            weight,
            style: self.style,
            stretch: self.stretch,
            simulations: self.simulations,
            platform_simulations: self.platform_simulations,
            data: self.data.clone(),
        }))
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
/// A face loaded from application data, with the attributes it is selected by.
#[derive(Clone)]
struct EmbeddedFont {
    font: Arc<NativeFont>,
    weight: FontWeight,
    style: FontStyle,
    stretch: FontStretch,
}
/// The weight, style and stretch a face declares in its OS/2 table. A face without the
/// table, or with a value outside the defined range, is a normal face.
fn declared_attributes(font: &NativeFont) -> (FontWeight, FontStyle, FontStretch) {
    let table =
        unsafe { Owned::try_new(ffi::d2_font_table(font.raw(), u32::from_be_bytes(*b"OS/2"))) };
    let bytes = table.map(|table| table.bytes()).unwrap_or_default();
    let field = |offset: usize| {
        bytes
            .get(offset..offset + 2)
            .map_or(0, |v| i32::from(u16::from_be_bytes([v[0], v[1]])))
    };
    // usWeightClass, usWidthClass and fsSelection: bit 0 is italic, bit 9 is oblique.
    let (weight, width, selection) = (field(4), field(6), field(62));
    let weight = if (1..=1000).contains(&weight) {
        FontWeight(weight)
    } else {
        FontWeight::Normal
    };
    let style = if selection & 1 != 0 {
        FontStyle::Italic
    } else if selection & 0x200 != 0 {
        FontStyle::Oblique
    } else {
        FontStyle::Normal
    };
    (
        weight,
        style,
        FontStretch::from_i32(width).unwrap_or(FontStretch::Normal),
    )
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
const SYSTEM_FONT_CACHE_MAX: usize = 256;
const CHAR_MATCH_CACHE_MAX: usize = 512;

type SystemFontKey = (String, i32, i32, i32);
type CharMatchKey = (i32, i32, i32, i32, Option<String>, Option<String>);

#[derive(Default)]
pub struct FontManager {
    embedded: RefCell<Vec<EmbeddedFont>>,
    default_family: OnceLock<String>,
    system_cache: RefCell<HashMap<SystemFontKey, Option<Arc<NativeFont>>>>,
    char_match_cache: RefCell<HashMap<CharMatchKey, Option<Arc<NativeFont>>>>,
}
impl FontManager {
    /// Loads a variable font using public DirectWrite axis identifiers (OpenType tags).
    /// Unknown axes and values outside their declared ranges are rejected.
    pub fn create_variable_typeface_from_stream(
        &self,
        stream: &mut dyn Read,
        simulations: FontSimulations,
        variations: &[(OpenTypeTag, f64)],
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let mut data = Vec::new();
        stream.read_to_end(&mut data).ok()?;
        // The one long-lived copy of the bytes: DirectWrite reads this buffer.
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
                ffi::d2_font_variations(original.0, tags.as_ptr(), values.as_ptr(), tags.len());
            if raw.is_null() {
                return None;
            }
            let font = NativeFont::from_raw(raw);
            let (mut weight, style, stretch) = declared_attributes(&font);
            // The table describes the default instance. A weight axis value replaces it.
            if let Some((_, value)) = variations
                .iter()
                .find(|(tag, _)| tag.value() == u32::from_be_bytes(*b"wght"))
            {
                weight = FontWeight((value.round() as i32).clamp(1, 1000));
            }
            {
                // A face that is loaded again does not get a second entry.
                let mut embedded = self.embedded.borrow_mut();
                if !embedded.iter().any(|f| {
                    f.font.name.eq_ignore_ascii_case(&font.name)
                        && f.weight == weight
                        && f.style == style
                        && f.stretch == stretch
                }) {
                    embedded.push(EmbeddedFont {
                        font: font.clone(),
                        weight,
                        style,
                        stretch,
                    });
                }
            }
            let mut face = Typeface::new(font, weight, style, stretch);
            face.simulations = simulations;
            face.data = Some(data);
            Some(Rc::new(face))
        }
    }
    fn system(
        name: &str,
        weight: FontWeight,
        style: FontStyle,
        stretch: FontStretch,
    ) -> Option<Arc<NativeFont>> {
        let name = CString::new(name).ok()?;
        unsafe {
            let p = ffi::d2_font(name.as_ptr(), weight.0, style as i32, stretch as i32);
            (!p.is_null()).then(|| NativeFont::from_raw(p))
        }
    }

    fn system_cached(
        &self,
        name: &str,
        weight: FontWeight,
        style: FontStyle,
        stretch: FontStretch,
    ) -> Option<Arc<NativeFont>> {
        let key = (name.to_owned(), weight.0, style as i32, stretch as i32);
        if let Some(hit) = self.system_cache.borrow().get(&key) {
            return hit.clone();
        }
        let resolved = Self::system(name, weight, style, stretch);
        let mut cache = self.system_cache.borrow_mut();
        if cache.len() >= SYSTEM_FONT_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, resolved.clone());
        resolved
    }
}
impl IFontManagerImpl for FontManager {
    fn get_default_font_family_name(&self) -> String {
        self.default_family
            .get_or_init(|| {
                // The name of the interface font of the system stands in when the font cannot be created.
                self.system_cached(
                    "",
                    FontWeight::Normal,
                    FontStyle::Normal,
                    FontStretch::Normal,
                )
                .map_or_else(|| "Segoe UI".to_owned(), |font| font.name.clone())
            })
            .clone()
    }
    fn get_installed_font_family_names(&self, _: bool) -> Vec<String> {
        unsafe {
            String::from_utf8_lossy(&Owned::new(ffi::d2_font_names()).bytes())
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
        // The face of an embedded family that is nearest to the request: stretch first,
        // then style, then weight. It reports its own attributes.
        let embedded = self
            .embedded
            .borrow()
            .iter()
            .filter(|f| f.font.name.eq_ignore_ascii_case(name))
            .min_by_key(|f| {
                (
                    (f.stretch as i32 - stretch as i32).abs(),
                    style_cost(style, f.style),
                    weight_cost(weight.0, f.weight.0),
                )
            })
            .cloned();
        if let Some(f) = embedded {
            return Some(Rc::new(Typeface::new(f.font, f.weight, f.style, f.stretch)));
        }
        let font = self.system_cached(name, weight, style, stretch)?;
        // The native lookup rejects absent families. Do not compare the returned
        // English display name with a valid localized name accepted by DirectWrite.
        Some(Rc::new(Typeface::matched(font, weight, style, stretch)))
    }
    fn try_match_character(
        &self,
        codepoint: i32,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
        name: Option<&str>,
        culture: Option<&Locale>,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let ch = char::from_u32(codepoint as u32)?;
        let culture_str = culture.map(ToString::to_string);
        let key: CharMatchKey = (
            codepoint,
            style as i32,
            weight.0,
            stretch as i32,
            name.map(str::to_owned),
            culture_str.clone(),
        );
        if let Some(hit) = self.char_match_cache.borrow().get(&key) {
            return hit
                .as_ref()
                .map(|font| Rc::new(Typeface::matched(font.clone(), weight, style, stretch)) as Rc<dyn IPlatformTypeface>);
        }
        let mut buf = [0; 2];
        let text = ch.encode_utf16(&mut buf);
        // The fallback lookup takes only the family name and the face attributes from its
        // base font. A family the system does not have, such as an embedded one, starts
        // from the default system font.
        let font = self
            .system_cached(name.unwrap_or(""), weight, style, stretch)
            .or_else(|| self.system_cached("", weight, style, stretch))?;
        let language = CString::new(culture_str.unwrap_or_default()).ok()?;
        let matched = unsafe {
            let p = ffi::d2_font_match(font.raw(), text.as_ptr(), text.len(), language.as_ptr());
            (!p.is_null()).then(|| NativeFont::from_raw(p))
        };
        let mut cache = self.char_match_cache.borrow_mut();
        if cache.len() >= CHAR_MATCH_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, matched.clone());
        matched.map(|matched| Rc::new(Typeface::matched(matched, weight, style, stretch)) as Rc<dyn IPlatformTypeface>)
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
        let bytes = unsafe { Owned::new(ffi::d2_font_family_faces(family.as_ptr())).bytes() };
        let faces: Vec<_> = String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| {
                let values: Vec<i32> = line.split(',').filter_map(|v| v.parse().ok()).collect();
                (values.len() == 3).then(|| {
                    ferroui_rendering_contracts::media::Typeface::from_name_with_style(
                        name,
                        match values[1] {
                            1 => FontStyle::Italic,
                            2 => FontStyle::Oblique,
                            _ => FontStyle::Normal,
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

struct ShapeAnalysisEntry {
    owner: Weak<[u16]>,
    language: CString,
    rtl: bool,
    analysis: Option<Rc<Owned>>,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static SHAPE_ANALYSES: RefCell<VecDeque<ShapeAnalysisEntry>> = const { RefCell::new(VecDeque::new()) };
}

pub(crate) fn trim_font_caches() {
    SHAPE_ANALYSES.with(|entries| entries.borrow_mut().clear());
}

pub(super) fn shape_analysis(
    text: &ReadOnlyMemory<u16>,
    language: &CString,
    rtl: bool,
) -> Option<Rc<Owned>> {
    const MAX_CACHED_ANALYSES: usize = 4;
    let owner = text.owner().filter(|owner| {
        (257..=128 * 1024).contains(&owner.len()) && !text.is_empty() && text.len() < owner.len()
    })?;
    // Short runs backed by independent buffers, such as tab padding, leave
    // the paragraph analysis for their neighboring text in the cache.
    SHAPE_ANALYSES.with(|entries| {
        let mut entries = entries.borrow_mut();
        // A weak owner keeps the allocation of its text: entries of dropped text leave first.
        entries.retain(|entry| entry.owner.strong_count() > 0);
        if let Some(index) = entries.iter().position(|entry| {
            std::ptr::eq(entry.owner.as_ptr(), Rc::as_ptr(owner))
                && entry.language == *language
                && entry.rtl == rtl
        }) {
            let entry = entries.remove(index).expect("entry found by index");
            let analysis = entry.analysis.clone();
            entries.push_front(entry);
            return analysis;
        }
        let analysis = unsafe {
            Owned::try_new(ffi::d2_analyze_shape_owner(
                owner.as_ptr(),
                owner.len(),
                language.as_ptr(),
                i32::from(rtl),
            ))
        }
        .map(Rc::new);
        if entries.len() == MAX_CACHED_ANALYSES {
            entries.pop_back();
        }
        // Cache declined owners too, so a multiline owner is checked once.
        entries.push_front(ShapeAnalysisEntry {
            owner: Rc::downgrade(owner),
            language: language.clone(),
            rtl,
            analysis: analysis.clone(),
        });
        analysis
    })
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
            .expect("DirectWrite requires a Direct2D typeface");
        let mut glyphs: Vec<ffi::Glyph> = Vec::with_capacity(text.len());
        extern "C" fn emit(p: ffi::Ptr, g: ffi::Glyph) {
            unsafe { (&mut *(p as *mut Vec<ffi::Glyph>)).push(g) }
        }
        let features = options.font_features();
        let mut tags = Vec::new();
        let mut values = Vec::new();
        let mut feature_starts = Vec::new();
        let mut feature_ends = Vec::new();
        if let Some(features) = features {
            for f in features.iter() {
                tags.push(OpenTypeTag::parse(&f.tag).value());
                values.push(f.value as i32);
                feature_starts.push(f.start as u32);
                feature_ends.push(f.end as u32);
            }
        }
        // Preserve the paragraph's UTF-16 joining context across formatter slices.
        // The adapter uses the original delimiters to exclude unrelated paragraphs.
        let units = text.owner().map(|v| v.as_ref()).unwrap_or_default();
        let language = CString::new(
            options
                .culture()
                .map(ToString::to_string)
                .unwrap_or_default(),
        )
        .unwrap();
        let right_to_left = options.bidi_level() & 1 != 0;
        let analysis = shape_analysis(text, &language, right_to_left);
        let result = unsafe {
            ffi::d2_shape(
                native.font.raw(),
                units.as_ptr(),
                units.len(),
                text.offset_in_owner(),
                text.len(),
                language.as_ptr(),
                options.font_rendering_em_size(),
                i32::from(right_to_left),
                tags.as_ptr(),
                values.as_ptr(),
                feature_starts.as_ptr(),
                feature_ends.as_ptr(),
                tags.len(),
                analysis.as_ref().map_or(std::ptr::null_mut(), |analysis| analysis.0),
                &mut glyphs as *mut _ as ffi::Ptr,
                emit,
            )
        };
        // Text the system cannot shape is an empty run.
        if result == 0 {
            glyphs.clear();
        }
        let shaped = ShapedBuffer::new(
            text.clone(),
            glyphs.len(),
            face.clone(),
            options.font_rendering_em_size(),
            options.bidi_level(),
        );
        for (i, g) in glyphs.iter().enumerate() {
            let mut id = g.glyph;
            if matches!(
                text.span().get(g.cluster as usize),
                Some(10 | 13 | 0x2028 | 0x2029)
            ) {
                id = face.character_to_glyph_map().get_glyph(32);
            }
            let last_in_cluster = glyphs
                .get(i + 1)
                .is_none_or(|next| next.cluster != g.cluster);
            let control = matches!(
                text.span().get(g.cluster as usize),
                Some(10 | 13 | 0x2028 | 0x2029 | 0x200c | 0x200d)
            );
            let mut advance = if control {
                0.
            } else {
                g.advance
                    + if last_in_cluster {
                        options.letter_spacing()
                    } else {
                        0.
                    }
            };
            if text.span().get(g.cluster as usize) == Some(&9) {
                id = face.character_to_glyph_map().get_glyph(32);
                advance = if options.incremental_tab_width() > 0.0 {
                    options.incremental_tab_width()
                } else {
                    4.0 * face.try_get_horizontal_glyph_advance(id).unwrap_or(0) as f64
                        * options.font_rendering_em_size()
                        / face.metrics().design_em_height as f64
                };
            }
            // The glyphs are in visual order and are positioned from left to right. The
            // system measures the horizontal offset along the reading direction, so in a
            // right-to-left run a positive offset points to the left.
            let x = if right_to_left { -g.x } else { g.x };
            shaped.set(
                i,
                GlyphInfo::with_offset(id, g.cluster, advance, Vector::new(x, g.y)),
            );
        }
        shaped
    }
}
