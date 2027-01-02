//! Paragraphs, their runs and their properties, and the styles of the list levels.

use super::bullet::{self, Bullet, BulletColor, BulletFont, BulletSize};
use super::{common_fields, inherit_fields, CharacterProperties};
use crate::xml::{a, named_enum, ElementExt, Named};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

named_enum! {
    pub enum TextAlignment {
        Left = "l", Center = "ctr", Right = "r", Justify = "just", JustifyLow = "justLow", Distribute = "dist",
        ThaiDistribute = "thaiDist",
    }
}

named_enum! {
    /// Where smaller characters of a line stand.
    pub enum FontAlignment { Auto = "auto", Top = "t", Center = "ctr", Baseline = "base", Bottom = "b" }
}

named_enum! {
    pub enum TabAlignment { Left = "l", Center = "ctr", Right = "r", Decimal = "dec" }
}

/// A tab stop, from the left edge of the text, in EMU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStop {
    pub position: i64,
    pub alignment: TabAlignment,
}

/// The distance of lines or paragraphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSpacing {
    /// Of the height of a line, in thousandths of a percent.
    Percent(i32),
    /// In hundredths of a point.
    Points(i32),
}

impl TextSpacing {
    fn read(element: &Element) -> Option<Self> {
        if let Some(part) = element.child_local("spcPct") {
            return part.percent("val").map(TextSpacing::Percent);
        }
        element.child_local("spcPts")?.int("val").map(TextSpacing::Points)
    }

    fn write(self, local: &str) -> Element {
        let (name, value) = match self {
            TextSpacing::Percent(value) => ("spcPct", value),
            TextSpacing::Points(value) => ("spcPts", value),
        };
        a(local).with_child(a(name).with_attr("val", value.to_string()))
    }
}

/// `a:pPr` and the levels of a list style. What is `None` is inherited.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParagraphProperties {
    /// The level in the list, from 0 to 8.
    pub level: Option<u8>,
    /// The distance of the text from the edge it starts at, in EMU.
    pub margin_start: Option<i64>,
    pub margin_end: Option<i64>,
    /// How far the first line starts from the margin; the bullet stands there.
    pub indent: Option<i64>,
    pub alignment: Option<TextAlignment>,
    pub default_tab: Option<i64>,
    pub right_to_left: Option<bool>,
    pub east_asian_break: Option<bool>,
    pub latin_break: Option<bool>,
    pub hanging_punctuation: Option<bool>,
    pub font_alignment: Option<FontAlignment>,
    pub line_spacing: Option<TextSpacing>,
    pub space_before: Option<TextSpacing>,
    pub space_after: Option<TextSpacing>,
    pub bullet_color: Option<BulletColor>,
    pub bullet_size: Option<BulletSize>,
    pub bullet_font: Option<BulletFont>,
    pub bullet: Option<Bullet>,
    pub tabs: Option<Arc<[TabStop]>>,
    /// The properties of the characters of a level. Those in a paragraph itself have no effect.
    pub characters: Option<Arc<CharacterProperties>>,
    pub extensions: Option<Arc<Element>>,
}

impl ParagraphProperties {
    pub fn read(element: &Element) -> Self {
        let mut properties = Self {
            level: element.int("lvl").map(|level| level.clamp(0, 8) as u8),
            margin_start: element.emu("marL"),
            margin_end: element.emu("marR"),
            indent: element.emu("indent"),
            alignment: element.named("algn"),
            default_tab: element.emu("defTabSz"),
            right_to_left: element.flag("rtl"),
            east_asian_break: element.flag("eaLnBrk"),
            latin_break: element.flag("latinLnBrk"),
            hanging_punctuation: element.flag("hangingPunct"),
            font_alignment: element.named("fontAlgn"),
            extensions: element.extensions(),
            ..Self::default()
        };
        for child in element.elements() {
            let name = &*child.local;
            match name {
                "lnSpc" => properties.line_spacing = TextSpacing::read(child),
                "spcBef" => properties.space_before = TextSpacing::read(child),
                "spcAft" => properties.space_after = TextSpacing::read(child),
                "tabLst" => {
                    let stop = |tab: &Element| {
                        Some(TabStop {
                            position: tab.emu("pos")?,
                            alignment: tab.named("algn").unwrap_or(TabAlignment::Left),
                        })
                    };
                    properties.tabs = Some(child.elements().filter_map(stop).collect());
                }
                "defRPr" => properties.characters = Some(Arc::new(CharacterProperties::read(child))),
                _ if bullet::COLORS.contains(&name) => properties.bullet_color = BulletColor::read(child),
                _ if bullet::SIZES.contains(&name) => properties.bullet_size = BulletSize::read(child),
                _ if bullet::FONTS.contains(&name) => properties.bullet_font = Some(BulletFont::read(child)),
                _ if bullet::KINDS.contains(&name) => properties.bullet = Bullet::read(child),
                _ => {}
            }
        }
        properties
    }

