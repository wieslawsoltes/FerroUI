//! Tables: rows, columns and cells.

use super::selection::CellRange;
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{Path, Position};
use std::sync::Arc;

/// Edges nearer than this, in twips, are one.
pub(super) const NEAR: i32 = 12;
/// The narrowest column in twips.
const NARROW: i32 = 60;

/// A line of a table or a paragraph that a command draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
    InsideHorizontal,
    InsideVertical,
    /// From the top left to the bottom right.
    Down,
    Up,
}

impl Side {
    pub const ALL: [Self; 6] = [
        Self::Top,
        Self::Bottom,
        Self::Left,
        Self::Right,
        Self::InsideHorizontal,
        Self::InsideVertical,
    ];
    pub const OUTSIDE: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];
    pub const INSIDE: [Self; 2] = [Self::InsideHorizontal, Self::InsideVertical];
}

/// How what comes behind moves when cells are added or deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shift {
    Horizontal,
    Vertical,
}

/// A row by the places of its cells.
pub(super) struct RowShape {
    row: Row,
    start: i32,
    pub cells: Vec<(Arc<Cell>, i32)>,
}

impl RowShape {
    /// The left edge of a cell.
    pub fn left(&self, cell: usize) -> i32 {
        self.start
            + self.cells[..cell]
                .iter()
                .map(|(_, width)| width)
                .sum::<i32>()
    }

    /// The cell whose left edge is at a place, or the number of the cells for the right edge.
    fn edge_at(&self, x: i32) -> Option<usize> {
        (0..=self.cells.len()).find(|cell| (self.left(*cell) - x).abs() <= NEAR)
    }

    /// The cell that a place is inside of.
    pub fn cell_over(&self, x: i32) -> Option<usize> {
        (0..self.cells.len())
            .find(|cell| self.left(*cell) + NEAR < x && x < self.left(*cell + 1) - NEAR)
    }
}

impl Table {
    /// The places of the edges of the grid.
    pub fn grid_edges(&self) -> Vec<i32> {
        let usual = self.grid.iter().copied().max().unwrap_or(1440).max(1);
        let mut edges = vec![0];
        let mut x = 0;
        for column in 0..self.column_count() {
            x += self.grid.get(column).copied().unwrap_or(usual).max(1);
            edges.push(x);
        }
        edges
    }

    pub(super) fn shapes(&self) -> Vec<RowShape> {
        let edges = self.grid_edges();
        let shape = |(index, row): (usize, &Arc<Row>)| {
            let mut column = self.column_of(index, 0);
            let start = edges[column];
            let cells = row
                .cells
                .iter()
                .map(|cell| {
                    let end = column + cell.props.span();
                    let width = edges[end] - edges[column];
                    column = end;
                    (cell.clone(), width)
                })
                .collect();
            RowShape {
                row: Row {
                    cells: Vec::new(),
                    ..(**row).clone()
                },
                start,
                cells,
            }
        };
        self.rows.iter().enumerate().map(shape).collect()
    }

    /// Makes the rows and the grid of places of cells.
    /// Makes all columns wider or narrower by a factor.
    pub(super) fn scale_columns(&mut self, by: f64) {
        let scaled = |x: i32| (f64::from(x) * by).round() as i32;
        let mut shapes = self.shapes();
        for shape in &mut shapes {
            let mut left = shape.start;
            shape.start = scaled(left);
            let mut edge = shape.start;
            for (_, width) in &mut shape.cells {
                left += *width;
                let right = scaled(left).max(edge + NARROW);
                *width = right - edge;
                edge = right;
            }
        }
        self.set_shapes(shapes);
        let props = Arc::make_mut(&mut self.props);
        if matches!(props.width, Some(Measure::Percent(_))) {
            props.width = Some(Measure::Twips(self.grid.iter().sum()));
        }
        if props.layout.is_none() {
            props.layout = Some(TableLayout::Fixed);
        }
    }

    pub(super) fn set_shapes(&mut self, mut shapes: Vec<RowShape>) {
        shapes.retain(|shape| !shape.cells.is_empty());
        let least = shapes.iter().map(|shape| shape.start).min().unwrap_or(0);
        for shape in &mut shapes {
            shape.start -= least;
        }
        let mut edges: Vec<i32> = vec![0];
        edges.extend(
            shapes
                .iter()
                .flat_map(|shape| (0..=shape.cells.len()).map(|cell| shape.left(cell))),
        );
        edges.sort_unstable();
        edges.dedup_by(|next, kept| *next - *kept <= NEAR);
        let column = |x: i32| {
            edges
                .iter()
                .enumerate()
                .min_by_key(|(_, edge)| (**edge - x).abs())
                .map_or(0, |(index, _)| index)
        };
        let last = edges.len() - 1;
        let old_widths: i32 = self.grid.iter().sum();
        self.rows = shapes
            .into_iter()
            .map(|shape| {
                let mut from = column(shape.start);
                let mut row = shape.row.clone();
                let props = Arc::make_mut(&mut row.props);
                props.grid_before = (from > 0).then_some(from as u16);
                props.width_before = (from > 0).then(|| Measure::Twips(edges[from]));
                for (cell, (data, _)) in shape.cells.iter().enumerate() {
                    let to = column(shape.left(cell + 1))
                        .max(from + 1)
                        .min(last.max(from + 1));
                    let width = edges.get(to).copied().unwrap_or(edges[last])
                        - edges.get(from).copied().unwrap_or(edges[last]);
                    let span = to - from;
                    let same = data.props.span() == span
                        && data.props.width == Some(Measure::Twips(width));
                    row.cells.push(if same {
                        data.clone()
                    } else {
                        let mut data = (**data).clone();
                        let props = Arc::make_mut(&mut data.props);
                        props.grid_span = (span > 1).then_some(span as u16);
                        if !matches!(props.width, Some(Measure::Auto)) {
                            props.width = Some(Measure::Twips(width));
                        }
                        Arc::new(data)
                    });
                    from = to;
                }
                let props = Arc::make_mut(&mut row.props);
                let rest = last.saturating_sub(from);
                props.grid_after = (rest > 0).then_some(rest as u16);
                props.width_after = (rest > 0).then(|| Measure::Twips(edges[last] - edges[from]));
                Arc::new(row)
            })
            .collect();
        self.grid = edges.windows(2).map(|pair| pair[1] - pair[0]).collect();
        // A width of the table that was the sum of the columns stays it.
        if let Some(Measure::Twips(width)) = self.props.width {
            let new: i32 = self.grid.iter().sum();
            if (width - old_widths).abs() <= NEAR && new != width {
                Arc::make_mut(&mut self.props).width = Some(Measure::Twips(new));
            }
        }
    }
}

