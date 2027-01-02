//! Tracked changes: what there is, and accepting or rejecting it.

use super::text::wrap_without;
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{Document, Path, Position, Str, TextRange};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// What a tracked change did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChangeKind {
    Inserted,
    Deleted,
    MovedFrom,
    MovedTo,
    Format,
    ParagraphFormat,
    SectionFormat,
    TableFormat,
    RowInserted,
    RowDeleted,
    CellInserted,
    CellDeleted,
}

impl ChangeKind {
    fn of(kind: RevisionKind) -> Self {
        match kind {
            RevisionKind::Inserted => Self::Inserted,
            RevisionKind::Deleted => Self::Deleted,
            RevisionKind::MovedFrom => Self::MovedFrom,
            RevisionKind::MovedTo => Self::MovedTo,
        }
    }
}

/// A tracked change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub author: Author,
    pub range: TextRange,
}

/// Which changes are meant.
#[derive(Clone, Debug, Default)]
pub struct ChangeFilter {
    /// Only those of this author.
    pub author: Option<Str>,
    /// Only insertions and deletions, or only formatting.
    pub formatting: Option<bool>,
}

impl ChangeFilter {
    fn has(&self, author: &Author, formatting: bool) -> bool {
        self.author.as_ref().is_none_or(|name| *name == author.name)
            && self.formatting.is_none_or(|wanted| wanted == formatting)
    }
}

/// Collects changes in the order of the text and joins those that go on.
#[derive(Default)]
struct Changes {
    found: Vec<Change>,
}

impl Changes {
    fn add(&mut self, kind: ChangeKind, author: &Author, start: Position, end: Position) {
        let goes_on = self.found.iter_mut().rev().take(4).find(|change| {
            change.kind == kind && change.author == *author && change.range.end == start
        });
        match goes_on {
            Some(change) => change.range.end = end,
            None => self.found.push(Change {
                kind,
                author: author.clone(),
                range: TextRange { start, end },
            }),
        }
    }

    fn blocks(&mut self, story: StoryId, blocks: &[Arc<Block>], at: &Path) {
        for (index, block) in blocks.iter().enumerate() {
            let path = at.with_index(index);
            match &**block {
                Block::Paragraph(paragraph) => {
                    let has_next = blocks
                        .get(index + 1)
                        .is_some_and(|block| block.paragraph().is_some());
                    self.paragraph(story, paragraph, &path, has_next);
                }
                Block::Table(table) => self.table(story, table, &path),
                Block::Other(_) => {}
            }
        }
    }

    fn paragraph(&mut self, story: StoryId, paragraph: &Paragraph, path: &Path, has_next: bool) {
        let place = |offset: usize| Position::new(story, path.clone(), offset);
        let behind = if has_next {
            Position::new(story, path.with_index(path.index() + 1), 0)
        } else {
            place(paragraph.len())
        };
        if let Some(change) = &paragraph.props.change {
            self.add(
                ChangeKind::ParagraphFormat,
                &change.author,
                place(0),
                behind.clone(),
            );
        }
        for (start, run) in paragraph.spans() {
            let end = start + run.length as usize;
            for revision in Wrap::revisions(run.wrap.as_ref()) {
                let kind = ChangeKind::of(revision.kind);
                self.add(kind, &revision.author, place(start), place(end));
            }
            if let Some(change) = &run.props.change {
                self.add(ChangeKind::Format, &change.author, place(start), place(end));
            }
        }
        for revision in &paragraph.mark_revisions {
            let kind = ChangeKind::of(revision.kind);
            self.add(
                kind,
                &revision.author,
                place(paragraph.len()),
                behind.clone(),
            );
        }
        if let Some(change) = &paragraph.mark.change {
            self.add(
                ChangeKind::Format,
                &change.author,
                place(paragraph.len()),
                behind.clone(),
            );
        }
        let section = paragraph.section.as_ref();
        if let Some(change) = section.and_then(|section| section.change.as_ref()) {
            let end = place(paragraph.len());
            self.add(ChangeKind::SectionFormat, &change.author, end.clone(), end);
        }
    }

