use ferroui_rendering_contracts::media::fonts::OpenTypeTag;
use ferroui_rendering_contracts::media::{
    FontSimulations, FontStretch, FontStyle, FontVariation, FontVariationAxis, FontVariationDesign,
    FontVariationInstance, FontVariationSettings, FontWeight, IFontMemory, IPlatformTypeface,
    IPlatformTypefaceSimulator,
};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use kurbo::{Affine, BezPath, Diagonal2, Join, Shape};
use peniko::{Blob, FontData};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::tables::os2::SelectionFlags;
use skrifa::raw::types::Tag;
use skrifa::raw::TableProvider;
use skrifa::string::StringId;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::any::Any;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// The slant of the oblique simulation: the horizontal shear of a glyph in
/// a space of which y points down, as the Skia backend sets it on its font.
pub const OBLIQUE_SKEW: f64 = -0.3;

/// The width of the outline the bold simulation adds around a glyph, for an
/// em size, in the units of the em size.
///
/// This is the rule of Skia's fake bold, which the Skia backend uses: a
/// twenty-fourth of the em size at 9 and below, a thirty-second at 36 and
/// above, interpolated between; the outline is stroked with that width, so
/// a glyph grows by half of it on every side.
///
/// Native glyph rendering evaluates this at the requested em size. Public
/// glyph paths evaluate it at the canonical path size, then scale the whole
/// outline to the requested size; see [`VelloFontFace::glyph_path`].
pub fn bold_simulation_outline_width(em_size: f64) -> f64 {
    const KEYS: (f64, f64) = (9.0, 36.0);
    const VALUES: (f64, f64) = (1.0 / 24.0, 1.0 / 32.0);

    let scale = if em_size <= KEYS.0 {
        VALUES.0
    } else if em_size >= KEYS.1 {
        VALUES.1
    } else {
        VALUES.0 + (VALUES.1 - VALUES.0) * (em_size - KEYS.0) / (KEYS.1 - KEYS.0)
    };

    em_size * scale
}

/// The font of a typeface as the renderers and the glyph runs use it: the
/// bytes of the font file, the font in it, the position in the variation
/// space and the simulations. It is what a glyph run keeps of its typeface,
/// and unlike the typeface it may be sent to the thread that draws.
#[derive(Debug)]
pub struct VelloFontFace {
    data: FontData,
    normalized_coords: Vec<NormalizedCoord>,
    normalized_coord_bits: Vec<i16>,
    units_per_em: u16,
    has_head_table: bool,
    font_simulations: FontSimulations,
    /// The bounds of the outlines of the glyphs that were asked for, in
    /// the units of the font: a glyph run measures every glyph it is made
    /// of, and a text is made of the same glyphs again and again.
    glyph_bounds: Mutex<HashMap<u16, Option<kurbo::Rect>>>,
}

impl VelloFontFace {
    /// Whether the renderers can draw glyphs of the font.
    ///
    /// They read the em square from the `head` table and fail without one.
    /// A font without it is a bitmap font of Apple (`bhed`, `bdat`), of
    /// which no renderer of the Vello project draws the glyphs: such a font
    /// is a typeface with metrics, and its glyph runs draw nothing.
    pub fn is_drawable(&self) -> bool {
        self.has_head_table
    }

    /// The font file and the index of the font in it, as the renderers take
    /// them.
    pub fn data(&self) -> &FontData {
        &self.data
    }

    /// The position in the variation space of the font, a coordinate for
    /// each axis in the order of the font; empty for the default instance.
    pub fn normalized_coords(&self) -> &[NormalizedCoord] {
        &self.normalized_coords
    }

    /// The position in the variation space as the renderers take it: the
    /// coordinates as fixed-point numbers of 14 fractional bits.
    pub fn normalized_coord_bits(&self) -> &[i16] {
        &self.normalized_coord_bits
    }

    /// The units of the em square of the font.
    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    /// The simulations that are applied when the font is drawn.
    pub fn font_simulations(&self) -> FontSimulations {
        self.font_simulations
    }

