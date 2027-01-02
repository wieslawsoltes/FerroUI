//! What is selected.

use super::MemberPath;
use crate::content::*;
use crate::{Document, Path, Position, TextRange};

/// The selected text, or the caret when both ends are at the same place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The end that stays when the selection is extended.
    pub anchor: Position,
    /// The end that moves; the caret is there.
    pub focus: Position,
    /// The caret stands at the end of the line that ends at its place, and not at the start of
    /// the next one.
    pub trailing: bool,
    /// The cells of both ends are selected whole.
    pub cells: bool,
    /// More selected text, which the ends do not belong to.
    pub others: Vec<TextRange>,
    /// What is selected in the group between the ends, by the ways to it ([`MemberPath`]). Empty
    /// when the group itself is.
    pub members: Vec<MemberPath>,
}

/// Selected cells of a table: a rectangle of its grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellRange {
    pub story: StoryId,
    pub table: Path,
    /// The first and the last row.
    pub rows: (usize, usize),
    /// The first column of the grid and the one behind the last.
    pub columns: (usize, usize),
}

impl CellRange {
    /// The row and the index of each cell in the rectangle.
    pub fn cells(&self, table: &Table) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for row in self.rows.0..=self.rows.1.min(table.rows.len().saturating_sub(1)) {
            let mut column = table.column_of(row, 0);
            for (index, cell) in table.rows[row].cells.iter().enumerate() {
                let end = column + cell.props.span();
                if column < self.columns.1 && end > self.columns.0 {
                    found.push((row, index));
                }
                column = end;
            }
        }
        found
    }

    /// Whether the rows are selected from their first to their last cell.
    pub fn is_whole_rows(&self, table: &Table) -> bool {
        (self.rows.0..=self.rows.1.min(table.rows.len().saturating_sub(1))).all(|row| {
            let cells = table.rows[row].cells.len();
            self.columns.0 <= table.column_of(row, 0)
                && self.columns.1 >= table.column_of(row, cells)
        })
    }

    pub fn is_whole_table(&self, table: &Table) -> bool {
        self.rows.0 == 0 && self.rows.1 + 1 >= table.rows.len() && self.is_whole_rows(table)
    }
}

impl Selection {
    /// The same selection after the text from `start` to `old` was replaced by text that ends at
    /// `new`.
    pub(super) fn carried(&self, start: &Position, old: &Position, new: &Position) -> Self {
        let moved = |position: &Position| {
            if old == new || position.story != old.story || position <= start {
                return position.clone();
            }
            let mut moved = position.clone();
            if position < old {
                moved = new.clone();
            } else if position.path == old.path {
                moved.path = new.path.clone();
                moved.offset = position.offset - old.offset + new.offset;
            } else if position.path.is_beside(&old.path) {
                let index = position.path.index() + new.path.index() - old.path.index();
                moved.path = position.path.with_index(index);
            } else if old.path.steps.is_empty() {
                moved.path.block = position.path.block + new.path.block - old.path.block;
            }
            moved
        };
        Self {
            anchor: moved(&self.anchor),
            focus: moved(&self.focus),
            ..self.clone()
        }
    }

    pub fn new(anchor: Position, focus: Position) -> Self {
        Self {
            anchor,
            focus,
            ..Self::default()
        }
    }

    pub fn at(position: Position) -> Self {
        Self::new(position.clone(), position)
    }

    /// Cells of a table from one to another, each by its row and its index.
    pub fn of_cells(
        document: &Document,
        story: StoryId,
        table: &Path,
        from: (usize, usize),
        to: (usize, usize),
    ) -> Option<Self> {
        let content = document.story(story)?;
        let edge = |(row, cell): (usize, usize), last: bool| {
            let blocks = &content.table(table)?.rows.get(row)?.cells.get(cell)?.blocks;
            let block = if last { blocks.len() - 1 } else { 0 };
            let path = table.inside(row, cell, block);
            let path = if last {
                content.last_in(&path)?
            } else {
                content.first_in(&path)?
            };
            let offset = if last {
                content.paragraph(&path)?.len()
            } else {
                0
            };
            Some(Position::new(story, path, offset))
        };
        let forward = from <= to;
        Some(Self {
            anchor: edge(from, !forward)?,
            focus: edge(to, forward)?,
            cells: true,
            ..Self::default()
        })
    }

    /// The whole table.
    pub fn of_table(document: &Document, story: StoryId, table: &Path) -> Option<Self> {
        let data = document.story(story)?.table(table)?;
        let row = data.rows.len().checked_sub(1)?;
        let cell = data.rows[row].cells.len().checked_sub(1)?;
        Self::of_cells(document, story, table, (0, 0), (row, cell))
    }

    /// Whether nothing is selected.
    pub fn is_caret(&self) -> bool {
        self.anchor == self.focus && !self.cells && self.others.is_empty()
    }

    /// The text between both ends.
    pub fn range(&self) -> TextRange {
        TextRange::new(self.anchor.clone(), self.focus.clone())
    }