impl Cell {
    /// Whether the cell has nothing but an empty paragraph.
    pub fn is_empty(&self) -> bool {
        match self.blocks.as_slice() {
            [block] => block.paragraph().is_some_and(Paragraph::is_empty),
            _ => false,
        }
    }

    /// A cell of the same look with an empty paragraph, which has the format of the first one.
    pub(super) fn emptied(&self) -> Self {
        let first = self
            .blocks
            .iter()
            .find_map(|block| block.paragraph())
            .map(|paragraph| Paragraph {
                props: paragraph.props.clone(),
                mark: paragraph
                    .runs
                    .first()
                    .map_or(&paragraph.mark, |run| &run.props)
                    .clone(),
                ..Paragraph::default()
            })
            .unwrap_or_default();
        Self {
            props: self.props.clone(),
            blocks: vec![Arc::new(Block::Paragraph(first))],
            wrap: None,
        }
    }

    pub(super) fn set_merge(&mut self, merge: Option<CellMerge>) {
        if self.props.vertical_merge != merge {
            Arc::make_mut(&mut self.props).vertical_merge = merge;
        }
    }
}

impl Editor {
    /// The selected cells, or the one the caret is in.
    pub fn selected_cells(&self) -> Option<CellRange> {
        if let Some(cells) = self.selection.cell_range(&self.document) {
            return Some(cells);
        }
        let (one, two) = (&self.selection.anchor, &self.selection.focus);
        // The innermost cell that both ends are in.
        let depth = (0..two.path.steps.len()).rev().find(|depth| {
            one.path.block == two.path.block
                && one.path.steps.get(..*depth) == two.path.steps.get(..*depth)
                && one.path.steps.get(*depth).is_some_and(|step| {
                    let other = two.path.steps[*depth];
                    (step.row, step.cell) == (other.row, other.cell)
                })
        })?;
        let step = two.path.steps[depth];
        let cell = (step.row as usize, step.cell as usize);
        Selection::of_cells(
            &self.document,
            two.story,
            &two.path.at_depth(depth),
            cell,
            cell,
        )?
        .cell_range(&self.document)
    }

    fn table_at(&self, cells: &CellRange) -> Option<&Table> {
        self.document.story(cells.story)?.table(&cells.table)
    }

