use crate::break_line::TabAlign;
use crate::fonts::{Face, TextContext};
use crate::style::{Caps, FontSlot, TextStyle};
use crate::symbols;
use ferroui_geometry::Vector;
use ferroui_rendering_contracts::media::text_formatting::unicode::{
    BidiAlgorithm, BidiClass, BidiData, Codepoint, GraphemeEnumerator, LineBreakEnumerator, Script,
};
use ferroui_rendering_contracts::media::text_formatting::{GlyphInfo, TextShaperOptions};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use std::rc::Rc;

/// The size of small capitals, of the size of the run.
const SMALL_CAPS: f32 = 0.8;
pub(crate) const TAB: u16 = 0x09;
pub(crate) const SOFT_HYPHEN: u16 = 0xAD;

/// Something in the text that takes room as one character: a picture, an equation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InlineObject {
    pub width: f64,
    /// The height above the baseline.
    pub ascent: f64,
    pub descent: f64,
}

/// What a [`Run`] holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunContent {
    Text,
    /// Text that takes no room and is not painted, such as field codes.
    Hidden,
    /// Every character of the run is this object; usually it is one.
    Object(InlineObject),
    /// The tab of the run goes to an edge or the middle of the line, whatever the tab stops are.
    TabTo(TabTo),
}

/// A place on the line that does not depend on tab stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabTo {
    /// [`TabAlign::Left`] is the start of the line, [`TabAlign::Right`] its end.
    pub align: TabAlign,
    /// Between the indentations and not between the edges of the column.
    pub indents: bool,
    pub leader: u8,
}

/// A piece of the text of a paragraph with one style.
#[derive(Clone)]
pub struct Run {
    /// The count of UTF-16 units.
    pub length: usize,
    pub style: Rc<TextStyle>,
    pub content: RunContent,
}

/// Which characters may not begin or end a line, beside the rules of Unicode.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kinsoku<'a> {
    pub not_at_start: &'a [u16],
    pub not_at_end: &'a [u16],
}

/// A paragraph to shape.
#[derive(Clone)]
pub struct ParagraphSource<'a> {
    pub text: &'a [u16],
    /// The runs; their lengths add up to the length of the text.
    pub runs: &'a [Run],
    /// The style of the paragraph mark: an empty paragraph has the height of it, and the last
    /// line is at least as high.
    pub mark: Rc<TextStyle>,
    pub right_to_left: bool,
    /// Room between East Asian text and Latin letters.
    pub auto_space_letters: bool,
    /// Room between East Asian text and digits.
    pub auto_space_digits: bool,
    pub kinsoku: Kinsoku<'a>,
    /// Places in the text, in their order, where a line can end beside those that the text has,
    /// as between the parts of an equation.
    pub breaks: &'a [usize],
}

