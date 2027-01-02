//! How text of old files looks: what paragraphs and characters say about themselves, and what they
//! take from the master ([MS-PPT] 2.9).

use super::look::text_color;
use super::record::{kind, Reader, Record};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::text::{
    AutoNumber, Bullet, BulletColor, BulletFont, BulletSize, CharacterProperties, FontAlignment, ListStyle,
    ParagraphProperties, TabAlignment, TabStop, TextAlignment, TextFont, TextSpacing, UnderlineKind,
};
use ferroui_openxml::SmallStr;
use std::sync::Arc;

/// The levels of a list.
pub(super) const LEVELS: usize = 5;
/// The kinds of text, each with a look in the master.
pub(super) const KINDS: usize = 9;

pub(super) mod text_kind {
    pub const TITLE: usize = 0;
    pub const BODY: usize = 1;
    pub const NOTES: usize = 2;
    pub const OTHER: usize = 4;
    pub const CENTER_BODY: usize = 5;
    pub const CENTER_TITLE: usize = 6;
    pub const HALF_BODY: usize = 7;
    pub const QUARTER_BODY: usize = 8;
}

/// Presentations are 576 units to the inch.
pub(super) fn emu(units: impl Into<i64>) -> i64 {
    let units: i64 = units.into();
    units * 3_175 / 2
}

/// Takes each value from the first of the two that has it.
macro_rules! over {
    ($own:expr, $base:expr, $type:ident { $($field:ident),+ $(,)? }) => {
        $type { $($field: $own.$field.clone().or_else(|| $base.$field.clone())),+ }
    };
}

/// Keeps what is not the same in the other one.
macro_rules! difference {
    ($own:expr, $base:expr, $type:ident { $($field:ident),+ $(; ..$rest:expr)? }) => {
        $type {
            $($field: $own.$field.clone().filter(|own| $base.$field.as_ref() != Some(own)),)+
            $(..$rest)?
        }
    };
}

/// The distance of a text from the edge, which has a limit.
fn margin(units: i16) -> i64 {
    emu(units).clamp(0, 51_206_400)
}

/// What is said about a paragraph. What is not there is inherited.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ParagraphLook {
    has_bullet: Option<bool>,
    has_bullet_font: Option<bool>,
    has_bullet_color: Option<bool>,
    has_bullet_size: Option<bool>,
    bullet: Option<u16>,
    bullet_font: Option<u16>,
    bullet_size: Option<i16>,
    bullet_color: Option<u32>,
    alignment: Option<u16>,
    line_spacing: Option<i16>,
    space_before: Option<i16>,
    space_after: Option<i16>,
    /// Where the text starts, and where its first line does, both from the edge.
    pub margin: Option<i16>,
    pub first_line: Option<i16>,
    pub default_tab: Option<i16>,
    pub tabs: Option<Vec<TabStop>>,
    font_alignment: Option<u16>,
    direction: Option<u16>,
    /// The picture that is the bullet.
    bullet_picture: Option<u16>,
    is_numbered: Option<bool>,
    /// The kind of the numbers and the first one.
    numbers: Option<(u16, u16)>,
}

pub(super) fn read_tabs(reader: &mut Reader<'_>) -> Option<Vec<TabStop>> {
    let count = reader.u16()?;
    let mut tabs = Vec::new();
    for _ in 0..count {
        let (position, kind) = (reader.i16()?, reader.u16()?);
        let alignment = match kind {
            1 => TabAlignment::Center,
            2 => TabAlignment::Right,
            3 => TabAlignment::Decimal,
            _ => TabAlignment::Left,
        };
        tabs.push(TabStop { position: emu(position), alignment });
    }
    tabs.sort_by_key(|tab| tab.position);
    Some(tabs)
}

