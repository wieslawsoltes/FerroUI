//! The steps that can be undone.

use super::Selection;
use crate::content::*;
use crate::props::SectionProps;
use crate::{Comment, Document, Note, Numbering, Settings, Styles, Theme};
use ferroui_openxml::properties::{CoreProperties, CustomProperties, ExtendedProperties};
use ferroui_openxml::Element;
use std::ops::Range;
use std::sync::Arc;

/// The steps that are kept.
const LIMIT: usize = 1000;
/// Typed text is one step up to this many letters, and then up to the next word.
const TYPED: u32 = 40;

/// What a step did. The user interface has the words for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Typing,
    Backspace,
    Delete,
    NewParagraph,
    Break,
    Cut,
    Paste,
    Move,
    Format,
    ParagraphFormat,
    Style,
    /// The theme and the looks of all styles.
    Design,
    List,
    Indent,
    Correct,
    Replace,
    InsertTable,
    Table,
    InsertPicture,
    InsertShape,
    InsertObject,
    Object,
    Ink,
    InsertField,
    Citation,
    UpdateFields,
    /// The fields show another letter of a merge.
    ShowLetter,
    InsertSymbol,
    InsertNote,
    Notes,
    Comment,
    Bookmark,
    Hyperlink,
    Section,
    Header,
    Revision,
    Control,
    Form,
    Sort,
    Settings,
    Properties,
    Other,
}

impl Action {
    /// The step in words, for the tip of the button that takes it back.
    pub fn name(self) -> &'static str {
        match self {
            Self::Typing => "Typing",
            Self::Backspace | Self::Delete => "Delete",
            Self::NewParagraph => "New Paragraph",
            Self::Break => "Break",
            Self::Cut => "Cut",
            Self::Paste => "Paste",
            Self::Move => "Move",
            Self::Format => "Text Formatting",
            Self::ParagraphFormat => "Paragraph Formatting",
            Self::Style => "Style",
            Self::Design => "Document Formatting",
            Self::List => "List",
            Self::Indent => "Indent",
            Self::Correct => "AutoCorrect",
            Self::Replace => "Replace",
            Self::InsertTable => "Insert Table",
            Self::Table => "Table",
            Self::InsertPicture => "Insert Picture",
            Self::InsertShape => "Insert Shape",
            Self::InsertObject => "Insert Object",
            Self::Object => "Object Formatting",
            Self::Ink => "Ink",
            Self::InsertField => "Insert Field",
            Self::Citation => "Citation",
            Self::UpdateFields => "Update Fields",
            Self::ShowLetter => "Preview Results",
            Self::InsertSymbol => "Insert Symbol",
            Self::InsertNote => "Insert Note",
            Self::Notes => "Notes",
            Self::Comment => "Comment",
            Self::Bookmark => "Bookmark",
            Self::Hyperlink => "Link",
            Self::Section => "Page Setup",
            Self::Header => "Header and Footer",
            Self::Revision => "Change",
            Self::Control => "Content Control",
            Self::Form => "Form Field",
            Self::Sort => "Sort",
            Self::Settings => "Settings",
            Self::Properties => "Properties",
            Self::Other => "Edit",
        }
    }
}

/// Blocks of a story that were replaced.
#[derive(Debug)]
pub(crate) struct Splice {
    pub story: StoryId,
    pub start: usize,
    /// The blocks that are not in the document.
    pub old: Vec<Arc<Block>>,
    /// The number of the blocks in the document that took their place.
    pub length: usize,
}

impl Splice {
    /// Puts the other blocks into the document.
    pub fn swap(&mut self, document: &mut Document) {
        let Some(story) = document.stories.get_mut(self.story.0 as usize) else {
            return;
        };
        let length = self.old.len();
        let range = self.start..self.start + self.length;
        self.old = Arc::make_mut(story)
            .blocks
            .splice(range, std::mem::take(&mut self.old))
            .collect();
        self.length = length;
    }
}

/// Everything of a document but its text.
#[derive(Clone, Debug)]
pub(crate) struct Head {
    section: Arc<SectionProps>,
    styles: Arc<Styles>,
    numbering: Arc<Numbering>,
    settings: Arc<Settings>,
    theme: Arc<Theme>,
    footnotes: Arc<Vec<Note>>,
    endnotes: Arc<Vec<Note>>,
    comments: Arc<Vec<Comment>>,
    background: Option<Arc<Element>>,
    core: CoreProperties,
    extended: ExtendedProperties,
    custom: CustomProperties,
    data: Arc<Vec<crate::DataPart>>,
}

