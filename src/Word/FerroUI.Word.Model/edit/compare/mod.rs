//! Comparing two versions of a document. The result is the new one, with what changed since the
//! old one as tracked changes.

mod diff;
mod pairs;
mod tokens;
mod write;

#[cfg(test)]
mod tests;

use super::import::Importer;
use crate::content::*;
use crate::props::*;
use crate::{Comment, Document, Str, StyleKind};
use diff::alike;
use pairs::{align, Pairs};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;
use tokens::{Blind, Keys};

/// How two documents are compared. By default everything counts.
#[derive(Clone, Debug)]
pub struct CompareSettings {
    /// Who the changes are by, and when they were made.
    pub author: Author,
    /// Changes are parts of words, and not whole words.
    pub by_characters: bool,
    /// Paragraphs that are at another place are marked as moved.
    pub moves: bool,
    /// The looks of text, paragraphs, tables and sections.
    pub formatting: bool,
    /// Whether letters are capital.
    pub case: bool,
    /// How many spaces there are.
    pub spaces: bool,
    pub tables: bool,
    pub fields: bool,
    /// Headers and footers.
    pub headers: bool,
    /// Footnotes and endnotes.
    pub notes: bool,
    /// The text in text boxes.
    pub boxes: bool,
}

impl Default for CompareSettings {
    fn default() -> Self {
        Self {
            author: Author::default(),
            by_characters: false,
            moves: true,
            formatting: true,
            case: true,
            spaces: true,
            tables: true,
            fields: true,
            headers: true,
            notes: true,
            boxes: true,
        }
    }
}

impl Document {
    /// The revised document with what changed since the original one as tracked changes. Accepting
    /// them gives the revised document, and rejecting them the content of the original one.
    /// Changes that are tracked in one of the documents count as accepted.
    pub fn compare(original: &Self, revised: &Self, options: &CompareSettings) -> Self {
        let (mut old, mut new) = (original.clone(), revised.clone());
        old.accept_changes();
        new.accept_changes();
        Self::compared(&old, new, options, false)
    }

    /// One document with the tracked changes and the comments of two people who each changed a
    /// copy of it. Where the copies differ without a tracked change, that is one of the author
    /// of the options.
    pub fn combine(original: &Self, revised: &Self, options: &CompareSettings) -> Self {
        Self::compared(original, revised.clone(), options, true)
    }

    fn compared(old: &Self, new: Self, options: &CompareSettings, combines: bool) -> Self {
        let mut result = new;
        let common = if combines {
            old.common_comments(&result)
        } else {
            FxHashSet::default()
        };
        let mut importer = Importer::new(old, &mut result, false);
        importer.know_same_names();
        let mut comparison = Comparing {
            original: old,
            importer,
            options,
            combines,
            common,
            keys: Keys::new(Blind {
                case: !options.case,
                spaces: !options.spaces,
                fields: !options.fields,
                by_characters: options.by_characters,
                by_revisions: combines,
            }),
            tables: 0,
            moves: 0,
            stories: vec![(StoryId::BODY, StoryId::BODY)],
            looks: FxHashMap::default(),
            wraps: FxHashMap::default(),
        };
        comparison.last_sections();
        comparison.run();
        result
    }

    /// The comments that another version of the document has, too.
    fn common_comments(&self, other: &Self) -> FxHashSet<u32> {
        let text = |document: &Self, comment: &Comment| {
            let mut text = String::new();
            if let Some(story) = document.story(comment.story) {
                story.visit_paragraphs(&mut |paragraph| {
                    text.push_str(&paragraph.plain_text());
                    text.push('\n');
                });
            }
            (comment.author.clone(), text)
        };
        let known: FxHashSet<_> = other.comments.iter().map(|one| text(other, one)).collect();
        let common = self
            .comments
            .iter()
            .filter(|one| known.contains(&text(self, one)));
        common.map(|comment| comment.id).collect()
    }
}

/// Least part of the words that two tables, or two rows, have in common to be the same one.
const MIN_ALIKE: f64 = 0.25;

