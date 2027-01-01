//! The commands for tables.

use super::{Editor, Selection, TextPlace, TextSelection};
use crate::model::{PlaceholderKind as K, Shape, ShapeContent};
use ferroui_drawingml::line::Line;
use ferroui_drawingml::table::{BorderSides, CellRange, Table, TableProperties};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::units::pixels_to_emu;
use std::sync::Arc;

impl Editor {
    /// The table that is selected, and its cells that are.
    pub fn selected_table(&self) -> Option<(u32, Arc<Table>, Option<CellRange>)> {
        let id = self.state.selection.single()?;
        let sheet = self.sheet();
        let ShapeContent::Table(table) = &sheet.shape(id)?.content else { return None };
        Some((id, Arc::clone(table), self.state.selection.cells))
    }

    /// Puts a table on the sheet, in the middle of it or at a place. Its first cell is edited.
    pub fn insert_table(&mut self, rows: usize, columns: usize, place: Option<EmuRect>, style: &str) -> Option<u32> {
        let (rows, columns) = (rows.clamp(1, 75), columns.clamp(1, 75));
        let width = self.document().sheet_size(self.view()).0;
        let mut id = None;
        self.run("Insert Table", None, |editor| {
            editor.state.document.ensure_table_style(style);
            let free = editor.free_placeholder(&[K::Object, K::Table]).filter(|_| place.is_none());
            let free = free.and_then(|id| Some((id, editor.laid().shape(id)?.transform.bounds)));
            let width = place.or(free.map(|(_, bounds)| bounds)).map_or(width * 2 / 3, |place| place.width);
            let mut table = Table::new(rows, columns, width, style);
            if let Some(place) = place {
                let height = table.height().max(place.height);
                table.resize(width, height);
            }
            let middle = editor.middle((table.width(), table.height()));
            let place = place.map_or((middle.x, middle.y), |place| (place.x, place.y));
            id = match free {
                Some((id, bounds)) => {
                    let table = Shape::table(table, bounds.x, bounds.y);
                    editor.change_sheet(|sheet| sheet.change_shape(id, |shape| shape.become_content(table)));
                    Some(id)
                }
                None => editor.insert_shape("Insert Table", Shape::table(table, place.0, place.1), "Table"),
            };
            if let Some(id) = id {
                editor.edit_shape(TextPlace { shape: id, cell: Some((0, 0)) }, false);
            }
            id.is_some()
        });
        id
    }

    /// Changes the selected table. `change` gets the selected cells, or all of them, and gives back
    /// the cells that are selected after it.
    fn change_table(
        &mut self,
        name: &'static str,
        change: impl FnOnce(&mut Table, CellRange) -> Option<Option<CellRange>>,
    ) -> bool {
        let Some((id, table, cells)) = self.selected_table() else { return false };
        let all = CellRange { row: 0, column: 0, rows: table.rows.len(), columns: table.columns.len() };
        let cells = cells.map_or(all, |cells| table.expand(cells));
        self.run(name, None, |editor| {
            let result = editor.change_sheet(|sheet| {
                sheet.change_shape(id, |shape| match &mut shape.content {
                    ShapeContent::Table(table) => change(Arc::make_mut(table), cells),
                    _ => None,
                })
            });
            let Some(after) = result.flatten().flatten() else { return false };
            let text = editor.state.selection.text;
            match after {
                Some(cells) if cells.is_single() && text.is_some() => {
                    let place = TextPlace { shape: id, cell: Some((cells.row, cells.column)) };
                    let end =
                        editor.text_body(place).map(|body| body.clamp(text.map(|text| text.focus).unwrap_or_default()));
                    editor.state.selection = Selection::text(place, TextSelection::caret(end.unwrap_or_default()));
                }
                Some(cells) => editor.state.selection = Selection::cells(id, cells),
                None => editor.state.selection = Selection::shape(id),
            }
            editor.fit(&[id]);
            true
        })
    }

    /// Adds as many rows as are selected, above or below them.
    pub fn insert_rows(&mut self, below: bool) -> bool {
        self.change_table("Insert Rows", |table, cells| {
            let (at, like) =
                if below { (cells.row + cells.rows, cells.row + cells.rows - 1) } else { (cells.row, cells.row) };
            table.insert_rows(at, cells.rows, like);
            Some(Some(CellRange { row: at, column: 0, rows: cells.rows, columns: table.columns.len() }))
        })
    }