    /// The tables of the font.
    ///
    /// # Panics
    /// Never for a face of a typeface: the font was read when the typeface
    /// was created.
    pub fn font_ref(&self) -> FontRef<'_> {
        FontRef::from_index(self.data.data.data(), self.data.index)
            .unwrap_or_else(|_| panic!("The font data of a typeface is a font"))
    }

    /// The outline of a glyph at an em size, in a space of which y points
    /// down and the origin is the origin of the glyph on the baseline,
    /// without hinting and with the simulations of the face applied: the
    /// bold simulation widens the outline, the oblique one shears it.
    /// Simulated bold paths use the same canonical em size of 64 as Skia's
    /// public glyph geometry, then scale the completed outline. They remain
    /// the same scalable shape at every requested size.
    ///
    /// Returns `None` for a glyph the font does not have or that has no
    /// outline (a bitmap glyph); a glyph without contours (a space) is an
    /// empty path.
    pub fn glyph_path(&self, glyph_index: u16, em_size: f64) -> Option<BezPath> {
        self.glyph_path_with(glyph_index, em_size, self.font_simulations)
    }

    /// The outline of a glyph in the units of the font, y pointing up,
    /// without simulations.
    fn unscaled_glyph_path_from_font(&self, font: &FontRef<'_>, glyph_index: u16) -> Option<BezPath> {
        let glyph = font.outline_glyphs().get(GlyphId::new(glyph_index as u32))?;

        let mut pen = PathPen(BezPath::new());
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::new(&self.normalized_coords));
        glyph.draw(settings, &mut pen).ok()?;

        Some(pen.0)
    }

    /// Acquires the glyph-bounds cache once for a batch of lookups at `em_size`
    /// (such as all glyphs of a `GlyphRunImpl`), parsing `FontRef` lazily only on
    /// cache misses. Both plain and simulated (bold/oblique) faces are cached:
    /// plain faces in unscaled font units (y-up) and simulated faces at
    /// `CANONICAL_PATH_EM_SIZE` (64.0, y-down), linearly scaled to `em_size`.
    pub(crate) fn glyph_bounds_lookup(&self, em_size: f64) -> Option<GlyphBoundsLookup<'_>> {
        if !(em_size.is_finite() && em_size > 0.0) {
            return None;
        }
        let simulated = !self.font_simulations.is_empty();
        let scale = if simulated {
            em_size / CANONICAL_PATH_EM_SIZE
        } else {
            em_size / self.units_per_em.max(1) as f64
        };
        Some(GlyphBoundsLookup {
            face: self,
            cache: self.glyph_bounds.lock().unwrap_or_else(|e| e.into_inner()),
            font: None,
            scale,
            simulated,
        })
    }

    /// The bounds of the outline of a glyph at an em size, in the space of
    /// [`glyph_path`](Self::glyph_path), with the simulations of the face.
    ///
    /// Returns `None` for a glyph without an outline and `Some(None)` for
    /// one without contours.
    pub fn glyph_path_bounds(&self, glyph_index: u16, em_size: f64) -> Option<Option<kurbo::Rect>> {
        self.glyph_bounds_lookup(em_size)?.get(glyph_index)
    }

    fn glyph_path_with(&self, glyph_index: u16, em_size: f64, font_simulations: FontSimulations) -> Option<BezPath> {
        if !(em_size.is_finite() && em_size > 0.0) {
            return None;
        }
        let font = self.font_ref();
        self.glyph_path_from_font(&font, glyph_index, em_size, font_simulations)
    }

    fn glyph_path_from_font(
        &self,
        font: &FontRef<'_>,
        glyph_index: u16,
        em_size: f64,
        font_simulations: FontSimulations,
    ) -> Option<BezPath> {
        // SkFont::getPaths calls setupForAsPaths before obtaining an outline:
        // the font is set to SkFontPriv::kCanonicalTextSizeForPaths (64), so
        // useStrokeForFakeBold expands it at that size, then getPaths scales
        // the completed path to the requested em size. Applying the native
        // glyph rasterizer's size-dependent expansion here instead makes
        // small public outlines too heavy and changes their scalable shape.
        // https://github.com/google/skia/blob/main/src/core/SkFont.cpp
        let bold = font_simulations.contains(FontSimulations::Bold);
        let path_em_size = if bold { CANONICAL_PATH_EM_SIZE } else { em_size };

        // Scale the font's outline in f64, without first rounding the size to
        // the single precision of the font scaler.
        let scale = path_em_size / self.units_per_em.max(1) as f64;
        let mut path = Affine::scale_non_uniform(scale, -scale) * self.unscaled_glyph_path_from_font(font, glyph_index)?;

        if bold && !path.elements().is_empty() {
            let amount = bold_simulation_outline_width(path_em_size) / 2.0;
            path = kurbo::expand_path(&path, Diagonal2::new(amount, amount), Join::Miter, 4.0, 0.01);
        }

        if font_simulations.contains(FontSimulations::Oblique) {
            path = Affine::skew(OBLIQUE_SKEW, 0.0) * path;
        }

        if bold && em_size != path_em_size {
            path = Affine::scale(em_size / path_em_size) * path;
        }

        Some(path)
    }
}

