//! The styles of tables (ECMA-376 Part 1, 20.1.4.2).

use super::TableProperties;
use crate::color::DrawingColor;
use crate::effect::Effects;
use crate::fill::Fill;
use crate::line::Line;
use crate::properties::{FontIndex, StyleReference, Styled, ThemeContext};
use crate::text::{CharacterProperties, TextFont};
use crate::theme::FontCollection;
use crate::xml::{a, named_enum, ElementExt, Named};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

/// A value a style gives itself, or one of the theme.
#[derive(Clone, Debug, PartialEq)]
pub enum Themed<T> {
    Own(T),
    Theme(StyleReference),
}

impl Themed<Fill> {
    fn read(parent: &Element) -> Option<Self> {
        parent.elements().find_map(|child| match &*child.local {
            "fill" => Some(Themed::Own(Fill::find(child).unwrap_or(Fill::None))),
            "fillRef" => Some(Themed::Theme(StyleReference::read(child))),
            _ => None,
        })
    }

    fn write(&self) -> Element {
        match self {
            Themed::Own(fill) => a("fill").with_child(fill.write()),
            Themed::Theme(reference) => reference.write(Ns::A, "fillRef"),
        }
    }

    pub fn resolve(&self, context: ThemeContext<'_>) -> Option<Styled<Fill>> {
        match self {
            Themed::Own(fill) => Some(Styled { value: fill.clone(), placeholder: None }),
            Themed::Theme(reference) => Some(Styled {
                value: context.theme.formats.fill(reference.index)?.clone(),
                placeholder: reference.color.as_ref().map(|color| context.resolve(color)),
            }),
        }
    }
}

impl Themed<Line> {
    fn read(parent: &Element) -> Option<Self> {
        parent.elements().find_map(|child| match &*child.local {
            "ln" => Some(Themed::Own(Line::read(child))),
            "lnRef" => Some(Themed::Theme(StyleReference::read(child))),
            _ => None,
        })
    }

    fn write(&self, local: &str) -> Element {
        a(local).with_child(match self {
            Themed::Own(line) => line.write("ln"),
            Themed::Theme(reference) => reference.write(Ns::A, "lnRef"),
        })
    }

    pub fn resolve(&self, context: ThemeContext<'_>) -> Option<Styled<Line>> {
        match self {
            Themed::Own(line) => Some(Styled { value: line.clone(), placeholder: None }),
            Themed::Theme(reference) => Some(Styled {
                value: context.theme.formats.line(reference.index)?.clone(),
                placeholder: reference.color.as_ref().map(|color| context.resolve(color)),
            }),
        }
    }
}

/// The font of a part of a table.
#[derive(Clone, Debug, PartialEq)]
pub enum TableFont {
    Own(Box<FontCollection>),
    Theme { font: FontIndex, color: Option<DrawingColor> },
}

/// `a:tcTxStyle`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartText {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub font: Option<TableFont>,
    pub color: Option<DrawingColor>,
    pub extensions: Option<Arc<Element>>,
}

