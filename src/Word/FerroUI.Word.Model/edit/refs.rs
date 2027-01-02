//! What text refers to: bookmarks, links, notes, captions, and the fields that name them.

use super::fields::field_piece;
use super::text::wrap_without;
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::resolve::{label, ListCounters, Resolver};
use crate::{Document, FieldCode, Note, Path, Position, Str, TextRange};
use smallvec::SmallVec;
use std::sync::Arc;

/// A named part of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub name: Str,
    pub range: TextRange,
}

impl Bookmark {
    /// Whether the program made the bookmark for itself.
    pub fn is_hidden(&self) -> bool {
        self.name.starts_with('_')
    }
}

/// What a cross-reference can lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetKind {
    NumberedItem,
    Heading,
    Bookmark,
    Footnote,
    Endnote,
    /// A caption; its label says for what.
    Caption,
}

impl TargetKind {
    pub const ALL: [Self; 6] = [
        Self::NumberedItem,
        Self::Heading,
        Self::Bookmark,
        Self::Footnote,
        Self::Endnote,
        Self::Caption,
    ];
}

/// Something a cross-reference can lead to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub kind: TargetKind,
    /// How it is listed.
    pub text: String,
    /// The number in front of it, or its label and number.
    pub number: String,
    /// The text that is referred to.
    pub range: TextRange,
    /// The bookmark or the label of the caption.
    pub name: Str,
}

/// What a cross-reference shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shown {
    #[default]
    Text,
    Page,
    /// The number of the paragraph, seen from where the reference is.
    Number,
    /// The number of the paragraph without the levels above it.
    NumberAlone,
    /// The number of the paragraph with all levels above it.
    NumberFull,
    /// The word "above" or "below".
    Place,
    /// Of a caption, only the label and the number.
    LabelAndNumber,
    /// Of a caption, only the text.
    CaptionText,
    /// The number of a note as its reference looks.
    NoteMark,
}