/// Canonical em size used when expanding simulated bold outlines and caching
/// simulated glyph bounds (`SkFontPriv::kCanonicalTextSizeForPaths`).
const CANONICAL_PATH_EM_SIZE: f64 = 64.0;

/// Single-lock batched glyph-bounds lookup handle returned by
/// [`VelloFontFace::glyph_bounds_lookup`].
pub(crate) struct GlyphBoundsLookup<'a> {
    face: &'a VelloFontFace,
    cache: std::sync::MutexGuard<'a, HashMap<u16, Option<kurbo::Rect>>>,
    font: Option<FontRef<'a>>,
    scale: f64,
    simulated: bool,
}

impl GlyphBoundsLookup<'_> {
    pub(crate) fn get(&mut self, glyph_index: u16) -> Option<Option<kurbo::Rect>> {
        let bounds = *self.cache.entry(glyph_index).or_insert_with(|| {
            // `None` for no outline, an empty rectangle marked by a
            // negative width for no contours.
            let font = self.font.get_or_insert_with(|| self.face.font_ref());
            let path = if self.simulated {
                self.face.glyph_path_from_font(font, glyph_index, CANONICAL_PATH_EM_SIZE, self.face.font_simulations)?
            } else {
                self.face.unscaled_glyph_path_from_font(font, glyph_index)?
            };

            Some(if path.elements().is_empty() { kurbo::Rect::new(0.0, 0.0, -1.0, 0.0) } else { path.bounding_box() })
        });

        let bounds = bounds?;
        if bounds.x1 < bounds.x0 {
            return Some(None);
        }

        let scale = self.scale;
        if self.simulated {
            Some(Some(kurbo::Rect::new(bounds.x0 * scale, bounds.y0 * scale, bounds.x1 * scale, bounds.y1 * scale)))
        } else {
            Some(Some(kurbo::Rect::new(bounds.x0 * scale, -bounds.y1 * scale, bounds.x1 * scale, -bounds.y0 * scale)))
        }
    }
}

/// Collects the outline of a glyph as a path.
struct PathPen(BezPath);

impl OutlinePen for PathPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x as f64, y as f64));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x as f64, y as f64));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to((cx0 as f64, cy0 as f64), (x as f64, y as f64));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to((cx0 as f64, cy0 as f64), (cx1 as f64, cy1 as f64), (x as f64, y as f64));
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

/// A platform typeface over the bytes of a font file.
///
/// The Skia backend wraps a typeface of Skia, which reads the font; here
/// the font is read with `skrifa`: its identity (family name, weight, style,
/// stretch) from the `name`, `OS/2` and `head` tables, its tables from the
/// table directory, the outlines of its glyphs by the scaler of `skrifa`.
/// The metrics of the glyph typeface are the base library's own, from the
/// tables this typeface serves, and the shaper reads the same tables.
pub struct VelloTypeface {
    face: Arc<VelloFontFace>,
    /// The values of the axes of the font the typeface was asked for, which the shaper is given:
    /// empty for the default instance. Kept as plain values so that the typeface stays `Send`
    /// and `Sync`.
    variations: Box<[FontVariation]>,
    family_name: String,
    font_simulations: FontSimulations,
    weight: FontWeight,
    style: FontStyle,
    stretch: FontStretch,
}