    fn table(&mut self, story: StoryId, table: &Table, path: &Path) {
        let ends = |row: usize, first: usize, last: usize| {
            let start = Position::new(story, path.inside(row, first, 0), 0);
            let cell = table.rows[row].cells.get(last);
            let block = cell.map_or(0, |cell| cell.blocks.len().saturating_sub(1));
            let length = cell
                .and_then(|cell| cell.blocks.last()?.paragraph())
                .map_or(0, Paragraph::len);
            let end = Position::new(story, path.inside(row, last, block), length);
            (start, end)
        };
        if let (Some(change), false) = (&table.props.change, table.rows.is_empty()) {
            let (start, _) = ends(0, 0, 0);
            self.add(
                ChangeKind::TableFormat,
                &change.author,
                start.clone(),
                start,
            );
        }
        for (index, row) in table.rows.iter().enumerate() {
            let (start, end) = ends(index, 0, row.cells.len().saturating_sub(1));
            for (author, kind) in [
                (&row.props.inserted, ChangeKind::RowInserted),
                (&row.props.deleted, ChangeKind::RowDeleted),
                (
                    &row.props
                        .change
                        .as_ref()
                        .map(|change| change.author.clone()),
                    ChangeKind::TableFormat,
                ),
            ] {
                let Some(author) = author else { continue };
                // Rows one below the other are one change.
                let above = self
                    .found
                    .iter_mut()
                    .rev()
                    .find(|change| change.kind == kind);
                match above {
                    Some(above)
                        if index > 0
                            && above.author == *author
                            && above.range.end.path.table().is_some_and(|(table, row, _)| {
                                table == *path && row + 1 == index
                            }) =>
                    {
                        above.range.end = end.clone();
                    }
                    _ => self.found.push(Change {
                        kind,
                        author: author.clone(),
                        range: TextRange {
                            start: start.clone(),
                            end: end.clone(),
                        },
                    }),
                }
            }
            for (number, cell) in row.cells.iter().enumerate() {
                let (start, end) = ends(index, number, number);
                for (author, kind) in [
                    (&cell.props.inserted, ChangeKind::CellInserted),
                    (&cell.props.deleted, ChangeKind::CellDeleted),
                    (
                        &cell
                            .props
                            .change
                            .as_ref()
                            .map(|change| change.author.clone()),
                        ChangeKind::TableFormat,
                    ),
                ] {
                    if let Some(author) = author {
                        self.add(kind, author, start.clone(), end.clone());
                    }
                }
                self.blocks(story, &cell.blocks, &path.inside(index, number, 0));
            }
        }
    }
}

impl Document {
    /// The tracked changes in a story, in the order of the text.
    pub fn changes(&self, story: StoryId) -> Vec<Change> {
        let mut changes = Changes::default();
        if let Some(content) = self.story(story) {
            changes.blocks(story, &content.blocks, &Path::top(0));
        }
        if story == StoryId::BODY {
            if let Some(change) = &self.section.change {
                let end = self.end_of(story);
                changes.add(ChangeKind::SectionFormat, &change.author, end.clone(), end);
            }
        }
        changes.found
    }

    /// Everybody who has changes or comments in the document.
    pub fn reviewers(&self) -> Vec<Str> {
        let mut names: Vec<Str> = Vec::new();
        let mut add = |name: &Str| {
            if !names.contains(name) {
                names.push(name.clone());
            }
        };
        for story in self.shown_stories() {
            for change in self.changes(story) {
                add(&change.author.name);
            }
        }
        for comment in self.comments.iter() {
            add(&comment.author.name);
        }
        names
    }

    /// Takes all tracked changes into the text.
    pub(crate) fn accept_changes(&mut self) {
        let filter = ChangeFilter::default();
        let mut settle = Settle {
            accept: true,
            range: None,
            filter: &filter,
            wraps: FxHashMap::default(),
        };
        for id in self.shown_stories() {
            let Some(story) = self.story(id).cloned() else {
                continue;
            };
            if let Some(mut blocks) = settle.blocks(&story.blocks, &Path::top(0)) {
                if blocks.is_empty() {
                    blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
                }
                let kind = story.kind;
                self.set_story(id, Arc::new(Story { kind, blocks }));
            }
        }
        if self.section.change.is_some() {
            Arc::make_mut(&mut self.section).change = None;
        }
    }
}