impl<'a> ParagraphSource<'a> {
    pub fn new(text: &'a [u16], runs: &'a [Run], mark: Rc<TextStyle>) -> Self {
        Self {
            text,
            runs,
            mark,
            right_to_left: false,
            auto_space_letters: false,
            auto_space_digits: false,
            kinsoku: Kinsoku::default(),
            breaks: &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Line,
    Page,
    Column,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    /// Glyphs of one font; the range is the one in the glyphs of the paragraph.
    Text {
        glyphs: (u32, u32),
    },
    Tab,
    TabTo(TabTo),
    Break(BreakKind),
    Object(InlineObject),
    Hidden,
}

/// A piece of a paragraph with one font and one direction.
#[derive(Clone)]
pub struct Item {
    pub start: u32,
    pub end: u32,
    /// The run the item comes from.
    pub run: u32,
    pub level: u8,
    pub kind: ItemKind,
    pub style: Rc<TextStyle>,
    pub face: Rc<Face>,
    /// The em size of the glyphs.
    pub size: f32,
    /// The room above and below the baseline, and the gap to the line before.
    pub ascent: f32,
    pub descent: f32,
    pub gap: f32,
}

/// A place where a line may end: the text of the line goes up to `measure`, the spaces behind it
/// up to `wrap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Opportunity {
    pub measure: u32,
    pub wrap: u32,
}

/// A paragraph as glyphs, without lines yet.
pub struct ShapedParagraph {
    pub(crate) text: ReadOnlyMemory<u16>,
    pub(crate) items: Vec<Item>,
    pub(crate) glyphs: Vec<GlyphInfo>,
    /// The position of each character from the start of the paragraph, in reading order, with the
    /// end of the last one; tabs take no room here.
    pub(crate) x: Vec<f64>,
    pub(crate) breaks: Vec<Opportunity>,
    /// The items that are tabs or breaks.
    pub(crate) stops: Vec<u32>,
    /// The room added behind characters between East Asian and other text.
    pub(crate) gaps: Vec<(u32, f32)>,
    pub(crate) right_to_left: bool,
    pub(crate) bidi: bool,
    pub(crate) mark: Rc<TextStyle>,
}

fn is_break(unit: u16) -> Option<BreakKind> {
    match unit {
        0x0A | 0x0B | 0x0D | 0x2028 | 0x2029 => Some(BreakKind::Line),
        0x0C => Some(BreakKind::Page),
        0x0E => Some(BreakKind::Column),
        _ => None,
    }
}

/// What decides the font of a character.
#[derive(Clone, Copy)]
struct Character {
    codepoint: u32,
    length: usize,
    script: Script,
    slot: FontSlot,
    /// Belongs to the character before it: marks, joiners, variation selectors.
    joined: bool,
}

fn character(units: &[u16], at: usize, style: &TextStyle) -> Character {
    let (codepoint, length) = Codepoint::read_at(units, at);
    let script = match codepoint.script() {
        // One font has them all, and they are shaped the same way.
        Script::Hiragana | Script::Katakana | Script::Bopomofo => Script::Han,
        script => script,
    };
    let value = codepoint.value();
    let joined = script == Script::Inherited
        || matches!(value, 0x200C | 0x200D | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF);
    Character {
        codepoint: value,
        length,
        script,
        slot: slot(value, script, style),
        joined,
    }
}

fn slot(value: u32, script: Script, style: &TextStyle) -> FontSlot {
    let style = style.style();
    if style.complex {
        return FontSlot::Complex;
    }
    let hinted = || {
        if style.east_asian_hint {
            FontSlot::EastAsia
        } else {
            FontSlot::HighAnsi
        }
    };
    match value {
        0..=0x7F => FontSlot::Ascii,
        0xA1
        | 0xA4
        | 0xA7
        | 0xA8
        | 0xAA
        | 0xAD
        | 0xAF
        | 0xB0..=0xB4
        | 0xB6..=0xBA
        | 0xBC..=0xBF
        | 0xD7
        | 0xF7 => hinted(),
        0x80..=0x2AF | 0x1E00..=0x1EFF => FontSlot::HighAnsi,
        0x2B0..=0x4FF => hinted(),
        0x1100..=0x11FF
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7FF
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFFEF
        | 0x20000..=0x3FFFF => FontSlot::EastAsia,
        0x2000..=0x2DFF | 0xE000..=0xF8FF => hinted(),
        _ if needs_shaping(script) => FontSlot::Complex,
        _ => FontSlot::HighAnsi,
    }
}

/// Whether a font has to put the characters of a script together: then the shaper is asked even
/// where the features of the run are off.
fn needs_shaping(script: Script) -> bool {
    !matches!(
        script,
        Script::Common
            | Script::Unknown
            | Script::Latin
            | Script::Greek
            | Script::Cyrillic
            | Script::Armenian
            | Script::Georgian
            | Script::Han
            | Script::Hangul
            | Script::Hiragana
            | Script::Katakana
            | Script::Bopomofo
    )
}

/// The text as it is shaped: capitals in place of small letters, and Unicode characters in place
/// of those of symbol fonts that are not installed. Lengths stay as they are.
fn shaped_text(source: &ParagraphSource<'_>) -> Option<Vec<u16>> {
    let mut changed: Option<Vec<u16>> = None;
    let mut start = 0;
    for run in source.runs {
        let end = (start + run.length).min(source.text.len());
        let style = run.style.style();
        let symbol = symbols::is_symbol_family(&style.fonts[0].family)
            && !run.style.face(FontSlot::Ascii).covers(0xF0B7)
            && !run.style.face(FontSlot::Ascii).covers(0xF0A7);
        if run.content == RunContent::Text && (style.caps != Caps::None || symbol) {
            let text = changed.get_or_insert_with(|| source.text.to_vec());
            for unit in &mut text[start..end] {
                if symbol {
                    if let Some(mapped) = symbols::symbol_to_unicode(&style.fonts[0].family, *unit)
                    {
                        *unit = mapped;
                    }
                }
                if style.caps != Caps::None {
                    *unit = upper_case(*unit);
                }
            }
        }
        start = end;
    }
    changed
}

fn upper_case(unit: u16) -> u16 {
    let Some(char) = char::from_u32(u32::from(unit)) else {
        return unit;
    };
    let mut upper = char.to_uppercase();
    match (upper.next(), upper.next()) {
        // A letter whose capital form is longer stays as it is.
        (Some(upper), None) => u16::try_from(u32::from(upper)).unwrap_or(unit),
        _ => unit,
    }
}

struct Builder<'a> {
    context: &'a TextContext,
    /// The text of the document, for what depends on the letters as they were typed.
    source: &'a [u16],
    text: ReadOnlyMemory<u16>,
    levels: Option<Vec<i8>>,
    base_level: u8,
    out: ShapedParagraph,
    /// The codepoints of a piece to shape as bytes.
    ascii: Vec<u8>,
}