    /// Runs a command for the selected cells when they can be changed.
    fn with_cells(&mut self, action: Action, change: impl FnOnce(&mut Self, &CellRange)) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        if !self.can_edit_table(cells.story, &cells.table) {
            return false;
        }
        self.change(action, |editor| change(editor, &cells));
        true
    }

    pub(super) fn can_edit_table(&self, story: StoryId, table: &Path) -> bool {
        Selection::of_table(&self.document, story, table)
            .is_some_and(|all| self.can_edit(&all.range()))
    }

    pub(super) fn caret_in_cell(&mut self, story: StoryId, table: &Path, row: usize, cell: usize) {
        let Some(content) = self.document.story(story) else {
            return;
        };
        let path = content.nearest(&table.inside(row, cell, 0));
        self.selection = Selection::at(Position::new(story, path, 0));
    }

    // ----- New tables -----

    /// The width of the text at a place, in twips.
    pub fn text_width(&self, position: &Position) -> i32 {
        if let Some((table_path, row, cell)) = position.path.table() {
            let table = self
                .document
                .story(position.story)
                .and_then(|story| story.table(&table_path));
            if let Some(table) = table {
                let edges = table.grid_edges();
                let column = table.column_of(row, cell);
                let span = table.rows[row].cells[cell].props.span();
                let margins = table.props.cell_margins.unwrap_or_default();
                let sides = margins.left.unwrap_or(108) + margins.right.unwrap_or(108);
                return (edges[column + span] - edges[column] - sides).max(NARROW);
            }
        }
        let section = self
            .document
            .section_at(if position.story == StoryId::BODY {
                position.path.block as usize
            } else {
                usize::MAX
            });
        let (size, margins) = (section.size(), section.page_margins());
        let width = size.width - margins.left - margins.right - margins.gutter;
        let columns = section.columns.clone().unwrap_or_default();
        if let Some((first, _)) = columns.widths.first() {
            return *first;
        }
        let count = i32::from(columns.count.max(1));
        ((width - columns.space * (count - 1)) / count).max(NARROW)
    }

    /// Puts an empty table at the caret.
    pub fn insert_table(&mut self, rows: usize, columns: usize) -> bool {
        if rows == 0 || columns == 0 || columns > 63 || !self.can_edit_selection() {
            return false;
        }
        self.change(Action::InsertTable, |editor| {
            editor.delete_selected();
            let position = editor.selection.focus.clone();
            let width = editor.text_width(&position);
            // Before Word 2013 the text in the cells was at the margin, and now the border is.
            let is_old = editor.document.settings.compatibility_mode() < 15;
            let sides = if is_old { 216 } else { 0 };
            let each = (width + sides) / columns as i32;
            let mut table = Table::new(rows, &vec![each; columns]);
            let style = editor.need_style("Table Grid");
            table.props = Arc::new(TableProps {
                style,
                width: Some(Measure::Auto),
                look: Some(TableLook::default()),
                ..TableProps::default()
            });
            if editor.tracks_changes() {
                let author = editor.now();
                for row in &mut table.rows {
                    let row = Arc::make_mut(row);
                    Arc::make_mut(&mut row.props).inserted = Some(author.clone());
                }
            }
            let path = editor.put_block(&position, Block::Table(table));
            editor.caret_in_cell(position.story, &path, 0, 0);
        });
        true
    }

    /// Puts a block before the paragraph at a place, or between its parts, and returns the way
    /// to it.
    pub(crate) fn put_block(&mut self, position: &Position, block: Block) -> Path {
        let mut path = position.path.clone();
        if position.offset > 0 {
            let mark = self.props_at(position);
            path = self.split_paragraph(position, &mark).path;
        }
        self.replace_blocks(position.story, &path, 0, vec![Arc::new(block)]);
        path
    }

    // ----- Rows -----

    /// Adds as many rows as are selected, above or below them.
    pub fn insert_rows(&mut self, below: bool) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            let count = cells.rows.1 - cells.rows.0 + 1;
            let (at, like) = if below {
                (cells.rows.1 + 1, cells.rows.1)
            } else {
                (cells.rows.0, cells.rows.0)
            };
            editor.add_rows(cells.story, &cells.table, at, like, count);
            let last = at + count - 1;
            let end = editor
                .table_at(cells)
                .and_then(|table| table.rows.get(last)?.cells.len().checked_sub(1));
            let select = Selection::of_cells(
                &editor.document,
                cells.story,
                &cells.table,
                (at, 0),
                (last, end.unwrap_or(0)),
            );
            match select {
                Some(select) => editor.selection = select,
                None => editor.caret_in_cell(cells.story, &cells.table, at, 0),
            }
        })
    }

    /// Adds rows that look like another one.
    pub(crate) fn add_rows(
        &mut self,
        story: StoryId,
        path: &Path,
        at: usize,
        like: usize,
        count: usize,
    ) {
        let inserted = self.tracks_changes().then(|| self.now());
        self.update_table(story, path, |table| {
            let model = table.rows[like].clone();
            let mut row = Row {
                props: model.props.clone(),
                wrap: model.wrap.clone(),
                ..Row::default()
            };
            let props = Arc::make_mut(&mut row.props);
            props.header = None;
            props.change = None;
            props.deleted = None;
            props.inserted = inserted;
            for (index, cell) in model.cells.iter().enumerate() {
                let mut new = cell.emptied();
                // A cell that goes on below the new row goes through it.
                let column = table.column_of(like, index);
                let through = table.rows.get(at).is_some_and(|row| {
                    let mut start = table.column_of(at, 0);
                    row.cells.iter().any(|cell| {
                        let found = start == column && cell.props.continues_merge();
                        start += cell.props.span();
                        found
                    })
                });
                new.set_merge(through.then_some(CellMerge::Continue));
                row.cells.push(Arc::new(new));
            }
            let rows = (0..count).map(|_| Arc::new(row.clone()));
            table.rows.splice(at..at, rows);
        });
    }

    /// Deletes the rows of the selected cells.
    pub fn delete_rows(&mut self) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            let Some(table) = editor.table_at(cells) else {
                return;
            };
            if editor.tracks_changes() {
                let range = cells.whole_rows(table);
                for range in range.ranges(&editor.document) {
                    editor.erase(&range);
                }
                let author = editor.now();
                editor.update_table(cells.story, &cells.table, |table| {
                    let mut gone = Vec::new();
                    let rows = cells.rows.0..=cells.rows.1;
                    for (index, row) in rows.clone().zip(&mut table.rows[rows]) {
                        let row = Arc::make_mut(row);
                        let own = row
                            .props
                            .inserted
                            .as_ref()
                            .is_some_and(|inserted| inserted.name == author.name);
                        if own {
                            gone.push(index);
                        } else {
                            Arc::make_mut(&mut row.props).deleted = Some(author.clone());
                        }
                    }
                    for index in gone.into_iter().rev() {
                        table.remove_row(index);
                    }
                });
                editor.drop_empty_table(cells);
                return;
            }
            editor.update_table(cells.story, &cells.table, |table| {
                for index in (cells.rows.0..=cells.rows.1).rev() {
                    table.remove_row(index);
                }
            });
            if !editor.drop_empty_table(cells) {
                let rows = editor.table_at(cells).map_or(1, |table| table.rows.len());
                editor.caret_in_cell(cells.story, &cells.table, cells.rows.0.min(rows - 1), 0);
            }
        })
    }

    /// Takes a table without rows away and returns whether it did.
    fn drop_empty_table(&mut self, cells: &CellRange) -> bool {
        if self
            .table_at(cells)
            .is_some_and(|table| !table.rows.is_empty())
        {
            return false;
        }
        self.remove_block(cells.story, &cells.table);
        true
    }

    /// Takes a block away and sets the caret where it was.
    pub(crate) fn remove_block(&mut self, story: StoryId, path: &Path) {
        let Some(blocks) = self
            .document
            .story(story)
            .and_then(|content| content.blocks_beside(path))
        else {
            return;
        };
        let last = path.index() + 1 == blocks.len();
        let with = if last {
            vec![Arc::new(Block::Paragraph(Paragraph::default()))]
        } else {
            Vec::new()
        };
        self.replace_blocks(story, path, 1, with);
        if let Some(content) = self.document.story(story) {
            let path = content.nearest(path);
            self.selection = Selection::at(Position::new(story, path, 0));
        }
    }

    pub fn delete_table(&mut self) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            if editor.tracks_changes() {
                let all = Selection::of_table(&editor.document, cells.story, &cells.table);
                if let Some(all) = all {
                    editor.selection = all;
                    editor.delete_rows();
                }
            } else {
                editor.remove_block(cells.story, &cells.table);
            }
        })
    }

    // ----- Columns and cells -----

    /// Adds as many columns as are selected, to the left or the right of them.
    pub fn insert_columns(&mut self, right: bool) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            let limit =
                editor.text_width(&Position::new(cells.story, cells.table.clone(), 0)) + 216;
            let mut select = None;
            editor.update_table(cells.story, &cells.table, |table| {
                let edges = table.grid_edges();
                let (from, to) = (edges[cells.columns.0], edges[cells.columns.1]);
                let x = if right { to } else { from };
                let old = table.grid.iter().sum::<i32>();
                // The widths of the columns in the row that is selected first.
                let shapes = table.shapes();
                let model = &shapes[cells.rows.0];
                let widths: Vec<i32> = (0..model.cells.len())
                    .filter(|cell| {
                        model.left(*cell) >= from - NEAR && model.left(cell + 1) <= to + NEAR
                    })
                    .map(|cell| model.cells[cell].1)
                    .collect();
                let widths = if widths.is_empty() {
                    vec![to - from]
                } else {
                    widths
                };
                let added: i32 = widths.iter().sum();
                let mut shapes = shapes;
                for (index, shape) in shapes.iter_mut().enumerate() {
                    if let Some(at) = shape.edge_at(x) {
                        let like = if right { at.checked_sub(1) } else { Some(at) }
                            .filter(|like| *like < shape.cells.len())
                            .unwrap_or(at.min(shape.cells.len() - 1));
                        let new = shape.cells[like].0.emptied();
                        let new: Vec<_> = widths
                            .iter()
                            .map(|width| (Arc::new(new.clone()), *width))
                            .collect();
                        shape.cells.splice(at..at, new);
                        if index == cells.rows.0 {
                            select = Some(at);
                        }
                    } else if let Some(over) = shape.cell_over(x) {
                        shape.cells[over].1 += added;
                    } else if x < shape.start {
                        shape.start += added;
                    }
                }
                // The table stays in the text where it was in it.
                let new = old + added;
                if old <= limit + NEAR && new > limit {
                    let scale = |x: i32| (i64::from(x) * i64::from(limit) / i64::from(new)) as i32;
                    for shape in &mut shapes {
                        let mut left = shape.start;
                        shape.start = scale(left);
                        for (_, width) in &mut shape.cells {
                            let right = left + *width;
                            *width = scale(right) - scale(left);
                            left = right;
                        }
                    }
                }
                table.set_shapes(shapes);
            });
            if let Some(cell) = select {
                editor.caret_in_cell(cells.story, &cells.table, cells.rows.0, cell);
            }
        })
    }

    /// Deletes the columns of the selected cells.
    pub fn delete_columns(&mut self) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let edges = table.grid_edges();
                let (from, to) = (edges[cells.columns.0], edges[cells.columns.1]);
                let moved = |x: i32| {
                    if x <= from {
                        x
                    } else {
                        from + (x - to).max(0)
                    }
                };
                let mut shapes = table.shapes();
                for shape in &mut shapes {
                    let mut left = shape.start;
                    shape.start = moved(left);
                    shape.cells.retain_mut(|(_, width)| {
                        let right = left + *width;
                        *width = moved(right) - moved(left);
                        left = right;
                        *width > NEAR
                    });
                }
                table.set_shapes(shapes);
            });
            if !editor.drop_empty_table(cells) {
                let (row, column) = (cells.rows.0, cells.columns.0);
                let cell = editor.table_at(cells).map_or(0, |table| {
                    let row = row.min(table.rows.len() - 1);
                    (0..table.rows[row].cells.len())
                        .rev()
                        .find(|cell| table.column_of(row, *cell) <= column)
                        .unwrap_or(0)
                });
                let rows = editor.table_at(cells).map_or(1, |table| table.rows.len());
                editor.caret_in_cell(cells.story, &cells.table, row.min(rows - 1), cell);
            }
        })
    }

    /// Deletes the selected cells and moves those behind them to the left or up.
    pub fn delete_cells(&mut self, shift: Shift) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let found = cells.cells(table);
                match shift {
                    Shift::Horizontal => {
                        let mut shapes = table.shapes();
                        for (row, cell) in found.into_iter().rev() {
                            shapes[row].cells.remove(cell);
                        }
                        table.set_shapes(shapes);
                    }
                    Shift::Vertical => {
                        let count = cells.rows.1 - cells.rows.0 + 1;
                        for (row, cell) in found {
                            if row != cells.rows.0 {
                                continue;
                            }
                            // The contents move up in cells at the same place of their rows.
                            for to in row..table.rows.len() {
                                let from = table
                                    .rows
                                    .get(to + count)
                                    .and_then(|row| row.cells.get(cell))
                                    .cloned();
                                let Some(slot) =
                                    Arc::make_mut(&mut table.rows[to]).cells.get_mut(cell)
                                else {
                                    continue;
                                };
                                let slot = Arc::make_mut(slot);
                                slot.blocks = match from {
                                    Some(from) => from.blocks.clone(),
                                    None => slot.emptied().blocks,
                                };
                            }
                        }
                    }
                }
            });
            if !editor.drop_empty_table(cells) {
                editor.caret_in_cell(cells.story, &cells.table, cells.rows.0, 0);
            }
        })
    }

    /// Adds as many cells as are selected, and moves the selected ones to the right or down.
    pub fn insert_cells(&mut self, shift: Shift) -> bool {
        if shift == Shift::Vertical {
            return self.insert_cells_above();
        }
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let found = cells.cells(table);
                let mut shapes = table.shapes();
                let rows = cells.rows.0..=cells.rows.1;
                for (row, shape) in rows.clone().zip(&mut shapes[rows]) {
                    let own: Vec<usize> = found
                        .iter()
                        .filter(|(other, _)| *other == row)
                        .map(|(_, cell)| *cell)
                        .collect();
                    let Some(&at) = own.first() else { continue };
                    let new: Vec<_> = own
                        .iter()
                        .map(|cell| {
                            let (data, width) = &shape.cells[*cell];
                            (Arc::new(data.emptied()), *width)
                        })
                        .collect();
                    shape.cells.splice(at..at, new);
                }
                table.set_shapes(shapes);
            });
        })
    }

    fn insert_cells_above(&mut self) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            let count = cells.rows.1 - cells.rows.0 + 1;
            let Some(rows) = editor.table_at(cells).map(|table| table.rows.len()) else {
                return;
            };
            editor.add_rows(cells.story, &cells.table, rows, rows - 1, count);
            editor.update_table(cells.story, &cells.table, |table| {
                for (row, cell) in cells.cells(table) {
                    if row != cells.rows.0 {
                        continue;
                    }
                    for to in (row..table.rows.len()).rev() {
                        let from = to
                            .checked_sub(count)
                            .filter(|from| *from >= row)
                            .and_then(|from| table.rows[from].cells.get(cell).cloned());
                        let Some(slot) = Arc::make_mut(&mut table.rows[to]).cells.get_mut(cell)
                        else {
                            continue;
                        };
                        let slot = Arc::make_mut(slot);
                        slot.blocks = match from {
                            Some(from) => from.blocks.clone(),
                            None => slot.emptied().blocks,
                        };
                    }
                }
            });
        })
    }

    /// Makes one cell of the selected ones.
    pub fn merge_cells(&mut self) -> bool {
        let several = self.selected_cells().is_some_and(|cells| {
            self.table_at(&cells)
                .is_some_and(|table| cells.cells(table).len() > 1)
        });
        several
            && self.with_cells(Action::Table, |editor, cells| {
                editor.merge(cells);
                editor.caret_in_cell_at(cells);
            })
    }

    pub(super) fn caret_in_cell_at(&mut self, cells: &CellRange) {
        let first = self
            .table_at(cells)
            .and_then(|table| cells.cells(table).first().copied());
        if let Some((row, cell)) = first {
            self.caret_in_cell(cells.story, &cells.table, row, cell);
        }
    }

    pub(super) fn merge(&mut self, cells: &CellRange) {
        self.update_table(cells.story, &cells.table, |table| {
            let found = cells.cells(table);
            let mut blocks: Vec<Arc<Block>> = Vec::new();
            for (row, cell) in &found {
                let cell = &table.rows[*row].cells[*cell];
                if !cell.is_empty() && !cell.props.continues_merge() {
                    blocks.extend(cell.blocks.iter().cloned());
                }
            }
            let several_rows = cells.rows.1 > cells.rows.0;
            let mut shapes = table.shapes();
            for row in (cells.rows.0..=cells.rows.1).rev() {
                let own: Vec<usize> = found
                    .iter()
                    .filter(|(other, _)| *other == row)
                    .map(|(_, cell)| *cell)
                    .collect();
                let (Some(&first), Some(&last)) = (own.first(), own.last()) else {
                    continue;
                };
                let width = shapes[row].left(last + 1) - shapes[row].left(first);
                let mut merged = shapes[row].cells[first].0.emptied();
                if row == cells.rows.0 {
                    if !blocks.is_empty() {
                        merged.blocks = std::mem::take(&mut blocks);
                    }
                    merged.set_merge(several_rows.then_some(CellMerge::Restart));
                    // The right border is the one of the last cell.
                    let right = shapes[row].cells[last].0.props.borders.clone();
                    if let (Some(right), Some(own)) =
                        (right, &mut Arc::make_mut(&mut merged.props).borders)
                    {
                        Arc::make_mut(own).right.clone_from(&right.right);
                    }
                } else {
                    merged.set_merge(Some(CellMerge::Continue));
                }
                shapes[row]
                    .cells
                    .splice(first..=last, [(Arc::new(merged), width)]);
            }
            // Rows that only hold parts of merged cells vanish.
            let only_parts = |shape: &RowShape| {
                shape
                    .cells
                    .iter()
                    .all(|(cell, _)| cell.props.continues_merge())
            };
            let mut row = shapes.len();
            while row > 0 {
                row -= 1;
                if only_parts(&shapes[row]) {
                    shapes.remove(row);
                }
            }
            let single = |shapes: &[RowShape], row: usize, x: i32| {
                shapes.get(row + 1).is_none_or(|next| {
                    next.edge_at(x)
                        .and_then(|cell| next.cells.get(cell))
                        .is_none_or(|(cell, _)| !cell.props.continues_merge())
                })
            };
            for row in 0..shapes.len() {
                for cell in 0..shapes[row].cells.len() {
                    let restart =
                        shapes[row].cells[cell].0.props.vertical_merge == Some(CellMerge::Restart);
                    if restart && single(&shapes, row, shapes[row].left(cell)) {
                        Arc::make_mut(&mut shapes[row].cells[cell].0).set_merge(None);
                    }
                }
            }
            table.set_shapes(shapes);
        });
    }

    /// Divides each selected cell into columns and rows, or all of them together when they are
    /// merged first.
    pub fn split_cells(&mut self, columns: usize, rows: usize, merge_first: bool) -> bool {
        if columns == 0 || rows == 0 || (columns, rows) == (1, 1) {
            return false;
        }
        self.with_cells(Action::Table, |editor, cells| {
            let mut cells = cells.clone();
            let several = editor
                .table_at(&cells)
                .is_some_and(|table| cells.cells(table).len() > 1);
            if merge_first && several {
                editor.merge(&cells);
                editor.caret_in_cell_at(&cells);
                if let Some(one) = editor.selected_cells() {
                    cells = one;
                }
            }
            editor.update_table(cells.story, &cells.table, |table| {
                let before = table.rows.len();
                if rows > 1 {
                    table.split_rows(&cells, rows);
                }
                let last = cells.rows.1 + table.rows.len() - before;
                if columns > 1 {
                    let found = cells.cells(table);
                    let mut shapes = table.shapes();
                    let first = found.first().map_or(0, |(row, _)| *row);
                    let edges = table.grid_edges();
                    let (from, to) = (edges[cells.columns.0], edges[cells.columns.1]);
                    for shape in &mut shapes[first..=last] {
                        for cell in (0..shape.cells.len()).rev() {
                            let inside = shape.left(cell) >= from - NEAR
                                && shape.left(cell + 1) <= to + NEAR;
                            if !inside {
                                continue;
                            }
                            let (data, width) = shape.cells[cell].clone();
                            let count = columns as i32;
                            let parts = (0..count).map(|index| {
                                let part = width * (index + 1) / count - width * index / count;
                                let data = if index == 0 {
                                    data.clone()
                                } else {
                                    Arc::new(data.emptied())
                                };
                                (data, part.max(NEAR + 1))
                            });
                            shape.cells.splice(cell..=cell, parts.collect::<Vec<_>>());
                        }
                    }
                    table.set_shapes(shapes);
                }
            });
            editor.caret_in_cell_at(&cells);
        })
    }

    /// Divides the table above the row of the caret.
    pub fn split_table(&mut self) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            let Some(table) = editor.table_at(cells).cloned() else {
                return;
            };
            let at = cells.rows.0;
            let between = Arc::new(Block::Paragraph(Paragraph::default()));
            if at == 0 {
                // An empty paragraph before a table at the start of the text.
                editor.replace_blocks(cells.story, &cells.table, 0, vec![between]);
                let position = Position::new(cells.story, cells.table.clone(), 0);
                editor.selection = Selection::at(position);
                return;
            }
            let (mut above, mut below) = (table.clone(), table);
            above.rows.truncate(at);
            below.rows.drain(..at);
            if let Some(first) = below.rows.first_mut() {
                restart_merges(first);
            }
            let blocks = vec![
                Arc::new(Block::Table(above)),
                between,
                Arc::new(Block::Table(below)),
            ];
            editor.replace_blocks(cells.story, &cells.table, 1, blocks);
            let path = cells.table.with_index(cells.table.index() + 1);
            editor.selection = Selection::at(Position::new(cells.story, path, 0));
        })
    }

    // ----- Sizes -----

    /// Sets the widths of the grid, as the layout found them. Commands for columns go by them.
    pub fn set_grid(&mut self, story: StoryId, table: &Path, widths: &[i32]) {
        let same = self
            .document
            .story(story)
            .and_then(|content| content.table(table))
            .is_none_or(|table| table.grid == widths || table.column_count() != widths.len());
        if same {
            return;
        }
        self.change(Action::Table, |editor| {
            editor.update_table(story, table, |table| table.grid = widths.to_vec());
        });
    }

    /// Moves an edge between columns. Without `rows` it moves in all rows. The cells on the other
    /// side of it take the difference, unless `whole` lets the table become wider.
    pub fn move_edge(
        &mut self,
        story: StoryId,
        table: &Path,
        from: i32,
        to: i32,
        rows: Option<(usize, usize)>,
        whole: bool,
    ) -> bool {
        if !self.can_edit_table(story, table) {
            return false;
        }
        self.change(Action::Table, |editor| {
            editor.update_table(story, table, |table| {
                let mut shapes = table.shapes();
                let count = shapes.len();
                let (first, last) = rows.unwrap_or((0, count - 1));
                let fits = |shape: &RowShape| {
                    let Some(edge) = shape.edge_at(from) else {
                        return i32::MIN..=i32::MAX;
                    };
                    let low = match edge {
                        0 => i32::MIN,
                        _ => shape.left(edge - 1) + NARROW,
                    };
                    let high = if edge == shape.cells.len() || (whole && edge > 0) {
                        i32::MAX
                    } else {
                        shape.left(edge + 1) - NARROW
                    };
                    low..=high
                };
                let mut to = to;
                for shape in &shapes[first..=last.min(count - 1)] {
                    let range = fits(shape);
                    to = to.max(*range.start()).min(*range.end());
                }
                for shape in &mut shapes[first..=last.min(count - 1)] {
                    let Some(edge) = shape.edge_at(from) else {
                        continue;
                    };
                    let by = to - shape.left(edge);
                    if edge == 0 {
                        shape.start += by;
                    } else {
                        shape.cells[edge - 1].1 += by;
                    }
                    if edge < shape.cells.len() && !(whole && edge > 0) {
                        shape.cells[edge].1 -= by;
                    }
                }
                let moved = shapes.iter().map(|shape| shape.start).min().unwrap_or(0);
                table.set_shapes(shapes);
                let props = Arc::make_mut(&mut table.props);
                if moved != 0 {
                    let indent = props.indent.and_then(Measure::twips).unwrap_or(0);
                    props.indent = Some(Measure::Twips(indent + moved));
                }
                if props.layout.is_none() {
                    props.layout = Some(TableLayout::Fixed);
                }
            });
        });
        true
    }

    /// Gives the selected columns a width.
    pub fn set_column_width(&mut self, width: i32) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let edges = table.grid_edges();
                let (from, to) = (edges[cells.columns.0], edges[cells.columns.1]);
                let mut shapes = table.shapes();
                for shape in &mut shapes {
                    let mut left = shape.start;
                    for (_, own) in &mut shape.cells {
                        let right = left + *own;
                        if left >= from - NEAR && right <= to + NEAR {
                            *own = width.max(NARROW);
                        }
                        left = right;
                    }
                }
                table.set_shapes(shapes);
            });
        })
    }

    /// Makes the selected columns equally wide.
    pub fn distribute_columns(&mut self) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let whole = cells.columns.1 - cells.columns.0 <= 1;
                let edges = table.grid_edges();
                let (from, to) = if whole {
                    (0, edges[edges.len() - 1])
                } else {
                    (edges[cells.columns.0], edges[cells.columns.1])
                };
                let mut shapes = table.shapes();
                for shape in &mut shapes {
                    let inside: Vec<usize> = (0..shape.cells.len())
                        .filter(|cell| {
                            shape.left(*cell) >= from - NEAR && shape.left(cell + 1) <= to + NEAR
                        })
                        .collect();
                    let sum: i32 = inside.iter().map(|cell| shape.cells[*cell].1).sum();
                    let count = inside.len() as i32;
                    for (index, cell) in inside.into_iter().enumerate() {
                        let index = index as i32;
                        shape.cells[cell].1 = sum * (index + 1) / count - sum * index / count;
                    }
                }
                table.set_shapes(shapes);
            });
        })
    }

    // ----- Properties -----

    /// Changes the properties of the table of the selection.
    pub fn change_table(&mut self, change: impl FnOnce(&mut TableProps)) -> bool {
        let tracked = self.tracks_changes().then(|| self.now());
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let old = (*table.props).clone();
                let props = Arc::make_mut(&mut table.props);
                change(props);
                if let Some(author) = &tracked {
                    super::format::note_change!(props, old, author);
                }
            });
        })
    }

    /// Changes the properties of the rows of the selection.
    pub fn change_rows(&mut self, mut change: impl FnMut(&mut RowProps)) -> bool {
        let tracked = self.tracks_changes().then(|| self.now());
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let last = cells.rows.1.min(table.rows.len() - 1);
                for row in &mut table.rows[cells.rows.0..=last] {
                    let row = Arc::make_mut(row);
                    let old = (*row.props).clone();
                    let props = Arc::make_mut(&mut row.props);
                    change(props);
                    if let Some(author) = &tracked {
                        super::format::note_change!(props, old, author);
                    }
                }
            });
        })
    }

    /// Changes the properties of the selected cells.
    pub fn change_cells(&mut self, mut change: impl FnMut(&mut CellProps)) -> bool {
        let tracked = self.tracks_changes().then(|| self.now());
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                for (row, cell) in cells.cells(table) {
                    let row = Arc::make_mut(&mut table.rows[row]);
                    let cell = Arc::make_mut(&mut row.cells[cell]);
                    let old = (*cell.props).clone();
                    let props = Arc::make_mut(&mut cell.props);
                    change(props);
                    if let Some(author) = &tracked {
                        super::format::note_change!(props, old, author);
                    }
                }
            });
        })
    }

    /// Gives the table a style by its name. A style that every program knows is added to the
    /// document.
    pub fn set_table_style_by_name(&mut self, name: &str) -> bool {
        let known = self.document.styles.by_name(name);
        let id = match known.map(|style| style.id.clone()) {
            Some(id) => id,
            None => {
                let Some(style) = crate::builtin_style(name) else {
                    return false;
                };
                let id = style.id.clone();
                self.put_style(style);
                id
            }
        };
        self.set_table_style(&id)
    }

    pub fn set_table_style(&mut self, id: &str) -> bool {
        let style = crate::Str::from(id);
        self.change_table(|props| {
            props.style = Some(style);
            props.borders = None;
            props.shading = None;
            if props.look.is_none() {
                props.look = Some(TableLook::default());
            }
        }) && self.change_cells_of_table(|props| {
            props.borders = None;
            props.shading = None;
        })
    }

    /// Takes the style, the borders and the colors of the table away.
    pub fn clear_table_style(&mut self) -> bool {
        self.change(Action::Table, |editor| {
            let is_done = editor.set_table_style("");
            editor.change_table(|props| (props.style, props.look) = (None, None)) && is_done
        })
    }

    /// The properties of the table that the selection is in.
    pub fn table_props(&self) -> Option<&TableProps> {
        let cells = self.selected_cells()?;
        self.table_at(&cells).map(|table| &*table.props)
    }

    /// Selects all cells of the table that the selection is in.
    pub fn select_table(&mut self) -> bool {
        let all = self
            .selected_cells()
            .and_then(|cells| Selection::of_table(&self.document, cells.story, &cells.table));
        let is_table = all.is_some();
        if let Some(all) = all {
            self.select(all);
        }
        is_table
    }

    fn change_cells_of_table(&mut self, mut change: impl FnMut(&mut CellProps)) -> bool {
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                for row in &mut table.rows {
                    let needs = row.cells.iter().any(|cell| {
                        let mut props = (*cell.props).clone();
                        change(&mut props);
                        props != *cell.props
                    });
                    if !needs {
                        continue;
                    }
                    for cell in &mut Arc::make_mut(row).cells {
                        let cell = Arc::make_mut(cell);
                        change(Arc::make_mut(&mut cell.props));
                    }
                }
            });
        })
    }

    // ----- Borders -----

    /// Draws lines around and between the selected cells, or takes them away. Outside of a table,
    /// and for a part of the text of a cell, the paragraphs get them.
    pub fn set_borders(&mut self, sides: &[Side], border: Option<Border>) -> bool {
        let in_text =
            !self.selection.is_caret() && self.selection.cell_range(&self.document).is_none();
        if in_text || self.selected_cells().is_none() {
            return self.set_paragraph_borders(sides, border);
        }
        let border = border.unwrap_or(Border::NONE);
        self.with_cells(Action::Table, |editor, cells| {
            editor.update_table(cells.story, &cells.table, |table| {
                let whole = cells.is_whole_table(table);
                let found = cells.cells(table);
                if whole {
                    let props = Arc::make_mut(&mut table.props);
                    let borders = Arc::make_mut(props.borders.get_or_insert_default());
                    for side in sides {
                        let slot = match side {
                            Side::Top => &mut borders.top,
                            Side::Bottom => &mut borders.bottom,
                            Side::Left => &mut borders.left,
                            Side::Right => &mut borders.right,
                            Side::InsideHorizontal => &mut borders.inside_h,
                            Side::InsideVertical => &mut borders.inside_v,
                            Side::Down | Side::Up => continue,
                        };
                        *slot = Some(border.clone());
                    }
                }
                let set = |table: &mut Table, row: usize, cell: usize, side: Side, own: bool| {
                    let Some(slot) = table
                        .rows
                        .get_mut(row)
                        .and_then(|row| Arc::make_mut(row).cells.get_mut(cell))
                    else {
                        return;
                    };
                    let props = Arc::make_mut(&mut Arc::make_mut(slot).props);
                    if !own && props.borders.is_none() {
                        return;
                    }
                    let borders = Arc::make_mut(props.borders.get_or_insert_default());
                    let slot = match side {
                        Side::Top => &mut borders.top,
                        Side::Bottom => &mut borders.bottom,
                        Side::Left => &mut borders.left,
                        Side::Right => &mut borders.right,
                        Side::Down => &mut borders.down,
                        Side::Up => &mut borders.up,
                        Side::InsideHorizontal | Side::InsideVertical => return,
                    };
                    // The table has the line already, so the cell needs none of its own; and a
                    // neighbour does not draw another one over it.
                    *slot = (own && !(whole && !matches!(side, Side::Down | Side::Up)))
                        .then(|| border.clone());
                };
                for (row, cell) in &found {
                    let (row, cell) = (*row, *cell);
                    let column = table.column_of(row, cell);
                    let end = column + table.rows[row].cells[cell].props.span();
                    let edges = [
                        (Side::Top, row == cells.rows.0, Side::InsideHorizontal),
                        (Side::Bottom, row == cells.rows.1, Side::InsideHorizontal),
                        (Side::Left, column <= cells.columns.0, Side::InsideVertical),
                        (Side::Right, end >= cells.columns.1, Side::InsideVertical),
                    ];
                    for (side, outer, inner) in edges {
                        let wanted = if outer { side } else { inner };
                        if !sides.contains(&wanted) {
                            continue;
                        }
                        set(table, row, cell, side, true);
                        if !outer {
                            continue;
                        }
                        // The cell on the other side of the line.
                        match side {
                            Side::Left if cell > 0 => set(table, row, cell - 1, Side::Right, false),
                            Side::Right => set(table, row, cell + 1, Side::Left, false),
                            Side::Top | Side::Bottom => {
                                let other = if side == Side::Top {
                                    row.checked_sub(1)
                                } else {
                                    Some(row + 1).filter(|row| *row < table.rows.len())
                                };
                                let Some(other) = other else { continue };
                                let beside: Vec<usize> = (0..table.rows[other].cells.len())
                                    .filter(|cell| {
                                        let start = table.column_of(other, *cell);
                                        let span = table.rows[other].cells[*cell].props.span();
                                        start >= column && start + span <= end
                                    })
                                    .collect();
                                let facing = if side == Side::Top {
                                    Side::Bottom
                                } else {
                                    Side::Top
                                };
                                for cell in beside {
                                    set(table, other, cell, facing, false);
                                }
                            }
                            _ => {}
                        }
                    }
                    for side in [Side::Down, Side::Up] {
                        if sides.contains(&side) {
                            set(table, row, cell, side, true);
                        }
                    }
                }
            });
        })
    }

    fn set_paragraph_borders(&mut self, sides: &[Side], border: Option<Border>) -> bool {
        self.change_paragraphs(Action::ParagraphFormat, &mut |props, base| {
            let mut borders = props
                .borders
                .clone()
                .or_else(|| base.borders.clone())
                .unwrap_or_default();
            let own = Arc::make_mut(&mut borders);
            for side in sides {
                let (slot, space) = match side {
                    Side::Top => (&mut own.top, 1),
                    Side::Bottom => (&mut own.bottom, 1),
                    Side::Left => (&mut own.left, 4),
                    Side::Right => (&mut own.right, 4),
                    Side::InsideHorizontal => (&mut own.between, 1),
                    _ => continue,
                };
                *slot = border.clone().map(|mut border| {
                    border.space = space;
                    border
                });
            }
            let none = ParagraphBorders::default();
            let inherited = base.borders.as_deref().unwrap_or(&none);
            props.borders = (*borders != *inherited).then_some(borders);
        })
    }

    // ----- Moving -----

    /// Goes to the next or the previous cell and selects its text. Behind the last cell a row is
    /// added. Returns false outside of a table.
    pub fn next_cell(&mut self, forward: bool) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let Some(table) = self.table_at(&cells) else {
            return false;
        };
        let places: Vec<(usize, usize)> = table
            .rows
            .iter()
            .enumerate()
            .flat_map(|(row, data)| {
                data.cells
                    .iter()
                    .enumerate()
                    .filter(|(_, cell)| !cell.props.continues_merge())
                    .map(move |(cell, _)| (row, cell))
            })
            .collect();
        let step = self
            .selection
            .focus
            .path
            .steps
            .get(cells.table.steps.len())
            .copied()
            .unwrap_or_default();
        let at = (step.row as usize, step.cell as usize);
        let index = places.iter().position(|place| *place == at).unwrap_or(0);
        let next = if forward {
            places.get(index + 1).copied()
        } else {
            index.checked_sub(1).map(|index| places[index])
        };
        let (row, cell) = match next {
            Some(next) => next,
            None if !forward => return true,
            None => {
                let rows = table.rows.len();
                if !self.can_edit_table(cells.story, &cells.table) {
                    return true;
                }
                self.change(Action::Table, |editor| {
                    editor.add_rows(cells.story, &cells.table, rows, rows - 1, 1);
                    editor.caret_in_cell(cells.story, &cells.table, rows, 0);
                });
                return true;
            }
        };
        let select = Selection::of_cells(
            &self.document,
            cells.story,
            &cells.table,
            (row, cell),
            (row, cell),
        );
        if let Some(mut select) = select {
            select.cells = select.anchor != select.focus;
            self.select(select);
        }
        true
    }
}