    /// Writes the properties as `a:pPr` or as a level such as `a:lvl1pPr`.
    pub fn write(&self, local: &str) -> Element {
        let mut element = a(local);
        element.put("marL", self.margin_start);
        element.put("marR", self.margin_end);
        element.put("lvl", self.level.filter(|level| *level > 0));
        element.put("indent", self.indent);
        element.put_named("algn", self.alignment);
        element.put("defTabSz", self.default_tab);
        element.put_flag("rtl", self.right_to_left);
        element.put_flag("eaLnBrk", self.east_asian_break);
        element.put_named("fontAlgn", self.font_alignment);
        element.put_flag("latinLnBrk", self.latin_break);
        element.put_flag("hangingPunct", self.hanging_punctuation);
        element.push_some(self.line_spacing.map(|spacing| spacing.write("lnSpc")));
        element.push_some(self.space_before.map(|spacing| spacing.write("spcBef")));
        element.push_some(self.space_after.map(|spacing| spacing.write("spcAft")));
        element.push_some(self.bullet_color.as_ref().map(BulletColor::write));
        element.push_some(self.bullet_size.as_ref().map(BulletSize::write));
        element.push_some(self.bullet_font.as_ref().map(BulletFont::write));
        element.push_some(self.bullet.as_ref().map(Bullet::write));
        element.push_some(self.tabs.as_ref().map(|tabs| {
            a("tabLst").with_children(
                tabs.iter().map(|tab| {
                    a("tab").with_attr("pos", tab.position.to_string()).with_attr("algn", tab.alignment.name())
                }),
            )
        }));
        element.push_some(self.characters.as_ref().map(|characters| characters.write("defRPr")));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// Takes from `base` what these properties do not say, its characters included.
    pub fn inherit(&mut self, base: &Self) {
        inherit_fields!(self, base;
            margin_start, margin_end, indent, alignment, default_tab, right_to_left, east_asian_break,
            latin_break, hanging_punctuation, font_alignment, line_spacing, space_before, space_after,
            bullet_color, bullet_size, bullet_font, bullet, tabs,
        );
        match (&mut self.characters, &base.characters) {
            (Some(own), Some(base)) => Arc::make_mut(own).inherit(base),
            (own @ None, base) => own.clone_from(base),
            (Some(_), None) => {}
        }
    }

    /// Forgets what is not the same in `other`, for what several paragraphs have in common.
    pub fn keep_common(&mut self, other: &Self) {
        common_fields!(self, other;
            level, margin_start, margin_end, indent, alignment, default_tab, right_to_left, east_asian_break,
            latin_break, hanging_punctuation, font_alignment, line_spacing, space_before, space_after,
            bullet_color, bullet_size, bullet_font, bullet, tabs, characters, extensions,
        );
    }

    /// Takes over what `change` says and leaves the rest as it is.
    pub fn apply(&mut self, change: &Self) {
        let mut merged = change.clone();
        merged.inherit(self);
        merged.level = change.level.or(self.level);
        merged.extensions = change.extensions.clone().or_else(|| self.extensions.take());
        *self = merged;
    }

    pub fn level(&self) -> usize {
        usize::from(self.level.unwrap_or(0).min(8))
    }
}

/// The properties of a level of a list.
pub type Level = Arc<ParagraphProperties>;

/// `a:lstStyle`, and the text styles of a master.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListStyle {
    /// For paragraphs without a level of their own.
    pub default: Option<Level>,
    pub levels: [Option<Level>; 9],
    pub extensions: Option<Arc<Element>>,
}

