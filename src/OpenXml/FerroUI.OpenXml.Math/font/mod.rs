//! The fonts of equations: which one is taken, its measures for mathematics, and its glyphs.

mod table;

pub(crate) use table::{Constant, Corner};

use ferroui_document_text::{
    Face, LineOptions, ParagraphSource, Run as TextRun, RunContent, RunStyle, ShapedParagraph,
    TextContext,
};
use ferroui_geometry::{Point, Rect};
use ferroui_rendering_contracts::media::fonts::OpenTypeTag;
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{GlyphRun, GlyphTypeface};
use ferroui_rendering_contracts::platform::{render_interface, IPlatformRenderInterface};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use table::{MathTable, Part, Substitutes, CONSTANTS};

/// Fonts for mathematics, the ones that are most like the font of the word processor first. The
/// last ones are fonts for text that have a table for mathematics.
const MATH_FONTS: [&str; 20] = [
    "Cambria Math",
    "STIX Two Math",
    "XITS Math",
    "STIX Math",
    "TeX Gyre Termes Math",
    "Libertinus Math",
    "Latin Modern Math",
    "NewComputerModernMath",
    "New Computer Modern Math",
    "DejaVu Math TeX Gyre",
    "TeX Gyre Pagella Math",
    "TeX Gyre Bonum Math",
    "TeX Gyre Schola Math",
    "Asana Math",
    "Garamond-Math",
    "Fira Math",
    "FreeSerif",
    "DejaVu Serif",
    "DejaVu Sans",
    "Noto Sans Math",
];

/// Fonts for the letters where no font for mathematics is there.
const TEXT_FONTS: [&str; 6] = [
    "Cambria",
    "Caladea",
    "Times New Roman",
    "Liberation Serif",
    "Times",
    "Noto Serif",
];

/// The size at which the outline of a glyph is measured when the font does not say its box.
const MEASURED_SIZE: f64 = 1000.0;
/// The most pieces a stretched glyph is put together of.
const MAX_PIECES: usize = 2048;

/// The fonts of equations on the current thread. One context serves all documents.
pub struct MathContext {
    pub(crate) text: Rc<TextContext>,
    pub(crate) render: Rc<dyn IPlatformRenderInterface>,
    fonts: RefCell<HashMap<Arc<str>, Rc<MathFont>>>,
    texts: RefCell<HashMap<TextKey, Rc<TextGlyphs>>>,
}

/// What a text is shaped with.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct TextKey {
    pub text: Box<str>,
    pub family: Arc<str>,
    pub is_bold: bool,
    pub is_italic: bool,
}

/// The shaped texts that are kept. Equations have few different ones.
const MAX_TEXTS: usize = 4096;

/// A text with its glyphs, at a size of [`TextGlyphs::SIZE`].
pub(crate) struct TextGlyphs {
    pub runs: Vec<Rc<GlyphRun>>,
    /// The left edge of each character, and the right edge of the last one.
    pub stops: Vec<f64>,
    /// The box of what is drawn.
    pub ink: Option<Rect>,
}

impl TextGlyphs {
    pub const SIZE: f64 = 100.0;
}

/// The box of the ink of a glyph around its origin, in em. The descent goes down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extent {
    pub left: f64,
    pub right: f64,
    pub ascent: f64,
    pub descent: f64,
}

/// A glyph, or several ones that are put together, for a height or a width.
#[derive(Clone, Debug)]
pub(crate) enum Stretched {
    Glyph(u16),
    /// Glyphs with their distances from the bottom or the left in em, the length of the whole,
    /// and its italics correction.
    Assembly {
        pieces: Vec<(u16, f64)>,
        length: f64,
        italic: f64,
    },
    /// A glyph that has to be drawn taller or wider by a factor.
    Scaled(u16, f64),
}

/// A font with what equations ask of it. Lengths are in em.
pub(crate) struct MathFont {
    pub face: Rc<Face>,
    em: f64,
    table: Option<MathTable>,
    substitutes: Substitutes,
    constants: [f64; CONSTANTS],
    pub script_scale: f64,
    pub script_script_scale: f64,
    pub display_operator_height: f64,
    pub degree_raise: f64,
    has_boxes: bool,
    extents: RefCell<HashMap<u16, Extent>>,
    render: Rc<dyn IPlatformRenderInterface>,
}