impl CellRange {
    /// The same rows from their first to their last cell.
    pub fn whole_rows(&self, table: &Table) -> Self {
        Self {
            columns: (0, table.column_count()),
            ..self.clone()
        }
    }

    /// The same columns from the first to the last row.
    pub fn whole_columns(&self, table: &Table) -> Self {
        Self {
            rows: (0, table.rows.len().saturating_sub(1)),
            ..self.clone()
        }
    }
}

/// Cells at the top of a table cannot be the lower part of others.
fn restart_merges(row: &mut Arc<Row>) {
    if row.cells.iter().any(|cell| cell.props.continues_merge()) {
        for cell in &mut Arc::make_mut(row).cells {
            if cell.props.continues_merge() {
                Arc::make_mut(cell).set_merge(Some(CellMerge::Restart));
            }
        }
    }
}

impl Table {
    /// Takes a row away. Cells that go on below it start in the next row.
    pub(crate) fn remove_row(&mut self, index: usize) {
        let removed: Vec<usize> = (0..self.rows[index].cells.len())
            .filter(|cell| {
                self.rows[index].cells[*cell].props.vertical_merge == Some(CellMerge::Restart)
            })
            .map(|cell| self.column_of(index, cell))
            .collect();
        if index + 1 < self.rows.len() && !removed.is_empty() {
            let starts: Vec<usize> = (0..self.rows[index + 1].cells.len())
                .filter(|cell| {
                    self.rows[index + 1].cells[*cell].props.continues_merge()
                        && removed.contains(&self.column_of(index + 1, *cell))
                })
                .collect();
            let next = Arc::make_mut(&mut self.rows[index + 1]);
            for cell in starts {
                Arc::make_mut(&mut next.cells[cell]).set_merge(Some(CellMerge::Restart));
            }
        }
        self.rows.remove(index);
    }

