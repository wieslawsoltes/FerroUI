//! Puts the paragraphs of a story together, with the tables they are in.

use super::chars::Change;
use super::table::Width;
use crate::content::*;
use crate::exchange::MAX_TABLE_DEPTH;
use crate::props::*;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::sync::Arc;

/// Text with more cells in a row goes into the last one.
const MAX_CELLS: usize = 1000;
/// Edges of cells in a table: where a file has more, those close to each other become one.
const MAX_EDGES: usize = 1000;

/// A cell in the definition of a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct CellDef {
    pub props: CellProps,
    /// The right edge.
    pub edge: i32,
    pub merges_left: bool,
    pub width: Width,
    pub revision: Change,
}

/// The definition of a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct RowDef {
    pub table: TableProps,
    pub row: RowProps,
    /// The left edge.
    pub left: i32,
    /// Half of the room between the text of two cells.
    pub gap: Option<i32>,
    pub index: Option<i32>,
    /// The columns take the widths of their text.
    pub fits: bool,
    /// The widths of the table, of the room before the row and of the room behind it.
    pub widths: [Width; 3],
    pub cells: Vec<CellDef>,
    /// The next cell, whose edge is not known yet.
    pub next: CellDef,
}

type Blocks = Vec<Arc<Block>>;

struct OpenRow {
    def: Arc<RowDef>,
    cells: Vec<Blocks>,
}

/// A table whose end is not known yet.
#[derive(Default)]
struct OpenTable {
    rows: Vec<OpenRow>,
    cells: Vec<Blocks>,
    blocks: Blocks,
}

pub(super) struct Builder {
    pub kind: StoryKind,
    pub paragraph: Paragraph,
    /// The number of paragraphs that are finished.
    pub count: u32,
    /// Whether the properties of the last paragraph are given.
    pub is_started: bool,
    blocks: Blocks,
    tables: Vec<OpenTable>,
}

impl Builder {
    pub(super) fn new(kind: StoryKind) -> Self {
        Self {
            kind,
            paragraph: Paragraph::default(),
            count: 0,
            is_started: false,
            blocks: Vec::new(),
            tables: Vec::new(),
        }
    }

    /// Whether the last paragraph has anything in it.
    pub(super) fn has_text(&self) -> bool {
        !self.paragraph.is_empty() || !self.paragraph.points.is_empty()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.blocks.is_empty() && self.tables.is_empty() && !self.has_text()
    }

    /// The last block outside of tables.
    pub(super) fn last_block(&mut self) -> Option<&mut Arc<Block>> {
        if self.tables.is_empty() {
            self.blocks.last_mut()
        } else {
            None
        }
    }

    /// Ends the paragraph, which is in so many tables.
    pub(super) fn end_paragraph(&mut self, depth: usize, def: &Arc<RowDef>) {
        let depth = depth.min(MAX_TABLE_DEPTH);
        self.close_tables(depth, def);
        while self.tables.len() < depth {
            self.tables.push(OpenTable::default());
        }
        let paragraph = std::mem::take(&mut self.paragraph);
        self.count += 1;
        self.holder().push(Arc::new(Block::Paragraph(paragraph)));
    }

    fn holder(&mut self) -> &mut Blocks {
        match self.tables.last_mut() {
            Some(table) => &mut table.blocks,
            None => &mut self.blocks,
        }
    }

    /// Ends the cell that so many tables are around.
    pub(super) fn end_cell(&mut self, depth: usize, def: &Arc<RowDef>) {
        let depth = depth.clamp(1, MAX_TABLE_DEPTH);
        self.end_paragraph(depth, def);
        if let Some(table) = self.tables.last_mut() {
            let blocks = std::mem::take(&mut table.blocks);
            table.cells.push(blocks);
        }
    }

    /// Ends the row that so many tables are around.
    pub(super) fn end_row(&mut self, depth: usize, def: &Arc<RowDef>) {
        let depth = depth.clamp(1, MAX_TABLE_DEPTH);
        self.close_tables(depth, def);
        if self.tables.len() < depth {
            return;
        }
        let Some(table) = self.tables.last_mut() else {
            return;
        };
        if !table.blocks.is_empty() {
            let blocks = std::mem::take(&mut table.blocks);
            table.cells.push(blocks);
        }
        if table.cells.is_empty() {
            return;
        }
        let cells = std::mem::take(&mut table.cells);
        if def.index == Some(0) && !table.rows.is_empty() {
            let rows = std::mem::take(&mut table.rows);
            let done = finish_table(rows);
            self.add_below(depth, done);
        }
        if let Some(table) = self.tables.last_mut() {
            table.rows.push(OpenRow {
                def: def.clone(),
                cells,
            });
        }
    }