const LEVELS: [&str; 9] =
    ["lvl1pPr", "lvl2pPr", "lvl3pPr", "lvl4pPr", "lvl5pPr", "lvl6pPr", "lvl7pPr", "lvl8pPr", "lvl9pPr"];

impl ListStyle {
    pub fn read(element: &Element) -> Self {
        let read = |name| element.child_local(name).map(|level| Arc::new(ParagraphProperties::read(level)));
        Self { default: read("defPPr"), levels: LEVELS.map(read), extensions: element.extensions() }
    }

    pub fn write(&self, ns: Ns, local: &str) -> Element {
        let mut element = Element::new(ns, local);
        element.push_some(self.default.as_ref().map(|level| level.write("defPPr")));
        for (level, name) in self.levels.iter().zip(LEVELS) {
            element.push_some(level.as_ref().map(|level| level.write(name)));
        }
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// The same properties for every level.
    pub fn uniform(properties: ParagraphProperties) -> Self {
        let level = Arc::new(properties);
        Self { default: None, levels: std::array::from_fn(|_| Some(Arc::clone(&level))), extensions: None }
    }

    pub fn is_empty(&self) -> bool {
        self.default.is_none() && self.levels.iter().all(Option::is_none)
    }

    /// Takes from `base` what this style does not say.
    pub fn inherit(&mut self, base: &Self) {
        fn merge(own: &mut Option<Level>, base: Option<&Level>) {
            match (own, base) {
                (Some(own), Some(base)) if !Arc::ptr_eq(own, base) => Arc::make_mut(own).inherit(base),
                (own @ None, Some(base)) => *own = Some(Arc::clone(base)),
                _ => {}
            }
        }
        for (own, level) in self.levels.iter_mut().zip(&base.levels) {
            merge(own, level.as_ref());
        }
        merge(&mut self.default, base.default.as_ref());
    }

    /// The properties of a level.
    pub fn level(&self, level: usize) -> Option<&Level> {
        self.levels[level.min(8)].as_ref().or(self.default.as_ref())
    }

    /// Changes the properties of a level.
    pub fn level_mut(&mut self, level: usize) -> &mut ParagraphProperties {
        Arc::make_mut(self.levels[level.min(8)].get_or_insert_with(Level::default))
    }
}

/// Text that is made when it is shown, such as the number of the slide (`a:fld`).
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// A GUID in braces.
    pub id: SmallStr,
    /// The kind, such as `slidenum` or `datetime1`.
    pub kind: Option<SmallStr>,
    pub paragraph: Option<Arc<ParagraphProperties>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunContent {
    Text,
    /// A line break in the paragraph.
    Break,
    Field(Arc<Field>),
    /// An equation (`a14:m`) or something newer than this crate: one character that is not editable.
    Other(Arc<Element>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub content: RunContent,
    /// The text; a break has none.
    pub text: Arc<str>,
    pub properties: Arc<CharacterProperties>,
}

impl Run {
    pub fn text(text: &str, properties: Arc<CharacterProperties>) -> Self {
        Self { content: RunContent::Text, text: text.into(), properties }
    }

    pub fn line_break(properties: Arc<CharacterProperties>) -> Self {
        Self { content: RunContent::Break, text: "".into(), properties }
    }

    /// The length in UTF-16 units.
    pub fn len(&self) -> usize {
        match self.content {
            RunContent::Break | RunContent::Other(_) => 1,
            RunContent::Text | RunContent::Field(_) => self.text.encode_utf16().count(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The runs that an element stands for. Ends of lines in its text are line breaks.
    fn read(element: &Element) -> Vec<Self> {
        let properties = Arc::new(element.child_local("rPr").map(CharacterProperties::read).unwrap_or_default());
        let text = element.child_local("t").map(Element::text).unwrap_or_default();
        let run = match &*element.local {
            "pPr" | "endParaRPr" => return Vec::new(),
            "r" if text.contains(['\n', '\r']) => {
                let mut runs = Vec::new();
                for (index, line) in text.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
                    if index > 0 {
                        runs.push(Self::line_break(properties.clone()));
                    }
                    if !line.is_empty() {
                        runs.push(Self::text(line, properties.clone()));
                    }
                }
                return runs;
            }
            "r" => Self::text(&text, properties),
            "br" => Self::line_break(properties),
            "fld" => {
                let field = Field {
                    id: SmallStr::new(element.attr("id").unwrap_or_default()),
                    kind: element.attr("type").map(SmallStr::new),
                    paragraph: element.child_local("pPr").map(|own| Arc::new(ParagraphProperties::read(own))),
                };
                let text = text.replace(['\n', '\r'], "");
                Self { content: RunContent::Field(Arc::new(field)), text: text.into(), properties }
            }
            _ => Self::object(element.clone()),
        };
        vec![run]
    }

    /// Something that is no text: an equation (`a14:m`).
    pub fn object(element: Element) -> Self {
        let properties = Arc::new(super::object::properties_of(&element));
        Self { content: RunContent::Other(Arc::new(element)), text: "".into(), properties }
    }

    /// Changes the properties of the text.
    pub(super) fn change(&mut self, change: &mut dyn FnMut(&mut CharacterProperties)) {
        match &mut self.content {
            RunContent::Other(element) => {
                super::object::change_properties(Arc::make_mut(element), change);
                self.properties = Arc::new(super::object::properties_of(element));
            }
            _ => change(Arc::make_mut(&mut self.properties)),
        }
    }

    fn write(&self) -> Element {
        let properties = (*self.properties != CharacterProperties::default()).then(|| self.properties.write("rPr"));
        let text = || a("t").with_text(&*self.text);
        match &self.content {
            RunContent::Other(element) => Element::clone(element),
            RunContent::Break => {
                let mut element = a("br");
                element.push_some(properties);
                element
            }
            RunContent::Text => {
                let mut element = a("r");
                element.push_some(properties);
                element.with_child(text())
            }
            RunContent::Field(field) => {
                let mut element = a("fld").with_attr("id", field.id.clone());
                element.put("type", field.kind.as_ref());
                element.push_some(properties);
                element.push_some(field.paragraph.as_ref().map(|own| own.write("pPr")));
                element.with_child(text())
            }
        }
    }
}

/// `a:p`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    pub properties: Arc<ParagraphProperties>,
    pub runs: Vec<Run>,
    /// The properties of the end: text that is typed there takes them, and an empty paragraph has
    /// its height from them.
    pub end: Option<Arc<CharacterProperties>>,
}

impl Paragraph {
    pub fn new(text: &str) -> Self {
        let runs = if text.is_empty() { Vec::new() } else { vec![Run::text(text, Arc::default())] };
        Self { runs, ..Self::default() }
    }

    pub fn read(element: &Element) -> Self {
        Self {
            properties: Arc::new(element.child_local("pPr").map(ParagraphProperties::read).unwrap_or_default()),
            runs: element.elements().flat_map(Run::read).collect(),
            end: element.child_local("endParaRPr").map(|end| Arc::new(CharacterProperties::read(end))),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("p");
        let properties = self.properties.write("pPr");
        if !properties.attributes.is_empty() || !properties.children.is_empty() {
            element.push(properties);
        }
        let mut element = element.with_children(self.runs.iter().map(Run::write));
        element.push_some(self.end.as_ref().map(|end| end.write("endParaRPr")));
        element
    }

    /// The length in UTF-16 units.
    pub fn len(&self) -> usize {
        self.runs.iter().map(Run::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(Run::is_empty)
    }

    /// The text, with a vertical tab for a line break, as PowerPoint gives it, and an object
    /// replacement character for what is not text.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for run in &self.runs {
            match run.content {
                RunContent::Break => text.push('\u{B}'),
                RunContent::Other(_) => text.push('\u{FFFC}'),
                RunContent::Text | RunContent::Field(_) => text.push_str(&run.text),
            }
        }
        text
    }
}