impl ParagraphLook {
    pub fn read(reader: &mut Reader<'_>) -> Option<Self> {
        let mut look = Self::default();
        let mask = reader.u32()?;
        let has = |bit: u32| mask >> bit & 1 != 0;
        if mask & 0xF != 0 {
            let flags = reader.u16()?;
            let flag = |bit: u32| has(bit).then_some(flags >> bit & 1 != 0);
            (look.has_bullet, look.has_bullet_font) = (flag(0), flag(1));
            (look.has_bullet_color, look.has_bullet_size) = (flag(2), flag(3));
        }
        if has(7) {
            look.bullet = Some(reader.u16()?);
        }
        if has(4) {
            look.bullet_font = Some(reader.u16()?);
        }
        if has(6) {
            look.bullet_size = Some(reader.i16()?);
        }
        if has(5) {
            look.bullet_color = Some(reader.u32()?);
        }
        if has(11) {
            look.alignment = Some(reader.u16()?);
        }
        if has(12) {
            look.line_spacing = Some(reader.i16()?);
        }
        if has(13) {
            look.space_before = Some(reader.i16()?);
        }
        if has(14) {
            look.space_after = Some(reader.i16()?);
        }
        if has(8) {
            look.margin = Some(reader.i16()?);
        }
        if has(10) {
            look.first_line = Some(reader.i16()?);
        }
        if has(15) {
            look.default_tab = Some(reader.i16()?);
        }
        if has(20) {
            look.tabs = Some(read_tabs(reader)?);
        }
        if has(16) {
            look.font_alignment = Some(reader.u16()?);
        }
        if mask >> 17 & 7 != 0 {
            reader.u16()?;
        }
        if has(21) {
            look.direction = Some(reader.u16()?);
        }
        Some(look)
    }

    /// Reads what PowerPoint 2000 added: pictures and numbers as bullets.
    pub fn read_later(reader: &mut Reader<'_>) -> Option<Self> {
        let mut look = Self::default();
        let mask = reader.u32()?;
        if mask >> 23 & 1 != 0 {
            // The picture of a bullet is taken back with a number that none has.
            look.bullet_picture = Some(reader.u16()?);
        }
        if mask >> 25 & 1 != 0 {
            look.is_numbered = Some(reader.u16()? != 0);
        }
        if mask >> 24 & 1 != 0 {
            look.numbers = Some((reader.u16()?, reader.u16()?));
        }
        Some(look)
    }

    /// What holds when something of it is not said, and is in `base`.
    pub fn over(&self, base: &Self) -> Self {
        over!(
            self,
            base,
            ParagraphLook {
                has_bullet,
                has_bullet_font,
                has_bullet_color,
                has_bullet_size,
                bullet,
                bullet_font,
                bullet_size,
                bullet_color,
                alignment,
                line_spacing,
                space_before,
                space_after,
                margin,
                first_line,
                default_tab,
                tabs,
                font_alignment,
                direction,
                bullet_picture,
                is_numbered,
                numbers,
            }
        )
    }

    /// What has to be said when `base` is inherited.
    pub fn difference(&self, base: &Self) -> Self {
        difference!(
            self,
            base,
            ParagraphLook {
                has_bullet,
                has_bullet_font,
                has_bullet_color,
                has_bullet_size,
                bullet,
                bullet_font,
                bullet_size,
                bullet_color,
                alignment,
                line_spacing,
                space_before,
                space_after,
                margin,
                first_line,
                default_tab,
                tabs,
                font_alignment,
                direction,
                bullet_picture,
                is_numbered,
                numbers
            }
        )
    }