/// Takes changes into the text, or out of it.
struct Settle<'f> {
    accept: bool,
    range: Option<&'f TextRange>,
    filter: &'f ChangeFilter,
    wraps: FxHashMap<usize, (Arc<Wrap>, Option<Arc<Wrap>>)>,
}

impl Settle<'_> {
    /// The properties after a change of them is settled.
    fn props<P: Clone>(
        &self,
        change: Option<&Arc<PropertyChange<P>>>,
        clear: impl FnOnce() -> P,
    ) -> Option<Arc<P>> {
        let change = change.filter(|change| self.filter.has(&change.author, true))?;
        Some(if self.accept {
            Arc::new(clear())
        } else {
            change.old.clone()
        })
    }

    fn is_meant(&self, revision: &Revision) -> bool {
        self.filter.has(&revision.author, false)
    }

    /// Whether what is in the revision goes.
    fn drops(&self, revision: &Revision) -> bool {
        self.is_meant(revision) && revision.kind.removes() == self.accept
    }

    /// Whether the range has a part of a block.
    fn touches(&self, first: &Path, behind: &Path) -> bool {
        self.range
            .is_none_or(|range| range.end.path >= *first && range.start.path < *behind)
    }

    fn wrap(&mut self, wrap: &Option<Arc<Wrap>>) -> Option<Arc<Wrap>> {
        let known = wrap.as_ref()?;
        let key = Arc::as_ptr(known) as usize;
        if let Some((_, new)) = self.wraps.get(&key) {
            return new.clone();
        }
        let new = wrap_without(
            wrap.clone(),
            &|kind| matches!(kind, WrapKind::Revision(revision) if self.is_meant(revision)),
        );
        self.wraps.insert(key, (known.clone(), new.clone()));
        new
    }

    /// The blocks with their changes settled, or nothing when they stay as they are.
    fn blocks(&mut self, blocks: &[Arc<Block>], at: &Path) -> Option<Vec<Arc<Block>>> {
        let mut settled: Vec<Arc<Block>> = Vec::with_capacity(blocks.len());
        let mut changed = false;
        // A paragraph that lost its mark and goes on with the next one.
        let mut open: Option<Paragraph> = None;
        for (index, block) in blocks.iter().enumerate() {
            let path = at.with_index(index);
            let touched = self.touches(&path, &at.with_index(index + 1));
            match &**block {
                Block::Paragraph(paragraph) => {
                    let (new, mark_gone) = if touched {
                        self.paragraph(paragraph, &path)
                    } else {
                        (None, false)
                    };
                    if new.is_none() && !mark_gone && open.is_none() {
                        settled.push(block.clone());
                        continue;
                    }
                    changed = true;
                    let mut paragraph = new.unwrap_or_else(|| paragraph.clone());
                    if let Some(mut first) = open.take() {
                        if self.accept && !first.is_empty() {
                            first.mark_revisions = std::mem::take(&mut paragraph.mark_revisions);
                            first.section = paragraph.section.take();
                            first.mark = paragraph.mark.clone();
                            first.append(paragraph);
                            paragraph = first;
                        } else {
                            paragraph.insert(0, &first);
                        }
                    }
                    let next = blocks.get(index + 1).map(|block| &**block);
                    match next {
                        Some(Block::Paragraph(_)) if mark_gone => open = Some(paragraph),
                        Some(_) if mark_gone && paragraph.is_empty() => {}
                        _ => {
                            if mark_gone {
                                // The last paragraph stays, whatever became of its mark.
                                paragraph.mark_revisions.clear();
                            }
                            settled.push(Arc::new(Block::Paragraph(paragraph)));
                        }
                    }
                }
                Block::Table(table) if touched => match self.table(table, &path) {
                    Some(table) => {
                        changed = true;
                        if !table.rows.is_empty() {
                            settled.push(Arc::new(Block::Table(table)));
                        }
                    }
                    None => settled.push(block.clone()),
                },
                _ => settled.push(block.clone()),
            }
        }
        changed.then_some(settled)
    }

    fn paragraph(&mut self, paragraph: &Paragraph, path: &Path) -> (Option<Paragraph>, bool) {
        let (from, to, mark) = match self.range {
            None => (0, paragraph.len(), true),
            Some(range) => match range.in_paragraph(path, paragraph.len()) {
                Some(part) => part,
                None => return (None, false),
            },
        };
        let has_moves = paragraph.points.iter().any(|point| {
            matches!(
                point.kind,
                PointKind::MoveStart { .. } | PointKind::MoveEnd { .. }
            )
        });
        let is_settled = !has_moves
            && paragraph.props.change.is_none()
            && paragraph.mark.change.is_none()
            && paragraph.mark_revisions.is_empty()
            && paragraph
                .section
                .as_ref()
                .is_none_or(|section| section.change.is_none())
            && paragraph.runs.iter().all(|run| {
                run.props.change.is_none() && Wrap::revisions(run.wrap.as_ref()).next().is_none()
            });
        if is_settled {
            return (None, false);
        }
        let mut new = paragraph.clone();
        let props = self.props(paragraph.props.change.as_ref(), || ParagraphProps {
            change: None,
            ..(*paragraph.props).clone()
        });
        new.props = props.unwrap_or(new.props);
        new.change_runs(from..to, &mut |run| {
            let dropped = Wrap::revisions(run.wrap.as_ref()).any(|revision| self.drops(revision));
            if !dropped {
                run.wrap = self.wrap(&run.wrap);
            }
            let props = self.props(run.props.change.as_ref(), || RunProps {
                change: None,
                ..(*run.props).clone()
            });
            if let Some(props) = props {
                run.props = props;
            }
        });
        let gone: Vec<_> = new
            .spans()
            .filter(|(start, run)| {
                *start >= from
                    && start + run.length as usize <= to
                    && Wrap::revisions(run.wrap.as_ref()).any(|revision| self.drops(revision))
            })
            .map(|(start, run)| start..start + run.length as usize)
            .collect();
        for span in gone.into_iter().rev() {
            new.points.retain(|point| {
                let at = point.offset as usize;
                let marks = matches!(
                    point.kind,
                    PointKind::CommentStart { .. } | PointKind::CommentEnd { .. }
                );
                !marks || at <= span.start || at >= span.end
            });
            new.remove(span);
        }
        if has_moves {
            let whole = self.range.is_none();
            new.points.retain(|point| match &point.kind {
                PointKind::MoveStart { author, .. } => !whole || !self.filter.has(author, false),
                PointKind::MoveEnd { .. } => !whole || self.filter.author.is_some(),
                _ => true,
            });
        }
        let mut mark_gone = false;
        if mark {
            mark_gone = new
                .mark_revisions
                .iter()
                .any(|revision| self.drops(revision));
            new.mark_revisions
                .retain(|revision| !self.is_meant(revision));
            let props = self.props(paragraph.mark.change.as_ref(), || RunProps {
                change: None,
                ..(*paragraph.mark).clone()
            });
            new.mark = props.unwrap_or(new.mark);
            if let Some(section) = &paragraph.section {
                let props = self.props(section.change.as_ref(), || SectionProps {
                    change: None,
                    ..(**section).clone()
                });
                new.section = props.or(new.section);
            }
        }
        (Some(new), mark_gone)
    }

    fn table(&mut self, table: &Table, path: &Path) -> Option<Table> {
        let mut new = table.clone();
        let mut changed = false;
        let props = self.props(table.props.change.as_ref(), || TableProps {
            change: None,
            ..(*table.props).clone()
        });
        if let Some(props) = props {
            new.props = props;
            changed = true;
        }
        let mut gone = Vec::new();
        for (index, row) in table.rows.iter().enumerate() {
            let first = path.inside(index, 0, 0);
            if !self.touches(&first, &path.inside(index + 1, 0, 0)) {
                continue;
            }
            match self.row(row, path, index) {
                Ok(None) => {}
                Ok(Some(row)) => {
                    new.rows[index] = Arc::new(row);
                    changed = true;
                }
                Err(Dropped) => {
                    gone.push(index);
                    changed = true;
                }
            }
        }
        for index in gone.into_iter().rev() {
            new.remove_row(index);
        }
        changed.then_some(new)
    }

    fn row(&mut self, row: &Row, table: &Path, index: usize) -> Result<Option<Row>, Dropped> {
        let meant = |author: &Option<Author>| {
            author
                .as_ref()
                .is_some_and(|author| self.filter.has(author, false))
        };
        let (inserted, deleted) = (meant(&row.props.inserted), meant(&row.props.deleted));
        if (deleted && self.accept) || (inserted && !self.accept) {
            return Err(Dropped);
        }
        let mut new = row.clone();
        let mut changed = false;
        let props = self.props(row.props.change.as_ref(), || RowProps {
            change: None,
            ..(*row.props).clone()
        });
        if let Some(props) = props {
            new.props = props;
            changed = true;
        }
        if inserted || deleted {
            let props = Arc::make_mut(&mut new.props);
            if inserted {
                props.inserted = None;
            }
            if deleted {
                props.deleted = None;
            }
            changed = true;
        }
        let mut gone = Vec::new();
        for (number, cell) in row.cells.iter().enumerate() {
            let first = table.inside(index, number, 0);
            if !self.touches(&first, &table.inside(index, number + 1, 0)) {
                continue;
            }
            let inserted = cell.props.inserted.as_ref();
            let deleted = cell.props.deleted.as_ref();
            let meant = |author: Option<&Author>| {
                author.is_some_and(|author| self.filter.has(author, false))
            };
            let (inserted, deleted) = (meant(inserted), meant(deleted));
            if (deleted && self.accept) || (inserted && !self.accept) {
                gone.push(number);
                changed = true;
                continue;
            }
            let props = self.props(cell.props.change.as_ref(), || CellProps {
                change: None,
                ..(*cell.props).clone()
            });
            let blocks = self.blocks(&cell.blocks, &first);
            if props.is_none() && blocks.is_none() && !inserted && !deleted {
                continue;
            }
            let mut copy = (**cell).clone();
            copy.props = props.unwrap_or(copy.props);
            copy.blocks = blocks.unwrap_or(copy.blocks);
            if inserted || deleted {
                let props = Arc::make_mut(&mut copy.props);
                props.inserted = None;
                props.deleted = None;
            }
            new.cells[number] = Arc::new(copy);
            changed = true;
        }
        for number in gone.into_iter().rev() {
            new.cells.remove(number);
        }
        if new.cells.is_empty() {
            return Err(Dropped);
        }
        Ok(changed.then_some(new))
    }
}