/// The features for glyphs of scripts, letters without a dot, and low accents.
const FEATURES: [&[u8; 4]; 3] = [b"ssty", b"dtls", b"flac"];
pub(crate) const SCRIPT_FORMS: usize = 0;
pub(crate) const DOTLESS_FORMS: usize = 1;
pub(crate) const FLAT_ACCENTS: usize = 2;

impl MathContext {
    /// A context with the fonts of a text context, for a render backend.
    pub fn new(text: Rc<TextContext>, render: Rc<dyn IPlatformRenderInterface>) -> Self {
        Self {
            text,
            render,
            fonts: RefCell::default(),
            texts: RefCell::default(),
        }
    }

    /// A context with the fonts and the render backend of the running platform.
    pub fn current() -> Self {
        Self::new(TextContext::current(), render_interface())
    }

    /// Forgets the fonts, after some were added or removed.
    pub fn clear(&self) {
        self.fonts.borrow_mut().clear();
        self.texts.borrow_mut().clear();
    }

    /// The name of the font that equations get when a document asks for `family`.
    pub fn font_name(&self, family: &str) -> String {
        self.font(family).face.typeface.family_name().to_owned()
    }

    pub(crate) fn font(&self, family: &str) -> Rc<MathFont> {
        if let Some(font) = self.fonts.borrow().get(family) {
            return Rc::clone(font);
        }
        let font = Rc::new(self.find_font(family));
        self.fonts
            .borrow_mut()
            .insert(family.into(), Rc::clone(&font));
        font
    }

    fn find_font(&self, family: &str) -> MathFont {
        let load = |name: &str| {
            let font = self
                .text
                .has_family(name)
                .then(|| self.text.face(&Arc::from(name), 400, false))?;
            Some(MathFont::new(font, Rc::clone(&self.render)))
        };
        // A font without a table can still be the only one with the characters.
        let mut without_table = None;
        for name in std::iter::once(family).chain(MATH_FONTS) {
            match load(name) {
                Some(font) if font.table.is_some() => return font,
                Some(font) if name == "Noto Sans Math" => without_table = Some(font),
                _ => {}
            }
        }
        let text = TEXT_FONTS.into_iter().find_map(load);
        text.or(without_table).unwrap_or_else(|| {
            MathFont::new(
                self.text.face(&Arc::from("Times New Roman"), 400, false),
                Rc::clone(&self.render),
            )
        })
    }

    /// The glyphs of a text that is no mathematics, or of a character that the font for
    /// mathematics does not have.
    pub(crate) fn text(&self, key: TextKey) -> Rc<TextGlyphs> {
        if let Some(known) = self.texts.borrow().get(&key) {
            return Rc::clone(known);
        }
        let glyphs = Rc::new(self.shape(&key));
        let mut texts = self.texts.borrow_mut();
        if texts.len() >= MAX_TEXTS {
            texts.clear();
        }
        texts.insert(key, Rc::clone(&glyphs));
        glyphs
    }