struct Comparing<'d> {
    original: &'d Document,
    /// Has the result, which starts as the revised document.
    importer: Importer<'d>,
    options: &'d CompareSettings,
    /// The tracked changes of both documents stay.
    combines: bool,
    /// The comments of the original document that are in the other one, too.
    common: FxHashSet<u32>,
    keys: Keys,
    /// The number of the last table, and of the last move.
    tables: u32,
    moves: u32,
    /// Stories that are still to be compared.
    stories: Vec<(StoryId, StoryId)>,
    /// The looks of text that are known, by both versions of them.
    looks: FxHashMap<(usize, usize), KnownLook>,
    wraps: FxHashMap<(usize, Revision), Wrapped>,
}

/// What a change is around, and the change around it.
type Wrapped = (Option<Arc<Wrap>>, Arc<Wrap>);

/// The two versions, and the new one with its change.
type KnownLook = (Arc<RunProps>, Arc<RunProps>, Arc<RunProps>);

impl Comparing<'_> {
    fn run(&mut self) {
        let mut seen = FxHashSet::default();
        while let Some((old, new)) = self.stories.pop() {
            if !seen.insert(new) {
                continue;
            }
            let Some(old) = self.original.story(old) else {
                continue;
            };
            let Some(story) = self.importer.target.story(new).cloned() else {
                continue;
            };
            let blocks = self.blocks(&old.blocks, &story.blocks);
            if !are_same(&blocks, &story.blocks) {
                let kind = story.kind;
                let story = Arc::new(Story { kind, blocks });
                self.importer.target.set_story(new, story);
            }
        }
    }

    fn revision(&self, kind: RevisionKind) -> Revision {
        Revision {
            kind,
            author: self.options.author.clone(),
        }
    }

    /// The blocks of a story or a cell, with their changes.
    fn blocks(&mut self, old: &[Arc<Block>], new: &[Arc<Block>]) -> Vec<Arc<Block>> {
        let (tables, new_tables) = self.number_tables(old, new);
        let old_side = self.keys.tokens(self.original, old, &tables);
        let new_side = self.keys.tokens(self.importer.target, new, &new_tables);
        let pairs = Pairs::between(&mut self.keys, &old_side, &new_side);
        write::Writer::new(self, (old, &old_side), (new, &new_side), &pairs).write()
    }

    /// Numbers for the tables of two stories. Those that are versions of the same table have the
    /// same one.
    fn number_tables(&mut self, old: &[Arc<Block>], new: &[Arc<Block>]) -> (Vec<u32>, Vec<u32>) {
        let mut bags = |blocks: &[Arc<Block>]| -> Vec<Vec<u32>> {
            let tables = blocks
                .iter()
                .filter(|block| matches!(***block, Block::Table(_)));
            tables
                .map(|block| self.keys.bag(std::slice::from_ref(block)))
                .collect()
        };
        let (bags, new_bags) = (bags(old), bags(new));
        let (mut numbers, mut new_numbers) = (vec![0; bags.len()], vec![0; new_bags.len()]);
        if bags.is_empty() && new_bags.is_empty() {
            return (numbers, new_numbers);
        }
        let (keys, new_keys) = (self.keys.of_bags(&bags), self.keys.of_bags(&new_bags));
        let lines = align(&keys, &new_keys, MIN_ALIKE, |at, other| {
            alike(&bags[at], &new_bags[other])
        });
        for (at, other) in lines {
            self.tables += 1;
            if let Some(at) = at {
                numbers[at] = self.tables;
            }
            if let Some(other) = other {
                new_numbers[other] = self.tables;
            }
        }
        (numbers, new_numbers)
    }

    /// A table with its changes, by rows and the text in cells.
    fn table(&mut self, old: &Table, new: &Arc<Block>) -> Arc<Block> {
        let Block::Table(table) = &**new else {
            return new.clone();
        };
        if !self.options.tables {
            return new.clone();
        }
        let mut bags = |table: &Table| -> Vec<Vec<u32>> {
            let of_row = |row: &Arc<Row>| {
                let mut bag: Vec<u32> = Vec::new();
                for cell in &row.cells {
                    bag.extend(self.keys.bag(&cell.blocks));
                }
                bag.sort_unstable();
                bag
            };
            table.rows.iter().map(of_row).collect()
        };
        let (bags, new_bags) = (bags(old), bags(table));
        let (keys, new_keys) = (self.keys.of_bags(&bags), self.keys.of_bags(&new_bags));
        let fits =
            |at: usize, other: usize| old.rows[at].cells.len() == table.rows[other].cells.len();
        let lines = align(&keys, &new_keys, MIN_ALIKE, |at, other| {
            if fits(at, other) {
                alike(&bags[at], &new_bags[other])
            } else {
                0.0
            }
        });
        let lines = join_lonely(lines, &fits);
        let mut rows = Vec::with_capacity(lines.len());
        for (at, other) in lines {
            let (at, other) = (at.map(|at| &old.rows[at]), other.map(|at| &table.rows[at]));
            match (at, other) {
                (Some(row), Some(new)) if row.cells.len() == new.cells.len() => {
                    rows.push(self.row(row, new));
                }
                (row, new) => {
                    rows.extend(row.map(|row| self.lonely_row(row, RevisionKind::Deleted)));
                    rows.extend(new.map(|row| self.lonely_row(row, RevisionKind::Inserted)));
                }
            }
        }
        let props = self.table_props(&old.props, &table.props);
        let same_rows = rows.len() == table.rows.len()
            && rows
                .iter()
                .zip(&table.rows)
                .all(|(one, other)| Arc::ptr_eq(one, other));
        if same_rows && Arc::ptr_eq(&props, &table.props) {
            return new.clone();
        }
        Arc::new(Block::Table(Table {
            props,
            grid: table.grid.clone(),
            rows,
            wrap: table.wrap.clone(),
        }))
    }

    /// A row that is only in one of the tables.
    fn lonely_row(&mut self, row: &Arc<Row>, kind: RevisionKind) -> Arc<Row> {
        let mut table = [Arc::new(Block::Table(Table {
            rows: vec![row.clone()],
            ..Table::default()
        }))];
        if kind.removes() {
            table = [self.imported(&table[0])];
        }
        super::fragment::mark_revised(&mut table, &self.revision(kind), self.combines);
        match &*table[0] {
            Block::Table(table) => table.rows[0].clone(),
            _ => row.clone(),
        }
    }

    /// A copy of a block of the original document, without what other parts of it refer to.
    fn imported(&mut self, block: &Arc<Block>) -> Arc<Block> {
        let combines = self.combines;
        let mut block = [block.clone()];
        super::fragment::change_paragraphs(&mut block, &mut |paragraph| {
            paragraph.points.clear();
            paragraph.section = None;
            paragraph.wrap = None;
            let comments: Vec<usize> = paragraph
                .spans()
                .filter(|(_, run)| write::is_comment(run))
                .map(|(start, _)| start)
                .collect();
            for start in comments.into_iter().rev() {
                paragraph.remove(start..start + 1);
            }
            for run in &mut paragraph.runs {
                run.wrap = write::only_links(run.wrap.take(), combines);
            }
        });
        self.importer.blocks(&block).swap_remove(0)
    }

    fn row(&mut self, old: &Row, new: &Arc<Row>) -> Arc<Row> {
        let mut props = if self.options.formatting && differs(&old.props, &new.props) {
            let mut before = old.props.clone();
            if before.inserted.is_some() || before.deleted.is_some() {
                let before = Arc::make_mut(&mut before);
                before.inserted = None;
                before.deleted = None;
            }
            Arc::new(RowProps {
                change: Some(self.change(before)),
                ..(*new.props).clone()
            })
        } else {
            new.props.clone()
        };
        let is_changed = |row: &Row| row.props.inserted.is_some() || row.props.deleted.is_some();
        if self.combines && is_changed(old) && !is_changed(new) {
            let props = Arc::make_mut(&mut props);
            props.inserted.clone_from(&old.props.inserted);
            props.deleted.clone_from(&old.props.deleted);
        }
        let pairs = old.cells.iter().zip(&new.cells);
        let cells: Vec<Arc<Cell>> = pairs.map(|(old, new)| self.cell(old, new)).collect();
        let same = cells.iter().zip(&new.cells);
        if Arc::ptr_eq(&props, &new.props) && same.into_iter().all(|(a, b)| Arc::ptr_eq(a, b)) {
            return new.clone();
        }
        Arc::new(Row {
            props,
            cells,
            ..(**new).clone()
        })
    }

    fn cell(&mut self, old: &Cell, new: &Arc<Cell>) -> Arc<Cell> {
        let blocks = self.blocks(&old.blocks, &new.blocks);
        let is_formatted = self.options.formatting && differs(&old.props, &new.props);
        if !is_formatted && are_same(&blocks, &new.blocks) {
            return new.clone();
        }
        let mut props = new.props.clone();
        if is_formatted {
            let change = self.change(old.props.clone());
            Arc::make_mut(&mut props).change = Some(change);
        }
        Arc::new(Cell {
            props,
            blocks,
            wrap: new.wrap.clone(),
        })
    }

    fn change<P>(&self, old: Arc<P>) -> Arc<PropertyChange<P>> {
        Arc::new(PropertyChange {
            author: self.options.author.clone(),
            old,
        })
    }

    // ----- Looks -----

    /// A style that has to be named: not the one that counts without a name.
    fn named(&self, style: Option<&Str>, kind: StyleKind) -> Option<Str> {
        let default = self.importer.target.styles.default_style(kind);
        let id = default.map(|style| &style.id);
        style.filter(|style| Some(*style) != id).cloned()
    }

    /// The looks when they are the same in both versions, or when one of them has a tracked change
    /// of them already. Nothing when they differ.
    fn both<P: PartialEq>(
        &self,
        old: &Arc<P>,
        new: &Arc<P>,
        old_change: &Option<Arc<PropertyChange<P>>>,
        new_change: &Option<Arc<PropertyChange<P>>>,
        plain: &dyn Fn(&P) -> P,
    ) -> Option<Arc<P>> {
        if !differs(old, new) || plain(old) == plain(new) || new_change.is_some() {
            return Some(new.clone());
        }
        // Only the old version has changed them.
        let before = &old_change.as_ref()?.old;
        (plain(before) == plain(new)).then(|| old.clone())
    }

    fn table_props(&mut self, old: &Arc<TableProps>, new: &Arc<TableProps>) -> Arc<TableProps> {
        if !self.options.formatting {
            return new.clone();
        }
        let old = self.importer.table_props(old);
        let plain = |props: &TableProps| TableProps {
            style: self.named(props.style.as_ref(), StyleKind::Table),
            ..props.clone()
        };
        if let Some(both) = self.both(&old, new, &old.change, &new.change, &plain) {
            return both;
        }
        Arc::new(TableProps {
            change: Some(self.change(old)),
            ..(**new).clone()
        })
    }

    fn paragraph_props(
        &mut self,
        old: &Arc<ParagraphProps>,
        new: &Arc<ParagraphProps>,
    ) -> Arc<ParagraphProps> {
        if !self.options.formatting {
            return new.clone();
        }
        let old = self.importer.paragraph_props(old);
        let plain = |props: &ParagraphProps| ParagraphProps {
            style: self.named(props.style.as_ref(), StyleKind::Paragraph),
            ..props.clone()
        };
        if let Some(both) = self.both(&old, new, &old.change, &new.change, &plain) {
            return both;
        }
        Arc::new(ParagraphProps {
            change: Some(self.change(old)),
            ..(**new).clone()
        })
    }

    fn run_props(&mut self, old: &Arc<RunProps>, new: &Arc<RunProps>) -> Arc<RunProps> {
        if !self.options.formatting {
            return new.clone();
        }
        let key = (Arc::as_ptr(old) as usize, Arc::as_ptr(new) as usize);
        if let Some((_, _, known)) = self.looks.get(&key) {
            return known.clone();
        }
        let before = self.importer.run_props(old);
        // The language that text is checked in is not seen.
        let plain = |props: &RunProps| RunProps {
            language: None,
            language_east_asia: None,
            language_complex: None,
            no_proof: None,
            style: self.named(props.style.as_ref(), StyleKind::Character),
            ..props.clone()
        };
        let both = self.both(&before, new, &before.change, &new.change, &plain);
        let made = both.unwrap_or_else(|| {
            Arc::new(RunProps {
                change: Some(self.change(before)),
                ..(**new).clone()
            })
        });
        let known = (old.clone(), new.clone(), made.clone());
        self.looks.insert(key, known);
        made
    }

    /// A section with its change. Its headers and footers are compared, too.
    fn section(&mut self, old: &SectionProps, new: &Arc<SectionProps>) -> Arc<SectionProps> {
        if self.options.headers {
            for header in new.headers.iter().flatten() {
                let same =
                    |other: &&HeaderRef| (other.footer, other.kind) == (header.footer, header.kind);
                if let Some(old) = old.headers.iter().flatten().find(same) {
                    self.stories.push((old.story, header.story));
                }
            }
        }
        let without_headers = |section: &SectionProps| SectionProps {
            headers: None,
            ..section.clone()
        };
        let old = without_headers(old);
        if !self.options.formatting || old == without_headers(new) {
            return new.clone();
        }
        Arc::new(SectionProps {
            change: Some(self.change(Arc::new(old))),
            ..(**new).clone()
        })
    }

    /// The text in both versions of a note or a shape is still to be compared.
    fn pair_stories(&mut self, old: &Object, new: &Object) {
        match (old, new) {
            (Object::Note { story: old, .. }, Object::Note { story: new, .. }) => {
                if self.options.notes {
                    self.stories.push((*old, *new));
                }
            }
            (Object::Drawing(old), Object::Drawing(new)) if self.options.boxes => {
                let (old, new) = (&old.stories, &new.stories);
                if old.len() == new.len() {
                    let pairs = old.iter().copied().zip(new.iter().copied());
                    self.stories.extend(pairs);
                }
            }
            _ => {}
        }
    }

    fn last_sections(&mut self) {
        let new = self.importer.target.section.clone();
        let old = self.original.section.clone();
        self.importer.target.section = self.section(&old, &new);
    }
}

