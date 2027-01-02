//! What cells look like, resolved to fonts, colors and brushes, and kept from tile to tile.

use crate::layout::{Scale, PIXELS_PER_POINT};
use crate::paint::IconPart;
use crate::theme::Colors;
use ferroui_document_text::{Face, FontSlot, RunStyle, TextContext, TextStyle};
use ferroui_drawingml::drawing::ImageCache;
use ferroui_drawingml::theme::Theme;
use ferroui_rendering_contracts::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_rendering_contracts::media::{IBrush, IImmutableBrush, IPen, PenLineCap, PenLineJoin};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use ferroui_spreadsheet_core::conditional::Icon;
use ferroui_spreadsheet_core::style::{
    Alignment, BorderStyle, Color, Fill, Font, FontPosition, GradientFill, Palette, PatternType, StyleTable, Underline,
};
use ferroui_spreadsheet_core::{CellStyle, NumberFormat, StyleChange, StyleId, Workbook};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// A font at the zoom of the view. Heights are whole device pixels.
pub struct CellFont {
    pub(crate) text: Rc<TextStyle>,
    pub(crate) face: Rc<Face>,
    /// The em size on the canvas.
    pub(crate) size: f64,
    /// Glyphs and advances on the canvas of the printable ASCII characters, where the font has all.
    pub(crate) ascii: Option<Box<[(u16, f64)]>>,
    pub(crate) ascent: i32,
    pub(crate) descent: i32,
    /// The height of a line, with a pixel above and below the text.
    pub(crate) line: i32,
    pub(crate) rise: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Paint {
    None,
    Solid(u32),
    Pattern { pattern: PatternType, foreground: u32, background: u32 },
    Gradient(Arc<GradientFill>),
}

/// A border, resolved. The heavier one of two is the larger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Line {
    pub style: BorderStyle,
    pub color: u32,
}

impl Line {
    pub fn is_none(&self) -> bool {
        self.style == BorderStyle::None
    }
}

/// How a cell looks.
pub struct Appearance {
    pub(crate) font: Rc<CellFont>,
    pub(crate) color: u32,
    pub(crate) underline: Underline,
    pub(crate) strikethrough: bool,
    pub(crate) fill: Paint,
    pub(crate) left: Line,
    pub(crate) right: Line,
    pub(crate) top: Line,
    pub(crate) bottom: Line,
    /// The diagonal, whether it goes up and whether it goes down.
    pub(crate) diagonal: (Line, bool, bool),
    pub(crate) alignment: Alignment,
    pub(crate) format: Arc<NumberFormat>,
}