impl VelloTypeface {
    /// Creates the typeface of the first font of a font file, applying the
    /// given style simulations when it is drawn.
    ///
    /// Returns `None` when the bytes are not a font.
    pub fn from_bytes(bytes: Vec<u8>, font_simulations: FontSimulations) -> Option<Rc<Self>> {
        Self::new(Blob::new(Arc::new(bytes)), 0, font_simulations, &[])
    }

    /// Creates the typeface of the first font of a font file at values of
    /// the axes of a variable font (see [`VelloTypeface::new`]).
    pub fn from_bytes_with_variations(
        bytes: Vec<u8>,
        font_simulations: FontSimulations,
        variation_settings: &[(&str, f32)],
    ) -> Option<Rc<Self>> {
        Self::new(Blob::new(Arc::new(bytes)), 0, font_simulations, variation_settings)
    }

    /// Creates the typeface of a font of a font file or collection.
    ///
    /// `variation_settings` are values of axes of a variable font by their
    /// tags, in the units of the axes (a weight of 700 for `wght`); an axis
    /// the font does not have is ignored and an axis that is not named
    /// keeps its default.
    ///
    /// Returns `None` when the bytes are not a font or the collection has no
    /// font of that index.
    pub fn new(
        data: Blob<u8>,
        index: u32,
        font_simulations: FontSimulations,
        variation_settings: &[(&str, f32)],
    ) -> Option<Rc<Self>> {
        let font = FontRef::from_index(data.data(), index).ok()?;

        // The em square: of the `head` table, or of the table a bitmap font
        // of Apple has in its place, which has the same layout.
        let head = font.head().ok();
        let units_per_em = match &head {
            Some(head) => head.units_per_em(),
            None => font
                .table_data(Tag::new(b"bhed"))
                .and_then(|table| table.as_bytes().get(18..20).map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]])))
                .unwrap_or(1000),
        };

        let settings: Vec<(Tag, f32)> = variation_settings
            .iter()
            .filter_map(|(tag, value)| Some((Tag::new_checked(tag.as_bytes()).ok()?, *value)))
            .collect();

        let axes = font.axes();
        let (normalized_coords, variations) = if settings.iter().any(|(tag, _)| axes.get_by_tag(*tag).is_some()) {
            let variations: Box<[FontVariation]> = settings
                .iter()
                .filter(|(tag, value)| axes.get_by_tag(*tag).is_some() && !value.is_nan())
                .map(|(tag, value)| {
                    FontVariation::new(OpenTypeTag::new(u32::from_be_bytes(tag.to_be_bytes())), *value as f64)
                })
                .collect();

            (axes.location(settings.iter().copied()).coords().to_vec(), variations)
        } else {
            (Vec::new(), Box::default())
        };

        let os2 = font.os2().ok();
        let has_head_table = head.is_some();
        let mac_style = head.as_ref().map(|head| head.mac_style());

        let mut weight = match &os2 {
            Some(os2) => FontWeight(os2.us_weight_class() as i32),
            None if mac_style.is_some_and(|style| style.bits() & 1 != 0) => FontWeight::Bold,
            None => FontWeight::Normal,
        };

        let mut style = match &os2 {
            Some(os2) if os2.fs_selection().contains(SelectionFlags::OBLIQUE) => FontStyle::Oblique,
            Some(os2) if os2.fs_selection().contains(SelectionFlags::ITALIC) => FontStyle::Italic,
            None if mac_style.is_some_and(|style| style.bits() & 2 != 0) => FontStyle::Italic,
            _ => FontStyle::Normal,
        };

        let mut stretch = os2
            .as_ref()
            .and_then(|os2| FontStretch::from_i32(os2.us_width_class() as i32))
            .unwrap_or(FontStretch::Normal);

        // An instance of a variable font is the weight and the width it was
        // asked for.
        for (tag, value) in &settings {
            if axes.get_by_tag(*tag).is_none() {
                continue;
            }

            if *tag == Tag::new(b"wght") {
                weight = FontWeight(value.round() as i32);
            } else if *tag == Tag::new(b"wdth") {
                stretch = stretch_of_percentage(*value);
            } else if (*tag == Tag::new(b"ital") && *value >= 0.5) || (*tag == Tag::new(b"slnt") && *value != 0.0) {
                if style == FontStyle::Normal {
                    style = FontStyle::Italic;
                }
            }
        }

        // The family as a user of the font names it: the typographic family
        // where the font has one, else the family of its style group.
        let family_name = [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]
            .into_iter()
            .find_map(|id| font.localized_strings(id).english_or_first())
            .map(|name| name.chars().collect::<String>())
            .unwrap_or_default();

        Some(Rc::new(Self {
            face: Arc::new(VelloFontFace {
                data: FontData::new(data, index),
                normalized_coord_bits: normalized_coords.iter().map(|coord| coord.to_bits()).collect(),
                normalized_coords,
                units_per_em,
                has_head_table,
                font_simulations,
                glyph_bounds: Mutex::new(HashMap::new()),
            }),
            variations,
            family_name,
            font_simulations,
            weight,
            style,
            stretch,
        }))
    }

    /// A typeface of the same font data at the same position with other simulations and the
    /// attributes it reports: the bytes of the font are shared, not copied. The bounds of the
    /// glyphs are measured again, as the simulations change the outlines.
    fn simulated(
        &self,
        font_simulations: FontSimulations,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Rc<Self> {
        let face = &self.face;
        Rc::new(Self {
            face: Arc::new(VelloFontFace {
                data: face.data.clone(),
                normalized_coords: face.normalized_coords.clone(),
                normalized_coord_bits: face.normalized_coord_bits.clone(),
                units_per_em: face.units_per_em,
                has_head_table: face.has_head_table,
                font_simulations,
                glyph_bounds: Mutex::new(HashMap::new()),
            }),
            variations: self.variations.clone(),
            family_name: self.family_name.clone(),
            font_simulations,
            weight,
            style,
            stretch,
        })
    }

    /// The font as the renderers and the glyph runs use it.
    pub fn face(&self) -> &Arc<VelloFontFace> {
        &self.face
    }

    /// Recovers the backend typeface behind a platform typeface.
    ///
    /// Returns `None` for typefaces created by another backend.
    pub fn try_get(platform_typeface: &dyn IPlatformTypeface) -> Option<&VelloTypeface> {
        platform_typeface.as_any().downcast_ref::<VelloTypeface>()
    }
}