    /// The properties for what is said here. Some of them also need what is inherited.
    pub fn properties(&self, base: &Self, source: &mut dyn StyleSource) -> ParagraphProperties {
        let all = self.over(base);
        let spacing = |value: i16| match value {
            0.. => TextSpacing::Percent(i32::from(value) * 1_000),
            _ => TextSpacing::Points((-i32::from(value) * 25 + 1) / 2),
        };
        let mut properties = ParagraphProperties {
            margin_start: self.margin.map(margin),
            alignment: self.alignment.map(|alignment| match alignment {
                1 => TextAlignment::Center,
                2 => TextAlignment::Right,
                3 => TextAlignment::Justify,
                4 => TextAlignment::Distribute,
                5 => TextAlignment::ThaiDistribute,
                6 => TextAlignment::JustifyLow,
                _ => TextAlignment::Left,
            }),
            default_tab: self.default_tab.map(margin),
            tabs: self.tabs.clone().map(Arc::from),
            line_spacing: self.line_spacing.map(spacing),
            space_before: self.space_before.map(spacing),
            space_after: self.space_after.map(spacing),
            font_alignment: self.font_alignment.map(|alignment| match alignment {
                1 => FontAlignment::Top,
                2 => FontAlignment::Center,
                3 => FontAlignment::Bottom,
                _ => FontAlignment::Baseline,
            }),
            right_to_left: self.direction.map(|direction| direction == 1),
            ..ParagraphProperties::default()
        };
        if self.margin.is_some() || self.first_line.is_some() {
            let (start, first) = (all.margin.map_or(0, margin), all.first_line.map_or(0, margin));
            properties.indent = Some(first - start);
        }
        let is_shown = all.has_bullet.unwrap_or(false);
        if self.has_bullet.is_some()
            || self.bullet.is_some()
            || self.bullet_picture.is_some()
            || self.is_numbered.is_some()
            || self.numbers.is_some()
        {
            properties.bullet = Some(if is_shown { all.shown_bullet(source) } else { Bullet::None });
        }
        if self.has_bullet_font.is_some() || self.bullet_font.is_some() {
            let font = all.bullet_font.filter(|_| all.has_bullet_font.unwrap_or(false));
            let font = font.and_then(|font| source.font(font));
            properties.bullet_font = Some(font.map_or(BulletFont::Text, BulletFont::Own));
        }
        if self.has_bullet_color.is_some() || self.bullet_color.is_some() {
            let color = all.bullet_color.filter(|_| all.has_bullet_color.unwrap_or(false));
            properties.bullet_color = Some(color.and_then(text_color).map_or(BulletColor::Text, BulletColor::Own));
        }
        if self.has_bullet_size.is_some() || self.bullet_size.is_some() {
            let size = all.bullet_size.filter(|_| all.has_bullet_size.unwrap_or(false));
            properties.bullet_size = Some(match size {
                Some(size @ 25..=400) => BulletSize::Percent(i32::from(size) * 1_000),
                Some(size @ -4_000..=-1) => BulletSize::Points(-i32::from(size) * 100),
                _ => BulletSize::Text,
            });
        }
        properties
    }

    fn shown_bullet(&self, source: &mut dyn StyleSource) -> Bullet {
        if let Some(picture) = self.bullet_picture.and_then(|number| source.bullet_picture(number)) {
            return Bullet::Picture(Box::new(picture));
        }
        if self.is_numbered.unwrap_or(false) {
            let (scheme, start) = self.numbers.unwrap_or((3, 1));
            let start = Some(u32::from(start)).filter(|start| (2..=32_767).contains(start));
            return Bullet::Auto { scheme: number_scheme(scheme), start };
        }
        let character = self.bullet.unwrap_or(0x2022);
        let is_symbol = self.has_bullet_font.unwrap_or(false)
            && self.bullet_font.and_then(|font| source.font(font)).is_some_and(|font| font.charset == Some(2));
        // The characters of symbol fonts are at a place of their own in Unicode, or as they are.
        let character = match character {
            0xF020..=0xF0FF if is_symbol => super::file::western((character & 0xFF) as u8),
            0x80..=0x9F => super::file::western(character as u8),
            _ => char::from_u32(character.into()).unwrap_or('•'),
        };
        Bullet::Character(SmallStr::new(character.encode_utf8(&mut [0; 4])))
    }
}

fn number_scheme(scheme: u16) -> AutoNumber {
    use AutoNumber::*;
    const ALL: [AutoNumber; 41] = [
        AlphaLowerPeriod,
        AlphaUpperPeriod,
        ArabicParenRight,
        ArabicPeriod,
        RomanLowerParenBoth,
        RomanLowerParenRight,
        RomanLowerPeriod,
        RomanUpperPeriod,
        AlphaLowerParenBoth,
        AlphaLowerParenRight,
        AlphaUpperParenBoth,
        AlphaUpperParenRight,
        ArabicParenBoth,
        ArabicPlain,
        RomanUpperParenBoth,
        RomanUpperParenRight,
        ChineseSimplifiedPlain,
        ChineseSimplifiedPeriod,
        CircleDoubleBytePlain,
        CircleWhitePlain,
        CircleBlackPlain,
        ChineseTraditionalPlain,
        ChineseTraditionalPeriod,
        Arabic1Minus,
        Arabic2Minus,
        Hebrew2Minus,
        JapaneseKoreanPlain,
        JapaneseKoreanPeriod,
        ArabicDoubleBytePlain,
        ArabicDoubleBytePeriod,
        ThaiAlphaPeriod,
        ThaiAlphaParenRight,
        ThaiAlphaParenBoth,
        ThaiNumberPeriod,
        ThaiNumberParenRight,
        ThaiNumberParenBoth,
        HindiAlphaPeriod,
        HindiNumberPeriod,
        JapaneseDoubleBytePeriod,
        HindiNumberParenRight,
        HindiAlpha1Period,
    ];
    ALL.get(usize::from(scheme)).copied().unwrap_or(ArabicPeriod)
}