impl PartText {
    fn read(element: &Element) -> Self {
        // The attribute has a third value, which is the one of the text itself.
        let switch = |name| match element.attr(name)? {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        let font = element.elements().find_map(|child| match &*child.local {
            "font" => Some(TableFont::Own(Box::new(FontCollection::read(child)))),
            "fontRef" => Some(TableFont::Theme {
                font: child.named("idx").unwrap_or(FontIndex::None),
                color: DrawingColor::find(child),
            }),
            _ => None,
        });
        Self {
            bold: switch("b"),
            italic: switch("i"),
            font,
            color: DrawingColor::find(element),
            extensions: element.extensions(),
        }
    }

    fn write(&self) -> Element {
        let mut element = a("tcTxStyle");
        let switch = |value: Option<bool>| value.map(|value| if value { "on" } else { "off" });
        element.put("b", switch(self.bold));
        element.put("i", switch(self.italic));
        element.push_some(self.font.as_ref().map(|font| match font {
            TableFont::Own(fonts) => fonts.write("font"),
            TableFont::Theme { font, color } => {
                let mut reference = a("fontRef").with_attr("idx", font.name());
                reference.push_some(color.as_ref().map(DrawingColor::write));
                reference
            }
        }));
        element.push_some(self.color.as_ref().map(DrawingColor::write));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// What the text of a cell inherits.
    pub fn characters(&self) -> CharacterProperties {
        let fonts = match &self.font {
            Some(TableFont::Theme { font: FontIndex::Minor, .. }) => ["+mn-lt", "+mn-ea", "+mn-cs"],
            Some(TableFont::Theme { font: FontIndex::Major, .. }) => ["+mj-lt", "+mj-ea", "+mj-cs"],
            Some(TableFont::Own(fonts)) => [&*fonts.latin, &*fonts.east_asian, &*fonts.complex_script],
            _ => ["", "", ""],
        };
        let [latin, east_asian, complex_script] = fonts.map(|name| (!name.is_empty()).then(|| TextFont::new(name)));
        let theme_color = match &self.font {
            Some(TableFont::Theme { color, .. }) => color.as_ref(),
            _ => None,
        };
        CharacterProperties {
            bold: self.bold,
            italic: self.italic,
            fill: self.color.as_ref().or(theme_color).cloned().map(Fill::Solid),
            latin,
            east_asian,
            complex: complex_script,
            ..CharacterProperties::default()
        }
    }
}

/// `a:tcBdr`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartBorders {
    pub left: Option<Themed<Line>>,
    pub right: Option<Themed<Line>>,
    pub top: Option<Themed<Line>>,
    pub bottom: Option<Themed<Line>>,
    /// Between the rows and between the columns of the part.
    pub inside_horizontal: Option<Themed<Line>>,
    pub inside_vertical: Option<Themed<Line>>,
    pub falling: Option<Themed<Line>>,
    pub rising: Option<Themed<Line>>,
    pub extensions: Option<Arc<Element>>,
}

impl PartBorders {
    fn read(element: &Element) -> Self {
        let line = |name| element.child_local(name).and_then(Themed::<Line>::read);
        Self {
            left: line("left"),
            right: line("right"),
            top: line("top"),
            bottom: line("bottom"),
            inside_horizontal: line("insideH"),
            inside_vertical: line("insideV"),
            falling: line("tl2br"),
            rising: line("tr2bl"),
            extensions: element.extensions(),
        }
    }

    fn write(&self) -> Element {
        let mut element = a("tcBdr");
        for (name, line) in [
            ("left", &self.left),
            ("right", &self.right),
            ("top", &self.top),
            ("bottom", &self.bottom),
            ("insideH", &self.inside_horizontal),
            ("insideV", &self.inside_vertical),
            ("tl2br", &self.falling),
            ("tr2bl", &self.rising),
        ] {
            element.push_some(line.as_ref().map(|line| line.write(name)));
        }
        element.push_some(self.extensions.as_deref().cloned());
        element
    }
}

named_enum! {
    /// The parts of a table a style describes, in the order of the schema.
    pub enum TablePart {
        Whole = "wholeTbl", OddRows = "band1H", EvenRows = "band2H", OddColumns = "band1V", EvenColumns = "band2V",
        LastColumn = "lastCol", FirstColumn = "firstCol", LastRow = "lastRow", BottomRight = "seCell",
        BottomLeft = "swCell", FirstRow = "firstRow", TopRight = "neCell", TopLeft = "nwCell",
    }
}

impl TablePart {
    pub const COUNT: usize = 13;

    /// The parts from the one that counts least to the one that counts most.
    pub const ORDER: [Self; Self::COUNT] = [
        TablePart::Whole,
        TablePart::OddColumns,
        TablePart::EvenColumns,
        TablePart::OddRows,
        TablePart::EvenRows,
        TablePart::LastColumn,
        TablePart::FirstColumn,
        TablePart::LastRow,
        TablePart::FirstRow,
        TablePart::BottomRight,
        TablePart::BottomLeft,
        TablePart::TopRight,
        TablePart::TopLeft,
    ];