    fn shape(&self, key: &TextKey) -> TextGlyphs {
        let mut style = RunStyle::new(&key.family, TextGlyphs::SIZE as f32);
        for slot in &mut style.fonts {
            slot.weight = if key.is_bold { 700 } else { 400 };
            slot.italic = key.is_italic;
        }
        let style = self.text.style(&style);
        // Characters with a meaning for paragraphs have none here.
        let printed = |unit: u16| match unit {
            0..0x20 | 0x7F | 0x2028 | 0x2029 | 0xFFFC => u16::from(b' '),
            _ => unit,
        };
        let units: Vec<u16> = key.text.encode_utf16().map(printed).collect();
        let runs = [TextRun {
            length: units.len(),
            style: Rc::clone(&style),
            content: RunContent::Text,
        }];
        let shaped: ShapedParagraph = self.text.shape(&ParagraphSource::new(&units, &runs, style));
        let mut glyphs = TextGlyphs {
            runs: Vec::new(),
            stops: Vec::new(),
            ink: None,
        };
        let lines = shaped.break_lines(&self.text, &LineOptions::new(f64::INFINITY));
        let Some(line) = lines.first() else {
            glyphs.stops = vec![0.0; key.text.chars().count() + 1];
            return glyphs;
        };
        for visual in shaped.visual_runs(line) {
            let Some(run) = visual.glyph_run(0.0) else {
                continue;
            };
            let bounds = run.build_geometry_impl_with(&*self.render).bounds();
            if bounds.width > 0.0 {
                glyphs.ink = Some(glyphs.ink.map_or(bounds, |ink| ink.union(bounds)));
            }
            glyphs.runs.push(run);
        }
        let mut offset = 0;
        for character in key.text.chars() {
            glyphs.stops.push(shaped.position(line, offset, false));
            offset += character.len_utf16();
        }
        glyphs.stops.push(shaped.position(line, offset, false));
        glyphs
    }
}

impl MathFont {
    fn new(face: Rc<Face>, render: Rc<dyn IPlatformRenderInterface>) -> Self {
        let read = |tag: &[u8; 4]| {
            let tag = OpenTypeTag::from_bytes(tag[0], tag[1], tag[2], tag[3]);
            face.typeface.platform_typeface().try_get_table(tag)
        };
        let em = f64::from(face.typeface.metrics().design_em_height.max(1));
        let table = read(b"MATH").and_then(|data| MathTable::new(data.span()));
        let substitutes = match read(b"GSUB").filter(|_| table.is_some()) {
            Some(data) => Substitutes::new(data.span(), &FEATURES),
            None => Substitutes::new(&[], &[]),
        };
        let percents = table
            .as_ref()
            .and_then(MathTable::script_percents)
            .unwrap_or((0, 0));
        let scale = |percent: i16, usual: f64| match percent {
            30..=100 => f64::from(percent) / 100.0,
            _ => usual,
        };
        let has_boxes = read(b"glyf").is_some();
        let mut font = Self {
            em,
            script_scale: scale(percents.0, 0.73),
            script_script_scale: scale(percents.1, 0.6),
            display_operator_height: 0.0,
            degree_raise: f64::from(
                table
                    .as_ref()
                    .and_then(MathTable::degree_raise_percent)
                    .filter(|percent| (1..=100).contains(percent))
                    .unwrap_or(66),
            ) / 100.0,
            constants: [0.0; CONSTANTS],
            has_boxes,
            extents: RefCell::default(),
            substitutes,
            table,
            face,
            render,
        };
        font.constants = font.measure();
        let height = font
            .table
            .as_ref()
            .and_then(MathTable::display_operator_height)
            .map_or(0.0, |height| f64::from(height) / em);
        // Some fonts have a height here that their own operators do not reach or that is none.
        font.display_operator_height = if height < 0.9 { 1.3 } else { height };
        font
    }

