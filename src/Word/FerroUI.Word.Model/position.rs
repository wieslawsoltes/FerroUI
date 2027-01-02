//! Places in a document: the way to a block through tables, and an offset in its text.

use crate::content::*;
use crate::Document;
use smallvec::SmallVec;
use std::sync::Arc;

/// From a table to a block in one of its cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Step {
    pub row: u32,
    pub cell: u32,
    pub block: u32,
}

/// The way to a block of a story. Ways compare in the order of the text.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Path {
    /// The index of the block in the story.
    pub block: u32,
    /// The way on through tables.
    pub steps: SmallVec<[Step; 1]>,
}

impl Path {
    pub fn top(block: usize) -> Self {
        Self {
            block: block as u32,
            steps: SmallVec::new(),
        }
    }

    /// The index of the block in the story or the cell it is in.
    pub fn index(&self) -> usize {
        self.steps.last().map_or(self.block, |step| step.block) as usize
    }

    /// The way to another block of the same story or cell.
    pub fn with_index(&self, index: usize) -> Self {
        let mut path = self.clone();
        match path.steps.last_mut() {
            Some(step) => step.block = index as u32,
            None => path.block = index as u32,
        }
        path
    }

    /// The way on to a block in a cell of the table this way leads to.
    pub fn inside(&self, row: usize, cell: usize, block: usize) -> Self {
        let mut path = self.clone();
        path.steps.push(Step {
            row: row as u32,
            cell: cell as u32,
            block: block as u32,
        });
        path
    }

    /// The table the block is in, with the row and the cell.
    pub fn table(&self) -> Option<(Self, usize, usize)> {
        let mut path = self.clone();
        let step = path.steps.pop()?;
        Some((path, step.row as usize, step.cell as usize))
    }

    /// The way to the block that holds this one at a depth: 0 is the block of the story.
    pub fn at_depth(&self, depth: usize) -> Self {
        Self {
            block: self.block,
            steps: self.steps[..depth.min(self.steps.len())].into(),
        }
    }

    /// Whether the block is the one of `other` or in it.
    pub fn is_in(&self, other: &Self) -> bool {
        self.block == other.block && self.steps.starts_with(&other.steps)
    }

    /// Whether both blocks are in the same story or cell.
    pub fn is_beside(&self, other: &Self) -> bool {
        match (self.steps.split_last(), other.steps.split_last()) {
            (None, None) => true,
            (Some((one, before)), Some((two, other_before))) => {
                self.block == other.block
                    && before == other_before
                    && (one.row, one.cell) == (two.row, two.cell)
            }
            _ => false,
        }
    }

    /// The innermost table that holds both blocks, when they are in different cells of it or one
    /// of them is beside it.
    pub fn common_table(&self, other: &Self) -> Option<Self> {
        if self.block != other.block {
            return None;
        }
        let same = self
            .steps
            .iter()
            .zip(&other.steps)
            .take_while(|(one, two)| one == two)
            .count();
        let (one, two) = (self.steps.get(same)?, other.steps.get(same)?);
        ((one.row, one.cell) != (two.row, two.cell)).then(|| self.at_depth(same))
    }
}

/// A place between two characters.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    pub story: StoryId,
    pub path: Path,
    /// UTF-16 units from the start of the paragraph.
    pub offset: u32,
}

impl Position {
    pub fn new(story: StoryId, path: Path, offset: usize) -> Self {
        Self {
            story,
            path,
            offset: offset as u32,
        }
    }

    pub fn with_offset(&self, offset: usize) -> Self {
        Self {
            offset: offset as u32,
            ..self.clone()
        }
    }
}

/// The text between two places of a story. The end is not before the start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextRange {
    pub start: Position,
    pub end: Position,
}

impl TextRange {
    /// The text between two places in any order.
    pub fn new(one: Position, other: Position) -> Self {
        debug_assert_eq!(one.story, other.story);
        if one <= other {
            Self {
                start: one,
                end: other,
            }
        } else {
            Self {
                start: other,
                end: one,
            }
        }
    }

