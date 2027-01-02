//! What is selected.

use super::EquationSelection;
use ferroui_drawingml::table::CellRange;
use ferroui_drawingml::text::{TextPosition, TextRange};
use ferroui_openxml_charts::Part;

/// A selection in a text, or a caret when both ends are the same.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextSelection {
    /// Where the selection began.
    pub anchor: TextPosition,
    /// Where the caret is.
    pub focus: TextPosition,
    /// Whether the caret is at the end of a line that wraps, and not at the start of the next one.
    pub trailing: bool,
    /// Where the caret was from left to right before it went up or down through lines.
    pub column: Option<f64>,
}

impl TextSelection {
    pub fn caret(position: TextPosition) -> Self {
        Self { anchor: position, focus: position, ..Self::default() }
    }

    pub fn range(range: TextRange) -> Self {
        Self { anchor: range.start, focus: range.end, ..Self::default() }
    }

    pub fn is_caret(&self) -> bool {
        self.anchor == self.focus
    }

    /// The selected text from its start to its end.
    pub fn to_range(self) -> TextRange {
        TextRange::new(self.anchor, self.focus)
    }
}

/// A text on a sheet: that of a shape, or of a cell of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextPlace {
    pub shape: u32,
    /// The row and the column.
    pub cell: Option<(usize, usize)>,
}

/// The selection on a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    /// The identifiers of the shapes, in the order in which they were selected.
    pub shapes: Vec<u32>,
    /// The cells of the table, when it is the only shape.
    pub cells: Option<CellRange>,
    /// The text of the only shape or cell, while it is edited.
    pub text: Option<TextSelection>,
    /// Where the caret is in an equation. It counts while the caret of the text is in front of that;
    /// [`Selection::equation`](Self::equation) says so.
    pub equation: Option<EquationSelection>,
    /// The part of the chart, when that is the only shape.
    pub chart: Option<Part>,
}

impl Selection {
    pub fn shape(id: u32) -> Self {
        Self { shapes: vec![id], ..Self::default() }
    }

    pub fn shapes(shapes: Vec<u32>) -> Self {
        Self { shapes, ..Self::default() }
    }

    pub fn text(place: TextPlace, text: TextSelection) -> Self {
        let cells = place.cell.map(|(row, column)| CellRange::cell(row, column));
        Self { shapes: vec![place.shape], cells, text: Some(text), ..Self::default() }
    }

    pub fn cells(table: u32, cells: CellRange) -> Self {
        Self { shapes: vec![table], cells: Some(cells), ..Self::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    /// The only shape that is selected.
    pub fn single(&self) -> Option<u32> {
        match self.shapes[..] {
            [shape] => Some(shape),
            _ => None,
        }
    }

    /// The text that is edited.
    pub fn text_place(&self) -> Option<TextPlace> {
        self.text?;
        let cell = self.cells.map(|cells| (cells.row_range().start, cells.column_range().start));
        Some(TextPlace { shape: self.single()?, cell })
    }
}