/// What is said about characters.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct CharacterLook {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    shadow: Option<bool>,
    font: Option<u16>,
    east_asian_font: Option<u16>,
    symbol_font: Option<u16>,
    size: Option<u16>,
    color: Option<u32>,
    position: Option<i16>,
    /// Which one of the later properties belongs to them.
    pub group: u8,
}

impl CharacterLook {
    pub fn read(reader: &mut Reader<'_>) -> Option<Self> {
        let mut look = Self::default();
        let mask = reader.u32()?;
        let has = |bit: u32| mask >> bit & 1 != 0;
        if mask & 0x3FFF != 0 {
            let style = reader.u16()?;
            let flag = |bit: u32| has(bit).then_some(style >> bit & 1 != 0);
            (look.bold, look.italic, look.underline, look.shadow) = (flag(0), flag(1), flag(2), flag(4));
            look.group = (style >> 10 & 0xF) as u8;
        }
        if has(16) {
            look.font = Some(reader.u16()?);
        }
        if has(21) {
            look.east_asian_font = Some(reader.u16()?);
        }
        if has(22) {
            reader.u16()?;
        }
        if has(23) {
            look.symbol_font = Some(reader.u16()?);
        }
        if has(17) {
            look.size = Some(reader.u16()?);
        }
        if has(18) {
            look.color = Some(reader.u32()?);
        }
        if has(19) {
            look.position = Some(reader.i16()?);
        }
        Some(look)
    }

    /// Passes over what PowerPoint 2000 and 2002 added.
    pub fn skip_later(reader: &mut Reader<'_>) -> Option<()> {
        if reader.u32()? >> 20 & 1 != 0 {
            reader.u32()?;
        }
        Some(())
    }

    pub fn over(&self, base: &Self) -> Self {
        Self {
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            underline: self.underline.or(base.underline),
            shadow: self.shadow.or(base.shadow),
            font: self.font.or(base.font),
            east_asian_font: self.east_asian_font.or(base.east_asian_font),
            symbol_font: self.symbol_font.or(base.symbol_font),
            size: self.size.or(base.size),
            color: self.color.or(base.color),
            position: self.position.or(base.position),
            group: self.group,
        }
    }

    pub fn difference(&self, base: &Self) -> Self {
        difference!(
            self,
            base,
            CharacterLook {
                bold,
                italic,
                underline,
                shadow,
                font,
                east_asian_font,
                symbol_font,
                size,
                color,
                position; ..CharacterLook::default()
            }
        )
    }

    pub fn font(&self) -> Option<u16> {
        self.font
    }

    pub fn properties(&self, base: &Self, source: &mut dyn StyleSource) -> CharacterProperties {
        let color = self.color.or(base.color).unwrap_or(0x0100_0000);
        CharacterProperties {
            size: self.size.map(|size| (i32::from(size) * 100).clamp(100, 400_000)),
            bold: self.bold,
            italic: self.italic,
            underline: self.underline.map(|line| if line { UnderlineKind::Single } else { UnderlineKind::None }),
            baseline: self.position.map(|position| i32::from(position).clamp(-100, 100) * 1_000),
            fill: self.color.and_then(text_color).map(Fill::Solid),
            effects: self.shadow.map(|has| Arc::new(if has { source.text_shadow(color) } else { Default::default() })),
            latin: self.font.and_then(|font| source.font(font)),
            east_asian: self.east_asian_font.and_then(|font| source.font(font)),
            symbol: self.symbol_font.and_then(|font| source.font(font)),
            ..CharacterProperties::default()
        }
    }
}

/// What the looks of text need of the file.
pub(super) trait StyleSource {
    fn font(&self, number: u16) -> Option<TextFont>;
    /// The picture of a bullet, by its number.
    fn bullet_picture(&mut self, number: u16) -> Option<Blip>;
    fn text_shadow(&self, color: u32) -> ferroui_drawingml::effect::Effects;
}

/// The look of a level of a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct LevelLook {
    pub paragraph: ParagraphLook,
    pub characters: CharacterLook,
}

impl LevelLook {
    fn over(&self, base: &Self) -> Self {
        Self { paragraph: self.paragraph.over(&base.paragraph), characters: self.characters.over(&base.characters) }
    }