impl Document {
    /// The bookmarks of a story, in the order of their starts.
    pub fn bookmarks_in(&self, story: StoryId) -> Vec<Bookmark> {
        let Some(content) = self.story(story) else {
            return Vec::new();
        };
        let mut found: Vec<(u32, Bookmark, bool)> = Vec::new();
        for (path, paragraph) in content.paragraphs(&content.first(), &content.last()) {
            for point in &paragraph.points {
                let place = || Position::new(story, path.clone(), point.offset as usize);
                match &point.kind {
                    PointKind::BookmarkStart { id, name, .. } => {
                        let bookmark = Bookmark {
                            name: name.clone(),
                            range: TextRange::at(place()),
                        };
                        found.push((*id, bookmark, false));
                    }
                    PointKind::BookmarkEnd { id } => {
                        let open = found
                            .iter_mut()
                            .rev()
                            .find(|(own, _, closed)| own == id && !closed);
                        if let Some((_, bookmark, closed)) = open {
                            bookmark.range.end = place();
                            *closed = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        found.into_iter().map(|(_, bookmark, _)| bookmark).collect()
    }

    /// The bookmarks of all stories.
    pub fn bookmarks(&self) -> Vec<Bookmark> {
        self.shown_stories()
            .into_iter()
            .flat_map(|story| self.bookmarks_in(story))
            .collect()
    }

    /// The bookmark of a name; capitals do not matter.
    pub fn bookmark(&self, name: &str) -> Option<Bookmark> {
        self.shown_stories().into_iter().find_map(|story| {
            self.bookmarks_in(story)
                .into_iter()
                .find(|bookmark| bookmark.name.eq_ignore_ascii_case(name))
        })
    }

    /// The link at a place, with the text it covers: an element, or the result of a field.
    pub fn link_at(&self, position: &Position) -> Option<(TextRange, Hyperlink)> {
        let story = self.story(position.story)?;
        let paragraph = story.paragraph(&position.path)?;
        let offset = position.offset as usize;
        let around = |at: usize| {
            let run = paragraph.run_of(at)?;
            Wrap::hyperlink(run.wrap.as_ref())
        };
        let link = around(offset)
            .map(|link| (offset, link))
            .or_else(|| offset.checked_sub(1).and_then(|at| Some((at, around(at)?))));
        if let Some((at, link)) = link {
            let same = |run: &Run| {
                Wrap::hyperlink(run.wrap.as_ref()).is_some_and(|other| std::ptr::eq(other, link))
                    || Wrap::hyperlink(run.wrap.as_ref()) == Some(link)
            };
            let spans: SmallVec<[(usize, &Run); 8]> = paragraph.spans().collect();
            let index = spans
                .iter()
                .position(|(start, run)| at < start + run.length as usize)?;
            let first = spans[..=index]
                .iter()
                .rev()
                .take_while(|(_, run)| same(run))
                .last()?;
            let last = spans[index..]
                .iter()
                .take_while(|(_, run)| same(run))
                .last()?;
            return Some((
                TextRange {
                    start: position.with_offset(first.0),
                    end: position.with_offset(last.0 + last.1.length as usize),
                },
                link.clone(),
            ));
        }
        if let Some(found) = self.object_link_at(position) {
            return Some(found);
        }
        story.fields_at(position).into_iter().find_map(|field| {
            let code = story.parsed_code(&field);
            let link = Hyperlink::of_code(&code)?;
            Some((field.result()?, link))
        })
    }
}

impl Hyperlink {
    /// The link that a field code makes: `HYPERLINK`, or a reference that can be followed.
    pub fn of_code(code: &FieldCode) -> Option<Self> {
        let text = |text: &str| Some(text.into());
        match &*code.name {
            "HYPERLINK" => Some(Self {
                target: code
                    .argument(0)
                    .filter(|text| !text.is_empty())
                    .and_then(text),
                anchor: code.switch("l").and_then(text),
                tooltip: code.switch("o").and_then(text),
                frame: code.switch("t").and_then(text),
                ..Self::default()
            }),
            "REF" | "PAGEREF" | "NOTEREF" if code.has("h") => Some(Self {
                anchor: text(code.argument(0)?),
                ..Self::default()
            }),
            _ => None,
        }
    }

    /// A link to an address, whose part behind `#` is a place in it.
    pub fn to(address: &str) -> Self {
        let (target, anchor) = address
            .split_once('#')
            .map_or((address, None), |(target, anchor)| (target, Some(anchor)));
        Self {
            target: (!target.is_empty()).then(|| target.into()),
            anchor: anchor.filter(|anchor| !anchor.is_empty()).map(Str::from),
            history: Some(true),
            ..Self::default()
        }
    }
}

/// Whether a bookmark can have the name.
pub fn is_bookmark_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_alphabetic())
        && chars.all(|char| char == '_' || char.is_alphanumeric())
        && name.chars().count() <= 40
}

/// The label, the number and the text below or above a picture or a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caption {
    /// Captions with the same label are counted together.
    pub label: String,
    /// The label is not written, only the number.
    pub hides_label: bool,
    pub format: NumberFormat,
    /// What follows the number, with the sign between them.
    pub text: String,
    pub is_above: bool,
}

impl Default for Caption {
    fn default() -> Self {
        Self {
            label: "Figure".into(),
            hides_label: false,
            format: NumberFormat::Decimal,
            text: String::new(),
            is_above: false,
        }
    }
}

impl Editor {
    // ----- Bookmarks -----

    /// Names the selected text. A bookmark of the same name goes to the new place.
    pub fn add_bookmark(&mut self, name: &str) -> bool {
        if !is_bookmark_name(name) || !self.can_edit_selection() {
            return false;
        }
        let range = self.selection.range();
        self.change(Action::Bookmark, |editor| {
            editor.remove_bookmark(name);
            editor.mark_bookmark(&range, name);
        });
        true
    }

    pub fn delete_bookmark(&mut self, name: &str) -> bool {
        if self.read_only || self.document.bookmark(name).is_none() {
            return false;
        }
        self.change(Action::Bookmark, |editor| editor.remove_bookmark(name));
        true
    }

    /// Selects the text of a bookmark.
    pub fn go_to_bookmark(&mut self, name: &str) -> bool {
        match self.document.bookmark(name) {
            Some(bookmark) => {
                self.select_range(bookmark.range);
                true
            }
            None => false,
        }
    }

    pub(super) fn remove_bookmark(&mut self, name: &str) {
        let mut places: Vec<(StoryId, Path, u32)> = Vec::new();
        for story in self.document.shown_stories() {
            let Some(content) = self.document.story(story) else {
                continue;
            };
            for (path, paragraph) in content.paragraphs(&content.first(), &content.last()) {
                for point in &paragraph.points {
                    match &point.kind {
                        PointKind::BookmarkStart { id, name: own, .. }
                            if own.eq_ignore_ascii_case(name) =>
                        {
                            places.push((story, path.clone(), *id));
                        }
                        PointKind::BookmarkEnd { id }
                            if places
                                .iter()
                                .any(|(other, _, own)| *other == story && own == id) =>
                        {
                            places.push((story, path.clone(), *id));
                        }
                        _ => {}
                    }
                }
            }
        }
        for (story, path, gone) in places {
            self.update_paragraph(story, &path, |paragraph| {
                paragraph.points.retain(|point| {
                    !matches!(point.kind,
                        PointKind::BookmarkStart { id, .. } | PointKind::BookmarkEnd { id }
                            if id == gone)
                });
            });
        }
    }

    /// A number that no bookmark has.
    pub(super) fn free_mark(&self) -> u32 {
        let mut next = 1;
        for (_, story) in self.document.stories() {
            story.visit_paragraphs(&mut |paragraph| {
                for point in &paragraph.points {
                    if let PointKind::BookmarkStart { id, .. } | PointKind::MoveStart { id, .. } =
                        &point.kind
                    {
                        next = next.max(id.saturating_add(1));
                    }
                }
            });
        }
        next
    }

    /// Puts the ends of a bookmark around a range.
    pub(crate) fn mark_bookmark(&mut self, range: &TextRange, name: &str) {
        let id = self.free_mark();
        self.mark_bookmark_as(range, name, id);
    }

    pub(crate) fn mark_bookmark_as(&mut self, range: &TextRange, name: &str, id: u32) {
        let (start, end) = (range.start.clone(), range.end.clone());
        let name: Str = name.into();
        let kind = PointKind::BookmarkStart {
            id,
            name,
            columns: None,
        };
        let same = start.path == end.path;
        self.update_paragraph(start.story, &start.path, |paragraph| {
            paragraph.add_point(start.offset as usize, kind);
            if same {
                paragraph.add_point(end.offset as usize, PointKind::BookmarkEnd { id });
            }
        });
        if !same {
            self.update_paragraph(end.story, &end.path, |paragraph| {
                paragraph.add_point(end.offset as usize, PointKind::BookmarkEnd { id });
            });
        }
    }

    /// The name of a hidden bookmark around a range, which is made where there is none.
    pub(crate) fn hidden_bookmark(&mut self, range: &TextRange, stem: &str) -> Str {
        let known = self
            .document
            .bookmarks_in(range.start.story)
            .into_iter()
            .find(|bookmark| bookmark.range == *range && bookmark.name.starts_with(stem));
        if let Some(known) = known {
            return known.name;
        }
        let used: Vec<Str> = self
            .document
            .bookmarks()
            .into_iter()
            .map(|bookmark| bookmark.name)
            .collect();
        // A number that is not likely in another document, so that text can be copied.
        let mut number = 100_000_000 + self.version.wrapping_mul(7919) % 99_000_000;
        let mut name: Str = format!("{stem}{number}").into();
        while used.contains(&name) {
            number += 1;
            name = format!("{stem}{number}").into();
        }
        self.mark_bookmark(range, &name);
        name
    }

    // ----- Links -----

    /// Makes the selected text a link, or changes the one at the caret. With `text` the link
    /// shows that; without anything selected it shows its address.
    pub fn set_link(&mut self, link: &Hyperlink, text: Option<&str>) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        if let Some(at) = self.selected_object() {
            return self.link_drawing(&at, Some(link));
        }
        let known = self.document.link_at(&self.selection.range().start);
        let mut range = self.selection.range();
        if let Some((around, _)) = &known {
            if range.is_empty() || (range.start >= around.start && range.end <= around.end) {
                range = around.clone();
            }
        }
        let shown = match text {
            Some(text) if !text.is_empty() => Some(text.to_owned()),
            _ if range.is_empty() => Some(link_text(link)),
            _ => None,
        };
        self.change(Action::Hyperlink, |editor| {
            if known.is_some() {
                editor.unlink(&range);
                range = editor.selection.range().valid_in(&editor.document, range);
            }
            if let Some(text) = shown.filter(|text| *text != editor.document.text_of(&range)) {
                let props = editor.props_at(&range.start);
                let gap = editor.erase(&range);
                let end = editor.put_text(&gap.end, &text, &props);
                range = TextRange {
                    start: gap.end,
                    end,
                };
            }
            let style = editor.need_style("Hyperlink");
            let Some(content) = editor.document.story(range.start.story) else {
                return;
            };
            let parts: Vec<(Path, usize, usize)> = content
                .paragraphs(&range.start.path, &range.end.path)
                .filter_map(|(path, paragraph)| {
                    let (from, to, _) = range.in_paragraph(&path, paragraph.len())?;
                    (from < to).then_some((path, from, to))
                })
                .collect();
            for (path, from, to) in parts {
                let mut wraps: Vec<(Option<Arc<Wrap>>, Arc<Wrap>)> = Vec::new();
                editor.update_paragraph(range.start.story, &path, |paragraph| {
                    paragraph.change_runs(from..to, &mut |run| {
                        let found = wraps.iter().find(|(old, _)| same_wrap(old, &run.wrap));
                        let new = match found {
                            Some((_, new)) => new.clone(),
                            None => {
                                let plain = wrap_without(run.wrap.clone(), &is_link);
                                let new = Wrap::new(plain, WrapKind::Hyperlink(link.clone()));
                                wraps.push((run.wrap.clone(), new.clone()));
                                new
                            }
                        };
                        run.wrap = Some(new);
                        if run.content.object().is_none() && run.props.style != style {
                            Arc::make_mut(&mut run.props).style.clone_from(&style);
                        }
                    });
                });
            }
            editor.selection = Selection::at(range.end.clone());
        });
        true
    }

    /// Makes the selected text a link to a heading or another part of the document.
    pub fn link_to(&mut self, target: &Target, tooltip: Option<&str>, text: Option<&str>) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        self.change(Action::Hyperlink, |editor| {
            let name = match target.kind {
                TargetKind::Bookmark => target.name.clone(),
                TargetKind::Heading => editor.hidden_bookmark(&target.range, "_Heading"),
                _ => editor.hidden_bookmark(&target.range, "_Ref"),
            };
            let link = Hyperlink {
                anchor: Some(name),
                tooltip: tooltip.map(Str::from),
                history: Some(true),
                ..Hyperlink::default()
            };
            let has_text = text.is_some() || !editor.selection.is_caret();
            let shown = text.or((!has_text).then_some(&*target.text));
            editor.set_link(&link, shown)
        })
    }

