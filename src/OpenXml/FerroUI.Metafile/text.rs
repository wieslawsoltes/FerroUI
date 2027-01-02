//! Text with the fonts of the running platform: its sizes for the parser, and its glyphs.

use crate::font::{Font, FontMetrics, FontSize};
use crate::operation::{Advance, Text};
use ferroui_document_text::{
    symbol_to_unicode, Face, LineOptions, ParagraphSource, Run, RunContent, RunStyle,
    ShapedParagraph, TextContext,
};
use ferroui_geometry::{Point, Rect, Vector};
use ferroui_rendering_contracts::media::fonts::OpenTypeTag;
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{GlyphInfoList, GlyphRun, GlyphTypeface};
use ferroui_rendering_contracts::platform::{IFontManagerImpl, ITextShaperImpl};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use ferroui_rendering_contracts::{FerroLocator, LocatorExtensions};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// Text is shaped in this size and scaled, so that a file does not fill the cache of styles with
/// its sizes.
const SHAPED_SIZE: f64 = 100.0;
/// The glyphs of most fonts are in the order of the characters from the space on. Files with the
/// numbers of glyphs count on a font that may not be there.
const FIRST_GLYPH: u16 = 0x20 - 3;
/// The first character of a symbol font.
const SYMBOLS: std::ops::RangeInclusive<u16> = 0xF000..=0xF0FF;

/// The fonts of this thread.
pub(crate) struct Fonts {
    context: Rc<TextContext>,
    sizes: RefCell<HashMap<Font, FontSize>>,
    /// Whether the families are installed.
    installed: RefCell<HashMap<Rc<str>, bool>>,
}

/// The glyphs of a text and the lines through it, in the coordinates of the text without its
/// stretch.
#[derive(Default)]
pub(crate) struct Glyphs {
    pub runs: Vec<Rc<GlyphRun>>,
    pub lines: Vec<Rect>,
}

/// The characters of "MT Extra", the font of an equation editor, that files have.
fn extra_symbol(code: u16) -> Option<u16> {
    Some(match u8::try_from(code).ok()? {
        b'&' => 0x02D9,
        b'K' => 0x2026,
        b'L' => 0x22EF,
        b'M' => 0x22EE,
        b'N' => 0x22F0,
        b'O' => 0x22F1,
        b'h' => 0x210F,
        b'l' => 0x2113,
        b'm' => 0x2213,
        b'o' => 0x2218,
        _ => return None,
    })
}

/// The characters of "Marlett", which has the parts of the buttons of windows. A box is made of five
/// of them, one over the other: the last one is a box here, and the others are left out.
fn window_symbol(code: u16) -> u16 {
    match u8::try_from(code) {
        Ok(b'a' | b'b') => 0x2713,
        Ok(b'c') => 0x25A1,
        Ok(b'h' | b'i') => 0x2022,
        Ok(b'j') => 0x25CB,
        _ => u16::from(b' '),
    }
}

fn is_covered(face: &Face, unit: u16) -> bool {
    face.typeface
        .character_to_glyph_map()
        .contains_glyph(i32::from(unit))
}

impl Fonts {
    /// The fonts of this thread. `None` without a font manager and a text shaper.
    pub fn current() -> Option<Self> {
        let services = FerroLocator::current();
        services.get_service::<dyn IFontManagerImpl>()?;
        services.get_service::<dyn ITextShaperImpl>()?;
        Some(Self {
            context: TextContext::current(),
            sizes: RefCell::default(),
            installed: RefCell::default(),
        })
    }

    fn has_family(&self, family: &Rc<str>) -> bool {
        if let Some(known) = self.installed.borrow().get(family) {
            return *known;
        }
        let is_installed = self.context.has_family(family);
        self.installed
            .borrow_mut()
            .insert(Rc::clone(family), is_installed);
        is_installed
    }