    pub fn at(position: Position) -> Self {
        Self {
            start: position.clone(),
            end: position,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// The part of a paragraph that is in the range: the offsets, and whether its mark is too.
    pub fn in_paragraph(&self, path: &Path, length: usize) -> Option<(usize, usize, bool)> {
        if *path < self.start.path || *path > self.end.path {
            return None;
        }
        let start = if *path == self.start.path {
            (self.start.offset as usize).min(length)
        } else {
            0
        };
        if *path == self.end.path {
            Some((
                start,
                (self.end.offset as usize).clamp(start, length),
                false,
            ))
        } else {
            Some((start, length, true))
        }
    }
}

/// The blocks a way leads through at one level: those of the story or of a cell.
fn cell<'b>(blocks: &'b [Arc<Block>], block: u32, step: &Step) -> Option<&'b Vec<Arc<Block>>> {
    let table = blocks.get(block as usize)?.table()?;
    let cell = table
        .rows
        .get(step.row as usize)?
        .cells
        .get(step.cell as usize)?;
    Some(&cell.blocks)
}

/// The first or the last paragraph of a block, at the end of `path`.
fn edge(block: &Block, path: &Path, last: bool) -> Option<Path> {
    match block {
        Block::Paragraph(_) => Some(path.clone()),
        Block::Table(table) => {
            let search = |row: usize| {
                let cells = &table.rows[row].cells;
                let inner = |cell: usize| {
                    let cell_data = &cells[cell];
                    if cell_data.props.continues_merge() {
                        return None;
                    }
                    edge_of(&cell_data.blocks, last, &|block| {
                        path.inside(row, cell, block)
                    })
                };
                if last {
                    (0..cells.len()).rev().find_map(inner)
                } else {
                    (0..cells.len()).find_map(inner)
                }
            };
            if last {
                (0..table.rows.len()).rev().find_map(search)
            } else {
                (0..table.rows.len()).find_map(search)
            }
        }
        Block::Other(_) => None,
    }
}

fn edge_of(blocks: &[Arc<Block>], last: bool, path: &dyn Fn(usize) -> Path) -> Option<Path> {
    let inner = |index: usize| edge(&blocks[index], &path(index), last);
    if last {
        (0..blocks.len()).rev().find_map(inner)
    } else {
        (0..blocks.len()).find_map(inner)
    }
}

impl Story {
    /// The blocks that the block of a way is among: those of the story or of a cell.
    pub fn blocks_beside(&self, path: &Path) -> Option<&Vec<Arc<Block>>> {
        let mut blocks = &self.blocks;
        let mut block = path.block;
        for step in &path.steps {
            blocks = cell(blocks, block, step)?;
            block = step.block;
        }
        Some(blocks)
    }

    pub fn block(&self, path: &Path) -> Option<&Arc<Block>> {
        self.blocks_beside(path)?.get(path.index())
    }

    pub fn paragraph(&self, path: &Path) -> Option<&Paragraph> {
        self.block(path)?.paragraph()
    }

    pub fn table(&self, path: &Path) -> Option<&Table> {
        self.block(path)?.table()
    }

    /// The first paragraph.
    pub fn first(&self) -> Path {
        edge_of(&self.blocks, false, &Path::top).unwrap_or_default()
    }

    /// The last paragraph.
    pub fn last(&self) -> Path {
        edge_of(&self.blocks, true, &Path::top).unwrap_or_default()
    }

    /// The first paragraph of the block of a way, which can be a table.
    pub fn first_in(&self, path: &Path) -> Option<Path> {
        edge(self.block(path)?, path, false)
    }

    pub fn last_in(&self, path: &Path) -> Option<Path> {
        edge(self.block(path)?, path, true)
    }

    /// The paragraph after the block of a way, in the order of the text.
    pub fn next(&self, path: &Path) -> Option<Path> {
        self.neighbour(path, false)
    }

    /// The paragraph before the block of a way.
    pub fn previous(&self, path: &Path) -> Option<Path> {
        self.neighbour(path, true)
    }