    /// Adds as many columns as are selected, to the left or to the right of them.
    pub fn insert_columns(&mut self, behind: bool) -> bool {
        self.change_table("Insert Columns", |table, cells| {
            let (at, like) = match behind {
                true => (cells.column + cells.columns, cells.column + cells.columns - 1),
                false => (cells.column, cells.column),
            };
            table.insert_columns(at, cells.columns, like);
            Some(Some(CellRange { row: 0, column: at, rows: table.rows.len(), columns: cells.columns }))
        })
    }

    /// Deletes the rows of the selected cells. Without any row left the table goes.
    pub fn delete_rows(&mut self) -> bool {
        let Some((id, table, cells)) = self.selected_table() else { return false };
        if cells.is_none_or(|cells| cells.rows >= table.rows.len()) {
            return self.delete_shapes_named("Delete Rows", &[id]);
        }
        self.change_table("Delete Rows", |table, cells| {
            table.delete_rows(cells.row_range());
            Some(Some(CellRange::cell(cells.row.min(table.rows.len() - 1), cells.column)))
        })
    }

    pub fn delete_columns(&mut self) -> bool {
        let Some((id, table, cells)) = self.selected_table() else { return false };
        if cells.is_none_or(|cells| cells.columns >= table.columns.len()) {
            return self.delete_shapes_named("Delete Columns", &[id]);
        }
        self.change_table("Delete Columns", |table, cells| {
            table.delete_columns(cells.column_range());
            Some(Some(CellRange::cell(cells.row, cells.column.min(table.columns.len() - 1))))
        })
    }

    pub fn merge_cells(&mut self) -> bool {
        self.change_table("Merge Cells", |table, cells| {
            if cells.is_single() {
                return None;
            }
            table.merge(cells);
            Some(Some(CellRange::cell(cells.row, cells.column)))
        })
    }

    /// Divides the selected cells into rows and columns.
    pub fn split_cells(&mut self, rows: usize, columns: usize) -> bool {
        self.change_table("Split Cells", |table, cells| {
            table.split(cells.row, cells.column, rows.clamp(1, 75), columns.clamp(1, 75));
            Some(Some(CellRange::cell(cells.row, cells.column)))
        })
    }

    /// Draws lines around and between the selected cells, or takes them away.
    pub fn set_borders(&mut self, sides: BorderSides, line: Option<&Line>) -> bool {
        self.change_table("Borders", |table, cells| {
            table.set_borders(cells, sides, line);
            Some(Some(cells))
        })
    }

    /// Fills the selected cells.
    pub fn shade_cells(&mut self, fill: &ferroui_drawingml::fill::Fill) -> bool {
        self.change_table("Shading", |table, cells| {
            table.change_cells(cells, |_, _, cell| cell.properties_mut().fill = Some(fill.clone()));
            Some(Some(cells))
        })
    }

    /// Gives the table another style. What its cells have of their own goes with `clears`.
    pub fn set_table_style(&mut self, style: &str, clears: bool) -> bool {
        self.run("Table Styles", None, |editor| {
            editor.state.document.ensure_table_style(style);
            let cells = editor.state.selection.cells;
            editor.change_table("Table Styles", |table, _| {
                table.properties.style = Some(style.into());
                if clears {
                    let all = CellRange { row: 0, column: 0, rows: table.rows.len(), columns: table.columns.len() };
                    table.change_cells(all, |_, _, cell| {
                        if cell.properties.is_some() {
                            let own = cell.properties_mut();
                            (own.fill, own.borders) = (None, Default::default());
                        }
                    });
                }
                Some(cells)
            })
        })
    }

    /// Changes which parts of its style a table shows: the header row, banded rows and so on.
    pub fn change_table_properties(&mut self, change: impl FnOnce(&mut TableProperties)) -> bool {
        let cells = self.state.selection.cells;
        self.change_table("Table Style Options", |table, _| {
            change(&mut table.properties);
            Some(cells)
        })
    }

    /// Moves the line behind a column: the next column gets what this one loses, unless the table
    /// is to become wider.
    pub fn move_column_line(&mut self, column: usize, width: i64, keeps_width: bool) -> bool {
        let cells = self.state.selection.cells;
        self.change_table("Column Width", |table, _| {
            const SMALLEST: i64 = 91_440;
            let old = table.columns.get(column)?.width;
            let mut width = width.max(SMALLEST);
            if let Some(next) = table.columns.get(column + 1).map(|next| next.width).filter(|_| keeps_width) {
                width = width.min(old + next - SMALLEST);
                table.set_column_width(column + 1, next + old - width);
            }
            table.set_column_width(column, width);
            (width != old).then_some(cells)
        })
    }