fn differs<P: PartialEq>(old: &Arc<P>, new: &Arc<P>) -> bool {
    !Arc::ptr_eq(old, new) && old != new
}

fn are_same(one: &[Arc<Block>], other: &[Arc<Block>]) -> bool {
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .all(|(one, other)| Arc::ptr_eq(one, other))
}

type Line = (Option<usize>, Option<usize>);

/// Puts rows together that have nothing in common, when there are as many in both tables between
/// two that have: what is in them was written anew.
fn join_lonely(lines: Vec<Line>, fits: &dyn Fn(usize, usize) -> bool) -> Vec<Line> {
    let mut joined = Vec::with_capacity(lines.len());
    let (mut old, mut new) = (Vec::new(), Vec::new());
    let flush = |old: &mut Vec<usize>, new: &mut Vec<usize>, joined: &mut Vec<Line>| {
        let pairs = || old.iter().copied().zip(new.iter().copied());
        if old.len() == new.len() && pairs().all(|(old, new)| fits(old, new)) {
            joined.extend(pairs().map(|(old, new)| (Some(old), Some(new))));
        } else {
            joined.extend(old.iter().map(|old| (Some(*old), None)));
            joined.extend(new.iter().map(|new| (None, Some(*new))));
        }
        old.clear();
        new.clear();
    };
    for line in lines {
        match line {
            (Some(at), None) => old.push(at),
            (None, Some(other)) => new.push(other),
            pair => {
                flush(&mut old, &mut new, &mut joined);
                joined.push(pair);
            }
        }
    }
    flush(&mut old, &mut new, &mut joined);
    joined
}

/// The name that connects both ends of a move.
fn move_name(number: u32) -> Str {
    format!("move{number}").into()
}