impl TextContext {
    /// Shapes the text of a paragraph.
    pub fn shape(&self, source: &ParagraphSource<'_>) -> ShapedParagraph {
        let length = source.text.len();
        let text = match shaped_text(source) {
            Some(text) => ReadOnlyMemory::from_vec(text),
            None => ReadOnlyMemory::from_slice(source.text),
        };
        let levels = bidi_levels(source, text.span());
        let out = ShapedParagraph {
            text: text.clone(),
            items: Vec::with_capacity(source.runs.len()),
            glyphs: Vec::with_capacity(length),
            x: vec![0.0; length + 1],
            breaks: Vec::new(),
            stops: Vec::new(),
            gaps: Vec::new(),
            right_to_left: source.right_to_left,
            bidi: levels.is_some() || source.right_to_left,
            mark: source.mark.clone(),
        };
        let mut builder = Builder {
            context: self,
            source: source.text,
            text,
            levels,
            base_level: u8::from(source.right_to_left),
            out,
            ascii: Vec::new(),
        };
        let mut start = 0;
        for (index, run) in source.runs.iter().enumerate() {
            let end = (start + run.length).min(length);
            builder.run(index as u32, run, start, end);
            start = end;
        }
        builder.spaces(source);
        let mut out = builder.out;
        // So far `x[i + 1]` is the advance of the character `i`.
        let mut position = 0.0;
        for value in &mut out.x {
            position += *value;
            *value = position;
        }
        out.find_breaks(source);
        out
    }
}

fn bidi_levels(source: &ParagraphSource<'_>, text: &[u16]) -> Option<Vec<i8>> {
    let plain = !source.right_to_left && BidiAlgorithm::is_left_to_right_text(text);
    if plain
        && source
            .runs
            .iter()
            .all(|run| !run.style.style().right_to_left)
    {
        return None;
    }
    let mut data = BidiData::default();
    data.set_paragraph_embedding_level(i8::from(source.right_to_left));
    data.append(text);
    // A run that is marked as right to left takes its neutral characters with it.
    let mut runs = source.runs.iter();
    let (mut end, mut right_to_left) = (0, false);
    let mut at = 0;
    for class in data.classes_mut() {
        while at >= end {
            let Some(run) = runs.next() else { break };
            end += run.length;
            right_to_left = run.style.style().right_to_left;
        }
        let neutral = matches!(
            class,
            BidiClass::WhiteSpace
                | BidiClass::OtherNeutral
                | BidiClass::CommonSeparator
                | BidiClass::EuropeanSeparator
                | BidiClass::EuropeanTerminator
        );
        if right_to_left && neutral {
            *class = BidiClass::RightToLeft;
        }
        at += Codepoint::read_at(text, at).1;
    }
    let mut algorithm = BidiAlgorithm::new();
    algorithm.process(&mut data);
    // The levels are those of codepoints.
    let mut levels = Vec::with_capacity(text.len());
    for &level in algorithm.resolved_levels() {
        let (_, length) = Codepoint::read_at(text, levels.len());
        levels.extend(std::iter::repeat_n(level, length));
    }
    levels.resize(text.len(), i8::from(source.right_to_left));
    Some(levels)
}