impl Appearance {
    pub(crate) fn has_borders(&self) -> bool {
        !(self.left.is_none() && self.right.is_none() && self.top.is_none() && self.bottom.is_none())
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FontKey {
    name: Arc<str>,
    /// In points.
    size: u64,
    bold: bool,
    italic: bool,
    position: FontPosition,
}

/// A style with the changes beneath and above it: those of a table and of conditional formats.
#[derive(PartialEq, Eq, Hash)]
struct ChangedStyle {
    id: StyleId,
    beneath: StyleChange,
    above: StyleChange,
}

/// What depends on the workbook and the zoom.
struct Resolved {
    scale: Scale,
    styles: Arc<StyleTable>,
    palette: Arc<Palette>,
    fonts: FxHashMap<FontKey, Rc<CellFont>>,
    looks: FxHashMap<StyleId, Rc<Appearance>>,
    changed: FxHashMap<ChangedStyle, Rc<Appearance>>,
}

/// A style, a color, the thickness of the line and where its dashes begin.
type PenKey = (BorderStyle, u32, i32, i32);

/// Fonts, colors, brushes and pens. One cache serves all tiles of a view.
pub struct Cache {
    pub(crate) render: Rc<dyn IPlatformRenderInterface>,
    pub(crate) context: Rc<TextContext>,
    pub(crate) colors: Colors,
    /// For the patterns and gradients that the drawings of Office paint too.
    pub(crate) theme: Theme,
    pub(crate) images: ImageCache,
    pub(crate) icons: RefCell<FxHashMap<Icon, Rc<[IconPart]>>>,
    /// Everything is in the color of the ink and nothing is filled.
    pub(crate) is_black_and_white: bool,
    outside: std::cell::OnceCell<Rc<Appearance>>,
    brushes: RefCell<FxHashMap<u32, Rc<dyn IBrush>>>,
    pens: RefCell<FxHashMap<PenKey, Rc<dyn IPen>>>,
    resolved: RefCell<Resolved>,
}

/// More looks than any worksheet has on the screen: what is over it is from cells seen before.
const MOST_LOOKS: usize = 20_000;

impl Cache {
    pub fn new(render: Rc<dyn IPlatformRenderInterface>, context: Rc<TextContext>, colors: Colors) -> Self {
        let resolved = Resolved {
            scale: Scale { zoom: 1.0, density: 1.0, digit_width: 7.0 },
            styles: Arc::default(),
            palette: Arc::default(),
            fonts: FxHashMap::default(),
            looks: FxHashMap::default(),
            changed: FxHashMap::default(),
        };
        let images = ImageCache::default();
        images.add_vector_reader(ferroui_metafile::vector_reader());
        Self {
            render,
            context,
            colors,
            theme: Theme::office(),
            images,
            icons: RefCell::default(),
            is_black_and_white: false,
            outside: std::cell::OnceCell::new(),
            brushes: RefCell::default(),
            pens: RefCell::default(),
            resolved: RefCell::new(resolved),
        }
    }

    /// The pictures of drawings. It gets the readers of more kinds of images.
    pub fn images(&self) -> &ImageCache {
        &self.images
    }

    /// For pages without colors: texts and lines are black, and cells are not filled.
    #[must_use]
    pub(crate) fn in_black_and_white(mut self) -> Self {
        self.is_black_and_white = true;
        self
    }

    /// The font of the normal style of the workbook.
    pub(crate) fn normal_font(&self) -> Font {
        self.resolved.borrow().styles.named.first().map(|named| &named.style.font).cloned().unwrap_or_default()
    }

    pub fn colors(&self) -> &Colors {
        &self.colors
    }

    /// The scale for a workbook: its normal font decides how wide a column is.
    pub fn scale(&self, workbook: &Workbook, zoom: f64, density: f64) -> Scale {
        let normal = workbook.styles.named.first().map(|named| &named.style.font).cloned().unwrap_or_default();
        Scale { zoom, density, digit_width: self.digit_width(&normal) }
    }

    /// The width of the widest digit of a font, in whole pixels at 100 %.
    pub fn digit_width(&self, font: &Font) -> f64 {
        let style = self.context.style(&run_style(font, font.size.0 * PIXELS_PER_POINT));
        let face = style.face(FontSlot::Ascii);
        let widest = (b'0'..=b'9').filter_map(|digit| advance(face, digit)).fold(0.0, f64::max);
        if widest > 0.0 {
            (widest * font.size.0 * PIXELS_PER_POINT).round().max(1.0)
        } else {
            7.0
        }
    }

    /// The length of a device pixel on the canvas.
    pub(crate) fn unit(&self) -> f64 {
        self.resolved.borrow().scale.unit()
    }

    /// Forgets what another workbook, theme or zoom had.
    pub(crate) fn prepare(&self, workbook: &Workbook, scale: Scale) {
        let mut resolved = self.resolved.borrow_mut();
        let resolved = &mut *resolved;
        if resolved.scale != scale {
            resolved.fonts.clear();
        }
        let is_full = resolved.looks.len() + resolved.changed.len() > MOST_LOOKS;
        if is_full || resolved.scale != scale || resolved.palette != workbook.palette {
            resolved.looks.clear();
            resolved.changed.clear();
        } else if !Arc::ptr_eq(&resolved.styles, &workbook.styles) {
            let (old, new) = (&resolved.styles, &workbook.styles);
            resolved.looks.retain(|id, _| old.is_same(new, *id));
            resolved.changed.retain(|key, _| old.is_same(new, key.id));
        }
        resolved.scale = scale;
        resolved.styles = workbook.styles.clone();
        resolved.palette = workbook.palette.clone();
    }

    pub(crate) fn brush(&self, color: u32) -> Rc<dyn IBrush> {
        let new = || Rc::new(ImmutableSolidColorBrush::from_uint32(color)) as Rc<dyn IBrush>;
        self.brushes.borrow_mut().entry(color).or_insert_with(new).clone()
    }

    /// The pen for a line with dashes. Lengths are device pixels; `phase` is where in the pattern
    /// of the dashes the line begins.
    pub(crate) fn pen(&self, line: Line, thickness: i32, dashes: &[i32], phase: i32, unit: f64) -> Rc<dyn IPen> {
        let key = (line.style, line.color, thickness, phase);
        if let Some(pen) = self.pens.borrow().get(&key) {
            return pen.clone();
        }
        // The pen counts its dashes in its own thickness.
        let of_thickness = |pixels: i32| f64::from(pixels) / f64::from(thickness.max(1));
        let dash = (!dashes.is_empty()).then(|| {
            let dashes: Vec<f64> = dashes.iter().map(|&dash| of_thickness(dash)).collect();
            Rc::new(ImmutableDashStyle::new(Some(&dashes), of_thickness(phase)))
        });
        let brush: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(line.color));
        let width = f64::from(thickness) * unit;
        let pen: Rc<dyn IPen> = Rc::new(ImmutablePen::new(Some(brush), width, dash, PenLineCap::Flat, PenLineJoin::Miter, 10.0));
        self.pens.borrow_mut().insert(key, pen.clone());
        pen
    }

    /// The font of a cell or of a part of its text.
    pub(crate) fn font(&self, font: &Font) -> Rc<CellFont> {
        let key = FontKey {
            name: font.name.clone(),
            size: font.size.0.to_bits(),
            bold: font.bold,
            italic: font.italic,
            position: font.position,
        };
        let scale = self.resolved.borrow().scale;
        if let Some(font) = self.resolved.borrow().fonts.get(&key) {
            return font.clone();
        }
        let whole = font.size.0.clamp(1.0, 409.0) * PIXELS_PER_POINT * scale.zoom;
        let (share, rise) = match font.position {
            FontPosition::Baseline => (1.0, 0.0),
            FontPosition::Superscript => (2.0 / 3.0, 0.35),
            FontPosition::Subscript => (2.0 / 3.0, -0.14),
        };
        let size = whole * share;
        let text = self.context.style(&run_style(font, size));
        let face = text.face(FontSlot::Ascii).clone();
        let ascii = (0x20..0x7F).map(|code| Some((glyph(&face, code)?, advance(&face, code)? * size))).collect();
        // The line has the height of the whole font, also where the letters are small.
        let pixels = |share: f64| (share * whole * scale.density).round() as i32;
        let (ascent, descent) = (pixels(face.ascent), pixels(face.descent));
        let new = Rc::new(CellFont {
            line: ascent + descent + (2.0 * scale.pixels()).round() as i32,
            ascent,
            descent,
            rise: rise * whole,
            text,
            face,
            size,
            ascii,
        });
        self.resolved.borrow_mut().fonts.insert(key, new.clone());
        new
    }

    /// A color of the workbook, or the one that is meant by the automatic color.
    pub(crate) fn color(&self, color: Color, automatic: u32) -> u32 {
        if self.is_black_and_white {
            return automatic;
        }
        self.resolved.borrow().palette.resolve(color).unwrap_or(automatic)
    }

    /// The look of what is beside the worksheet.
    pub(crate) fn outside(&self) -> Rc<Appearance> {
        self.outside
            .get_or_init(|| Rc::new(self.resolve(&CellStyle::default(), Arc::new(NumberFormat::parse("General")))))
            .clone()
    }

    /// How a format looks.
    pub(crate) fn look(&self, id: StyleId) -> Rc<Appearance> {
        if let Some(look) = self.resolved.borrow().looks.get(&id) {
            return look.clone();
        }
        let styles = self.resolved.borrow().styles.clone();
        let look = Rc::new(self.resolve(styles.get(id), styles.number_format(id).clone()));
        self.resolved.borrow_mut().looks.insert(id, look.clone());
        look
    }

    /// How a format looks in a table and with conditional formats.
    pub(crate) fn changed_look(&self, id: StyleId, beneath: StyleChange, above: StyleChange) -> Rc<Appearance> {
        if beneath.is_empty() && above.is_empty() {
            return self.look(id);
        }
        let key = ChangedStyle { id, beneath, above };
        if let Some(look) = self.resolved.borrow().changed.get(&key) {
            return look.clone();
        }
        let styles = self.resolved.borrow().styles.clone();
        let mut style = styles.get(id).over(&key.beneath);
        key.above.apply(&mut style);
        let format = match &key.above.number_format {
            Some(code) => Arc::new(NumberFormat::parse(code)),
            None => styles.number_format(id).clone(),
        };
        let look = Rc::new(self.resolve(&style, format));
        self.resolved.borrow_mut().changed.insert(key, look.clone());
        look
    }

    fn resolve(&self, style: &CellStyle, format: Arc<NumberFormat>) -> Appearance {
        let ink = self.colors.ink;
        let line = |border: ferroui_spreadsheet_core::style::Border| Line {
            style: border.style,
            color: if border.is_none() { 0 } else { self.color(border.color, ink) },
        };
        let fill = match &style.fill {
            _ if self.is_black_and_white => Paint::None,
            Fill::Pattern { pattern: PatternType::None, .. } => Paint::None,
            Fill::Pattern { pattern: PatternType::Solid, foreground, .. } => {
                Paint::Solid(self.color(*foreground, self.colors.paper))
            }
            Fill::Pattern { pattern, foreground, background } => Paint::Pattern {
                pattern: *pattern,
                foreground: self.color(*foreground, ink),
                background: self.color(*background, self.colors.paper),
            },
            Fill::Gradient(gradient) => Paint::Gradient(gradient.clone()),
        };
        let borders = &style.borders;
        Appearance {
            font: self.font(&style.font),
            color: self.color(style.font.color, ink),
            underline: style.font.underline,
            strikethrough: style.font.strikethrough,
            fill,
            left: line(borders.left),
            right: line(borders.right),
            top: line(borders.top),
            bottom: line(borders.bottom),
            diagonal: (line(borders.diagonal), borders.diagonal_up, borders.diagonal_down),
            alignment: style.alignment,
            format,
        }
    }
}

/// The glyph of an ASCII character.
fn glyph(face: &Face, code: u8) -> Option<u16> {
    face.typeface.character_to_glyph_map().try_get_glyph(i32::from(code))
}

/// The advance of an ASCII character in em.
fn advance(face: &Face, code: u8) -> Option<f64> {
    let advance = face.typeface.try_get_horizontal_glyph_advance(glyph(face, code)?)?;
    Some(f64::from(advance) / f64::from(face.typeface.metrics().design_em_height))
}

/// Excel sets neither kerning nor ligatures.
pub(crate) fn run_style(font: &Font, size: f64) -> RunStyle {
    let mut style = RunStyle::new(&font.name, size as f32);
    style.kerning = false;
    style.ligatures = false;
    for slot in &mut style.fonts {
        slot.weight = if font.bold { 700 } else { 400 };
        slot.italic = font.italic;
    }
    style
}