    /// The link at the start of the selection, or that of what is selected in a group.
    pub fn link_here(&self) -> Option<Hyperlink> {
        if self.selected_members().is_some() {
            return self.document.drawing_link(&self.selected_drawing()?);
        }
        let known = self.document.link_at(&self.selection.range().start);
        known.map(|(_, link)| link)
    }

    /// Makes links in the selection, or the one at the caret, plain text.
    pub fn remove_link(&mut self) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        if let Some((at, _)) = self.selected_members() {
            return self.link_here().is_some() && self.link_drawing(&at, None);
        }
        let mut range = self.selection.range();
        let object = self.selected_object();
        let linked = object.filter(|at| self.document.object_link_at(at).is_some());
        if let Some(at) = linked {
            return self.link_drawing(&at, None);
        }
        if range.is_empty() {
            match self.document.link_at(&range.start) {
                Some((around, _)) => range = around,
                None => return false,
            }
        }
        self.change(Action::Hyperlink, |editor| editor.unlink(&range));
        true
    }

    fn unlink(&mut self, range: &TextRange) {
        let story = range.start.story;
        let Some(content) = self.document.story(story).cloned() else {
            return;
        };
        // Fields that are links lose their marks and their code.
        let fields: Vec<_> = content
            .fields(story)
            .into_iter()
            .filter(|field| {
                field.begin < range.end
                    && field.end >= range.start
                    && Hyperlink::of_code(&content.parsed_code(field)).is_some()
                    && &*content.parsed_code(field).name == "HYPERLINK"
            })
            .collect();
        let style = self.document.styles.by_name("Hyperlink");
        let style = style.map(|style| style.id.clone());
        let parts: Vec<(Path, usize, usize)> = content
            .paragraphs(&range.start.path, &range.end.path)
            .filter_map(|(path, paragraph)| {
                let (from, to, _) = range.in_paragraph(&path, paragraph.len())?;
                (from < to).then_some((path, from, to))
            })
            .collect();
        for (path, from, to) in parts {
            self.update_paragraph(story, &path, |paragraph| {
                let mut wraps: Vec<(Arc<Wrap>, Option<Arc<Wrap>>)> = Vec::new();
                let in_field = !fields.is_empty();
                paragraph.change_runs(from..to, &mut |run| {
                    let had = Wrap::hyperlink(run.wrap.as_ref()).is_some();
                    if let Some(wrap) = run.wrap.clone().filter(|_| had) {
                        let found = wraps.iter().find(|(old, _)| Arc::ptr_eq(old, &wrap));
                        run.wrap = match found {
                            Some((_, new)) => new.clone(),
                            None => {
                                let new = wrap_without(Some(wrap.clone()), &is_link);
                                wraps.push((wrap, new.clone()));
                                new
                            }
                        };
                    }
                    if (had || in_field) && style.is_some() && run.props.style == style {
                        Arc::make_mut(&mut run.props).style = None;
                    }
                });
            });
        }
        for field in fields.into_iter().rev() {
            let end = TextRange {
                start: field.end.clone(),
                end: field.end.with_offset(field.end.offset as usize + 1),
            };
            self.cut(&end);
            let code = field.code_end();
            let start = TextRange {
                start: field.begin.clone(),
                end: code.with_offset(code.offset as usize + 1),
            };
            self.cut(&start);
        }
    }

    // ----- Notes -----

    /// Puts a footnote or an endnote at the caret and goes into its text. `mark` is the sign of
    /// a note without a number.
    pub fn insert_note(&mut self, endnote: bool, mark: Option<&str>) -> Option<StoryId> {
        let at = self.selection.range().end;
        let kind = self.document.story(at.story)?.kind;
        if !matches!(kind, StoryKind::Body) || !self.can_edit(&TextRange::at(at.clone())) {
            return None;
        }
        let (text, reference, kind) = if endnote {
            ("endnote text", "endnote reference", StoryKind::Endnote)
        } else {
            ("footnote text", "footnote reference", StoryKind::Footnote)
        };
        let story = self.change(Action::InsertNote, |editor| {
            editor.need_separators(endnote);
            let style = editor.need_style(text);
            let sign = Arc::new(RunProps {
                style: editor.need_style(reference),
                ..RunProps::default()
            });
            let mut paragraph = Paragraph {
                props: Arc::new(ParagraphProps {
                    style,
                    ..ParagraphProps::default()
                }),
                ..Paragraph::default()
            };
            match mark {
                Some(mark) => paragraph.push_text(mark, &sign),
                None => paragraph.push_object(Object::NoteNumber { endnote }, &sign, None),
            }
            paragraph.push_text(" ", &Arc::default());
            let length = paragraph.len();
            let story = editor.document.add_story(Story {
                kind,
                blocks: vec![Arc::new(Block::Paragraph(paragraph))],
            });
            editor.add_note(endnote, story);
            let note = Object::Note {
                endnote,
                story,
                custom_mark: mark.is_some(),
            };
            let behind = editor.put_object(&at, note, &sign);
            if let Some(mark) = mark {
                editor.put_text(&behind, mark, &sign);
            }
            editor.selection = Selection::at(Position::new(story, Path::top(0), length));
            story
        });
        Some(story)
    }

    fn add_note(&mut self, endnote: bool, story: StoryId) {
        let notes = if endnote {
            &mut self.document.endnotes
        } else {
            &mut self.document.footnotes
        };
        let notes = Arc::make_mut(notes);
        let id = notes
            .iter()
            .map(|note| note.id + 1)
            .max()
            .unwrap_or(1)
            .max(1);
        notes.push(Note {
            id,
            separator: None,
            story,
        });
    }

    /// The lines over notes, which every file with notes has.
    fn need_separators(&mut self, endnote: bool) {
        let notes = self.document.notes(endnote);
        if notes.iter().any(|note| note.separator.is_some()) {
            return;
        }
        for (index, (name, object)) in [
            ("separator", Object::Separator),
            ("continuationSeparator", Object::ContinuationSeparator),
        ]
        .into_iter()
        .enumerate()
        {
            let mut paragraph = Paragraph {
                props: Arc::new(ParagraphProps {
                    after: Some(0),
                    line: Some(240),
                    line_rule: Some(LineRule::Auto),
                    ..ParagraphProps::default()
                }),
                ..Paragraph::default()
            };
            paragraph.push_object(object, &Arc::default(), None);
            let story = self.document.add_story(Story {
                kind: StoryKind::NoteSeparator,
                blocks: vec![Arc::new(Block::Paragraph(paragraph))],
            });
            let notes = if endnote {
                &mut self.document.endnotes
            } else {
                &mut self.document.footnotes
            };
            Arc::make_mut(notes).insert(
                index,
                Note {
                    id: index as i32 - 1,
                    separator: Some(name.into()),
                    story,
                },
            );
        }
    }

    /// The references to notes in the body, in their order.
    pub fn note_references(&self, endnote: bool) -> Vec<(Position, StoryId)> {
        let body = self.document.body();
        let mut found = Vec::new();
        for (path, paragraph) in body.paragraphs(&body.first(), &body.last()) {
            for (start, run) in paragraph.spans() {
                if let Some(Object::Note {
                    endnote: own,
                    story,
                    ..
                }) = run.content.object().map(|object| &**object)
                {
                    if *own == endnote {
                        found.push((Position::new(StoryId::BODY, path.clone(), start), *story));
                    }
                }
            }
        }
        found
    }

    /// Goes to the next or the previous reference to a note.
    pub fn go_to_note(&mut self, endnote: bool, forward: bool) -> bool {
        let here = self.selection.range();
        let notes = self.note_references(endnote);
        let found = if forward {
            notes
                .iter()
                .find(|(at, _)| here.start.story != StoryId::BODY || *at >= here.end)
                .or(notes.first())
        } else {
            notes
                .iter()
                .rev()
                .find(|(at, _)| here.start.story != StoryId::BODY || *at < here.start)
                .or(notes.last())
        };
        let Some((at, _)) = found.cloned() else {
            return false;
        };
        let end = at.with_offset(at.offset as usize + 1);
        self.select(Selection::new(at, end));
        true
    }

    /// Goes from a note to its reference, or from a reference into the note.
    pub fn follow_note(&mut self) -> bool {
        let here = self.selection.focus.clone();
        for endnote in [false, true] {
            for (at, story) in self.note_references(endnote) {
                if here.story == story {
                    self.set_caret(at.with_offset(at.offset as usize + 1));
                    return true;
                }
                let beside = here.offset == at.offset || here.offset == at.offset + 1;
                if here.story == at.story && here.path == at.path && beside {
                    self.set_caret(self.document.start_of(story));
                    return true;
                }
            }
        }
        false
    }

    /// Makes footnotes endnotes or the other way round: the one with the caret, or all.
    pub fn convert_notes(&mut self, to_endnotes: bool, all: bool) -> bool {
        let story = self.selection.focus.story;
        let notes: Vec<(Position, StoryId)> = self
            .note_references(!to_endnotes)
            .into_iter()
            .filter(|(_, own)| all || *own == story)
            .collect();
        if notes.is_empty() || self.read_only {
            return false;
        }
        let (text, reference, kind) = if to_endnotes {
            ("endnote text", "endnote reference", StoryKind::Endnote)
        } else {
            ("footnote text", "footnote reference", StoryKind::Footnote)
        };
        self.change(Action::Notes, |editor| {
            editor.need_separators(to_endnotes);
            let old = [
                editor.need_style("footnote text"),
                editor.need_style("endnote text"),
            ];
            let text = editor.need_style(text);
            let reference = editor.need_style(reference);
            for (at, story) in notes {
                let offset = at.offset as usize;
                editor.update_paragraph(at.story, &at.path, |paragraph| {
                    paragraph.change_runs(offset..offset + 1, &mut |run| {
                        if let Content::Object(object) = &mut run.content {
                            if let Object::Note { endnote, .. } = Arc::make_mut(object) {
                                *endnote = to_endnotes;
                            }
                        }
                        Arc::make_mut(&mut run.props).style.clone_from(&reference);
                    });
                });
                let Some(content) = editor.document.story(story).cloned() else {
                    continue;
                };
                let blocks = content
                    .blocks
                    .iter()
                    .map(|block| {
                        let Block::Paragraph(paragraph) = &**block else {
                            return block.clone();
                        };
                        let mut paragraph = paragraph.clone();
                        if old.contains(&paragraph.props.style) {
                            Arc::make_mut(&mut paragraph.props).style.clone_from(&text);
                        }
                        for run in &mut paragraph.runs {
                            if let Content::Object(object) = &mut run.content {
                                if let Object::NoteNumber { endnote } = Arc::make_mut(object) {
                                    *endnote = to_endnotes;
                                    Arc::make_mut(&mut run.props).style.clone_from(&reference);
                                }
                            }
                        }
                        Arc::new(Block::Paragraph(paragraph))
                    })
                    .collect();
                editor.replace_changed(story, blocks);
                editor.set_story_kind(story, kind);
                let from = if to_endnotes {
                    &mut editor.document.footnotes
                } else {
                    &mut editor.document.endnotes
                };
                Arc::make_mut(from).retain(|note| note.story != story);
                editor.add_note(to_endnotes, story);
            }
        });
        true
    }

    fn set_story_kind(&mut self, story: StoryId, kind: StoryKind) {
        if let Some(content) = self.document.stories.get_mut(story.0 as usize) {
            Arc::make_mut(content).kind = kind;
        }
    }

    // ----- Fields, symbols and captions -----

    /// Puts a field at the caret, in the place of the selected text. What it shows is computed
    /// when fields are updated.
    pub fn insert_field(&mut self, code: &str, shown: &str) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let props = self.typing_props();
        self.change(Action::InsertField, |editor| {
            editor.delete_selected();
            let at = editor.selection.focus.clone();
            let end = editor.put_field(&at, code, shown, &props);
            editor.selection = Selection::at(end);
        });
        self.typing = None;
        true
    }

    /// Puts a field at a place and returns the one behind it.
    pub(crate) fn put_field(
        &mut self,
        at: &Position,
        code: &str,
        shown: &str,
        props: &Arc<RunProps>,
    ) -> Position {
        let wrap = self.wrap_at(at);
        let piece = field_piece(&format!(" {} ", code.trim()), shown, props, wrap);
        self.put_piece(at, &piece)
    }

    /// Puts a character of a font with signs at the caret.
    pub fn insert_symbol(&mut self, font: &str, unit: u16) -> bool {
        self.insert_object(
            Object::Symbol {
                font: font.into(),
                unit,
            },
            Action::InsertSymbol,
        )
    }

    /// Puts an object at the caret, in the place of the selected text.
    pub fn insert_object(&mut self, object: Object, action: Action) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let props = self.typing_props();
        self.change(action, |editor| {
            editor.delete_selected();
            let at = editor.selection.focus.clone();
            let end = editor.put_object(&at, object, &props);
            editor.selection = Selection::at(end);
        });
        true
    }

    /// Puts a caption with a number of its own below or above the paragraph or the table with
    /// the caret.
    pub fn insert_caption(&mut self, caption: &Caption) -> bool {
        let (label, above) = (caption.label.as_str(), caption.is_above);
        if !self.can_edit_selection() {
            return false;
        }
        let place = self.selection.range().start;
        let (story, path) = (place.story, place.path.clone());
        let block = match self.selection.cell_range(&self.document) {
            Some(cells) => cells.table,
            None => match path.table() {
                // A picture in a cell has its caption there, a table has its own outside.
                Some((table, ..)) if self.selection.is_caret() => table,
                _ => path,
            },
        };
        self.change(Action::InsertField, |editor| {
            let style = editor.need_style("caption");
            let keep = above.then_some(true);
            let mut paragraph = Paragraph {
                props: Arc::new(ParagraphProps {
                    style,
                    keep_next: keep,
                    ..ParagraphProps::default()
                }),
                ..Paragraph::default()
            };
            let plain = Arc::default();
            let wrap = editor.inserted(None);
            if !label.is_empty() && !caption.hides_label {
                paragraph.push_units(
                    &format!("{label}\u{A0}"),
                    &plain,
                    Content::Text,
                    wrap.clone(),
                );
            }
            let name = label.replace(' ', "_");
            let number = editor
                .sequence_before(&Position::new(story, block.clone(), 0), &name)
                .unwrap_or(0)
                + 1;
            let switch = match caption.format {
                NumberFormat::UpperRoman => "ROMAN",
                NumberFormat::LowerRoman => "roman",
                NumberFormat::UpperLetter => "ALPHABETIC",
                NumberFormat::LowerLetter => "alphabetic",
                _ => "ARABIC",
            };
            let code = format!(" SEQ {name} \\* {switch} ");
            let shown = crate::numbers::format(number, caption.format, None, None);
            paragraph.append(field_piece(&code, &shown, &plain, wrap.clone()));
            paragraph.push_units(&caption.text, &plain, Content::Text, wrap);
            let end = paragraph.len();
            let at = if above {
                block.clone()
            } else {
                block.with_index(block.index() + 1)
            };
            if !above {
                // What the caption is for stays on its page.
                editor.update_paragraph(story, &block, |paragraph| {
                    Arc::make_mut(&mut paragraph.props).keep_next = Some(true);
                });
            }
            editor.replace_blocks(story, &at, 0, vec![Arc::new(Block::Paragraph(paragraph))]);
            editor.selection = Selection::at(Position::new(story, at, end));
        });
        true
    }

    /// The number the last `SEQ` field of a name before a place has.
    fn sequence_before(&self, place: &Position, name: &str) -> Option<i32> {
        let story = self.document.story(place.story)?;
        let mut number = None;
        for field in story.fields(place.story) {
            if field.begin >= *place {
                break;
            }
            let code = story.parsed_code(&field);
            if code.name == "SEQ" && code.argument(0) == Some(name) {
                let reset = code.switch("r").and_then(|text| text.parse().ok());
                number = match (reset, code.has("c")) {
                    (Some(number), _) => Some(number),
                    (None, true) => number,
                    (None, false) => Some(number.unwrap_or(0) + 1),
                };
            }
        }
        number
    }

    // ----- Cross-references -----

    /// What cross-references can lead to.
    pub fn targets(&mut self, kind: TargetKind) -> Vec<Target> {
        let document = self.document.clone();
        match kind {
            TargetKind::Bookmark => document
                .bookmarks()
                .into_iter()
                .filter(|bookmark| !bookmark.is_hidden())
                .map(|bookmark| Target {
                    kind,
                    text: bookmark.name.to_string(),
                    number: String::new(),
                    range: bookmark.range,
                    name: bookmark.name,
                })
                .collect(),
            TargetKind::Footnote | TargetKind::Endnote => {
                let endnote = kind == TargetKind::Endnote;
                let notes = self.note_references(endnote);
                notes
                    .into_iter()
                    .enumerate()
                    .map(|(index, (at, story))| Target {
                        kind,
                        text: document
                            .story(story)
                            .map(|story| story.plain_text().trim().to_owned())
                            .unwrap_or_default(),
                        number: (index + 1).to_string(),
                        range: TextRange {
                            end: at.with_offset(at.offset as usize + 1),
                            start: at,
                        },
                        name: Str::default(),
                    })
                    .collect()
            }
            TargetKind::Caption => captions(&document),
            TargetKind::NumberedItem | TargetKind::Heading => {
                let resolver = self.resolver();
                let body = document.body();
                let mut counters = ListCounters::default();
                let mut found = Vec::new();
                for (path, paragraph) in body.paragraphs(&body.first(), &body.last()) {
                    let format = resolver.paragraph_in(body, &path);
                    let number = format
                        .list
                        .and_then(|(list, level)| counters.label(resolver, list, level));
                    let wanted = match kind {
                        TargetKind::Heading => heading_level(resolver, paragraph).is_some(),
                        _ => number.is_some(),
                    };
                    if !wanted || paragraph.is_empty() {
                        continue;
                    }
                    let place = |offset| Position::new(StoryId::BODY, path.clone(), offset);
                    found.push(Target {
                        kind,
                        text: paragraph.plain_text().trim().to_owned(),
                        number: number.unwrap_or_default(),
                        range: TextRange {
                            start: place(0),
                            end: place(paragraph.len()),
                        },
                        name: Str::default(),
                    });
                }
                found
            }
        }
    }

    /// Puts a reference to something at the caret.
    pub fn insert_reference(&mut self, target: &Target, shown: Shown, link: bool) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let props = self.typing_props();
        self.change(Action::InsertField, |editor| {
            editor.delete_selected();
            let at = editor.selection.focus.clone();
            let length = editor.paragraph_at(&at).map_or(0, Paragraph::len);
            let name = match target.kind {
                TargetKind::Bookmark => target.name.clone(),
                _ => {
                    let range = editor.part_of_target(target, shown);
                    editor.hidden_bookmark(&range, "_Ref")
                }
            };
            let is_note = matches!(target.kind, TargetKind::Footnote | TargetKind::Endnote);
            let (field, switch) = match shown {
                Shown::Page => ("PAGEREF", ""),
                Shown::Place if is_note => ("NOTEREF", " \\p"),
                Shown::NoteMark => ("NOTEREF", " \\f"),
                _ if is_note => ("NOTEREF", ""),
                Shown::Number => ("REF", " \\r"),
                Shown::NumberAlone => ("REF", " \\n"),
                Shown::NumberFull => ("REF", " \\w"),
                Shown::Place => ("REF", " \\p"),
                Shown::Text | Shown::LabelAndNumber | Shown::CaptionText => ("REF", ""),
            };
            let link = if link { " \\h" } else { "" };
            let code = format!("{field} {name}{switch}{link}");
            let end = editor.put_field(&at, &code, "", &props);
            editor.selection = Selection::at(end.clone());
            let whole = TextRange {
                start: at,
                end: end.clone(),
            };
            editor.refresh_fields(&whole, &super::NoSource);
            // The field is in one paragraph still, whatever it shows.
            let now = editor.paragraph_at(&end).map_or(0, Paragraph::len);
            let grown =
                now as i64 - length as i64 - (end.offset as i64 - whole.start.offset as i64);
            let offset = (i64::from(end.offset) + grown).max(0) as usize;
            editor.selection = Selection::at(end.with_offset(offset));
        });
        self.typing = None;
        true
    }

    /// The part of what is referred to that the bookmark goes around.
    fn part_of_target(&self, target: &Target, shown: Shown) -> TextRange {
        let mut range = target.range.clone();
        if target.kind != TargetKind::Caption {
            return range;
        }
        let Some(story) = self.document.story(range.start.story) else {
            return range;
        };
        let field = story.fields(range.start.story).into_iter().find(|field| {
            field.begin.path == range.start.path && story.parsed_code(field).name == "SEQ"
        });
        let Some(field) = field else { return range };
        let behind = field.range().end;
        match shown {
            Shown::LabelAndNumber => range.end = behind,
            Shown::CaptionText => {
                let text = story
                    .paragraph(&behind.path)
                    .map(|paragraph| &paragraph.text[behind.offset as usize..])
                    .unwrap_or_default();
                let skip = text
                    .iter()
                    .take_while(|unit| matches!(**unit, 0x20 | 0x2E | 0x3A | 0x09 | 0xA0))
                    .count();
                range.start = behind.with_offset(behind.offset as usize + skip);
            }
            _ => {}
        }
        range
    }
}