    /// The cells of a part that a cell is in, as rows and columns from the first to behind the
    /// last. `None` when the part does not have the cell.
    pub fn region(
        self,
        properties: &TableProperties,
        (rows, columns): (usize, usize),
        (row, column): (usize, usize),
    ) -> Option<[(usize, usize); 2]> {
        let (last_row, last_column) = (rows - 1, columns - 1);
        let is = |condition: bool, rows, columns| condition.then_some([rows, columns]);
        let band = |index: usize, first: bool, last: bool, count: usize, is_odd: bool| {
            let start = usize::from(first);
            let end = count - usize::from(last && count > 1);
            (index >= start && index < end && (index - start).is_multiple_of(2) == is_odd).then_some((index, index + 1))
        };
        let rows_of = |is_odd| {
            let band = band(row, properties.first_row, properties.last_row, rows, is_odd)?;
            properties.banded_rows.then_some([band, (0, columns)])
        };
        let columns_of = |is_odd| {
            let band = band(column, properties.first_column, properties.last_column, columns, is_odd)?;
            properties.banded_columns.then_some([(0, rows), band])
        };
        let first_row = properties.first_row && row == 0;
        let end_row = properties.last_row && row == last_row && rows > 1;
        let first_column = properties.first_column && column == 0;
        let end_column = properties.last_column && column == last_column && columns > 1;
        let (one_row, one_column) = ((row, row + 1), (column, column + 1));
        match self {
            TablePart::Whole => Some([(0, rows), (0, columns)]),
            TablePart::OddRows => rows_of(true),
            TablePart::EvenRows => rows_of(false),
            TablePart::OddColumns => columns_of(true),
            TablePart::EvenColumns => columns_of(false),
            TablePart::FirstColumn => is(first_column, (0, rows), one_column),
            TablePart::LastColumn => is(end_column, (0, rows), one_column),
            TablePart::FirstRow => is(first_row, one_row, (0, columns)),
            TablePart::LastRow => is(end_row, one_row, (0, columns)),
            TablePart::TopLeft => is(first_row && first_column, one_row, one_column),
            TablePart::TopRight => is(first_row && end_column, one_row, one_column),
            TablePart::BottomLeft => is(end_row && first_column, one_row, one_column),
            TablePart::BottomRight => is(end_row && end_column, one_row, one_column),
        }
    }
}

/// How a part of a table looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartStyle {
    pub text: Option<PartText>,
    pub borders: Option<PartBorders>,
    pub fill: Option<Themed<Fill>>,
    /// `a:cell3D`.
    pub three_d: Option<Arc<Element>>,
}

impl PartStyle {
    fn read(element: &Element) -> Self {
        let cell = element.child_local("tcStyle");
        Self {
            text: element.child_local("tcTxStyle").map(PartText::read),
            borders: cell.and_then(|cell| cell.child_local("tcBdr")).map(PartBorders::read),
            fill: cell.and_then(Themed::<Fill>::read),
            three_d: cell.and_then(|cell| cell.child_local("cell3D")).cloned().map(Arc::new),
        }
    }

    fn write(&self, local: &str) -> Element {
        let mut cell = a("tcStyle");
        cell.push_some(self.borders.as_ref().map(PartBorders::write));
        cell.push_some(self.fill.as_ref().map(Themed::<Fill>::write));
        cell.push_some(self.three_d.as_deref().cloned());
        let mut element = a(local);
        element.push_some(self.text.as_ref().map(PartText::write));
        element.push(cell);
        element
    }
}

/// `a:tblStyle`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableStyle {
    /// The identifier, a GUID in braces.
    pub id: SmallStr,
    pub name: String,
    /// What is behind the cells of the table.
    pub background: Option<Themed<Fill>>,
    pub effects: Option<Themed<Arc<Effects>>>,
    pub parts: [Option<Box<PartStyle>>; TablePart::COUNT],
    pub extensions: Option<Arc<Element>>,
}