/// The row goes as a whole.
struct Dropped;

impl Editor {
    /// Turns the tracking of changes on or off.
    pub fn set_tracking(&mut self, on: bool) -> bool {
        if self.read_only || self.document.settings.track_revisions() == on {
            return false;
        }
        self.change(Action::Settings, |editor| {
            Arc::make_mut(&mut editor.document.settings).set_flag("trackRevisions", on);
        });
        true
    }

    /// Whether there are changes in the selection or at the caret.
    pub fn has_change_here(&self) -> bool {
        let range = self.selection.range();
        let changes = self.document.changes(range.start.story);
        changes
            .iter()
            .any(|change| change.range.start <= range.end && range.start <= change.range.end)
    }

    /// Accepts or rejects the changes that the selection touches, or the one at the caret.
    pub fn settle_selected(&mut self, accept: bool) -> bool {
        let mut range = self.selection.range();
        if range.is_empty() {
            let changes = self.document.changes(range.start.story);
            let around = |change: &&Change| {
                change.range.start <= range.start && range.start <= change.range.end
            };
            // Text goes before formatting: the key for it can be used again.
            let formats = |change: &&Change| {
                matches!(
                    change.kind,
                    ChangeKind::Format | ChangeKind::ParagraphFormat | ChangeKind::SectionFormat
                )
            };
            let change = changes
                .iter()
                .filter(around)
                .min_by_key(|change| formats(change));
            let Some(change) = change else { return false };
            range = change.range.clone();
        }
        self.settle(accept, Some(&range), &ChangeFilter::default())
    }