impl Head {
    pub fn of(document: &Document) -> Self {
        Self {
            section: document.section.clone(),
            styles: document.styles.clone(),
            numbering: document.numbering.clone(),
            settings: document.settings.clone(),
            theme: document.theme.clone(),
            footnotes: document.footnotes.clone(),
            endnotes: document.endnotes.clone(),
            comments: document.comments.clone(),
            background: document.background.clone(),
            core: document.core.clone(),
            extended: document.extended.clone(),
            custom: document.custom.clone(),
            data: document.data.clone(),
        }
    }

    fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.section, &other.section)
            && Arc::ptr_eq(&self.styles, &other.styles)
            && Arc::ptr_eq(&self.numbering, &other.numbering)
            && Arc::ptr_eq(&self.settings, &other.settings)
            && Arc::ptr_eq(&self.theme, &other.theme)
            && Arc::ptr_eq(&self.footnotes, &other.footnotes)
            && Arc::ptr_eq(&self.endnotes, &other.endnotes)
            && Arc::ptr_eq(&self.comments, &other.comments)
            && self.background == other.background
            && self.core == other.core
            && self.extended == other.extended
            && self.custom == other.custom
            && Arc::ptr_eq(&self.data, &other.data)
    }

    /// Whether the data that content controls show is still that of a document.
    pub fn has_data_of(&self, document: &Document) -> bool {
        Arc::ptr_eq(&self.data, &document.data)
            && self.core == document.core
            && self.extended == document.extended
    }

    /// Whether nothing but that data is different.
    fn is_but_data(&self, other: &Self) -> bool {
        let mut own = self.clone();
        own.data.clone_from(&other.data);
        own.core.clone_from(&other.core);
        own.extended.clone_from(&other.extended);
        own.is(other)
    }

    pub fn swap(&mut self, document: &mut Document) {
        use std::mem::swap;
        swap(&mut self.section, &mut document.section);
        swap(&mut self.styles, &mut document.styles);
        swap(&mut self.numbering, &mut document.numbering);
        swap(&mut self.settings, &mut document.settings);
        swap(&mut self.theme, &mut document.theme);
        swap(&mut self.footnotes, &mut document.footnotes);
        swap(&mut self.endnotes, &mut document.endnotes);
        swap(&mut self.comments, &mut document.comments);
        swap(&mut self.background, &mut document.background);
        swap(&mut self.core, &mut document.core);
        swap(&mut self.extended, &mut document.extended);
        swap(&mut self.custom, &mut document.custom);
        swap(&mut self.data, &mut document.data);
    }
}

/// A change that can be undone.
#[derive(Debug)]
pub(crate) struct Record {
    pub action: Action,
    pub splices: Vec<Splice>,
    /// The other side of the change: before it while it is done, after it while it is undone.
    pub head: Head,
    pub before: Selection,
    pub after: Selection,
    /// The letters typed, where the next ones can join.
    typed: Option<u32>,
    /// The step that follows belongs to a new word.
    pub starts_word: bool,
    /// How many stories there were before the change. Those behind them came with it.
    stories: u32,
    id: u64,
}

impl Record {
    pub fn new(action: Action, document: &Document, before: Selection) -> Self {
        Self {
            action,
            splices: Vec::new(),
            head: Head::of(document),
            stories: document.stories().count() as u32,
            after: before.clone(),
            before,
            typed: None,
            starts_word: false,
            id: 0,
        }
    }

    /// The blocks that the change put in the place of others, by their places now, and the
    /// stories that are new in a document.
    pub fn changed_blocks(&self, document: &Document) -> Vec<(StoryId, Range<usize>)> {
        let is_new = |story: StoryId| story.0 >= self.stories;
        let new = document.stories().filter(|(id, _)| is_new(*id));
        let mut changed: Vec<(StoryId, Range<usize>)> =
            new.map(|(id, story)| (id, 0..story.blocks.len())).collect();
        for splice in self.splices.iter().filter(|splice| !is_new(splice.story)) {
            let old = splice.start..splice.start + splice.old.len();
            let mut new = splice.start..splice.start + splice.length;
            let moved = |at: usize| at + splice.length - splice.old.len();
            changed.retain_mut(|(story, range)| {
                if *story != splice.story || range.end <= old.start {
                    return true;
                }
                if range.start >= old.end {
                    *range = moved(range.start)..moved(range.end);
                    return true;
                }
                new.start = new.start.min(range.start);
                if range.end > old.end {
                    new.end = new.end.max(moved(range.end));
                }
                false
            });
            changed.push((splice.story, new));
        }
        changed
    }

