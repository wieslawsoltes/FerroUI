use super::common::*;
use super::paragraph::{AnchorAlign, HorizontalAnchor, LineRule, VerticalAnchor};
use crate::Str;
use std::sync::Arc;

/// The borders of a table or a cell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TableBorders {
    pub top: Option<Border>,
    pub left: Option<Border>,
    pub bottom: Option<Border>,
    pub right: Option<Border>,
    pub inside_h: Option<Border>,
    pub inside_v: Option<Border>,
    /// The diagonals of a cell: from the top left, and from the top right.
    pub down: Option<Border>,
    pub up: Option<Border>,
}

impl TableBorders {
    pub fn all(border: Border) -> Self {
        Self {
            top: Some(border.clone()),
            left: Some(border.clone()),
            bottom: Some(border.clone()),
            right: Some(border.clone()),
            inside_h: Some(border.clone()),
            inside_v: Some(border),
            down: None,
            up: None,
        }
    }

    pub fn apply(&mut self, over: &Self) {
        let take = |mine: &mut Option<Border>, over: &Option<Border>| {
            if over.is_some() {
                mine.clone_from(over);
            }
        };
        take(&mut self.top, &over.top);
        take(&mut self.left, &over.left);
        take(&mut self.bottom, &over.bottom);
        take(&mut self.right, &over.right);
        take(&mut self.inside_h, &over.inside_h);
        take(&mut self.inside_v, &over.inside_v);
        take(&mut self.down, &over.down);
        take(&mut self.up, &over.up);
    }
}

/// The room between the borders of a cell and its text, in twips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellMargins {
    pub top: Option<i32>,
    pub left: Option<i32>,
    pub bottom: Option<i32>,
    pub right: Option<i32>,
}

impl CellMargins {
    pub fn apply(&mut self, over: &Self) {
        self.top = over.top.or(self.top);
        self.left = over.left.or(self.left);
        self.bottom = over.bottom.or(self.bottom);
        self.right = over.right.or(self.right);
    }
}

/// The place of a table with text around it, in twips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TablePosition {
    pub left_space: i32,
    pub right_space: i32,
    pub top_space: i32,
    pub bottom_space: i32,
    pub horizontal_anchor: Option<HorizontalAnchor>,
    pub vertical_anchor: Option<VerticalAnchor>,
    pub x: Option<i32>,
    pub x_align: Option<AnchorAlign>,
    pub y: Option<i32>,
    pub y_align: Option<AnchorAlign>,
}

named! {
    pub enum TableLayout { Fixed = "fixed", Autofit = "autofit", }
}

/// Which parts of a table style apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TableLook {
    pub first_row: bool,
    pub last_row: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub no_row_bands: bool,
    pub no_column_bands: bool,
}

impl Default for TableLook {
    fn default() -> Self {
        Self {
            first_row: true,
            last_row: false,
            first_column: true,
            last_column: false,
            no_row_bands: false,
            no_column_bands: true,
        }
    }
}

properties! {
    pub struct TableProps {
        style: Str,
        position: Arc<TablePosition>,
        /// Whether the table may cover other floating tables.
        overlap: bool,
        right_to_left: bool,
        row_band_size: u16,
        column_band_size: u16,
        width: Measure,
        justification: Justification,
        cell_spacing: Measure,
        indent: Measure,
        borders: Arc<TableBorders>,
        shading: Shading,
        layout: TableLayout,
        cell_margins: CellMargins,
        look: TableLook,
        caption: Str,
        description: Str,
        change: Arc<PropertyChange<TableProps>>,
    }
}

impl TableProps {
    /// Lays properties over these, and borders and margins side by side.
    pub fn apply_over(&mut self, over: &Self) {
        let (borders, margins) = (self.borders.take(), self.cell_margins);
        self.apply(over);
        self.borders = merge_borders(borders, over.borders.as_ref());
        self.cell_margins = merge_margins(margins, over.cell_margins);
    }
}

fn merge_borders(
    below: Option<Arc<TableBorders>>,
    over: Option<&Arc<TableBorders>>,
) -> Option<Arc<TableBorders>> {
    match (below, over) {
        (Some(mut below), Some(over)) => {
            Arc::make_mut(&mut below).apply(over);
            Some(below)
        }
        (below, over) => over.cloned().or(below),
    }
}

fn merge_margins(below: Option<CellMargins>, over: Option<CellMargins>) -> Option<CellMargins> {
    match (below, over) {
        (Some(mut below), Some(over)) => {
            below.apply(&over);
            Some(below)
        }
        (below, over) => over.or(below),
    }
}

properties! {
    pub struct RowProps {
        conditional_style: Str,
        div_id: Str,
        /// Columns of the grid left out before the first cell.
        grid_before: u16,
        grid_after: u16,
        width_before: Measure,
        width_after: Measure,
        height: i32,
        height_rule: LineRule,
        hidden: bool,
        cant_split: bool,
        /// The row repeats at the top of each page.
        header: bool,
        cell_spacing: Measure,
        justification: Justification,
        inserted: Author,
        deleted: Author,
        change: Arc<PropertyChange<RowProps>>,
        /// Properties of the table that only this row has.
        exceptions: Arc<TableProps>,
    }
}

named! {
    pub enum CellMerge { Restart = "restart", Continue = "continue", }
}

properties! {
    pub struct CellProps {
        conditional_style: Str,
        width: Measure,
        grid_span: u16,
        horizontal_merge: CellMerge,
        vertical_merge: CellMerge,
        borders: Arc<TableBorders>,
        shading: Shading,
        no_wrap: bool,
        margins: CellMargins,
        text_direction: TextDirection,
        fit_text: bool,
        vertical_align: VerticalAlign,
        hide_mark: bool,
        inserted: Author,
        deleted: Author,
        change: Arc<PropertyChange<CellProps>>,
    }
}

impl CellProps {
    /// Lays properties over these, and borders and margins side by side.
    pub fn apply_over(&mut self, over: &Self) {
        let (borders, margins) = (self.borders.take(), self.margins);
        self.apply(over);
        self.borders = merge_borders(borders, over.borders.as_ref());
        self.margins = merge_margins(margins, over.margins);
    }

    /// The cell is the lower part of the one above it.
    pub fn continues_merge(&self) -> bool {
        self.vertical_merge == Some(CellMerge::Continue)
    }

    pub fn span(&self) -> usize {
        usize::from(self.grid_span.unwrap_or(1).max(1))
    }
}

named! {
    /// A part of a table with formatting of its own in a table style.
    pub enum TablePart {
        WholeTable = "wholeTable",
        FirstRow = "firstRow",
        LastRow = "lastRow",
        FirstColumn = "firstCol",
        LastColumn = "lastCol",
        Band1Vertical = "band1Vert",
        Band2Vertical = "band2Vert",
        Band1Horizontal = "band1Horz",
        Band2Horizontal = "band2Horz",
        NorthEastCell = "neCell",
        NorthWestCell = "nwCell",
        SouthEastCell = "seCell",
        SouthWestCell = "swCell",
    }
}