/// The stretch of a width in percent of the normal width, as the `wdth`
/// axis of a variable font has it: the nearest of the nine classes.
fn stretch_of_percentage(percentage: f32) -> FontStretch {
    const CLASSES: [f32; 9] = [50.0, 62.5, 75.0, 87.5, 100.0, 112.5, 125.0, 150.0, 200.0];

    let mut nearest = 4;
    for (index, class) in CLASSES.iter().enumerate() {
        if (class - percentage).abs() < (CLASSES[nearest] - percentage).abs() {
            nearest = index;
        }
    }

    FontStretch::from_i32(nearest as i32 + 1).unwrap_or(FontStretch::Normal)
}

impl IFontMemory for VelloTypeface {
    fn try_get_table(&self, tag: OpenTypeTag) -> Option<ReadOnlyMemory<u8>> {
        let data = self.face.font_ref().table_data(Tag::from_u32(tag.value()))?;
        let bytes = data.as_bytes();

        if bytes.is_empty() {
            return None;
        }

        Some(ReadOnlyMemory::from_slice(bytes))
    }

    fn dispose(&self) {
        // The font data is reference counted and released with the last
        // handle to it: this object, a glyph run, a scene.
    }
}

/// The simulator of a typeface of this backend, for `register_typeface_simulator`. A feature that
/// makes simulated faces registers it (the desktop feature `simulated-typefaces`), not the
/// backend: an application without one links no simulator.
pub fn typeface_simulator_of(typeface: &dyn IPlatformTypeface) -> Option<&dyn IPlatformTypefaceSimulator> {
    typeface.as_any().downcast_ref::<VelloTypeface>().map(|typeface| typeface as &dyn IPlatformTypefaceSimulator)
}

