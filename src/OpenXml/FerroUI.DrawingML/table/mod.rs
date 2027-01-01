//! Tables (ECMA-376 Part 1, 21.1.3): the grid with its cells, the styles of tables, their layout
//! and the changes to them.

mod edit;
mod layout;
mod style;
mod styles;
#[cfg(test)]
mod tests;

pub use edit::{BorderSides, CellRange};
pub use layout::{LaidBorder, LaidCell, TableInput, TableLayout};
pub use style::{PartBorders, PartStyle, PartText, TableFont, TablePart, TableStyle, TableStyleList, Themed};
pub use styles::{BuiltInStyle, StyleFamily};

use crate::effect::Effects;
use crate::fill::Fill;
use crate::line::Line;
use crate::text::{BodyProperties, TextAnchor, TextBody, TextOverflow, VerticalText};
use crate::xml::{a, ElementExt};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

/// Which style a table has, and for which of its parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableProperties {
    pub fill: Option<Fill>,
    pub effects: Option<Arc<Effects>>,
    /// The identifier of a style of the document.
    pub style: Option<SmallStr>,
    /// A style that is saved with the table itself.
    pub own_style: Option<Arc<TableStyle>>,
    pub right_to_left: bool,
    pub first_row: bool,
    pub first_column: bool,
    pub last_row: bool,
    pub last_column: bool,
    pub banded_rows: bool,
    pub banded_columns: bool,
    pub extensions: Option<Arc<Element>>,
}

impl TableProperties {
    pub fn read(element: &Element) -> Self {
        let flag = |name| element.flag(name).unwrap_or(false);
        Self {
            fill: Fill::find(element),
            effects: Effects::find(element).map(Arc::new),
            style: element.child_local("tableStyleId").map(|id| SmallStr::new(id.text().trim())),
            own_style: element.child_local("tableStyle").map(|style| Arc::new(TableStyle::read(style))),
            right_to_left: flag("rtl"),
            first_row: flag("firstRow"),
            first_column: flag("firstCol"),
            last_row: flag("lastRow"),
            last_column: flag("lastCol"),
            banded_rows: flag("bandRow"),
            banded_columns: flag("bandCol"),
            extensions: element.extensions(),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("tblPr");
        for (name, value) in [
            ("rtl", self.right_to_left),
            ("firstRow", self.first_row),
            ("firstCol", self.first_column),
            ("lastRow", self.last_row),
            ("lastCol", self.last_column),
            ("bandRow", self.banded_rows),
            ("bandCol", self.banded_columns),
        ] {
            element.put_flag(name, value.then_some(true));
        }
        element.push_some(self.fill.as_ref().map(Fill::write));
        element.push_some(self.effects.as_ref().map(|effects| effects.write()));
        match (&self.own_style, &self.style) {
            (Some(style), _) => element.push(style.write("tableStyle")),
            (None, Some(id)) => element.push(a("tableStyleId").with_text(id.as_str())),
            (None, None) => {}
        }
        element.push_some(self.extensions.as_deref().cloned());
        element
    }
}

/// A column: its width in EMU.
#[derive(Clone, Debug, PartialEq)]
pub struct TableColumn {
    pub width: i64,
    pub extensions: Option<Arc<Element>>,
}

/// The lines around and across a cell, as the cell itself gives them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellBorders {
    pub left: Option<Line>,
    pub right: Option<Line>,
    pub top: Option<Line>,
    pub bottom: Option<Line>,
    /// From the top left to the bottom right.
    pub falling: Option<Line>,
    /// From the bottom left to the top right.
    pub rising: Option<Line>,
}

/// `a:tcPr`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellProperties {
    /// The distances from the edges to the text, in EMU.
    pub left: Option<i64>,
    pub right: Option<i64>,
    pub top: Option<i64>,
    pub bottom: Option<i64>,
    pub vertical: Option<VerticalText>,
    pub anchor: Option<TextAnchor>,
    pub is_centered: Option<bool>,
    pub overflow: Option<TextOverflow>,
    pub borders: CellBorders,
    pub fill: Option<Fill>,
    /// `a:cell3D`.
    pub three_d: Option<Arc<Element>>,
    pub headers: Option<Arc<Element>>,
    pub extensions: Option<Arc<Element>>,
}