    /// Lets the record join the one before when both are of the same kind.
    pub fn join(&mut self, letters: u32, starts_word: bool) {
        self.typed = Some(self.typed.unwrap_or(0) + letters);
        self.starts_word = starts_word;
    }

    /// Adds replaced blocks. When they are among those the last replacement put in, only the
    /// older ones are kept.
    pub fn add(&mut self, splice: Splice) {
        if let Some(last) = self.splices.last_mut() {
            if last.story == splice.story {
                let end = last.start + last.length;
                if splice.start >= last.start && splice.start + splice.old.len() <= end {
                    last.length = last.length - splice.old.len() + splice.length;
                    return;
                }
                if splice.start == end {
                    last.old.extend(splice.old);
                    last.length += splice.length;
                    return;
                }
            }
        }
        self.splices.push(splice);
    }
}

#[derive(Debug, Default)]
pub(crate) struct History {
    undo: Vec<Record>,
    redo: Vec<Record>,
    /// The last record does not take more letters.
    closed: bool,
    last_id: u64,
    /// The step after which the document was saved; nothing when it cannot come back.
    saved: Option<u64>,
    dropped: bool,
}

impl History {
    /// Adds a step and returns whether it changed anything.
    pub fn add(&mut self, mut record: Record, head: Head, after: Selection) -> bool {
        let head_changed = !record.head.is(&head);
        if record.splices.is_empty() && !head_changed {
            return false;
        }
        record.after = after;
        self.redo.clear();
        // What is typed into a content control can change the data that it shows.
        let joins = !head_changed || (record.typed.is_some() && record.head.is_but_data(&head));
        if !self.closed && joins {
            if let Some(last) = self.undo.last_mut() {
                if last.takes(&record) && self.saved != Some(last.id) {
                    for splice in record.splices {
                        last.add(splice);
                    }
                    last.after = record.after;
                    last.typed = Some(last.typed.unwrap_or(0) + record.typed.unwrap_or(0));
                    return true;
                }
            }
        }
        self.closed = false;
        self.last_id += 1;
        record.id = self.last_id;
        self.undo.push(record);
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
            self.dropped = true;
        }
        true
    }

    /// The number of the last step. It stays the same when something joins that step.
    pub fn last_step(&self) -> u64 {
        self.last_id
    }

    pub fn interrupt(&mut self) {
        self.closed = true;
    }

    pub fn take_undo(&mut self) -> Option<Record> {
        self.closed = true;
        self.undo.pop()
    }

    pub fn put_redo(&mut self, record: Record) {
        self.redo.push(record);
    }

    pub fn take_redo(&mut self) -> Option<Record> {
        self.closed = true;
        self.redo.pop()
    }

    /// Takes what can be done again away, to keep it for later.
    pub fn take_all_redo(&mut self) -> Vec<Record> {
        std::mem::take(&mut self.redo)
    }

    pub fn put_all_redo(&mut self, records: Vec<Record>) {
        self.redo = records;
    }

    pub fn put_undo(&mut self, record: Record) {
        self.undo.push(record);
    }

    pub fn undo_actions(&self) -> impl Iterator<Item = Action> + '_ {
        self.undo.iter().rev().map(|record| record.action)
    }

    pub fn redo_actions(&self) -> impl Iterator<Item = Action> + '_ {
        self.redo.iter().rev().map(|record| record.action)
    }

    fn current(&self) -> u64 {
        match self.undo.last() {
            Some(record) => record.id,
            // No step leads back to the start any more.
            None if self.dropped => u64::MAX,
            None => 0,
        }
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.current());
        self.closed = true;
    }

    /// Takes the document for another one than the saved one until it is saved again.
    pub fn mark_changed(&mut self) {
        self.saved = Some(u64::MAX - 1);
    }

    pub fn is_changed(&self) -> bool {
        self.current() != self.saved.unwrap_or(0)
    }
}

impl Record {
    fn takes(&self, next: &Self) -> bool {
        if self.action == Action::ShowLetter && next.action == Action::ShowLetter {
            return true;
        }
        let (Some(typed), Some(_)) = (self.typed, next.typed) else {
            return false;
        };
        self.action == next.action
            && self.after == next.before
            && (typed < TYPED || !next.starts_word)
    }
}