impl Builder<'_> {
    fn level(&self, at: usize) -> u8 {
        match &self.levels {
            Some(levels) => levels[at] as u8,
            None => self.base_level,
        }
    }

    fn push(
        &mut self,
        run: u32,
        style: &Rc<TextStyle>,
        slot: FontSlot,
        range: (usize, usize),
        kind: ItemKind,
    ) {
        let (face, size) = (
            style.face(slot).clone(),
            style.style().fonts[slot as usize].size,
        );
        self.push_with(run, style, face, size, range, kind, self.base_level);
    }

    // Each argument is a field of the item.
    #[allow(clippy::too_many_arguments)]
    fn push_with(
        &mut self,
        run: u32,
        style: &Rc<TextStyle>,
        face: Rc<Face>,
        size: f32,
        (start, end): (usize, usize),
        kind: ItemKind,
        level: u8,
    ) {
        let rise = style.style().rise;
        let (ascent, descent, gap) = match &kind {
            ItemKind::Hidden => (0.0, 0.0, 0.0),
            ItemKind::Object(object) => (
                object.ascent as f32 + rise,
                object.descent as f32 - rise,
                0.0,
            ),
            _ => {
                let scaled = |value: f64| (value * f64::from(size)) as f32;
                (
                    scaled(face.ascent) + rise,
                    scaled(face.descent) - rise,
                    scaled(face.gap),
                )
            }
        };
        if matches!(
            kind,
            ItemKind::Tab | ItemKind::TabTo(_) | ItemKind::Break(_)
        ) {
            self.out.stops.push(self.out.items.len() as u32);
        }
        let (start, end) = (start as u32, end as u32);
        self.out.items.push(Item {
            start,
            end,
            run,
            level,
            kind,
            style: style.clone(),
            face,
            size,
            ascent,
            descent,
            gap,
        });
    }

    fn run(&mut self, index: u32, run: &Run, start: usize, end: usize) {
        let style = &run.style;
        match run.content {
            _ if start == end => {}
            RunContent::Hidden => self.push(
                index,
                style,
                FontSlot::Ascii,
                (start, end),
                ItemKind::Hidden,
            ),
            RunContent::Object(object) => {
                for at in start..end {
                    self.out.x[at + 1] = object.width;
                    let level = self.level(at);
                    let face = style.face(FontSlot::Ascii).clone();
                    self.push_with(
                        index,
                        style,
                        face,
                        0.0,
                        (at, at + 1),
                        ItemKind::Object(object),
                        level,
                    );
                }
            }
            RunContent::TabTo(tab) => self.push(
                index,
                style,
                style.base_slot(),
                (start, end),
                ItemKind::TabTo(tab),
            ),
            RunContent::Text => self.text(index, style, start, end),
        }
    }

    fn text(&mut self, run: u32, style: &Rc<TextStyle>, start: usize, end: usize) {
        let text = self.text.clone();
        let units = &text.span()[..end];
        let small = style.style().caps == Caps::Small;
        let plain_slot = style.slots[0].face.ascii.len() == 95 && !style.style().complex && !small;
        let mut at = start;
        while at < end {
            let unit = units[at];
            let special = match unit {
                TAB => Some(ItemKind::Tab),
                _ => is_break(unit).map(ItemKind::Break),
            };
            if let Some(kind) = special {
                self.push(run, style, style.base_slot(), (at, at + 1), kind);
                at += 1;
                continue;
            }
            // The next piece with one font, script and direction.
            let from = at;
            let level = self.level(at);
            let first = character(units, at, style);
            let slot = style.same[first.slot as usize];
            let lowered = |at: usize| small && self.source[at] != units[at];
            let lower = lowered(at);
            let mut script = first.script;
            let spec = &style.style().fonts[usize::from(slot)];
            let primary = &style.slots[usize::from(slot)].face;
            let face_of = |character: &Character| {
                let invisible = character.codepoint < 0x20
                    || Codepoint::new(character.codepoint).is_default_ignorable();
                if invisible || primary.covers(character.codepoint) {
                    return primary.clone();
                }
                self.context
                    .fallback(spec, character.codepoint, character.script)
                    .unwrap_or_else(|| primary.clone())
            };
            let face = face_of(&first);
            at += first.length;
            let mut marks = first.script == Script::Inherited;
            while at < end {
                let unit = units[at];
                if self.levels.is_some() && self.level(at) != level {
                    break;
                }
                // Printable ASCII, which is most text.
                if plain_slot
                    && slot == 0
                    && (0x20..0x7F).contains(&unit)
                    && Rc::ptr_eq(&face, primary)
                {
                    if unit > 0x40 && (unit | 0x20).wrapping_sub(0x61) < 26 {
                        if !matches!(script, Script::Latin | Script::Common | Script::Unknown) {
                            break;
                        }
                        script = Script::Latin;
                    }
                    at += 1;
                    continue;
                }
                if unit == TAB || is_break(unit).is_some() {
                    break;
                }
                let next = character(units, at, style);
                if next.joined {
                    marks = true;
                    at += next.length;
                    continue;
                }
                let neutral = |script: Script| {
                    matches!(script, Script::Common | Script::Unknown | Script::Inherited)
                };
                if style.same[next.slot as usize] != slot
                    || small && lowered(at) != lower
                    || !neutral(next.script) && !neutral(script) && next.script != script
                    || !Rc::ptr_eq(&face, &face_of(&next))
                {
                    break;
                }
                if neutral(script) {
                    script = next.script;
                }
                at += next.length;
            }
            let size = if lower {
                spec.size * SMALL_CAPS
            } else {
                spec.size
            };
            let glyphs = self.glyphs(style, &face, slot, size, (from, at), level, script, marks);
            self.push_with(
                run,
                style,
                face,
                size,
                (from, at),
                ItemKind::Text { glyphs },
                level,
            );
        }
    }

    /// Makes the glyphs of a piece and writes the advances of its characters.
    // Each argument describes the piece.
    #[allow(clippy::too_many_arguments)]
    fn glyphs(
        &mut self,
        style: &TextStyle,
        face: &Rc<Face>,
        slot: u8,
        size: f32,
        (start, end): (usize, usize),
        level: u8,
        script: Script,
        marks: bool,
    ) -> (u32, u32) {
        let first = self.out.glyphs.len();
        let text = self.text.clone();
        let units = &text.span()[start..end];
        let scale = f64::from(style.style().scale);
        let options = &style.slots[usize::from(slot)].options;
        let spacing = options.letter_spacing();
        let complex = needs_shaping(script);
        let plain = !complex && !marks && level & 1 == 0;
        if plain && style.direct {
            self.direct_glyphs(face, size, units, spacing);
        } else {
            let features = if complex {
                &style.complex_features
            } else {
                &style.plain_features
            };
            let same_font = Rc::ptr_eq(&face.typeface, options.glyph_typeface())
                && size == style.style().fonts[usize::from(slot)].size;
            let options = if same_font && features.is_none() && level == 0 {
                options.clone()
            } else {
                TextShaperOptions::with_all(
                    face.typeface.clone(),
                    f64::from(size),
                    level as i8,
                    options.culture().cloned(),
                    0.0,
                    spacing,
                    features.clone(),
                )
            };
            if plain && features.is_none() && units.iter().all(|unit| (0x20..0x7F).contains(unit)) {
                self.ascii.clear();
                self.ascii.extend(units.iter().map(|&unit| unit as u8));
                let mut glyphs = Vec::new();
                self.context
                    .shaper()
                    .shape_ascii(&self.ascii, &options, &mut glyphs);
                self.out.glyphs.append(&mut glyphs);
            } else {
                // The characters around decide the forms of joined scripts only; without them the
                // shaper finds a repeated word in its cache.
                let piece = if complex {
                    text.slice(start, end - start)
                } else {
                    ReadOnlyMemory::from_slice(units)
                };
                let buffer = self.context.shaper().shape_text(&piece, &options);
                self.out.glyphs.extend_from_slice(&buffer.glyph_infos());
            }
        }
        let glyphs = &mut self.out.glyphs[first..];
        let advances = &mut self.out.x[start + 1..=end];
        // A character that ends a line at most takes no room.
        for glyph in glyphs.iter_mut() {
            if units.get(glyph.glyph_cluster as usize) == Some(&SOFT_HYPHEN) {
                glyph.glyph_advance = 0.0;
            }
        }
        if level & 1 == 0
            && glyphs.len() == units.len()
            && glyphs
                .iter()
                .enumerate()
                .all(|(at, glyph)| glyph.glyph_cluster as usize == at)
        {
            for (advance, glyph) in advances.iter_mut().zip(glyphs.iter()) {
                *advance = glyph.glyph_advance * scale;
            }
        } else {
            cluster_advances(units, glyphs, scale, advances);
        }
        (first as u32, self.out.glyphs.len() as u32)
    }

    /// One glyph for each character, with its own width: text without kerning and ligatures.
    fn direct_glyphs(&mut self, face: &Face, size: f32, units: &[u16], spacing: f64) {
        let size = f64::from(size);
        let em = f64::from(face.typeface.metrics().design_em_height.max(1));
        let map = face.typeface.character_to_glyph_map();
        let mut at = 0;
        while at < units.len() {
            let unit = units[at];
            if let Some(&(glyph, advance)) = face.ascii.get(usize::from(unit.wrapping_sub(0x20))) {
                let advance = f64::from(advance) * size + spacing;
                self.out
                    .glyphs
                    .push(GlyphInfo::new(glyph, at as i32, advance));
                at += 1;
                continue;
            }
            let (codepoint, length) = Codepoint::read_at(units, at);
            let (glyph, advance) = if codepoint.is_default_ignorable()
                && codepoint.value() != u32::from(SOFT_HYPHEN)
            {
                (map.try_get_glyph(0x20).unwrap_or(0), 0.0)
            } else {
                // A no-break space is a space, and a no-break hyphen a hyphen, in a font without them.
                let other = match codepoint.value() {
                    0xA0 | 0x202F => 0x20,
                    0x2011 | 0xAD => 0x2D,
                    value => value as i32,
                };
                let glyph = map
                    .try_get_glyph(codepoint.value() as i32)
                    .or_else(|| map.try_get_glyph(other))
                    .unwrap_or(0);
                let advance = face
                    .typeface
                    .try_get_horizontal_glyph_advance(glyph)
                    .unwrap_or(0);
                (glyph, f64::from(advance) / em * size + spacing)
            };
            self.out.glyphs.push(GlyphInfo {
                glyph_index: glyph,
                glyph_cluster: at as i32,
                glyph_advance: advance,
                glyph_offset: Vector::new(0.0, 0.0),
            });
            at += length;
        }
    }

    /// The room between East Asian text and letters or digits: a quarter of the size.
    fn spaces(&mut self, source: &ParagraphSource<'_>) {
        if !source.auto_space_letters && !source.auto_space_digits {
            return;
        }
        #[derive(Clone, Copy, PartialEq)]
        enum Class {
            EastAsian,
            Letter,
            Digit,
            Other,
        }
        let class = |at: usize| match Codepoint::read_at(self.text.span(), at).0 {
            codepoint if codepoint.value() < 0x30 => Class::Other,
            codepoint if (0x30..0x3A).contains(&codepoint.value()) => Class::Digit,
            codepoint => match codepoint.script() {
                Script::Han
                | Script::Hiragana
                | Script::Katakana
                | Script::Bopomofo
                | Script::Hangul => Class::EastAsian,
                Script::Latin | Script::Greek | Script::Cyrillic => Class::Letter,
                _ => Class::Other,
            },
        };
        let mut before: Option<(Class, f32)> = None;
        for item in &self.out.items {
            if !matches!(item.kind, ItemKind::Text { .. }) {
                if item.kind != ItemKind::Hidden {
                    before = None;
                }
                continue;
            }
            for at in item.start..item.end {
                let now = class(at as usize);
                if let Some((last, size)) = before {
                    let other = match (last, now) {
                        (Class::EastAsian, other) | (other, Class::EastAsian) if last != now => {
                            other
                        }
                        _ => Class::Other,
                    };
                    let wanted = other == Class::Letter && source.auto_space_letters
                        || other == Class::Digit && source.auto_space_digits;
                    if wanted {
                        let gap = size.max(item.size) * 0.25;
                        self.out.gaps.push((at - 1, gap));
                        self.out.x[at as usize] += f64::from(gap);
                    }
                }
                before = Some((now, item.size));
            }
        }
    }
}