    /// Accepts or rejects all changes of the document that the filter has.
    pub fn settle_all(&mut self, accept: bool, filter: &ChangeFilter) -> bool {
        self.settle(accept, None, filter)
    }

    /// Accepts or rejects the changes of a range, or all of them.
    pub fn settle(
        &mut self,
        accept: bool,
        range: Option<&TextRange>,
        filter: &ChangeFilter,
    ) -> bool {
        if self.read_only || self.protection() != crate::ProtectionKind::None {
            return false;
        }
        let stories = match range {
            Some(range) => vec![range.start.story],
            None => self.document.shown_stories(),
        };
        let whole = range.map(|range| self.whole(range));
        let mut settle = Settle {
            accept,
            range: whole.as_ref(),
            filter,
            wraps: FxHashMap::default(),
        };
        let mut new: Vec<(StoryId, Vec<Arc<Block>>)> = Vec::new();
        for story in stories {
            let Some(content) = self.document.story(story) else {
                continue;
            };
            if let Some(blocks) = settle.blocks(&content.blocks, &Path::top(0)) {
                new.push((story, blocks));
            }
        }
        let at_end = whole
            .as_ref()
            .is_none_or(|range| range.end == self.document.end_of(StoryId::BODY));
        let section = settle
            .props(self.document.section.change.as_ref(), || SectionProps {
                change: None,
                ..(*self.document.section).clone()
            })
            .filter(|_| at_end);
        if new.is_empty() && section.is_none() {
            return false;
        }
        self.change(Action::Revision, |editor| {
            for (story, blocks) in new {
                editor.replace_changed(story, blocks);
            }
            if let Some(section) = section {
                editor.document.section = section;
            }
            if let Some(range) = range {
                editor.selection = Selection::at(range.start.clone());
            }
        });
        true
    }