impl TextRange {
    /// A range that is still there after marks around it went.
    fn valid_in(self, document: &Document, other: Self) -> Self {
        let Some(story) = document.story(other.start.story) else {
            return self;
        };
        Self {
            start: story.valid(&other.start),
            end: story.valid(&other.end),
        }
    }
}

fn is_link(kind: &WrapKind) -> bool {
    matches!(kind, WrapKind::Hyperlink(_))
}

/// What a link shows that has no text of its own.
fn link_text(link: &Hyperlink) -> String {
    match (&link.target, &link.anchor) {
        (Some(target), Some(anchor)) => format!("{target}#{anchor}"),
        (Some(target), None) => target
            .strip_prefix("mailto:")
            .map_or(target.to_string(), |address| {
                address.split('?').next().unwrap_or(address).to_owned()
            }),
        (None, Some(anchor)) => anchor.to_string(),
        (None, None) => String::new(),
    }
}

/// The level of a paragraph that is a heading, from 1. A style that is only based on one for
/// headings has an outline level, but makes no heading.
pub(crate) fn heading_level(resolver: &Resolver, paragraph: &Paragraph) -> Option<u8> {
    let style = resolver.paragraph_style(&paragraph.props);
    resolver.styles().get(style)?.heading_level()
}

/// The captions of a document: paragraphs with a `SEQ` field.
fn captions(document: &Document) -> Vec<Target> {
    let mut found = Vec::new();
    for id in document.shown_stories() {
        let Some(story) = document.story(id) else {
            continue;
        };
        for field in story.fields(id) {
            let code = story.parsed_code(&field);
            let (Some(name), true) = (code.argument(0), code.name == "SEQ") else {
                continue;
            };
            let Some(paragraph) = story.paragraph(&field.begin.path) else {
                continue;
            };
            let range = TextRange {
                start: field.begin.with_offset(0),
                end: field.begin.with_offset(paragraph.len()),
            };
            let label = TextRange {
                start: range.start.clone(),
                end: field.range().end,
            };
            found.push(Target {
                kind: TargetKind::Caption,
                text: paragraph.plain_text(),
                number: document.text_of(&label),
                range,
                name: name.replace('_', " ").into(),
            });
        }
    }
    found
}