    /// The constants of the font. What the font does not say, or says as zero where that cannot
    /// be meant, comes from the height of its letters.
    fn measure(&self) -> [f64; CONSTANTS] {
        use Constant as C;
        let height = |character: char, usual: f64| {
            let glyph = self.glyph(character);
            glyph
                .map(|glyph| self.extent(glyph).ascent)
                .filter(|height| *height > 0.1)
                .unwrap_or(usual)
        };
        let x_height = height('x', 0.45);
        let cap_height = height('H', 0.66);
        let minus = self.glyph('−').map(|glyph| self.extent(glyph));
        let axis = minus.map_or(x_height / 2.0, |extent| {
            (extent.ascent - extent.descent) / 2.0
        });
        let thickness = minus
            .map_or(0.05, |extent| extent.ascent + extent.descent)
            .clamp(0.03, 0.09);
        let mut constants = [0.0; CONSTANTS];
        let usual: [(C, f64); CONSTANTS] = [
            (C::MathLeading, 0.15),
            (C::AxisHeight, axis),
            (C::AccentBaseHeight, x_height),
            (C::FlattenedAccentBaseHeight, cap_height),
            (C::SubscriptShiftDown, 0.2),
            (C::SubscriptTopMax, x_height * 0.8),
            (C::SubscriptBaselineDropMin, 0.16),
            (C::SuperscriptShiftUp, 0.36),
            (C::SuperscriptShiftUpCramped, 0.27),
            (C::SuperscriptBottomMin, x_height / 4.0),
            (C::SuperscriptBaselineDropMax, 0.24),
            (C::SubSuperscriptGapMin, thickness * 4.0),
            (C::SuperscriptBottomMaxWithSubscript, x_height * 0.8),
            (C::SpaceAfterScript, 0.05),
            (C::UpperLimitGapMin, 0.13),
            (C::UpperLimitBaselineRiseMin, 0.2),
            (C::LowerLimitGapMin, 0.13),
            (C::LowerLimitBaselineDropMin, 0.6),
            (C::StackTopShiftUp, 0.45),
            (C::StackTopDisplayStyleShiftUp, 0.68),
            (C::StackBottomShiftDown, 0.35),
            (C::StackBottomDisplayStyleShiftDown, 0.69),
            (C::StackGapMin, thickness * 3.0),
            (C::StackDisplayStyleGapMin, thickness * 6.0),
            (C::StretchStackTopShiftUp, 0.2),
            (C::StretchStackBottomShiftDown, 0.6),
            (C::StretchStackGapAboveMin, 0.1),
            (C::StretchStackGapBelowMin, 0.1),
            (C::FractionNumeratorShiftUp, 0.4),
            (C::FractionNumeratorDisplayStyleShiftUp, 0.65),
            (C::FractionDenominatorShiftDown, 0.36),
            (C::FractionDenominatorDisplayStyleShiftDown, 0.66),
            (C::FractionNumeratorGapMin, thickness),
            (C::FractionNumDisplayStyleGapMin, thickness * 2.5),
            (C::FractionRuleThickness, thickness),
            (C::FractionDenominatorGapMin, thickness),
            (C::FractionDenomDisplayStyleGapMin, thickness * 2.5),
            (C::SkewedFractionHorizontalGap, 0.3),
            (C::SkewedFractionVerticalGap, thickness),
            (C::OverbarVerticalGap, thickness * 2.5),
            (C::OverbarRuleThickness, thickness),
            (C::OverbarExtraAscender, thickness),
            (C::UnderbarVerticalGap, thickness * 2.5),
            (C::UnderbarRuleThickness, thickness),
            (C::UnderbarExtraDescender, thickness),
            (C::RadicalVerticalGap, thickness * 1.25),
            (
                C::RadicalDisplayStyleVerticalGap,
                thickness + x_height / 4.0,
            ),
            (C::RadicalRuleThickness, thickness),
            (C::RadicalExtraAscender, thickness),
            (C::RadicalKernBeforeDegree, 0.07),
            (C::RadicalKernAfterDegree, -0.27),
        ];
        for (constant, usual) in usual {
            let own = self
                .table
                .as_ref()
                .and_then(|table| table.constant(constant))
                .unwrap_or(0);
            let own = f64::from(own) / self.em;
            constants[constant as usize] = if own == 0.0 || own.abs() > 4.0 {
                usual
            } else {
                own
            };
        }
        constants
    }

    pub fn constant(&self, constant: Constant) -> f64 {
        self.constants[constant as usize]
    }

    pub fn typeface(&self) -> &Rc<GlyphTypeface> {
        &self.face.typeface
    }

    pub fn glyph(&self, character: char) -> Option<u16> {
        let glyph = self
            .face
            .typeface
            .character_to_glyph_map()
            .try_get_glyph(character as i32)?;
        (glyph != 0).then_some(glyph)
    }

    /// The form of a glyph that a feature gives.
    pub fn form(&self, feature: usize, glyph: u16, alternate: usize) -> Option<u16> {
        self.substitutes.get(feature, glyph, alternate)
    }