    pub fn set_row_height(&mut self, row: usize, height: i64) -> bool {
        let cells = self.state.selection.cells;
        self.change_table("Row Height", |table, _| {
            table.rows.get(row)?;
            table.set_row_height(row, height);
            Some(cells)
        })
    }

    /// Gives the selected columns a width.
    pub fn set_column_widths(&mut self, width: i64) -> bool {
        self.change_table("Column Width", |table, cells| {
            cells.column_range().for_each(|column| table.set_column_width(column, width));
            Some(Some(cells))
        })
    }

    /// Gives the selected rows a height.
    pub fn set_row_heights(&mut self, height: i64) -> bool {
        self.change_table("Row Height", |table, cells| {
            cells.row_range().for_each(|row| table.set_row_height(row, height));
            Some(Some(cells))
        })
    }

    pub fn distribute_columns(&mut self) -> bool {
        self.change_table("Distribute Columns", |table, cells| {
            table.distribute_columns(cells.column_range());
            Some(Some(cells))
        })
    }

    pub fn distribute_rows(&mut self) -> bool {
        let heights = self.row_heights();
        self.change_table("Distribute Rows", |table, cells| {
            table.distribute_rows(cells.row_range(), &heights);
            Some(Some(cells))
        })
    }

    /// The heights the rows of the selected table have on the sheet, in EMU.
    fn row_heights(&self) -> Vec<i64> {
        let laid = self.laid();
        let table = self.state.selection.single().and_then(|id| laid.shape(id)?.table.clone());
        let Some(table) = table else { return Vec::new() };
        (0..table.row_count())
            .map(|row| pixels_to_emu(table.range_bounds(CellRange { row, column: 0, rows: 1, columns: 1 }).height))
            .collect()
    }

    pub fn select_cells(&mut self, table: u32, cells: CellRange) {
        let sheet = self.sheet();
        let Some(ShapeContent::Table(content)) = sheet.shape(table).map(|shape| &shape.content) else { return };
        self.select(Selection::cells(table, content.expand(cells)));
    }

    /// Goes to the next cell, or to the one before. With `grows` the table gets another row behind
    /// its last cell.
    pub(super) fn next_cell(&mut self, forward: bool, grows: bool) -> bool {
        let Some((id, table, Some(cells))) = self.selected_table() else { return false };
        let count = table.columns.len();
        let mut at = cells.row * count + cells.column;
        loop {
            let Some(next) = (if forward { at.checked_add(1) } else { at.checked_sub(1) }) else { return false };
            at = next;
            if at >= count * table.rows.len() {
                if !grows {
                    return false;
                }
                let row = table.rows.len();
                return self.run("Insert Rows", None, |editor| {
                    editor.change_table("Insert Rows", |table, _| {
                        table.insert_rows(row, 1, row - 1);
                        Some(Some(CellRange::cell(row, 0)))
                    }) && editor.edit_shape(TextPlace { shape: id, cell: Some((row, 0)) }, false)
                });
            }
            let cell = (at / count, at % count);
            if table.cell(cell.0, cell.1).is_some_and(|cell| !cell.is_merged()) {
                let place = TextPlace { shape: id, cell: Some(cell) };
                // The tab key selects the text of the cell; the arrows only go into it.
                if grows {
                    return self.edit_shape(place, true);
                }
                let Some(body) = self.text_body(place) else { return false };
                let caret = TextSelection::caret(if forward { body.start() } else { body.end() });
                self.select(Selection::text(place, caret));
                return true;
            }
        }
    }

    /// Goes to the cell below or above, as the arrow keys do at the last line of a cell.
    pub(super) fn move_to_cell_beside(&mut self, down: bool) -> bool {
        let Some((id, table, Some(cells))) = self.selected_table() else { return false };
        let region = table.region(cells.row, cells.column);
        let row = if down { Some(region.row + region.rows) } else { region.row.checked_sub(1) };
        let Some(row) = row.filter(|row| *row < table.rows.len()) else { return false };
        let place = TextPlace { shape: id, cell: Some(table.anchor(row, cells.column)) };
        let Some(body) = self.text_body(place) else { return false };
        let position =
            if down { body.start() } else { ferroui_drawingml::text::TextPosition::new(body.paragraphs.len() - 1, 0) };
        self.select(Selection::text(place, TextSelection::caret(position)));
        true
    }
}