    /// Adds a table next to the open one of a depth.
    fn add_below(&mut self, depth: usize, table: Table) {
        let holder = match depth.checked_sub(2) {
            Some(index) => &mut self.tables[index].blocks,
            None => &mut self.blocks,
        };
        holder.push(Arc::new(Block::Table(table)));
    }

    /// Ends the tables deeper than `depth`.
    fn close_tables(&mut self, depth: usize, def: &Arc<RowDef>) {
        while self.tables.len() > depth {
            let level = self.tables.len();
            let Some(mut table) = self.tables.pop() else {
                return;
            };
            // Cells without the end of their row make one anyway.
            if !table.blocks.is_empty() {
                table.cells.push(std::mem::take(&mut table.blocks));
            }
            if !table.cells.is_empty() {
                let def = table
                    .rows
                    .last()
                    .map_or_else(|| def.clone(), |row| row.def.clone());
                table.rows.push(OpenRow {
                    def,
                    cells: table.cells,
                });
            }
            if !table.rows.is_empty() {
                let done = finish_table(table.rows);
                self.add_below(level, done);
            }
        }
    }

    /// The story, and whether it ends with the end of a paragraph that is in the file.
    pub(super) fn finish(mut self, def: &Arc<RowDef>) -> (Story, bool) {
        let mut is_whole = true;
        if self.has_text() {
            self.end_paragraph(0, def);
            is_whole = false;
        }
        self.close_tables(0, def);
        let ends_with_text = matches!(
            self.blocks.last().map(|block| &**block),
            Some(Block::Paragraph(_))
        );
        if !ends_with_text {
            self.blocks
                .push(Arc::new(Block::Paragraph(Paragraph::default())));
            is_whole = false;
        }
        let story = Story {
            kind: self.kind,
            blocks: self.blocks,
        };
        (story, is_whole)
    }
}

/// The edges of the cells in all rows as columns: an edge belongs to the last one that is not
/// behind it.
struct Edges(Vec<i32>);

impl Edges {
    fn new(rows: &[OpenRow]) -> Self {
        let mut edges: Vec<i32> = Vec::new();
        let mut last: Option<&Arc<RowDef>> = None;
        for row in rows {
            if last.is_some_and(|last| Arc::ptr_eq(last, &row.def)) {
                continue;
            }
            last = Some(&row.def);
            edges.push(row.def.left);
            let used = row.cells.len().max(1);
            edges.extend(visible(&row.def).take(used).map(|cell| cell.1));
            if edges.len() > MAX_EDGES * 64 {
                edges.sort_unstable();
                edges.dedup();
            }
        }
        edges.sort_unstable();
        // The word processor rounds edges, so that those of one column differ a little.
        let mut room = 3;
        loop {
            let mut kept: Vec<i32> = Vec::new();
            for edge in &edges {
                if kept.last().is_none_or(|last| edge - last > room) {
                    kept.push(*edge);
                }
            }
            if kept.len() <= MAX_EDGES {
                return Self(kept);
            }
            room *= 2;
        }
    }

    fn column(&self, edge: i32) -> usize {
        self.0.partition_point(|known| *known <= edge).max(1) - 1
    }
}

/// The cells of a definition that are seen, with their right edges: those that go on to the left
/// are part of the one before.
fn visible(def: &RowDef) -> impl Iterator<Item = (usize, i32)> + '_ {
    let mut cells: Vec<(usize, i32)> = Vec::with_capacity(def.cells.len());
    let mut edge = def.left;
    for (index, cell) in def.cells.iter().enumerate() {
        edge = edge.max(cell.edge);
        match cells.last_mut() {
            Some(last) if cell.merges_left => last.1 = edge,
            _ => cells.push((index, edge)),
        }
    }
    cells.into_iter()
}

/// The properties of a row and of its cells.
type RowParts = (Arc<RowProps>, Arc<[Arc<CellProps>]>);