impl CellProperties {
    pub fn read(element: &Element) -> Self {
        let line = |name| element.child_local(name).map(Line::read);
        let keep = |name| element.child_local(name).cloned().map(Arc::new);
        Self {
            left: element.emu("marL"),
            right: element.emu("marR"),
            top: element.emu("marT"),
            bottom: element.emu("marB"),
            vertical: element.named("vert"),
            anchor: element.named("anchor"),
            is_centered: element.flag("anchorCtr"),
            overflow: element.named("horzOverflow"),
            borders: CellBorders {
                left: line("lnL"),
                right: line("lnR"),
                top: line("lnT"),
                bottom: line("lnB"),
                falling: line("lnTlToBr"),
                rising: line("lnBlToTr"),
            },
            fill: Fill::find(element),
            three_d: keep("cell3D"),
            headers: keep("headers"),
            extensions: element.extensions(),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("tcPr");
        element.put("marL", self.left);
        element.put("marR", self.right);
        element.put("marT", self.top);
        element.put("marB", self.bottom);
        element.put_named("vert", self.vertical);
        element.put_named("anchor", self.anchor);
        element.put_flag("anchorCtr", self.is_centered);
        element.put_named("horzOverflow", self.overflow);
        let borders = &self.borders;
        for (name, line) in [
            ("lnL", &borders.left),
            ("lnR", &borders.right),
            ("lnT", &borders.top),
            ("lnB", &borders.bottom),
            ("lnTlToBr", &borders.falling),
            ("lnBlToTr", &borders.rising),
        ] {
            element.push_some(line.as_ref().map(|line| line.write(name)));
        }
        element.push_some(self.three_d.as_deref().cloned());
        element.push_some(self.fill.as_ref().map(Fill::write));
        element.push_some(self.headers.as_deref().cloned());
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// The properties of the text in the cell: those of its own body do not count in a table.
    pub fn body(&self) -> BodyProperties {
        BodyProperties {
            left: self.left,
            right: self.right,
            top: self.top,
            bottom: self.bottom,
            vertical: self.vertical,
            anchor: self.anchor,
            is_centered: self.is_centered,
            horizontal_overflow: self.overflow,
            ..BodyProperties::default()
        }
    }
}

/// A cell. One that another cell reaches over is still there, with its own text.
#[derive(Clone, Debug, PartialEq)]
pub struct TableCell {
    pub text: Option<Arc<TextBody>>,
    pub properties: Option<Arc<CellProperties>>,
    /// How many rows and columns the cell reaches over.
    pub row_span: u32,
    pub column_span: u32,
    /// Whether the cell is part of the one to its left, or of the one above it.
    pub is_merged_left: bool,
    pub is_merged_up: bool,
    pub id: Option<SmallStr>,
    pub extensions: Option<Arc<Element>>,
}

impl Default for TableCell {
    fn default() -> Self {
        Self::new("")
    }
}

impl TableCell {
    pub fn new(text: &str) -> Self {
        Self {
            text: Some(Arc::new(TextBody::new(text))),
            properties: Some(Arc::default()),
            row_span: 1,
            column_span: 1,
            is_merged_left: false,
            is_merged_up: false,
            id: None,
            extensions: None,
        }
    }

    pub fn read(element: &Element) -> Self {
        let span = |name| element.int(name).and_then(|span| u32::try_from(span).ok()).unwrap_or(1).max(1);
        Self {
            text: element.child_local("txBody").map(|text| Arc::new(TextBody::read(text))),
            properties: element.child_local("tcPr").map(|properties| Arc::new(CellProperties::read(properties))),
            row_span: span("rowSpan"),
            column_span: span("gridSpan"),
            is_merged_left: element.flag("hMerge").unwrap_or(false),
            is_merged_up: element.flag("vMerge").unwrap_or(false),
            id: element.attr("id").map(SmallStr::new),
            extensions: element.extensions(),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("tc");
        element.put("rowSpan", Some(self.row_span).filter(|span| *span > 1));
        element.put("gridSpan", Some(self.column_span).filter(|span| *span > 1));
        element.put_flag("hMerge", self.is_merged_left.then_some(true));
        element.put_flag("vMerge", self.is_merged_up.then_some(true));
        element.put("id", self.id.as_ref());
        element.push_some(self.text.as_ref().map(|text| text.write(Ns::A, "txBody")));
        element.push_some(self.properties.as_ref().map(|properties| properties.write()));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// Whether the cell belongs to another one, which is shown in its place.
    pub fn is_merged(&self) -> bool {
        self.is_merged_left || self.is_merged_up
    }

    pub fn properties_mut(&mut self) -> &mut CellProperties {
        Arc::make_mut(self.properties.get_or_insert_default())
    }

    pub fn text_mut(&mut self) -> &mut TextBody {
        Arc::make_mut(self.text.get_or_insert_with(|| Arc::new(TextBody::new(""))))
    }
}

/// A row: its height in EMU, which its text can make larger, and a cell for every column.
#[derive(Clone, Debug, PartialEq)]
pub struct TableRow {
    pub height: i64,
    pub cells: Vec<Arc<TableCell>>,
    pub extensions: Option<Arc<Element>>,
}

/// `a:tbl`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub properties: TableProperties,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<Arc<TableRow>>,
}

impl Table {
    /// The height of a row in a new table, in EMU.
    pub const ROW_HEIGHT: i64 = 370_840;

    /// An empty table as it is inserted: with the style of the document, a heading and bands.
    pub fn new(rows: usize, columns: usize, width: i64, style: &str) -> Self {
        let columns = columns.max(1);
        let row =
            Arc::new(TableRow { height: Self::ROW_HEIGHT, cells: vec![Arc::default(); columns], extensions: None });
        Self {
            properties: TableProperties {
                style: Some(SmallStr::new(style)),
                first_row: true,
                banded_rows: true,
                ..TableProperties::default()
            },
            columns: vec![TableColumn { width: width / columns as i64, extensions: None }; columns],
            rows: vec![row; rows.max(1)],
        }
    }

    pub fn read(element: &Element) -> Self {
        let children = |parent: &'_ Element, name: &'static str| -> Vec<Element> {
            parent.elements().filter(|child| child.local == name).cloned().collect()
        };
        let columns: Vec<TableColumn> = element
            .child_local("tblGrid")
            .into_iter()
            .flat_map(Element::elements)
            .filter(|column| column.local == "gridCol")
            .map(|column| TableColumn { width: column.emu("w").unwrap_or(0).max(0), extensions: column.extensions() })
            .collect();
        let rows = children(element, "tr")
            .iter()
            .map(|row| {
                let mut cells: Vec<Arc<TableCell>> = row
                    .elements()
                    .filter(|cell| cell.local == "tc")
                    .map(|cell| Arc::new(TableCell::read(cell)))
                    .collect();
                // A file can have too few or too many cells in a row.
                cells.resize_with(columns.len(), Arc::default);
                let height = row.emu("h").unwrap_or(0).max(0);
                Arc::new(TableRow { height, cells, extensions: row.extensions() })
            })
            .collect();
        let properties = element.child_local("tblPr").map(TableProperties::read).unwrap_or_default();
        Self { properties, columns, rows }
    }

    pub fn write(&self) -> Element {
        let mut grid = a("tblGrid");
        for column in &self.columns {
            let mut element = a("gridCol").with_attr("w", column.width.to_string());
            element.push_some(column.extensions.as_deref().cloned());
            grid.push(element);
        }
        let mut element = a("tbl").with_child(self.properties.write()).with_child(grid);
        for row in &self.rows {
            let mut line = a("tr").with_attr("h", row.height.to_string());
            for cell in &row.cells {
                line.push(cell.write());
            }
            line.push_some(row.extensions.as_deref().cloned());
            element.push(line);
        }
        element
    }

    pub fn cell(&self, row: usize, column: usize) -> Option<&Arc<TableCell>> {
        self.rows.get(row)?.cells.get(column)
    }

    /// The width of all columns, in EMU.
    pub fn width(&self) -> i64 {
        self.columns.iter().map(|column| column.width).sum()
    }

    /// The height of all rows as it was saved, in EMU.
    pub fn height(&self) -> i64 {
        self.rows.iter().map(|row| row.height).sum()
    }

    /// The text of the cells, with tabs between columns and a line for each row.
    pub fn text(&self) -> String {
        let row = |row: &Arc<TableRow>| {
            let cells = row.cells.iter().map(|cell| cell.text.as_ref().map(|text| text.text()).unwrap_or_default());
            cells.collect::<Vec<_>>().join("\t")
        };
        self.rows.iter().map(row).collect::<Vec<_>>().join("\n")
    }
}