impl TableStyle {
    pub fn read(element: &Element) -> Self {
        let background = element.child_local("tblBg");
        let mut style = Self {
            id: SmallStr::new(element.attr("styleId").unwrap_or_default()),
            name: element.attr("styleName").unwrap_or_default().to_owned(),
            background: background.and_then(Themed::<Fill>::read),
            effects: background.and_then(|background| {
                background.elements().find_map(|child| match &*child.local {
                    "effect" => Effects::find(child).map(|effects| Themed::Own(Arc::new(effects))),
                    "effectRef" => Some(Themed::Theme(StyleReference::read(child))),
                    _ => None,
                })
            }),
            parts: Default::default(),
            extensions: element.extensions(),
        };
        for child in element.elements() {
            if let Some(part) = TablePart::from_name(&child.local) {
                style.parts[part as usize] = Some(Box::new(PartStyle::read(child)));
            }
        }
        style
    }

    /// Writes the style as an element of a name: `tblStyle` in the list of the document.
    pub fn write(&self, local: &str) -> Element {
        let mut element = a(local).with_attr("styleId", self.id.clone()).with_attr("styleName", self.name.as_str());
        if self.background.is_some() || self.effects.is_some() {
            let mut background = a("tblBg");
            background.push_some(self.background.as_ref().map(Themed::<Fill>::write));
            background.push_some(self.effects.as_ref().map(|effects| match effects {
                Themed::Own(effects) => a("effect").with_child(effects.write()),
                Themed::Theme(reference) => reference.write(Ns::A, "effectRef"),
            }));
            element.push(background);
        }
        for (part, name) in TablePart::NAMES {
            element.push_some(self.part(*part).map(|style| style.write(name)));
        }
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    pub fn part(&self, part: TablePart) -> Option<&PartStyle> {
        self.parts[part as usize].as_deref()
    }

    pub fn part_mut(&mut self, part: TablePart) -> &mut PartStyle {
        self.parts[part as usize].get_or_insert_default()
    }
}

/// The table styles of a document (`a:tblStyleLst`).
#[derive(Clone, Debug, PartialEq)]
pub struct TableStyleList {
    /// The style of new tables.
    pub default: SmallStr,
    pub styles: Vec<Arc<TableStyle>>,
}

impl Default for TableStyleList {
    fn default() -> Self {
        Self { default: SmallStr::new(super::BuiltInStyle::DEFAULT), styles: Vec::new() }
    }
}

impl TableStyleList {
    pub fn read(element: &Element) -> Self {
        Self {
            default: SmallStr::new(element.attr("def").unwrap_or(super::BuiltInStyle::DEFAULT)),
            styles: element
                .elements()
                .filter(|style| style.local == "tblStyle")
                .map(|style| Arc::new(TableStyle::read(style)))
                .collect(),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("tblStyleLst").with_attr("def", self.default.clone());
        for style in &self.styles {
            element.push(style.write("tblStyle"));
        }
        element
    }

    /// A style of the document, or a built-in one that the document does not have yet.
    pub fn find(&self, id: &str) -> Option<Arc<TableStyle>> {
        let own = self.styles.iter().find(|style| style.id.eq_ignore_ascii_case(id)).cloned();
        own.or_else(|| super::BuiltInStyle::find(id).map(|style| Arc::new(style.build())))
    }

    /// Adds the definition of a built-in style, which every document has to have for the styles it
    /// uses. Returns whether the list was changed.
    pub fn ensure(&mut self, id: &str) -> bool {
        if self.styles.iter().any(|style| style.id.eq_ignore_ascii_case(id)) {
            return false;
        }
        let Some(style) = super::BuiltInStyle::find(id) else { return false };
        self.styles.push(Arc::new(style.build()));
        true
    }

    /// The style of a table. One that says nothing has the lines of a grid.
    pub fn of(&self, properties: &TableProperties) -> Option<Arc<TableStyle>> {
        let id = properties.style.as_deref().unwrap_or(super::BuiltInStyle::TABLE_GRID);
        properties.own_style.clone().or_else(|| self.find(id))
    }
}