    fn neighbour(&self, path: &Path, back: bool) -> Option<Path> {
        let mut path = path.clone();
        loop {
            let blocks = self.blocks_beside(&path)?;
            let index = path.index();
            let beside = |index: usize| edge(&blocks[index], &path.with_index(index), back);
            let found = if back {
                (0..index.min(blocks.len())).rev().find_map(beside)
            } else {
                (index + 1..blocks.len()).find_map(beside)
            };
            if found.is_some() {
                return found;
            }
            // On to the cell beside this one, or out of the table.
            let (table_path, row, cell) = path.table()?;
            let table = self.table(&table_path)?;
            let cells = table.rows.iter().enumerate().flat_map(|(row, data)| {
                data.cells
                    .iter()
                    .enumerate()
                    .map(move |(cell, data)| (row, cell, data))
            });
            let inside = |(row, cell, data): (usize, usize, &Arc<Cell>)| {
                if data.props.continues_merge() {
                    return None;
                }
                edge_of(&data.blocks, back, &|block| {
                    table_path.inside(row, cell, block)
                })
            };
            let found = if back {
                let before: Vec<_> = cells
                    .take_while(|(r, c, _)| (*r, *c) < (row, cell))
                    .collect();
                before.into_iter().rev().find_map(inside)
            } else {
                cells
                    .skip_while(|(r, c, _)| (*r, *c) <= (row, cell))
                    .find_map(inside)
            };
            if found.is_some() {
                return found;
            }
            path = table_path;
        }
    }

    /// The paragraphs from one way to another, both included.
    pub fn paragraphs<'s>(
        &'s self,
        from: &Path,
        to: &Path,
    ) -> impl Iterator<Item = (Path, &'s Paragraph)> + 's {
        let to = to.clone();
        let first = match self.paragraph(from) {
            Some(_) => Some(from.clone()),
            None => self.first_in(from).or_else(|| self.next(from)),
        };
        std::iter::successors(first, |path| self.next(path))
            .take_while(move |path| *path <= to)
            .filter_map(|path| {
                let paragraph = self.paragraph(&path)?;
                Some((path, paragraph))
            })
    }

    /// A way to a paragraph that is there, near to one that may have gone.
    pub fn nearest(&self, path: &Path) -> Path {
        let mut found = Path::top((path.block as usize).min(self.blocks.len().saturating_sub(1)));
        for step in &path.steps {
            let Some(table) = self.table(&found) else {
                break;
            };
            let row = (step.row as usize).min(table.rows.len().saturating_sub(1));
            let Some(cells) = table.rows.get(row).map(|row| &row.cells) else {
                break;
            };
            let cell = (step.cell as usize).min(cells.len().saturating_sub(1));
            let Some(blocks) = cells.get(cell).map(|cell| &cell.blocks) else {
                break;
            };
            let block = (step.block as usize).min(blocks.len().saturating_sub(1));
            found = found.inside(row, cell, block);
        }
        self.first_in(&found)
            .or_else(|| self.next(&found))
            .or_else(|| self.previous(&found))
            .unwrap_or_default()
    }

    /// The same place, or the nearest one that exists.
    pub fn valid(&self, position: &Position) -> Position {
        let path = self.nearest(&position.path);
        let length = self.paragraph(&path).map_or(0, Paragraph::len);
        let offset = if path == position.path {
            (position.offset as usize).min(length)
        } else {
            0
        };
        Position::new(position.story, path, offset)
    }
}

impl Document {
    /// The paragraph a position is in.
    pub fn paragraph(&self, position: &Position) -> Option<&Paragraph> {
        self.story(position.story)?.paragraph(&position.path)
    }

    pub fn start_of(&self, story: StoryId) -> Position {
        let path = self.story(story).map(|story| story.first());
        Position::new(story, path.unwrap_or_default(), 0)
    }

    pub fn end_of(&self, story: StoryId) -> Position {
        let Some(content) = self.story(story) else {
            return Position::new(story, Path::default(), 0);
        };
        let path = content.last();
        let length = content.paragraph(&path).map_or(0, Paragraph::len);
        Position::new(story, path, length)
    }

    /// The text of a range that can be read, with a line feed after each paragraph but the last.
    pub fn text_of(&self, range: &TextRange) -> String {
        let Some(story) = self.story(range.start.story) else {
            return String::new();
        };
        let mut text = String::new();
        for (path, paragraph) in story.paragraphs(&range.start.path, &range.end.path) {
            let Some((from, to, mark)) = range.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            if (from, to) == (0, paragraph.len()) {
                text.push_str(&paragraph.plain_text());
            } else {
                text.push_str(&paragraph.slice(from..to).plain_text());
            }
            if mark {
                text.push('\n');
            }
        }
        text
    }
}