    /// What a level of a style has to say when `base` is inherited.
    pub fn style(&self, base: &Self, source: &mut dyn StyleSource) -> Option<Arc<ParagraphProperties>> {
        let (paragraph, characters) =
            (self.paragraph.difference(&base.paragraph), self.characters.difference(&base.characters));
        let has_paragraph = paragraph != ParagraphLook::default();
        let has_characters = characters != CharacterLook::default();
        if !has_paragraph && !has_characters {
            return None;
        }
        let mut properties = paragraph.properties(&base.paragraph, source);
        properties.characters = has_characters.then(|| Arc::new(characters.properties(&base.characters, source)));
        Some(Arc::new(properties))
    }
}

pub(super) type Levels = [LevelLook; LEVELS];

/// The look of each kind of text, with everything that it inherits.
#[derive(Clone, Debug, Default)]
pub(super) struct TextLooks(pub [Levels; KINDS]);

impl TextLooks {
    /// The looks that are in a file for all masters: the one of text that is in no placeholder.
    pub fn of_document(document: Record<'_>) -> Self {
        let environment = document.child(kind::ENVIRONMENT).unwrap_or_default();
        let paragraph = environment.child(kind::DEFAULT_PARAGRAPH);
        // The exceptions of paragraphs have two bytes before them.
        let paragraph = paragraph.and_then(|atom| ParagraphLook::read(&mut Reader::new(atom.data.get(2..)?)));
        let characters = environment.child(kind::DEFAULT_CHARACTERS);
        let characters = characters.and_then(|atom| CharacterLook::read(&mut Reader::new(atom.data)));
        let usual = LevelLook {
            paragraph: ParagraphLook {
                has_bullet: Some(false),
                has_bullet_font: Some(false),
                has_bullet_color: Some(false),
                has_bullet_size: Some(false),
                alignment: Some(0),
                line_spacing: Some(100),
                space_before: Some(0),
                space_after: Some(0),
                margin: Some(0),
                first_line: Some(0),
                default_tab: Some(576),
                ..ParagraphLook::default()
            },
            characters: CharacterLook {
                bold: Some(false),
                italic: Some(false),
                underline: Some(false),
                font: Some(0),
                size: Some(18),
                color: Some(0x0100_0000),
                ..CharacterLook::default()
            },
        };
        let own = LevelLook { paragraph: paragraph.unwrap_or_default(), characters: characters.unwrap_or_default() };
        let base = own.over(&usual);
        let mut looks = Self(std::array::from_fn(|_| std::array::from_fn(|_| base.clone())));
        looks.read_styles(environment);
        looks.read_later_styles(document);
        looks
    }

    /// The looks of a master.
    pub fn of_master(&self, master: Record<'_>) -> Self {
        // Every kind of text starts with what other text of the document has.
        let other = &self.0[text_kind::OTHER];
        let mut looks = Self(std::array::from_fn(|_| other.clone()));
        looks.0[text_kind::NOTES] = self.0[text_kind::NOTES].clone();
        looks.read_styles(master);
        looks.read_later_styles(master);
        looks
    }

    fn read_styles(&mut self, sheet: Record<'_>) {
        let mut atoms: Vec<Record<'_>> = sheet.all(kind::MASTER_STYLE).collect();
        // The titles and the texts come before those that are based on them.
        atoms.sort_by_key(|atom| atom.instance);
        let mut read = [false; KINDS];
        for atom in atoms {
            let of = usize::from(atom.instance);
            if of >= KINDS {
                continue;
            }
            let base = base_of(of).map(|base| self.0[base].clone());
            if let Some(base) = &base {
                self.0[of] = base.clone();
            }
            read[of] = true;
            self.read_levels(of, atom, base);
        }
        for of in 0..KINDS {
            if let Some(base) = base_of(of).filter(|_| !read[of]) {
                self.0[of] = self.0[base].clone();
            }
        }
    }