    pub fn advance(&self, glyph: u16) -> f64 {
        f64::from(
            self.face
                .typeface
                .try_get_horizontal_glyph_advance(glyph)
                .unwrap_or(0),
        ) / self.em
    }

    pub fn extent(&self, glyph: u16) -> Extent {
        if let Some(extent) = self.extents.borrow().get(&glyph) {
            return *extent;
        }
        let extent = if self.has_boxes {
            self.face
                .typeface
                .try_get_glyph_metrics(glyph)
                .map_or(Extent::default(), |metrics| {
                    let (x, y) = (f64::from(metrics.x_bearing), f64::from(metrics.y_bearing));
                    Extent {
                        left: x / self.em,
                        right: (x + f64::from(metrics.width)) / self.em,
                        ascent: y / self.em,
                        descent: (f64::from(metrics.height) - y) / self.em,
                    }
                })
        } else {
            let bounds = glyph_run(self.typeface(), MEASURED_SIZE, &[(glyph, 0.0, 0.0)])
                .build_geometry_impl_with(&*self.render)
                .bounds();
            Extent {
                left: bounds.x / MEASURED_SIZE,
                right: (bounds.x + bounds.width) / MEASURED_SIZE,
                ascent: -bounds.y / MEASURED_SIZE,
                descent: (bounds.y + bounds.height) / MEASURED_SIZE,
            }
        };
        self.extents.borrow_mut().insert(glyph, extent);
        extent
    }

    fn lengths(&self, value: Option<i16>) -> Option<f64> {
        value.map(|value| f64::from(value) / self.em)
    }

    pub fn italics_correction(&self, glyph: u16) -> Option<f64> {
        self.lengths(self.table.as_ref()?.italics_correction(glyph))
    }

    pub fn accent_attachment(&self, glyph: u16) -> Option<f64> {
        self.lengths(self.table.as_ref()?.accent_attachment(glyph))
    }

    pub fn is_extended_shape(&self, glyph: u16) -> bool {
        self.table
            .as_ref()
            .is_some_and(|table| table.is_extended_shape(glyph))
    }

    pub fn kern(&self, glyph: u16, corner: Corner, height: f64) -> f64 {
        let table = self.table.as_ref();
        self.lengths(table.and_then(|table| table.kern(glyph, corner, height * self.em)))
            .unwrap_or(0.0)
    }

    /// The forms of a glyph from the font, the smallest first and the plain one in front.
    pub fn variants(&self, glyph: u16, is_vertical: bool) -> Vec<(u16, f64)> {
        let extent = self.extent(glyph);
        let own = if is_vertical {
            extent.ascent + extent.descent
        } else {
            extent.right - extent.left
        };
        let mut all = vec![(glyph, own)];
        if let Some(table) = &self.table {
            let lengths = table.variants(glyph, is_vertical).into_iter();
            all.extend(
                lengths
                    .filter(|(other, _)| *other != glyph)
                    .map(|(glyph, length)| (glyph, f64::from(length) / self.em)),
            );
        }
        all
    }

    /// Whether an upright glyph can not be put together from pieces.
    pub fn has_no_pieces(&self, glyph: u16) -> bool {
        self.table
            .as_ref()
            .is_none_or(|table| table.assembly(glyph, true).is_none())
    }

    /// A form of a glyph that is as high or as wide as `length`. Where the font has none, the
    /// plain glyph is scaled if that is allowed, or the largest form is taken.
    pub fn stretch(
        &self,
        glyph: u16,
        is_vertical: bool,
        length: f64,
        may_scale: bool,
    ) -> Stretched {
        let variants = self.variants(glyph, is_vertical);
        if let Some((variant, _)) = variants.iter().find(|(_, own)| *own >= length) {
            return Stretched::Glyph(*variant);
        }
        let (largest, own) = variants.last().copied().unwrap_or((glyph, 0.0));
        let assembly = self
            .table
            .as_ref()
            .and_then(|table| table.assembly(glyph, is_vertical));
        if let Some((parts, italic)) = assembly {
            if let Some((pieces, total)) = self.assemble(&parts, length) {
                // Some fonts have pieces that are far too long together for this length. The
                // plain glyph is better then.
                let is_fitting = total < length.max(own) * 1.3;
                if is_fitting || may_scale && length > own * 2.5 {
                    let italic = f64::from(italic) / self.em;
                    return Stretched::Assembly {
                        pieces,
                        length: total,
                        italic,
                    };
                }
            }
        }
        if may_scale && own > 0.0 {
            Stretched::Scaled(largest, length / own)
        } else {
            Stretched::Glyph(largest)
        }
    }