    /// Replaces the blocks of a story that are not the same any more.
    pub(crate) fn replace_changed(&mut self, story: StoryId, mut blocks: Vec<Arc<Block>>) {
        let Some(old) = self.document.story(story).map(|story| &story.blocks) else {
            return;
        };
        if blocks.is_empty() {
            blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
        }
        let start = old
            .iter()
            .zip(&blocks)
            .take_while(|(old, new)| Arc::ptr_eq(old, new))
            .count();
        let end = old[start..]
            .iter()
            .rev()
            .zip(blocks[start..].iter().rev())
            .take_while(|(old, new)| Arc::ptr_eq(old, new))
            .count();
        let count = old.len() - start - end;
        let behind = blocks.len() - end;
        let new = blocks.drain(start..behind).collect();
        self.replace_blocks(story, &Path::top(start), count, new);
    }

    /// Selects the next or the previous change, going on in other stories and around the end.
    pub fn go_to_change(&mut self, forward: bool) -> Option<Change> {
        let selected = self.selection.range();
        let mut stories = self.document.shown_stories();
        let at = stories
            .iter()
            .position(|story| *story == selected.start.story)
            .unwrap_or(0);
        stories.rotate_left(at);
        if !forward {
            stories[1..].reverse();
        }
        let mut first = None;
        for (index, story) in stories.iter().enumerate() {
            let changes = self.document.changes(*story);
            let found = match (index, forward) {
                (0, true) => {
                    first = changes.first().cloned();
                    changes
                        .iter()
                        .filter(|change| change.range != selected)
                        .find(|change| {
                            change.range.start >= selected.end
                                || (selected.is_empty() && change.range.start >= selected.start)
                        })
                }
                (0, false) => {
                    first = changes.last().cloned();
                    changes
                        .iter()
                        .rev()
                        .filter(|change| change.range != selected)
                        .find(|change| change.range.end <= selected.start)
                }
                (_, true) => changes.first(),
                (_, false) => changes.last(),
            };
            if let Some(change) = found {
                let change = change.clone();
                self.select_range(change.range.clone());
                return Some(change);
            }
        }
        let change = first?;
        self.select_range(change.range.clone());
        Some(change)
    }
}