    fn read_levels(&mut self, of: usize, atom: Record<'_>, base: Option<Levels>) -> Option<()> {
        let mut reader = Reader::new(atom.data);
        let count = usize::from(reader.u16()?).min(LEVELS);
        let mut before: Option<LevelLook> = None;
        for index in 0..count {
            let level = if of >= text_kind::CENTER_BODY { usize::from(reader.u16()?).min(LEVELS - 1) } else { index };
            let paragraph = ParagraphLook::read(&mut reader)?;
            let characters = CharacterLook::read(&mut reader)?;
            let own = LevelLook { paragraph, characters };
            let inherited = match (&base, &before) {
                (Some(base), _) => &base[level],
                (None, Some(before)) => before,
                (None, None) => &self.0[of][level],
            };
            let look = own.over(inherited);
            self.0[of][level] = look.clone();
            before = Some(look);
        }
        // The levels that are not there are as the last one.
        if let (None, Some(last)) = (&base, before) {
            self.0[of][count..].fill(last);
        }
        Some(())
    }

    /// The pictures and numbers that are bullets.
    fn read_later_styles(&mut self, sheet: Record<'_>) {
        let Some(records) = sheet.extension("___PPT9") else { return };
        for atom in records.filter(|record| record.kind == kind::MASTER_STYLE_9) {
            let of = usize::from(atom.instance);
            if of >= KINDS {
                continue;
            }
            let mut reader = Reader::new(atom.data);
            let count = usize::from(reader.u16().unwrap_or(0)).min(LEVELS);
            for level in &mut self.0[of][..count] {
                if of >= text_kind::CENTER_BODY && reader.u16().is_none() {
                    break;
                }
                let Some(look) = ParagraphLook::read_later(&mut reader) else { break };
                level.paragraph = look.over(&level.paragraph);
                if CharacterLook::skip_later(&mut reader).is_none() {
                    break;
                }
            }
        }
    }

    /// A kind of text as a style with all its levels.
    pub fn style(&self, of: usize, source: &mut dyn StyleSource) -> ListStyle {
        list_style(&self.0[of], &Levels::default(), source)
    }
}

/// The style for levels that inherit others.
pub(super) fn list_style(levels: &Levels, base: &Levels, source: &mut dyn StyleSource) -> ListStyle {
    let mut style = ListStyle::default();
    for (index, own) in style.levels.iter_mut().enumerate() {
        // The levels that old files do not have are as the last one.
        let level = index.min(LEVELS - 1);
        *own = levels[level].style(&base[level], source);
    }
    style
}

/// The kind of text that another one is based on.
pub(super) fn base_of(of: usize) -> Option<usize> {
    match of {
        text_kind::CENTER_BODY | text_kind::HALF_BODY | text_kind::QUARTER_BODY => Some(text_kind::BODY),
        text_kind::CENTER_TITLE => Some(text_kind::TITLE),
        _ => None,
    }
}

/// The fonts of a document.
pub(super) fn fonts(document: Record<'_>) -> Vec<(u16, TextFont)> {
    let environment = document.child(kind::ENVIRONMENT).unwrap_or_default();
    let list = environment.child(kind::FONTS).unwrap_or_default();
    let font = |atom: Record<'_>| {
        let name = super::record::wide_string(atom.data.get(..64)?);
        let (charset, family) = (*atom.data.get(64)?, *atom.data.get(67)?);
        let mut font = TextFont::new(name.trim());
        (font.charset, font.pitch_family) = (Some(i32::from(charset as i8)), Some(i32::from(family as i8)));
        Some((atom.instance, font)).filter(|(_, font)| !font.typeface.is_empty())
    };
    list.all(kind::FONT).filter_map(font).collect()
}

/// What a ruler changes of the levels of a text.
pub(super) fn ruler(data: &[u8]) -> Option<[ParagraphLook; LEVELS]> {
    let mut reader = Reader::new(data);
    let mask = reader.u32()?;
    let has = |bit: usize| mask >> bit & 1 != 0;
    let mut levels: [ParagraphLook; LEVELS] = Default::default();
    if has(1) {
        reader.u16()?;
    }
    if has(0) {
        let tab = reader.i16()?;
        levels.iter_mut().for_each(|level| level.default_tab = Some(tab));
    }
    if has(2) {
        let tabs = read_tabs(&mut reader)?;
        levels.iter_mut().for_each(|level| level.tabs = Some(tabs.clone()));
    }
    for (index, level) in levels.iter_mut().enumerate() {
        if has(3 + index) {
            level.margin = Some(reader.i16()?);
        }
        if has(8 + index) {
            level.first_line = Some(reader.i16()?);
        }
    }
    Some(levels)
}