    /// The font, or the one that takes its place.
    fn family(&self, font: &Font) -> Arc<str> {
        let other = match &*font.family.to_ascii_lowercase() {
            // These have the letters of a serif font beside their symbols.
            "symbol" | "mt extra" | "tms rmn" | "ms serif" | "new york" => "Times New Roman",
            // Fonts of old systems, which were pictures and not outlines.
            "system" | "helv" | "ms sans serif" | "geneva" | "chicago" | "ms shell dlg"
            | "ms shell dlg 2" => "Arial",
            "fixedsys" | "terminal" | "monaco" => "Courier New",
            _ => return Arc::from(&*font.family),
        };
        Arc::from(if self.has_family(&font.family) {
            &*font.family
        } else {
            other
        })
    }

    fn face(&self, font: &Font) -> Rc<Face> {
        self.context
            .face(&self.family(font), font.weight, font.italic)
    }

    /// The font for the characters of a symbol font that is not there. Its stand-in may not have
    /// them all.
    fn symbol_family(&self, font: &Font, units: &[u16]) -> Arc<str> {
        const FAMILIES: [&str; 5] = [
            "Cambria Math",
            "STIX Two Math",
            "OpenSymbol",
            "FreeSerif",
            "DejaVu Serif",
        ];
        // The pieces of tall brackets, which only meet when they are as high as those of "Symbol".
        const PIECES: std::ops::RangeInclusive<u16> = 0x239B..=0x23AE;
        let family = self.family(font);
        let has_all = |family: &Arc<str>| {
            let face = self.context.face(family, font.weight, font.italic);
            units.iter().all(|unit| is_covered(&face, *unit))
        };
        if !font.is_symbol || *family == *font.family || has_all(&family) {
            return family;
        }
        let fits =
            |name: &str| name != "FreeSerif" || !units.iter().any(|unit| PIECES.contains(unit));
        let is_there = |name: &&str| fits(name) && self.has_family(&Rc::from(*name));
        FAMILIES
            .into_iter()
            .filter(is_there)
            .map(Arc::from)
            .find(has_all)
            .unwrap_or(family)
    }

    /// The characters as the font has them.
    fn characters(&self, font: &Font, units: &[u16], is_glyphs: bool) -> Vec<u16> {
        let face = self.face(font);
        let is_extra = font.family.eq_ignore_ascii_case("MT Extra");
        let is_window = font.family.eq_ignore_ascii_case("Marlett");
        let character = |unit: u16| {
            if is_glyphs {
                let character = unit.saturating_add(FIRST_GLYPH);
                return if (0x20..0x7F).contains(&character) {
                    character
                } else {
                    u16::from(b' ')
                };
            }
            if SYMBOLS.contains(&unit) && !is_covered(&face, unit) {
                let code = unit - SYMBOLS.start();
                if is_window {
                    return window_symbol(code);
                }
                let known = if is_extra {
                    extra_symbol(code)
                } else {
                    symbol_to_unicode(&font.family, unit)
                };
                return known.unwrap_or(code);
            }
            unit
        };
        let printed = |unit: u16| match unit {
            // Characters with a meaning for paragraphs have none here.
            0..0x20 | 0x7F | 0x2028 | 0x2029 | 0xFFFC => u16::from(b' '),
            _ => unit,
        };
        units.iter().map(|unit| printed(character(*unit))).collect()
    }

    fn shape(&self, font: &Font, units: &[u16], right_to_left: bool) -> ShapedParagraph {
        let mut style = RunStyle::new(&self.symbol_family(font, units), SHAPED_SIZE as f32);
        for slot in &mut style.fonts {
            slot.weight = font.weight;
            slot.italic = font.italic;
        }
        (style.kerning, style.ligatures, style.contextual) = (false, false, false);
        style.right_to_left = right_to_left;
        let style = self.context.style(&style);
        let runs = [Run {
            length: units.len(),
            style: Rc::clone(&style),
            content: RunContent::Text,
        }];
        let mut source = ParagraphSource::new(units, &runs, style);
        source.right_to_left = right_to_left;
        self.context.shape(&source)
    }