/// The number of a paragraph in its list, as a reference to it shows it.
pub(super) fn number_of(
    resolver: &Resolver,
    story: &Story,
    path: &Path,
    from: &Path,
    code: &FieldCode,
) -> Option<String> {
    let mut counters = ListCounters::default();
    let (mut here, mut there) = (None, None);
    for (at, _) in story.paragraphs(&story.first(), &story.last()) {
        let format = resolver.paragraph_in(story, &at);
        let counted = format
            .list
            .and_then(|(list, level)| Some((list, level, counters.count(resolver, list, level)?)));
        if at == *path {
            there = counted.clone();
        }
        if at == *from {
            here = counted;
        }
        if at >= *path && at >= *from {
            break;
        }
    }
    let Some((list, level, numbers)) = there else {
        return Some("0".into());
    };
    let trim = |text: String| text.trim_end_matches(['.', ' ']).to_owned();
    let own = trim(label(resolver, list, level, &numbers));
    // A number that names the levels above it already is the full one.
    let is_full = |level: u8| {
        resolver
            .numbering()
            .level(list, level, resolver.styles())
            .is_some_and(|(format, _)| level == 0 || format.text.contains("%1"))
    };
    if code.has("n") || (level == 0) || is_full(level) {
        return Some(own);
    }
    let same_list = here
        .as_ref()
        .filter(|(other, ..)| *other == list && code.has("r"));
    let common = same_list.map_or(0, |(_, _, others)| {
        others
            .iter()
            .zip(&numbers)
            .take_while(|(one, other)| one == other)
            .count()
            .min(usize::from(level))
    });
    let mut text = String::new();
    for above in common..usize::from(level) {
        text.push_str(&trim(label(
            resolver,
            list,
            above as u8,
            &numbers[..=above],
        )));
    }
    text.push_str(&own);
    Some(text)
}