fn finish_table(rows: Vec<OpenRow>) -> Table {
    let edges = Edges::new(&rows);
    let mut props = rows[0].def.table_props();
    let left = rows.iter().map(|row| row.def.left).min().unwrap_or(0);
    if props.indent.is_none() && left != 0 && props.position.is_none() {
        props.indent = Some(Measure::Twips(left));
    }
    let mut known: FxHashMap<usize, RowParts> = FxHashMap::default();
    let mut same_rows: Vec<Arc<RowDef>> = Vec::new();
    let mut table_rows = Vec::with_capacity(rows.len());
    let mut widths: FxHashMap<usize, i32> = FxHashMap::default();
    for row in rows {
        let key = Arc::as_ptr(&row.def) as usize;
        let cells_of_def = known.entry(key).or_insert_with(|| {
            same_rows.push(row.def.clone());
            row_props(&row.def, &props, &edges, row.cells.len())
        });
        let (row_props, cell_props) = cells_of_def.clone();
        let mut cells: Vec<Arc<Cell>> = Vec::with_capacity(row.cells.len());
        let mut sources = row.cells.into_iter().enumerate();
        // The text of a cell that goes on to the left belongs to the cell it is part of.
        let merged = |index: usize| {
            row.def
                .cells
                .get(index)
                .is_some_and(|cell| cell.merges_left)
        };
        for (index, mut blocks) in &mut sources {
            let is_part = (index > 0 && merged(index)) || cells.len() >= MAX_CELLS;
            if let Some(last) = cells.last_mut().filter(|_| is_part) {
                let has_text = |block: &Arc<Block>| match &**block {
                    Block::Paragraph(paragraph) => !paragraph.is_empty(),
                    _ => true,
                };
                if blocks.iter().any(has_text) {
                    Arc::make_mut(last).blocks.append(&mut blocks);
                }
                continue;
            }
            let props = cell_props.get(cells.len()).cloned().unwrap_or_default();
            cells.push(Arc::new(Cell {
                props,
                blocks,
                wrap: None,
            }));
        }
        let is_known = row.def.cells.len() >= cells.len();
        if !is_known {
            let columns = cells.iter().map(|cell| cell.props.span()).sum::<usize>();
            widths.entry(columns).or_insert(0);
        }
        table_rows.push(Arc::new(Row {
            props: row_props,
            cells,
            wrap: None,
            id: None,
        }));
    }
    let mut grid: Vec<i32> = edges.0.windows(2).map(|pair| pair[1] - pair[0]).collect();
    // Rows with more cells than they define.
    let columns = widths.keys().copied().max().unwrap_or(0).min(MAX_EDGES);
    while grid.len() < columns {
        grid.push(1440);
    }
    Table {
        props: Arc::new(props),
        grid,
        rows: table_rows,
        wrap: None,
    }
}

/// The properties of a row and its cells in the columns of the table.
fn row_props(
    def: &RowDef,
    table: &TableProps,
    edges: &Edges,
    count: usize,
) -> (Arc<RowProps>, Arc<[Arc<CellProps>]>) {
    let mut row = def.row.clone();
    let first = edges.column(def.left);
    let last = edges.0.len().saturating_sub(1);
    if first > 0 {
        row.grid_before = Some(first as u16);
        row.width_before = Some(Measure::Twips(def.left - edges.0[0]));
    }
    let mut column = first;
    let mut left = def.left;
    let mut cells = Vec::new();
    for (index, edge) in visible(def).take(count) {
        let mut props = def.cells[index].props.clone();
        let end = edges.column(edge).max(column);
        // A cell without a width is in no column of its own, but has to be somewhere.
        let span = (end - column).max(1);
        if span > 1 {
            props.grid_span = Some(span as u16);
        }
        if props.width.is_none() {
            props.width = Some(Measure::Twips(edge - left));
        }
        (column, left) = (column + span, edge);
        cells.push(Arc::new(props));
    }
    if column < last && !cells.is_empty() {
        row.grid_after = Some((last - column) as u16);
        row.width_after = Some(Measure::Twips(edges.0[last] - edges.0[column]));
    }
    // What differs from the first row is an exception of this one.
    let mut own = def.table_props().without(table);
    own.indent = None;
    let is_exception = own.borders.is_some()
        || own.shading.is_some()
        || own.cell_margins.is_some()
        || own.justification.is_some()
        || own.layout.is_some();
    if is_exception {
        row.exceptions = Some(Arc::new(TableProps {
            borders: own.borders,
            shading: own.shading,
            cell_margins: own.cell_margins,
            justification: own.justification,
            layout: own.layout,
            ..TableProps::default()
        }));
    }
    (Arc::new(row), cells.into())
}

/// The revisions of a paragraph mark that is at the end of a cell or a row.
pub(super) type Revisions = SmallVec<[Arc<Revision>; 1]>;