    /// Divides cells into parts one over the other. The other cells of their rows go through all
    /// of them.
    fn split_rows(&mut self, cells: &CellRange, count: usize) {
        for row in (cells.rows.0..=cells.rows.1).rev() {
            let own: Vec<usize> = cells
                .cells(self)
                .into_iter()
                .filter(|(other, _)| *other == row)
                .map(|(_, cell)| cell)
                .collect();
            let merged_rows = own
                .first()
                .map(|cell| {
                    let column = self.column_of(row, *cell);
                    (row + 1..self.rows.len())
                        .take_while(|below| {
                            (0..self.rows[*below].cells.len()).any(|cell| {
                                self.column_of(*below, cell) == column
                                    && self.rows[*below].cells[cell].props.continues_merge()
                            })
                        })
                        .count()
                })
                .unwrap_or(0);
            if merged_rows > 0 {
                // Parts of a merged cell become cells again.
                let all = merged_rows + 1;
                let column = self.column_of(row, own[0]);
                for offset in 0..all {
                    let starts = offset == 0 || offset * count / all != (offset - 1) * count / all;
                    let Some(cell) = (0..self.rows[row + offset].cells.len())
                        .find(|cell| self.column_of(row + offset, *cell) == column)
                    else {
                        continue;
                    };
                    let goes_on =
                        offset + 1 < all && (offset + 1) * count / all == offset * count / all;
                    let data = Arc::make_mut(&mut self.rows[row + offset]);
                    Arc::make_mut(&mut data.cells[cell]).set_merge(if !starts {
                        Some(CellMerge::Continue)
                    } else {
                        goes_on.then_some(CellMerge::Restart)
                    });
                }
                continue;
            }
            if self.rows[row]
                .cells
                .iter()
                .enumerate()
                .any(|(index, cell)| own.contains(&index) && cell.props.continues_merge())
            {
                continue;
            }
            let mut below = Row {
                props: self.rows[row].props.clone(),
                wrap: self.rows[row].wrap.clone(),
                ..Row::default()
            };
            Arc::make_mut(&mut below.props).header = None;
            for (index, cell) in self.rows[row].cells.iter().enumerate() {
                let mut part = cell.emptied();
                part.set_merge((!own.contains(&index)).then_some(CellMerge::Continue));
                below.cells.push(Arc::new(part));
            }
            let first = Arc::make_mut(&mut self.rows[row]);
            for (index, cell) in first.cells.iter_mut().enumerate() {
                if !own.contains(&index) && cell.props.vertical_merge.is_none() {
                    Arc::make_mut(cell).set_merge(Some(CellMerge::Restart));
                }
            }
            let rows = (1..count).map(|_| Arc::new(below.clone()));
            self.rows.splice(row + 1..row + 1, rows);
        }
    }
}

/// The text of a cell for sorting and computing.
pub(crate) fn cell_text(cell: &Cell) -> String {
    let mut text = String::new();
    visit_paragraphs(&cell.blocks, &mut |paragraph| {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&paragraph.plain_text());
    });
    text
}