    /// The glyphs of a text at their places.
    pub fn glyphs(&self, text: &Text) -> Glyphs {
        let stretch = text.stretch;
        let mut glyphs = Glyphs::default();
        // The places of the units, when the text has them.
        let (widths, points) = match &text.advance {
            Advance::Natural => (None, None),
            Advance::Widths(widths) => (
                Some(
                    widths
                        .iter()
                        .map(|width| width / stretch)
                        .collect::<Vec<_>>(),
                ),
                None,
            ),
            Advance::Points(points) => (
                None,
                Some(
                    points
                        .iter()
                        .map(|point| Point::new(point.x / stretch, point.y))
                        .collect::<Vec<_>>(),
                ),
            ),
        };
        let places = Places {
            size: text.size,
            widths: widths.as_deref(),
            points: points.as_deref(),
        };
        let width = if text.is_glyphs && self.has_family(&text.font.family) {
            self.numbered(text, &places, &mut glyphs)
        } else {
            self.shaped(text, &places, &mut glyphs)
        };
        if text.underline || text.strike_out {
            let face = self.face(&text.font);
            let mut line = |middle: f64, thickness: f64| {
                let (middle, thickness) = (middle * text.size, (thickness * text.size).max(0.5));
                glyphs
                    .lines
                    .push(Rect::new(0.0, middle - thickness / 2.0, width, thickness));
            };
            if text.underline {
                line(face.underline_position, face.underline_thickness);
            }
            if text.strike_out {
                line(-face.strike_position, face.strike_thickness);
            }
        }
        glyphs
    }

    /// A text of numbers of glyphs. Gives its width.
    fn numbered(&self, text: &Text, places: &Places<'_>, glyphs: &mut Glyphs) -> f64 {
        let face = self.face(&text.font);
        let em = f64::from(face.typeface.metrics().design_em_height.max(1));
        let mut infos: Vec<_> = (0i32..)
            .zip(&text.units)
            .map(|(cluster, glyph)| {
                let advance = face
                    .typeface
                    .try_get_horizontal_glyph_advance(*glyph)
                    .unwrap_or(0);
                GlyphInfo::new(*glyph, cluster, f64::from(advance) / em * text.size)
            })
            .collect();
        let width = places.apply(&mut infos, 0, text.units.len());
        let units = vec![u16::from(b' '); text.units.len()];
        glyphs
            .runs
            .extend(run(&face.typeface, text.size, units.into(), infos, 0.0, 0));
        width
    }

    /// A text of characters. Gives its width.
    fn shaped(&self, text: &Text, places: &Places<'_>, glyphs: &mut Glyphs) -> f64 {
        let units = self.characters(&text.font, &text.units, text.is_glyphs);
        let shaped = self.shape(&text.font, &units, text.right_to_left);
        let scale = text.size / SHAPED_SIZE;
        let mut x = 0.0;
        for line in shaped.break_lines(&self.context, &LineOptions::new(f64::INFINITY)) {
            for visual in shaped.visual_runs(&line) {
                let Some(source) = visual.glyph_run(0.0) else {
                    continue;
                };
                let mut infos = source.glyph_list();
                for info in &mut infos {
                    info.glyph_advance *= scale;
                    info.glyph_offset =
                        Vector::new(info.glyph_offset.x * scale, info.glyph_offset.y * scale);
                }
                let width = places.apply(&mut infos, visual.start, visual.end);
                // The run may have a size of its own, such as that of a font that stands in.
                let size = visual.size * scale;
                let characters = units[visual.start..visual.end].to_vec();
                let (origin, level) = (
                    if places.points.is_some() { 0.0 } else { x },
                    i32::from(visual.right_to_left),
                );
                glyphs.runs.extend(run(
                    &visual.face.typeface,
                    size,
                    characters.into(),
                    infos,
                    origin,
                    level,
                ));
                x += width;
            }
        }
        x
    }
}