    /// The same ends with places that exist.
    pub fn valid(&self, document: &Document) -> Self {
        let Some(story) = document
            .story(self.focus.story)
            .filter(|_| self.anchor.story == self.focus.story)
        else {
            return Self::at(document.start_of(StoryId::BODY));
        };
        let mut valid = self.clone();
        valid.anchor = story.valid(&self.anchor);
        valid.focus = story.valid(&self.focus);
        valid.cells &= !valid.focus.path.steps.is_empty() && !valid.anchor.path.steps.is_empty();
        valid.others.retain(|range| {
            range.start.story == self.focus.story
                && story.valid(&range.start) == range.start
                && story.valid(&range.end) == range.end
        });
        if !valid.members.is_empty() {
            let range = valid.range();
            let is_single = range.end == range.start.with_offset(range.start.offset as usize + 1);
            let group = document.drawing_at(&range.start).filter(|_| is_single);
            let has = |path: &MemberPath| group.is_some_and(|group| group.has_member(path));
            valid.members.retain(has);
        }
        valid
    }

    /// The selected cells, when the ends are in different cells of a table or the cells are
    /// selected whole.
    pub fn cell_range(&self, document: &Document) -> Option<CellRange> {
        let content = document.story(self.focus.story)?;
        let (one, two) = (&self.anchor.path, &self.focus.path);
        let table_path = one.common_table(two).or_else(|| {
            (self.cells && one.is_beside(two))
                .then(|| two.table())
                .flatten()
                .map(|(table, ..)| table)
        })?;
        let depth = table_path.steps.len();
        let (one, two) = (one.steps.get(depth)?, two.steps.get(depth)?);
        let table = content.table(&table_path)?;
        let columns = |row: u32, cell: u32| {
            let (row, cell) = (row as usize, cell as usize);
            let start = table.column_of(row, cell);
            (start, start + table.rows[row].cells[cell].props.span())
        };
        let (a, b) = (columns(one.row, one.cell), columns(two.row, two.cell));
        Some(CellRange {
            story: self.focus.story,
            table: table_path,
            rows: (
                one.row.min(two.row) as usize,
                last_merged(
                    table,
                    one.row.max(two.row) as usize,
                    if one.row > two.row { a.0 } else { b.0 },
                ),
            ),
            columns: (a.0.min(b.0), a.1.max(b.1)),
        })
    }

    /// The selected text in pieces that each lie in one cell or in the story itself. One that
    /// reaches over a table covers it whole.
    pub fn ranges(&self, document: &Document) -> Vec<TextRange> {
        let mut ranges = match self.cell_range(document) {
            Some(cells) => cells.ranges(document),
            None => vec![whole_rows(document, &self.range())],
        };
        ranges.extend(self.others.iter().map(|range| whole_rows(document, range)));
        ranges.sort_by(|one, two| one.start.cmp(&two.start));
        ranges
    }
}

impl CellRange {
    /// The text of each cell.
    pub fn ranges(&self, document: &Document) -> Vec<TextRange> {
        let Some(content) = document.story(self.story) else {
            return Vec::new();
        };
        let Some(table) = content.table(&self.table) else {
            return Vec::new();
        };
        let cell = |(row, cell): (usize, usize)| {
            let data = &table.rows[row].cells[cell];
            if data.props.continues_merge() {
                return None;
            }
            let first = content.first_in(&self.table.inside(row, cell, 0))?;
            let last = content.last_in(&self.table.inside(row, cell, data.blocks.len() - 1))?;
            let length = content.paragraph(&last)?.len();
            Some(TextRange {
                start: Position::new(self.story, first, 0),
                end: Position::new(self.story, last, length),
            })
        };
        self.cells(table).into_iter().filter_map(cell).collect()
    }
}

/// The last row of the cell in a row, which can go on over the rows below.
fn last_merged(table: &Table, row: usize, column: usize) -> usize {
    let continues = |row: &usize| {
        let mut start = table.column_of(*row, 0);
        table.rows[*row].cells.iter().any(|cell| {
            let found = start == column && cell.props.continues_merge();
            start += cell.props.span();
            found
        })
    };
    (row + 1..table.rows.len())
        .take_while(continues)
        .last()
        .unwrap_or(row)
}

/// A range that begins or ends in a table the other end is not in, with the whole rows.
pub(crate) fn whole_rows(document: &Document, range: &TextRange) -> TextRange {
    let Some(content) = document.story(range.start.story) else {
        return range.clone();
    };
    let (start, end) = (&range.start.path, &range.end.path);
    // The level at which both are blocks of the same story or cell.
    let same = start
        .steps
        .iter()
        .zip(&end.steps)
        .take_while(|(one, two)| (one.row, one.cell, one.block) == (two.row, two.cell, two.block))
        .count();
    let depth = if start.block != end.block {
        0
    } else {
        match (start.steps.get(same), end.steps.get(same)) {
            (Some(one), Some(two)) if (one.row, one.cell) == (two.row, two.cell) => same + 1,
            // In different cells of one table, or in the same paragraph.
            _ => return range.clone(),
        }
    };
    let mut whole = range.clone();
    if start.steps.len() > depth {
        let table = start.at_depth(depth);
        let row = start.steps[depth].row as usize;
        if let Some(path) = content.first_in(&table.inside(row, 0, 0)) {
            whole.start = Position::new(range.start.story, path, 0);
        }
    }
    if end.steps.len() > depth {
        let table = end.at_depth(depth);
        let row = end.steps[depth].row as usize;
        let last = content.table(&table).and_then(|data| {
            let cell = data.rows[row].cells.len().checked_sub(1)?;
            let block = data.rows[row].cells[cell].blocks.len().checked_sub(1)?;
            content.last_in(&table.inside(row, cell, block))
        });
        if let Some(path) = last {
            let length = content.paragraph(&path).map_or(0, Paragraph::len);
            whole.end = Position::new(range.end.story, path, length);
        }
    }
    whole
}