    /// Puts pieces together to a length: as few of those that may repeat as are needed, and as
    /// much over each other as is allowed.
    fn assemble(&self, parts: &[Part], length: f64) -> Option<(Vec<(u16, f64)>, f64)> {
        let wanted = length * self.em;
        let least = f64::from(self.table.as_ref().map_or(0, MathTable::least_overlap));
        let fixed: f64 = parts
            .iter()
            .filter(|part| !part.is_repeated)
            .map(|part| f64::from(part.length))
            .sum();
        let fixed_count = parts.iter().filter(|part| !part.is_repeated).count();
        let repeated: f64 = parts
            .iter()
            .filter(|part| part.is_repeated)
            .map(|part| f64::from(part.length))
            .sum();
        let repeated_count = parts.len() - fixed_count;
        // The length with the least overlap, for a count of repetitions.
        let longest = |times: f64| {
            let pieces = fixed_count as f64 + times * repeated_count as f64;
            fixed + times * repeated - least * (pieces - 1.0).max(0.0)
        };
        let mut times = 0.0;
        if longest(0.0) < wanted || fixed_count == 0 {
            let step = repeated - least * repeated_count as f64;
            if step <= 0.0 {
                return None;
            }
            times = ((wanted - longest(0.0)) / step)
                .ceil()
                .max(if fixed_count == 0 { 1.0 } else { 0.0 });
        }
        if times * repeated_count as f64 > MAX_PIECES as f64 {
            return None;
        }
        let pieces: Vec<&Part> = parts
            .iter()
            .flat_map(|part| {
                std::iter::repeat_n(part, if part.is_repeated { times as usize } else { 1 })
            })
            .collect();
        let joints = pieces.len().saturating_sub(1);
        let extra = longest(times) - wanted;
        let share = if joints > 0 {
            extra.max(0.0) / joints as f64
        } else {
            0.0
        };
        let mut placed = Vec::with_capacity(pieces.len());
        let mut at = 0.0;
        for (index, part) in pieces.iter().enumerate() {
            if index > 0 {
                let before = pieces[index - 1];
                let most = f64::from(before.end_overlap.min(part.start_overlap)).max(least);
                // A piece never begins before the one in front of it.
                let overlap = (least + share).min(most).min(f64::from(before.length));
                at += f64::from(before.length) - overlap;
            }
            placed.push((part.glyph, at / self.em));
        }
        let total = at + pieces.last().map_or(0.0, |part| f64::from(part.length));
        (!placed.is_empty()).then_some((placed, total / self.em))
    }
}

/// Glyphs on one line at places around the origin, from left to right, with the axis of the
/// places going down.
pub(crate) fn glyph_run(
    typeface: &Rc<GlyphTypeface>,
    size: f64,
    glyphs: &[(u16, f64, f64)],
) -> Rc<GlyphRun> {
    let start = glyphs.first().map_or((0.0, 0.0), |(_, x, y)| (*x, *y));
    let infos: Vec<GlyphInfo> = (0..glyphs.len())
        .map(|index| {
            let (glyph, x, _) = glyphs[index];
            let end = glyphs.get(index + 1).map_or(x, |(_, next, _)| *next);
            GlyphInfo::new(glyph, index as i32, end - x)
        })
        .collect();
    let text = vec![u16::from(b' '); glyphs.len()];
    GlyphRun::new(
        Rc::clone(typeface),
        size,
        text.into(),
        infos.into(),
        Some(Point::new(start.0, start.1)),
        0,
    )
}