/// Reads what is said about the language of a text, and whatever else belongs to it.
pub(super) fn read_language(reader: &mut Reader<'_>) -> Option<Option<u16>> {
    let mask = reader.u32()?;
    let has = |bit: u32| mask >> bit & 1 != 0;
    if has(0) {
        reader.u16()?;
    }
    let language = if has(1) { Some(reader.u16()?) } else { None };
    if has(2) {
        reader.u16()?;
    }
    if has(6) {
        reader.u16()?;
    }
    if has(5) {
        reader.u32()?;
    }
    if has(9) {
        let count = reader.u32()? as usize;
        reader.take(count.checked_mul(4)?)?;
    }
    Some(language)
}

/// The name of a language by its number in Windows.
pub(super) fn language(number: u16) -> Option<&'static str> {
    const ALL: [(u16, &str); 75] = [
        (0x0401, "ar-SA"),
        (0x0402, "bg-BG"),
        (0x0403, "ca-ES"),
        (0x0404, "zh-TW"),
        (0x0405, "cs-CZ"),
        (0x0406, "da-DK"),
        (0x0407, "de-DE"),
        (0x0408, "el-GR"),
        (0x0409, "en-US"),
        (0x040A, "es-ES"),
        (0x040B, "fi-FI"),
        (0x040C, "fr-FR"),
        (0x040D, "he-IL"),
        (0x040E, "hu-HU"),
        (0x040F, "is-IS"),
        (0x0410, "it-IT"),
        (0x0411, "ja-JP"),
        (0x0412, "ko-KR"),
        (0x0413, "nl-NL"),
        (0x0414, "nb-NO"),
        (0x0415, "pl-PL"),
        (0x0416, "pt-BR"),
        (0x0418, "ro-RO"),
        (0x0419, "ru-RU"),
        (0x041A, "hr-HR"),
        (0x041B, "sk-SK"),
        (0x041C, "sq-AL"),
        (0x041D, "sv-SE"),
        (0x041E, "th-TH"),
        (0x041F, "tr-TR"),
        (0x0420, "ur-PK"),
        (0x0421, "id-ID"),
        (0x0422, "uk-UA"),
        (0x0423, "be-BY"),
        (0x0424, "sl-SI"),
        (0x0425, "et-EE"),
        (0x0426, "lv-LV"),
        (0x0427, "lt-LT"),
        (0x0429, "fa-IR"),
        (0x042A, "vi-VN"),
        (0x042B, "hy-AM"),
        (0x042D, "eu-ES"),
        (0x042F, "mk-MK"),
        (0x0436, "af-ZA"),
        (0x0437, "ka-GE"),
        (0x0439, "hi-IN"),
        (0x043E, "ms-MY"),
        (0x0441, "sw-KE"),
        (0x0452, "cy-GB"),
        (0x0456, "gl-ES"),
        (0x0804, "zh-CN"),
        (0x0807, "de-CH"),
        (0x0809, "en-GB"),
        (0x080A, "es-MX"),
        (0x080C, "fr-BE"),
        (0x0810, "it-CH"),
        (0x0813, "nl-BE"),
        (0x0814, "nn-NO"),
        (0x0816, "pt-PT"),
        (0x081A, "sr-Latn-CS"),
        (0x081D, "sv-FI"),
        (0x0C01, "ar-EG"),
        (0x0C04, "zh-HK"),
        (0x0C07, "de-AT"),
        (0x0C09, "en-AU"),
        (0x0C0A, "es-ES"),
        (0x0C0C, "fr-CA"),
        (0x0C1A, "sr-Cyrl-CS"),
        (0x1004, "zh-SG"),
        (0x1009, "en-CA"),
        (0x100C, "fr-CH"),
        (0x1409, "en-NZ"),
        (0x1809, "en-IE"),
        (0x1C09, "en-ZA"),
        (0x2C0A, "es-AR"),
    ];
    ALL.iter().find(|(known, _)| *known == number).map(|(_, name)| *name)
}

/// The properties that PowerPoint 2000 added to the runs of a text, in their order.
pub(super) fn later_runs(atom: Record<'_>) -> Vec<ParagraphLook> {
    let mut reader = Reader::new(atom.data);
    let mut looks = Vec::new();
    while !reader.rest.is_empty() {
        let Some(look) = ParagraphLook::read_later(&mut reader) else { break };
        looks.push(look);
        if CharacterLook::skip_later(&mut reader).is_none() || read_language(&mut reader).is_none() {
            break;
        }
    }
    looks
}
