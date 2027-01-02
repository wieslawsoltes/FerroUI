//! Editing: a document with a selection and a history.
//!
//! [`Editor`] owns the [`Document`]. A command changes it in one [`Step`] that can be undone. The
//! change itself is kept as the blocks that were replaced, so a step costs what it touched and
//! not what the document is long.
//!
//! The editor does not know the lines and pages. Where a command needs them (the place of the
//! caret one line up, the number of a page in a table of contents) the caller passes what the
//! layout found.

mod accessible;
mod arrange;
mod asian;
mod authorities;
mod background;
mod building;
mod calculate;
mod case;
mod chart;
mod chunks;
mod comment;
mod compare;
mod control;
mod convert;
mod data;
mod design;
mod diagram;
mod draw_table;
mod embedded;
mod equation;
mod fields;
mod find;
mod form;
mod format;
pub(crate) mod fragment;
mod gesture;
mod group;
mod guard;
mod history;
mod import;
mod ink;
mod inspect;
mod items;
mod links;
mod list;
mod mailings;
mod member;
mod merge;
pub(crate) mod object;
mod outline;
mod paragraph;
mod places;
mod proof;
mod refs;
mod review;
mod section;
mod selection;
mod shape_text;
mod sources;
mod stats;
mod styles;
mod table;
mod table_place;
mod text;
mod toc;
mod update;

#[cfg(test)]
mod tests;

pub use accessible::{contrast, AccessibilityIssue, IssueKind, IssueLevel, Mend};
pub use asian::{
    CombinedText, EnclosedText, Enclosure, PhoneticAlignment, PhoneticGuide, PhoneticWord,
};
pub use authorities::{AuthorityOptions, AUTHORITIES};
pub use background::{
    GradientDirection, GradientOrder, PageFill, PageGradient, PagePattern, PagePicture,
};
pub use building::PropertyPrompt;
pub use case::Case;
pub use compare::CompareSettings;
pub use control::PlacedControl;
pub use convert::{DropCapLook, Separator, SortKey, SortKind};
pub use design::{ParagraphSpacing, StyleSet};
pub use diagram::DiagramParts;
pub use draw_table::DrawnLine;
pub use embedded::ObjectInfo;
pub use fields::Field;
pub use find::{Found, Replacement, Search};
pub use form::PlacedForm;
pub use format::{next_size, Format, Toggle};
pub use fragment::{Fragment, PasteMode};
pub use history::Action;
pub use ink::MOST_STROKES;
pub use inspect::Personal;
pub use list::Outline;
pub use mailings::{Envelope, EnvelopeSize, LabelSheet, ENVELOPES, LABEL_SHEETS};
pub use member::{Member, MemberPath};
pub use merge::merge_field_code;
pub use object::{lies_across, Corner, ObjectOrder, Picture, ShapeLook};
pub use outline::Heading;
pub use places::PlaceKind;
pub use proof::ProofText;
pub use refs::{is_bookmark_name, Bookmark, Caption, Shown, Target, TargetKind};
pub use review::{Change, ChangeFilter, ChangeKind};
pub use section::{PageNumberPlace, PictureWatermark, SectionScope, Watermark};
pub use selection::{CellRange, Selection};
pub use stats::{Counter, Statistics};
pub(crate) use table::cell_text;
pub use table::{Shift, Side};
pub use toc::{ContentsOptions, IndexOptions};
pub use update::{FieldSource, FieldUpdate, NoSource};

use crate::content::*;
use crate::dates::{DateNames, English};
use crate::props::*;
use crate::resolve::Resolver;
use crate::{Document, Path, Position, Step, Str, TextRange};
use history::{Head, History, Record, Splice};
use std::any::Any;
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT: AtomicU64 = AtomicU64::new(1);

/// Where the time of a tracked change comes from: W3CDTF text such as `2024-05-01T10:30:00Z`.
pub type Clock = Box<dyn Fn() -> Option<Str>>;

/// A document that is edited.
pub struct Editor {
    document: Document,
    selection: Selection,
    history: History,
    open: Option<Record>,
    depth: u32,
    /// The format the next typed text has, when it is not the one of the text at the caret.
    typing: Option<Arc<RunProps>>,
    /// The end of a content control, when what is put there goes behind the control and not into
    /// it.
    behind: Option<Position>,
    resolver: Option<Resolver>,
    matches: Option<find::Matches>,
    gesture: Option<gesture::Gesture>,
    version: u64,
    /// Above 0 while changes are made that are never tracked.
    untracked: u32,
    /// A number no other editor of the program has.
    origin: u64,
    /// The name tracked changes and comments carry.
    pub author: Str,
    pub initials: Str,
    pub clock: Clock,
    /// The names of months and days in date controls.
    pub names: Rc<dyn DateNames>,
    /// Typed text takes the place of the text behind the caret.
    pub overtype: bool,
    /// The document cannot be changed, whatever its protection says.
    pub read_only: bool,
    /// What the program keeps with the editor for its own use, such as which part of a selected
    /// chart is meant. It is not in the history.
    pub attached: Option<Rc<dyn Any>>,
}