/// The simulations of a typeface are applied to its outlines when they are drawn
/// (`VelloFontFace::glyph_path`), so every variant can be made.
impl IPlatformTypefaceSimulator for VelloTypeface {
    fn try_create_simulated_typeface(
        &self,
        font_simulations: FontSimulations,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<dyn IPlatformTypeface>> {
        let typeface: Rc<dyn IPlatformTypeface> = self.simulated(font_simulations, style, weight, stretch);
        Some(typeface)
    }
}

impl IPlatformTypeface for VelloTypeface {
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
            return FontVariationSettings::empty();
        }

        FontVariationSettings::new(self.variations.iter().copied())
    }

    /// The axes and the named instances of the font, read with `skrifa` (`fvar` and the `name`
    /// table).
    fn variation_design(&self) -> FontVariationDesign {
        let font = self.face.font_ref();
        let string = |id: StringId| -> Option<String> {
            font.localized_strings(id).english_or_first().map(|name| name.chars().collect())
        };
        let axes: Vec<_> = font.axes().iter().collect();
        FontVariationDesign {
            axes: axes
                .iter()
                .map(|axis| FontVariationAxis {
                    tag: OpenTypeTag::new(u32::from_be_bytes(axis.tag().to_be_bytes())),
                    name: string(axis.name_id()),
                    min_value: axis.min_value() as f64,
                    default_value: axis.default_value() as f64,
                    max_value: axis.max_value() as f64,
                    is_hidden: axis.is_hidden(),
                })
                .collect(),
            named_instances: font
                .named_instances()
                .iter()
                .map(|instance| FontVariationInstance {
                    name: string(instance.subfamily_name_id()),
                    postscript_name: instance.postscript_name_id().and_then(|id| string(id)),
                    coordinates: FontVariationSettings::new(axes.iter().zip(instance.user_coords()).map(
                        |(axis, value)| {
                            FontVariation::new(
                                OpenTypeTag::new(u32::from_be_bytes(axis.tag().to_be_bytes())),
                                value as f64,
                            )
                        },
                    )),
                })
                .collect(),
        }
    }

    /// The typeface of the same font data at the position: the axes of `settings` take their
    /// values, the others the values this typeface was made with. The optical size of a text is
    /// chosen with it (#859).
    fn with_variation_settings(&self, settings: &FontVariationSettings) -> Option<Rc<dyn IPlatformTypeface>> {
        let mut values: Vec<(String, f32)> = self
            .variations
            .iter()
            .filter(|variation| settings.try_get_value(variation.tag).is_none())
            .chain(settings.variations())
            .filter_map(|variation| {
                let tag = String::from_utf8(variation.tag.value().to_be_bytes().to_vec()).ok()?;
                Some((tag, variation.value as f32))
            })
            .collect();
        use ferroui_system::collections::SharedSort;
        values.sort_shared_by(|a, b| a.0.cmp(&b.0));
        let values: Vec<(&str, f32)> = values.iter().map(|(tag, value)| (tag.as_str(), *value)).collect();
        let data = &self.face.data;
        let typeface: Rc<dyn IPlatformTypeface> =
            VelloTypeface::new(data.data.clone(), data.index, self.font_simulations, &values)?;
        Some(typeface)
    }

    fn try_get_stream(&self) -> Option<Box<dyn Read>> {
        let bytes = self.face.data.data.data();

        if bytes.is_empty() {
            return None;
        }

        Some(Box::new(Cursor::new(bytes.to_vec())))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod font_data_tests {
    use super::*;
    use crate::FontManagerImpl;
    use ferroui_rendering_contracts::platform::IFontManagerImpl;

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
    fn the_stream_path_keeps_the_decoded_buffer_itself() {
        let bytes = include_bytes!("../../FerroUI.Rendering.Contracts/test_assets/fonts/Inter-Regular.ttf").to_vec();
        let address = bytes.as_ptr();
        let mut reader = MovingReader(bytes);
        let typeface = FontManagerImpl::new()
            .try_create_glyph_typeface_from_stream(&mut reader, FontSimulations::None)
            .expect("a typeface");
        assert_eq!(reader.0.capacity(), 0);
        let typeface = typeface.as_any().downcast_ref::<VelloTypeface>().expect("a Vello typeface");
        assert_eq!(typeface.face.data.data.data().as_ptr(), address, "no copy was made");
    }

    #[test]
    fn a_simulated_variant_shares_the_font_data() {
        let bytes = include_bytes!("../../FerroUI.Rendering.Contracts/test_assets/fonts/Inter-Regular.ttf").to_vec();
        let source = VelloTypeface::from_bytes(bytes, FontSimulations::Bold).expect("a typeface");
        let simulations = FontSimulations::Oblique;
        let variant = typeface_simulator_of(&*source)
            .expect("a simulator")
            .try_create_simulated_typeface(simulations, FontStyle::Oblique, FontWeight::Bold, FontStretch::Normal)
            .expect("a variant");
        let variant = VelloTypeface::try_get(&*variant).expect("a Vello typeface");
        assert_eq!(variant.face.data.data.data().as_ptr(), source.face.data.data.data().as_ptr());
        assert_eq!(variant.face.data.data.id(), source.face.data.data.id(), "the same blob");
        assert_eq!(variant.font_simulations(), simulations, "the bold of the source is left out");
        assert_eq!(variant.face.font_simulations(), simulations);
        assert_eq!(
            (variant.style(), variant.weight(), variant.stretch()),
            (FontStyle::Oblique, FontWeight::Bold, FontStretch::Normal)
        );
        assert_eq!(variant.family_name(), source.family_name());
        let upright = source.face.glyph_path(36, 16.0).expect("an outline").bounding_box();
        let slanted = variant.face.glyph_path(36, 16.0).expect("an outline").bounding_box();
        assert_ne!(upright, slanted, "the variant draws with its own simulations");
    }

    #[test]
    fn simulated_bold_and_oblique_glyph_path_bounds_match_outline_and_hit_cache() {
        let bytes = include_bytes!("../../FerroUI.Rendering.Contracts/test_assets/fonts/Inter-Regular.ttf").to_vec();
        for sims in [
            FontSimulations::Bold,
            FontSimulations::Oblique,
            FontSimulations::Bold | FontSimulations::Oblique,
        ] {
            let typeface = VelloTypeface::from_bytes(bytes.clone(), sims).expect("a typeface");
            let face = typeface.face();
            for em_size in [12.0, 24.0, 64.0] {
                let mut lookup = face.glyph_bounds_lookup(em_size).expect("valid em size");
                for glyph_id in [36u16, 40, 44, 50] {
                    let cached = lookup.get(glyph_id).expect("glyph exists").expect("has contours");
                    let direct = face.glyph_path(glyph_id, em_size).expect("outline").bounding_box();
                    assert!((cached.x0 - direct.x0).abs() < 1e-9, "{sims:?}@{em_size} g{glyph_id} x0");
                    assert!((cached.y0 - direct.y0).abs() < 1e-9, "{sims:?}@{em_size} g{glyph_id} y0");
                    assert!((cached.x1 - direct.x1).abs() < 1e-9, "{sims:?}@{em_size} g{glyph_id} x1");
                    assert!((cached.y1 - direct.y1).abs() < 1e-9, "{sims:?}@{em_size} g{glyph_id} y1");
                }
            }
            assert_eq!(face.glyph_bounds.lock().unwrap().len(), 4);
        }
    }
}