fn run(
    typeface: &Rc<GlyphTypeface>,
    size: f64,
    units: ReadOnlyMemory<u16>,
    infos: Vec<GlyphInfo>,
    x: f64,
    level: i32,
) -> Option<Rc<GlyphRun>> {
    if infos.is_empty() {
        return None;
    }
    let origin = Some(Point::new(x, 0.0));
    Some(GlyphRun::new(
        Rc::clone(typeface),
        size,
        units,
        GlyphInfoList::from(infos),
        origin,
        level,
    ))
}

/// Where a text puts its characters.
struct Places<'a> {
    size: f64,
    widths: Option<&'a [f64]>,
    points: Option<&'a [Point]>,
}

impl Places<'_> {
    /// Moves the glyphs of the units from `start` to `end` to their places. Gives their width.
    fn apply(&self, infos: &mut [GlyphInfo], start: usize, end: usize) -> f64 {
        if let Some(points) = self.points {
            // Every glyph has its place by its offset, and the run does not go on.
            let mut last = 0.0;
            let mut before: Option<(i32, f64)> = None;
            for info in infos.iter_mut() {
                let inside = match before {
                    Some((cluster, inside)) if cluster == info.glyph_cluster => inside,
                    _ => 0.0,
                };
                before = Some((info.glyph_cluster, inside + info.glyph_advance));
                let unit = start + info.glyph_cluster.max(0) as usize;
                let place = points
                    .get(unit)
                    .or(points.last())
                    .copied()
                    .unwrap_or_default();
                info.glyph_offset += Vector::new(place.x + inside, place.y);
                last = place.x + self.size / 2.0;
                info.glyph_advance = 0.0;
            }
            return last;
        }
        let Some(widths) = self.widths else {
            return infos.iter().map(|info| info.glyph_advance).sum();
        };
        let width = |from: usize, to: usize| -> f64 {
            widths
                .get(from..to.min(widths.len()))
                .unwrap_or(&[])
                .iter()
                .sum()
        };
        let count = infos.len();
        let is_backward = count > 1 && infos[0].glyph_cluster > infos[count - 1].glyph_cluster;
        let mut first = 0;
        while first < count {
            // The glyphs of a cluster share its room: the last one takes what is left.
            let cluster = infos[first].glyph_cluster;
            let length = infos[first..]
                .iter()
                .take_while(|info| info.glyph_cluster == cluster)
                .count();
            let next = if is_backward {
                first.checked_sub(1).map(|index| infos[index].glyph_cluster)
            } else {
                infos.get(first + length).map(|info| info.glyph_cluster)
            };
            let from = start + cluster.max(0) as usize;
            let to = next.map_or(end, |next| start + next.max(0) as usize);
            let others: f64 = infos[first..first + length - 1]
                .iter()
                .map(|info| info.glyph_advance)
                .sum();
            infos[first + length - 1].glyph_advance = width(from, to) - others;
            first += length;
        }
        width(start, end)
    }
}

impl FontMetrics for Fonts {
    fn size(&self, font: &Font) -> FontSize {
        if let Some(size) = self.sizes.borrow().get(font) {
            return *size;
        }
        let face = self.face(font);
        let em = f64::from(face.typeface.metrics().design_em_height.max(1));
        let table = face
            .typeface
            .platform_typeface()
            .try_get_table(OpenTypeTag::from_bytes(b'O', b'S', b'/', b'2'));
        let average = table.and_then(|table| {
            let bytes = table.span().get(2..4)?;
            Some(f64::from(i16::from_be_bytes([bytes[0], bytes[1]])) / em)
        });
        let size = FontSize {
            ascent: face.ascent,
            descent: face.descent,
            average: average.filter(|average| *average > 0.05).unwrap_or(0.45),
        };
        self.sizes.borrow_mut().insert(font.clone(), size);
        size
    }

    fn widths(&self, font: &Font, text: &[u16]) -> Vec<f64> {
        let units = self.characters(font, text, false);
        let shaped = self.shape(font, &units, false);
        (0..units.len())
            .map(|at| shaped.advance(at, at + 1) / SHAPED_SIZE)
            .collect()
    }
}