impl Editor {
    pub fn new(document: Document) -> Self {
        let selection = Selection::at(document.start_of(StoryId::BODY));
        Self {
            document,
            selection,
            history: History::default(),
            open: None,
            depth: 0,
            typing: None,
            behind: None,
            resolver: None,
            matches: None,
            gesture: None,
            version: 0,
            untracked: 0,
            origin: NEXT.fetch_add(1, Ordering::Relaxed),
            author: Str::default(),
            initials: Str::default(),
            clock: Box::new(|| None),
            names: Rc::new(English),
            overtype: false,
            read_only: false,
            attached: None,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The document without the editor.
    pub fn into_document(self) -> Document {
        self.document
    }

    /// A number that grows with every change of the document.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The effective properties of the text. Made anew when the styles or the lists change.
    pub fn resolver(&mut self) -> &Resolver {
        let document = &self.document;
        if self
            .resolver
            .as_ref()
            .is_some_and(|resolver| !resolver.is_for(document))
        {
            self.resolver = None;
        }
        self.resolver.get_or_insert_with(|| Resolver::new(document))
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Selects text. Places that do not exist become the nearest ones, and the next typed text
    /// takes the format of the text at the caret.
    pub fn select(&mut self, selection: Selection) {
        let selection = selection.valid(&self.document);
        self.behind = None;
        if selection != self.selection {
            self.typing = None;
            self.history.interrupt();
            self.selection = selection;
        }
    }

    pub fn select_range(&mut self, range: TextRange) {
        self.select(Selection::new(range.start, range.end));
    }

    pub fn set_caret(&mut self, position: Position) {
        self.select(Selection::at(position));
    }

    /// The story the caret is in.
    pub fn story(&self) -> &Arc<Story> {
        self.document
            .story(self.selection.focus.story)
            .unwrap_or_else(|| self.document.body())
    }

    /// Whether changes are kept as revisions.
    pub fn tracks_changes(&self) -> bool {
        self.untracked == 0
            && (self.document.settings.track_revisions()
                || self.protection() == crate::ProtectionKind::TrackedChanges)
    }

    /// The author of a change that is made now.
    pub fn now(&self) -> Author {
        Author {
            name: self.author.clone(),
            date: (self.clock)(),
        }
    }

    // ----- Changes -----

    /// Makes a change that is undone as one. Changes inside of it become a part of it.
    pub fn change<R>(&mut self, action: Action, change: impl FnOnce(&mut Self) -> R) -> R {
        if self.depth == 0 {
            self.open = Some(Record::new(action, &self.document, self.selection.clone()));
        }
        self.depth += 1;
        let result = change(self);
        if self.depth == 1 {
            self.keep_data();
        }
        self.depth -= 1;
        if self.depth == 0 {
            self.selection = self.selection.valid(&self.document);
            if let Some(record) = self.open.take() {
                let after = Head::of(&self.document);
                if self.history.add(record, after, self.selection.clone()) {
                    self.version += 1;
                }
            }
        }
        result
    }

    /// Ends the joining of typed letters to one step.
    pub fn end_typing(&mut self) {
        self.history.interrupt();
    }

    pub fn undo(&mut self) -> bool {
        let Some(mut step) = self.history.take_undo() else {
            return false;
        };
        for splice in step.splices.iter_mut().rev() {
            splice.swap(&mut self.document);
        }
        step.head.swap(&mut self.document);
        self.selection = step.before.valid(&self.document);
        self.typing = None;
        self.version += 1;
        self.history.put_redo(step);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(mut step) = self.history.take_redo() else {
            return false;
        };
        for splice in &mut step.splices {
            splice.swap(&mut self.document);
        }
        step.head.swap(&mut self.document);
        self.selection = step.after.valid(&self.document);
        self.typing = None;
        self.version += 1;
        self.history.put_undo(step);
        true
    }

    /// The steps that can be undone, the latest first.
    pub fn undo_actions(&self) -> impl Iterator<Item = Action> + '_ {
        self.history.undo_actions()
    }

    pub fn redo_actions(&self) -> impl Iterator<Item = Action> + '_ {
        self.history.redo_actions()
    }

    /// Forgets what can be undone.
    pub fn clear_history(&mut self) {
        self.history = History::default();
    }

    /// Notes that the document is saved as it is now.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// Notes that the document has to be saved again, for a reason that is not in the document.
    pub fn mark_changed(&mut self) {
        self.history.mark_changed();
    }

    /// Says whether the file of the document gets the Strict form of ISO/IEC 29500 from now on.
    pub fn set_strict(&mut self, strict: bool) {
        if self.document.strict != strict {
            self.document.strict = strict;
            self.mark_changed();
        }
    }

    /// Whether the document differs from the one that was saved.
    pub fn is_changed(&self) -> bool {
        self.history.is_changed()
    }

    // ----- Blocks -----

    fn record(&mut self, splice: Splice) {
        match &mut self.open {
            Some(record) => record.add(splice),
            None => debug_assert!(false, "a change outside of a step"),
        }
    }

    /// Replaces `count` blocks of the story or the cell that the block of `at` is in.
    pub(crate) fn replace_blocks(
        &mut self,
        story: StoryId,
        at: &Path,
        count: usize,
        with: Vec<Arc<Block>>,
    ) {
        let index = at.index();
        if let Some((table, row, cell)) = at.table() {
            self.update_table(story, &table, |table| {
                let row = Arc::make_mut(&mut table.rows[row]);
                let cell = Arc::make_mut(&mut row.cells[cell]);
                cell.blocks.splice(index..index + count, with);
            });
            return;
        }
        let Some(content) = self.document.stories.get_mut(story.0 as usize) else {
            return;
        };
        let length = with.len();
        let old = Arc::make_mut(content)
            .blocks
            .splice(index..index + count, with)
            .collect();
        self.record(Splice {
            story,
            start: index,
            old,
            length,
        });
    }

    /// Changes one block.
    pub(crate) fn update_block<R>(
        &mut self,
        story: StoryId,
        path: &Path,
        change: impl FnOnce(&mut Block) -> R,
    ) -> Option<R> {
        let content = self.document.stories.get_mut(story.0 as usize)?;
        content.block(path)?;
        let start = path.block as usize;
        let slot = Arc::make_mut(content).blocks.get_mut(start)?;
        let old = slot.clone();
        let result = descend(Arc::make_mut(slot), &path.steps).map(change);
        self.record(Splice {
            story,
            start,
            old: vec![old],
            length: 1,
        });
        result
    }

    pub(crate) fn update_paragraph<R>(
        &mut self,
        story: StoryId,
        path: &Path,
        change: impl FnOnce(&mut Paragraph) -> R,
    ) -> Option<R> {
        self.document.story(story)?.paragraph(path)?;
        self.update_block(story, path, |block| match block {
            Block::Paragraph(paragraph) => Some(change(paragraph)),
            _ => None,
        })
        .flatten()
    }

    pub(crate) fn update_table<R>(
        &mut self,
        story: StoryId,
        path: &Path,
        change: impl FnOnce(&mut Table) -> R,
    ) -> Option<R> {
        self.document.story(story)?.table(path)?;
        self.update_block(story, path, |block| match block {
            Block::Table(table) => Some(change(table)),
            _ => None,
        })
        .flatten()
    }

    /// A part of a paragraph.
    pub(crate) fn paragraph_at(&self, position: &Position) -> Option<&Paragraph> {
        self.document.paragraph(position)
    }
}

fn descend<'b>(block: &'b mut Block, steps: &[Step]) -> Option<&'b mut Block> {
    let Some((step, rest)) = steps.split_first() else {
        return Some(block);
    };
    let Block::Table(table) = block else {
        return None;
    };
    let row = Arc::make_mut(table.rows.get_mut(step.row as usize)?);
    let cell = Arc::make_mut(row.cells.get_mut(step.cell as usize)?);
    descend(
        Arc::make_mut(cell.blocks.get_mut(step.block as usize)?),
        rest,
    )
}

/// The block at the end of a way, to change it.
fn block_mut<'s>(story: &'s mut Story, path: &Path) -> Option<&'s mut Block> {
    let block = story.blocks.get_mut(path.block as usize)?;
    descend(Arc::make_mut(block), &path.steps)
}

/// The offsets of a range as `usize`.
fn span(from: u32, to: u32) -> Range<usize> {
    from as usize..to as usize
}