/// The advances of characters whose glyphs are not one each: a cluster with several letters (a
/// ligature) gives each of them an equal part, and the other characters of a letter get nothing.
fn cluster_advances(units: &[u16], glyphs: &[GlyphInfo], scale: f64, advances: &mut [f64]) {
    let mut starts = vec![false; units.len() + 1];
    for glyph in glyphs {
        let at = (glyph.glyph_cluster.max(0) as usize).min(units.len().saturating_sub(1));
        advances[at] += glyph.glyph_advance * scale;
        starts[at] = true;
    }
    starts[units.len()] = true;
    let mut start = 0;
    while start < units.len() {
        let end = start
            + 1
            + starts[start + 1..]
                .iter()
                .position(|&start| start)
                .unwrap_or(0);
        if end - start > 1 {
            let mut letters = GraphemeEnumerator::new(&units[start..end]);
            let mut places: smallvec::SmallVec<[usize; 8]> = smallvec::SmallVec::new();
            while let Some(letter) = letters.move_next() {
                places.push(start + letter.offset());
            }
            if places.len() > 1 {
                let part = advances[start] / places.len() as f64;
                for at in places {
                    advances[at] = part;
                }
            }
        }
        start = end;
    }
}

impl ShapedParagraph {
    /// The count of UTF-16 units.
    pub fn len(&self) -> usize {
        self.x.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The text as it was shaped: in capitals where the style asks for them.
    pub fn text(&self) -> &[u16] {
        self.text.span()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_right_to_left(&self) -> bool {
        self.right_to_left
    }

    /// The index of the item with the character.
    pub(crate) fn item_at(&self, at: usize) -> usize {
        self.items.partition_point(|item| item.end as usize <= at)
    }

    /// The width of the text between two offsets, without the tabs in it.
    pub fn advance(&self, start: usize, end: usize) -> f64 {
        self.x[end] - self.x[start]
    }

    /// The width of the widest piece that cannot be broken.
    pub fn min_width(&self) -> f64 {
        let mut start = 0;
        let mut width = 0f64;
        for place in &self.breaks {
            width = width.max(self.x[place.measure as usize] - self.x[start as usize]);
            start = place.wrap;
        }
        width.max(self.x[self.len()] - self.x[start as usize])
    }

    /// Finds the places to break. What is hidden does not count: the text around it is one.
    fn find_breaks(&mut self, source: &ParagraphSource<'_>) {
        let hidden = self.items.iter().any(|item| item.kind == ItemKind::Hidden);
        let text = self.text.clone();
        let text = text.span();
        let mut places = Vec::new();
        let mut visible = Vec::new();
        let mut map = Vec::new();
        if hidden {
            for item in self
                .items
                .iter()
                .filter(|item| item.kind != ItemKind::Hidden)
            {
                let range = item.start as usize..item.end as usize;
                visible.extend_from_slice(&text[range.clone()]);
                map.extend(range.map(|at| at as u32));
            }
            map.push(text.len() as u32);
        }
        let units: &[u16] = if hidden { &visible } else { text };
        let kinsoku = source.kinsoku;
        let mut lines = LineBreakEnumerator::new(units);
        let mut tab = 0;
        let mut push_tabs = |upto: usize, places: &mut Vec<Opportunity>| {
            // A tab can begin a line too.
            while let Some(at) = units[tab..upto]
                .iter()
                .position(|&unit| unit == TAB)
                .map(|at| tab + at)
            {
                let measure = units[..at]
                    .iter()
                    .rposition(|&unit| unit != 0x20)
                    .map_or(0, |at| at + 1);
                if at > 0 && places.last().is_none_or(|last| (last.wrap as usize) < at) {
                    places.push(Opportunity {
                        measure: measure as u32,
                        wrap: at as u32,
                    });
                }
                tab = at + 1;
            }
        };
        while let Some(place) = lines.move_next() {
            let (measure, wrap) = (place.position_measure(), place.position_wrap());
            push_tabs(wrap.min(units.len()), &mut places);
            let forbidden = !place.required()
                && wrap < units.len()
                && wrap > 0
                && (kinsoku.not_at_start.contains(&units[wrap])
                    || kinsoku.not_at_end.contains(&units[wrap - 1]));
            if !forbidden
                && wrap > 0
                && wrap < units.len()
                && places.last().is_none_or(|last| (last.wrap as usize) < wrap)
            {
                places.push(Opportunity {
                    measure: measure as u32,
                    wrap: wrap as u32,
                });
            }
        }
        if hidden {
            for place in &mut places {
                // What is hidden behind the last character of a line stays with it.
                place.measure = match place.measure {
                    0 => 0,
                    measure => map[measure as usize - 1] + 1,
                };
                place.wrap = map[place.wrap as usize];
            }
        }
        for &at in source.breaks {
            let at = at as u32;
            let index = places.partition_point(|place| place.wrap < at);
            if places.get(index).is_none_or(|place| place.wrap != at) {
                let place = Opportunity {
                    measure: at,
                    wrap: at,
                };
                places.insert(index, place);
            }
        }
        self.breaks = places;
    }
}
