//! Copied content, and putting it into a document.

use super::import::Importer;
use super::selection::CellRange;
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::resolve::Resolver;
use crate::{Document, Path, Position, TextRange};
use ferroui_openxml::Element;
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Content that was copied out of a document.
#[derive(Clone, Debug)]
pub struct Fragment {
    /// A document whose body is the content.
    document: Document,
    /// The mark of the last paragraph was copied too.
    whole: bool,
    /// The content is a table of copied cells, and whether these are whole rows.
    cells: Option<bool>,
    /// The editor it was copied in.
    origin: Option<u64>,
}

/// How pasted text looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PasteMode {
    /// As it looked where it was copied.
    KeepSource,
    /// Styles go by their names, and those of this document decide how they look.
    #[default]
    UseDestination,
    /// As the text around it, but for what makes words stand out.
    Merge,
    TextOnly,
}

impl Fragment {
    /// The content of a document, such as one that was read from another format. `whole` says
    /// that the last paragraph goes in with its mark.
    pub fn new(document: Document, whole: bool) -> Self {
        Self {
            document,
            whole,
            cells: None,
            origin: None,
        }
    }

    /// Plain text.
    pub fn from_text(text: &str) -> Self {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let (text, whole) = match text.strip_suffix('\n') {
            Some(text) => (text, true),
            None => (text.as_str(), false),
        };
        let mut document = Document::blank();
        let blocks = text
            .split('\n')
            .map(|line| Arc::new(Block::Paragraph(Paragraph::new(line))))
            .collect();
        document.set_story(
            StoryId::BODY,
            Arc::new(Story {
                kind: StoryKind::Body,
                blocks,
            }),
        );
        Self::new(document, whole)
    }

    /// What was copied out of a page, such as from [`from_clipboard`](crate::html::from_clipboard).
    /// `pictures` gives the data of pictures that are not in it.
    pub fn from_html(page: &str, pictures: Option<crate::html::Pictures<'_>>) -> Self {
        let (document, whole) = crate::html::read_part(page, pictures);
        Self::new(document, whole)
    }

    /// The content as a page, in which comments are around what was copied. Programs for Windows
    /// want it with a header: see [`to_clipboard`](crate::html::to_clipboard).
    pub fn to_html(&self, options: &crate::html::Options<'_>) -> String {
        crate::html::write_part(&self.to_document(), options, self.whole)
    }

    /// Content in the Rich Text Format.
    ///
    /// # Errors
    ///
    /// Only data that is no RTF at all is an error.
    pub fn from_rtf(data: &[u8]) -> ferroui_openxml::Result<Self> {
        let (document, whole) = crate::rtf::read_part(data)?;
        Ok(Self::new(document, whole))
    }

    /// The content in the Rich Text Format.
    pub fn to_rtf(&self) -> Vec<u8> {
        crate::rtf::write_part(&self.to_document(), self.whole, false)
    }

    /// An equation alone.
    pub fn from_equation(element: Arc<Element>) -> Self {
        let mut document = Document::blank();
        let object = Object::Equation(Equation { element });
        let mut paragraph = Paragraph::default();
        paragraph.push_object(object, &Arc::default(), None);
        document.set_story(
            StoryId::BODY,
            Arc::new(Story {
                kind: StoryKind::Body,
                blocks: vec![Arc::new(Block::Paragraph(paragraph))],
            }),
        );
        Self::new(document, false)
    }

    /// The equation that is all of the content.
    pub fn equation(&self) -> Option<&Equation> {
        let [block] = self.document.body().blocks.as_slice() else {
            return None;
        };
        let Block::Paragraph(paragraph) = &**block else {
            return None;
        };
        match &**paragraph.object_at(0).filter(|_| paragraph.len() == 1)? {
            Object::Equation(equation) => Some(equation),
            _ => None,
        }
    }

    /// The document whose body is the content. It can have parts that the content does not use.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Whether the mark of the last paragraph belongs to the content.
    pub fn is_whole(&self) -> bool {
        self.whole
    }

    /// Whether there is nothing in it, neither text nor an object.
    pub fn is_empty(&self) -> bool {
        self.document.body().blocks.iter().all(|block| {
            let paragraph = block.paragraph();
            paragraph.is_some_and(|paragraph| paragraph.text.is_empty())
        })
    }

    /// The picture, the shape or the chart that is all of the content.
    pub fn only_drawing(&self) -> Option<&Arc<Object>> {
        let [block] = &*self.document.body().blocks else {
            return None;
        };
        let paragraph = block.paragraph().filter(|paragraph| paragraph.len() == 1)?;
        let object = paragraph.object_at(0)?;
        matches!(**object, Object::Drawing(_)).then_some(object)
    }

    pub fn text(&self) -> String {
        let mut text = self.document.body().plain_text();
        if !self.whole && text.ends_with('\n') {
            text.pop();
        }
        text
    }

    /// A document with the content and what it uses only, for the clipboard.
    pub fn to_document(&self) -> Document {
        let source = &self.document;
        let mut target = Document {
            styles: source.styles.clone(),
            numbering: source.numbering.clone(),
            theme: source.theme.clone(),
            settings: source.settings.clone(),
            ..Document::default()
        };
        let mut importer = Importer::new(source, &mut target, false);
        let blocks = importer.blocks(&source.body().blocks);
        target.set_story(
            StoryId::BODY,
            Arc::new(Story {
                kind: StoryKind::Body,
                blocks,
            }),
        );
        target
    }
}

impl Document {
    /// A document with a part of the text of this one.
    fn with_body(&self, blocks: Vec<Arc<Block>>) -> Self {
        let mut document = self.clone();
        document.set_story(
            StoryId::BODY,
            Arc::new(Story {
                kind: StoryKind::Body,
                blocks,
            }),
        );
        document
    }

    /// The blocks of a range of text, and whether the mark of the last paragraph is in it.
    fn blocks_of(&self, range: &TextRange) -> (Vec<Arc<Block>>, bool) {
        let Some(story) = self.story(range.start.story) else {
            return (Vec::new(), false);
        };
        let (start, end) = (&range.start, &range.end);
        let depth = (0..=start.path.steps.len())
            .find(|depth| {
                let (one, two) = (start.path.at_depth(*depth), end.path.at_depth(*depth));
                one.is_beside(&two) && (one != two || start.path.steps.len() == *depth)
            })
            .unwrap_or(0);
        let (first, last) = (start.path.at_depth(depth), end.path.at_depth(depth));
        let Some(blocks) = story.blocks_beside(&first) else {
            return (Vec::new(), false);
        };
        let (from, to) = (first.index(), last.index().min(blocks.len() - 1));
        let mut copied = Vec::new();
        let mut whole = true;
        for (index, block) in blocks.iter().enumerate().take(to + 1).skip(from) {
            match &**block {
                Block::Paragraph(paragraph) => {
                    let path = first.with_index(index);
                    let Some((start, end, mark)) = range.in_paragraph(&path, paragraph.len())
                    else {
                        continue;
                    };
                    if !mark && index != from && end == 0 {
                        // The selection ends before the first letter of the paragraph.
                        continue;
                    }
                    whole = mark;
                    if (start, end) == (0, paragraph.len()) && mark {
                        copied.push(block.clone());
                        continue;
                    }
                    let mut part = paragraph.slice(start..end);
                    if mark {
                        part.section = paragraph.section.clone();
                        part.mark_revisions = paragraph.mark_revisions.clone();
                    }
                    copied.push(Arc::new(Block::Paragraph(part)));
                }
                Block::Table(table) => {
                    whole = true;
                    let step = |path: &Path| path.steps.get(depth).map(|step| step.row as usize);
                    let first_row = if index == from {
                        step(&start.path)
                    } else {
                        None
                    };
                    let last_row = if index == to { step(&end.path) } else { None };
                    let rows =
                        first_row.unwrap_or(0)..last_row.map_or(table.rows.len(), |row| row + 1);
                    if rows == (0..table.rows.len()) {
                        copied.push(block.clone());
                    } else {
                        let mut part = table.clone();
                        part.rows = table.rows[rows].to_vec();
                        copied.push(Arc::new(Block::Table(part)));
                    }
                }
                Block::Other(_) => copied.push(block.clone()),
            }
        }
        (copied, whole)
    }

    /// The selected cells as a table of their own.
    fn table_of(&self, cells: &CellRange) -> Option<Table> {
        let table = self.story(cells.story)?.table(&cells.table)?;
        let found = cells.cells(table);
        let mut part = table.clone();
        part.wrap = None;
        part.rows = (cells.rows.0..=cells.rows.1.min(table.rows.len() - 1))
            .map(|row| {
                let mut copy = (*table.rows[row]).clone();
                copy.cells = found
                    .iter()
                    .filter(|(other, _)| *other == row)
                    .map(|(_, cell)| table.rows[row].cells[*cell].clone())
                    .collect();
                let props = Arc::make_mut(&mut copy.props);
                let first = table.column_of(row, 0);
                props.grid_before = first
                    .checked_sub(cells.columns.0)
                    .filter(|before| *before > 0)
                    .map(|before| before as u16);
                props.grid_after = None;
                Arc::new(copy)
            })
            .collect();
        part.grid = table
            .grid
            .get(cells.columns.0..cells.columns.1.min(table.grid.len()))
            .map(<[i32]>::to_vec)
            .unwrap_or_default();
        Some(part)
    }
}

impl Editor {
    /// Copies what is selected.
    pub fn copy(&self) -> Option<Fragment> {
        if self.selection.is_caret() {
            return None;
        }
        let origin = Some(self.origin);
        if let Some(members) = self.members_out() {
            let mut paragraph = Paragraph::default();
            for drawing in members {
                paragraph.push_object(Object::Drawing(drawing), &Arc::default(), None);
            }
            return Some(Fragment {
                document: self
                    .document
                    .with_body(vec![Arc::new(Block::Paragraph(paragraph))]),
                whole: false,
                cells: None,
                origin,
            });
        }
        if let Some(cells) = self.selection.cell_range(&self.document) {
            let whole_rows = self
                .document
                .story(cells.story)?
                .table(&cells.table)
                .is_some_and(|table| cells.is_whole_rows(table));
            let table = self.document.table_of(&cells)?;
            let blocks = vec![
                Arc::new(Block::Table(table)),
                Arc::new(Block::Paragraph(Paragraph::default())),
            ];
            return Some(Fragment {
                document: self.document.with_body(blocks),
                whole: false,
                cells: Some(whole_rows),
                origin,
            });
        }
        let mut blocks = Vec::new();
        let mut whole = false;
        for range in self.selection.ranges(&self.document) {
            let (more, mark) = self.document.blocks_of(&self.whole(&range));
            blocks.extend(more);
            whole = mark;
        }
        if blocks
            .last()
            .is_none_or(|block| block.paragraph().is_none())
        {
            blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
            whole = false;
        }
        Some(Fragment {
            document: self.document.with_body(blocks),
            whole,
            cells: None,
            origin,
        })
    }

    /// The selected part of the text as a fragment, or the whole story.
    pub fn copy_range(&self, range: &TextRange) -> Fragment {
        let (mut blocks, mut whole) = self.document.blocks_of(&self.whole(range));
        if blocks
            .last()
            .is_none_or(|block| block.paragraph().is_none())
        {
            blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
            whole = false;
        }
        Fragment {
            document: self.document.with_body(blocks),
            whole,
            cells: None,
            origin: Some(self.origin),
        }
    }

    /// Copies what is selected and deletes it.
    pub fn cut_selection(&mut self) -> Option<Fragment> {
        if !self.can_edit_selection() {
            return None;
        }
        let fragment = self.copy()?;
        if self.selected_members().is_some() {
            return self
                .change(Action::Cut, |editor| editor.delete_members())
                .then_some(fragment);
        }
        let rows = fragment.cells == Some(true);
        self.change(Action::Cut, |editor| {
            if rows {
                editor.delete_rows();
            } else {
                editor.delete_selected();
            }
        });
        Some(fragment)
    }

    /// Puts copied content in the place of the selection and sets the caret behind it.
    pub fn paste(&mut self, fragment: &Fragment, mode: PasteMode) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        if mode == PasteMode::TextOnly {
            let text = fragment.text();
            return self.change(Action::Paste, |editor| editor.insert_text(&text));
        }
        self.change(Action::Paste, |editor| {
            if let Some(whole_rows) = fragment.cells {
                if editor.paste_cells(fragment, whole_rows, mode) {
                    return;
                }
            }
            editor.delete_selected();
            let position = editor.selection.focus.clone();
            let blocks = editor.take_over(fragment, mode, &position);
            let end = editor.put_blocks(&position, blocks, fragment.whole);
            editor.selection = Selection::at(end);
        });
        true
    }

    /// Puts copied content at a place as a part of a change and returns the place behind it.
    pub(crate) fn put_fragment(&mut self, fragment: &Fragment, at: &Position) -> Position {
        let blocks = self.take_over(fragment, PasteMode::UseDestination, at);
        self.put_blocks(at, blocks, fragment.whole)
    }

    /// Moves or copies the selected text to another place, and selects it there.
    pub fn move_text(&mut self, to: &Position, copy: bool) -> bool {
        let range = self.selection.range();
        let inside = to.story == range.start.story && *to >= range.start && *to <= range.end;
        if self.selection.is_caret()
            || self.selection.cell_range(&self.document).is_some()
            || inside
            || !self.can_edit(&TextRange::at(to.clone()))
            || (!copy && !self.can_edit_selection())
        {
            return false;
        }
        let fragment = self.copy_range(&range);
        self.change(Action::Move, |editor| {
            // The later place is changed first, so the earlier one stays valid.
            let first = to.story != range.start.story || *to > range.end;
            let mut start = to.clone();
            if !copy && !first {
                editor.erase(&range);
            }
            let blocks = editor.take_over(&fragment, PasteMode::UseDestination, to);
            let end = editor.put_blocks(to, blocks, fragment.whole);
            editor.selection = Selection::new(start.clone(), end.clone());
            if !copy && first {
                let gap = editor.erase(&range);
                if to.story == range.start.story && !editor.tracks_changes() {
                    // What was behind the old place moved up with its paragraphs.
                    let shift = |position: &Position| shifted(position, &range, &gap.start);
                    start = shift(&start);
                    editor.selection = Selection::new(start.clone(), shift(&end));
                }
            }
        });
        true
    }

    /// The blocks of a fragment with all that they refer to in this document.
    pub(super) fn taken(&mut self, fragment: &Fragment, mode: PasteMode) -> Vec<Arc<Block>> {
        let same = fragment.origin == Some(self.origin);
        let source = &fragment.document;
        let blocks = match mode {
            PasteMode::KeepSource if !same => self.keep_looks(source),
            _ => source.body().blocks.clone(),
        };
        self.take_sources(source);
        Importer::new(source, &mut self.document, same).blocks(&blocks)
    }

    /// The blocks of a fragment as they fit into this document at a place.
    fn take_over(
        &mut self,
        fragment: &Fragment,
        mode: PasteMode,
        position: &Position,
    ) -> Vec<Arc<Block>> {
        let mut blocks = self.taken(fragment, mode);
        if mode == PasteMode::Merge {
            let props = self
                .paragraph_at(position)
                .map(|paragraph| paragraph.props.clone())
                .unwrap_or_default();
            let text = self.props_at(position);
            merge_looks(&mut blocks, &props, &text);
        }
        if self.tracks_changes() {
            let author = self.now();
            let revision = Revision {
                kind: RevisionKind::Inserted,
                author,
            };
            mark_revised(&mut blocks, &revision, false);
        } else {
            accept_all(&mut blocks);
        }
        blocks
    }

    /// Writes what the styles of the source say that this document says in another way into the
    /// text itself.
    fn keep_looks(&mut self, source: &Document) -> Vec<Arc<Block>> {
        let there = Resolver::new(source);
        let styles = self.document.styles.clone();
        let here = self.resolver();
        let body = source.body();
        let mut story = (**body).clone();
        let mut runs: FxHashMap<(usize, usize), Arc<RunProps>> = FxHashMap::default();
        let mut next = Some(body.first());
        while let Some(path) = next {
            next = body.next(&path);
            let Some(paragraph) = body.paragraph(&path) else {
                continue;
            };
            let format = there.paragraph_in(body, &path);
            // What the style of the same name gives here.
            let style = paragraph
                .props
                .style
                .as_ref()
                .or(source
                    .styles
                    .default_style(crate::StyleKind::Paragraph)
                    .map(|style| &style.id))
                .and_then(|id| source.styles.get(id));
            let known = style.and_then(|style| styles.by_name(&style.name));
            let own = Arc::new(ParagraphProps {
                style: known.map(|style| style.id.clone()),
                list: paragraph.props.list.map(|_| ListRef {
                    list: Some(0),
                    level: None,
                }),
                ..ParagraphProps::default()
            });
            let base = here.paragraph(&own, None);
            let mut props = (*paragraph.props).clone();
            if known.is_some() {
                let mut looks = ParagraphProps::usual();
                looks.apply(&format.props);
                let mut usual = ParagraphProps::usual();
                usual.apply(&base.props);
                let mut differs = looks.without(&usual);
                differs.style = None;
                differs.list = None;
                differs.frame = None;
                differs.change = None;
                if format.list.is_some() {
                    // The list has the indents.
                    differs.indent_start = None;
                    differs.first_line = None;
                }
                differs.apply(&paragraph.props);
                props = differs;
            }
            let mut run_looks = |own: &Arc<RunProps>| {
                let key = (Arc::as_ptr(own) as usize, Arc::as_ptr(&format) as usize);
                runs.entry(key)
                    .or_insert_with(|| {
                        let mut looks = RunProps::usual();
                        looks.apply(&there.run(own, &format));
                        for font in [
                            &mut looks.font_ascii,
                            &mut looks.font_high_ansi,
                            &mut looks.font_east_asia,
                            &mut looks.font_complex,
                        ] {
                            if let Some(FontRef::Theme(_)) = font {
                                let name = font.as_ref().map(|font| there.font(font));
                                *font = name.filter(|name| !name.is_empty()).map(FontRef::Name);
                            }
                        }
                        if let Some(color @ Color::Theme { .. }) = looks.color {
                            looks.color = there.rgb(&color).map(Color::Rgb);
                        }
                        let style = own.style.as_ref().and_then(|id| source.styles.get(id));
                        let known = style.and_then(|style| styles.by_name(&style.name));
                        let styled = Arc::new(RunProps {
                            style: known.map(|style| style.id.clone()),
                            ..RunProps::default()
                        });
                        let mut usual = RunProps::usual();
                        usual.apply(&here.run(&styled, &base));
                        for font in [
                            &mut usual.font_ascii,
                            &mut usual.font_high_ansi,
                            &mut usual.font_east_asia,
                            &mut usual.font_complex,
                        ] {
                            if let Some(FontRef::Theme(_)) = font {
                                let name = font.as_ref().map(|font| here.font(font));
                                *font = name.map(FontRef::Name);
                            }
                        }
                        let mut differs = looks.without(&usual);
                        differs.style.clone_from(&own.style);
                        differs.language.clone_from(&own.language);
                        differs.change.clone_from(&own.change);
                        Arc::new(differs)
                    })
                    .clone()
            };
            let mut copy = paragraph.clone();
            copy.props = Arc::new(props);
            for run in &mut copy.runs {
                run.props = run_looks(&run.props);
            }
            copy.mark = run_looks(&copy.mark);
            copy.normalize();
            if let Some(slot) = super::block_mut(&mut story, &path) {
                *slot = Block::Paragraph(copy);
            }
        }
        story.blocks
    }

    /// Puts blocks at a place and returns the one behind them. Without `whole` the last
    /// paragraph goes on with the text behind the place.
    pub(crate) fn put_blocks(
        &mut self,
        at: &Position,
        mut blocks: Vec<Arc<Block>>,
        whole: bool,
    ) -> Position {
        let story = at.story;
        if blocks.is_empty() {
            return at.clone();
        }
        if let ([block], false) = (blocks.as_slice(), whole) {
            if let Some(piece) = block.paragraph() {
                let empty = self
                    .paragraph_at(at)
                    .is_some_and(|paragraph| paragraph.is_empty());
                let mut piece = piece.clone();
                let around = self
                    .paragraph_at(at)
                    .and_then(|paragraph| super::text::wrap_between(paragraph, at.offset as usize));
                surround(&mut piece, super::text::without_revisions(around));
                let looks = (piece.props.clone(), piece.mark.clone());
                let end = self.put_piece(at, &piece);
                if empty && !piece.is_empty() {
                    self.update_paragraph(story, &at.path, |paragraph| {
                        if paragraph.props.style.is_none() && paragraph.props.list.is_none() {
                            (paragraph.props, paragraph.mark) = looks;
                        }
                    });
                }
                return end;
            }
        }
        // What goes into a control or another element between paragraphs is in it too.
        if let Some(around) = self.paragraph_at(at).and_then(|own| own.wrap.clone()) {
            for block in &mut blocks {
                let mut wrap = Some(around.clone());
                for own in Wrap::outside_in(block.wrap()) {
                    wrap = Some(Wrap::new(wrap, own.kind.clone()));
                }
                Arc::make_mut(block).set_wrap(wrap);
            }
        }
        let mark = self.props_at(at);
        let offset = at.offset as usize;
        let length = self.paragraph_at(at).map_or(0, Paragraph::len);
        let mut path = at.path.clone();
        if offset > 0 {
            path = self.split_paragraph(at, &mark).path;
            // The first paragraph goes on with the text before the place.
            if let Some(Block::Paragraph(first)) = blocks.first().map(|block| &**block) {
                let first = first.clone();
                let before = at.path.clone();
                self.update_paragraph(story, &before, |paragraph| {
                    paragraph.mark = first.mark.clone();
                    paragraph.append(first);
                });
                blocks.remove(0);
            }
        }
        // `path` leads to the text behind the place.
        let mut tail_offset = None;
        if !whole {
            if let Some(Block::Paragraph(last)) = blocks.last().map(|block| &**block) {
                let last = last.clone();
                blocks.pop();
                let at_end = offset >= length;
                tail_offset = Some(last.len());
                self.update_paragraph(story, &path, |paragraph| {
                    if at_end && !last.is_empty() {
                        paragraph.props = last.props.clone();
                        paragraph.mark = last.mark.clone();
                    }
                    paragraph.insert(0, &last);
                });
            }
        }
        let count = blocks.len();
        self.replace_blocks(story, &path, 0, blocks);
        let behind = path.with_index(path.index() + count);
        match tail_offset {
            Some(offset) => Position::new(story, behind, offset),
            None => Position::new(story, behind, 0),
        }
    }

    /// Pastes copied cells into a table: whole rows as new ones, other cells over those from the
    /// caret on.
    fn paste_cells(&mut self, fragment: &Fragment, whole_rows: bool, mode: PasteMode) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let position = self.selection.focus.clone();
        let blocks = self.take_over(fragment, mode, &position);
        let Some(Block::Table(source)) = blocks.first().map(|block| &**block) else {
            return false;
        };
        let source = source.clone();
        let (row, first) = (cells.rows.0, cells.columns.0);
        if whole_rows && self.selection.is_caret() {
            self.update_table(cells.story, &cells.table, |table| {
                table.rows.splice(row..row, source.rows.iter().cloned());
                let columns = table.column_count();
                let last = table.grid.last().copied().unwrap_or(1440);
                table.grid.resize(columns.max(table.grid.len()), last);
            });
            return true;
        }
        let rows = self
            .document
            .story(cells.story)
            .and_then(|story| story.table(&cells.table))
            .map_or(0, |table| table.rows.len());
        let missing = (row + source.rows.len()).saturating_sub(rows);
        if missing > 0 {
            self.add_rows(cells.story, &cells.table, rows, rows - 1, missing);
        }
        self.update_table(cells.story, &cells.table, |table| {
            let start = (0..table.rows[row].cells.len())
                .find(|cell| table.column_of(row, *cell) >= first)
                .unwrap_or(0);
            for (index, from) in source.rows.iter().enumerate() {
                let Some(target) = table.rows.get_mut(row + index) else {
                    break;
                };
                let target = Arc::make_mut(target);
                for (cell, from) in from.cells.iter().enumerate() {
                    if let Some(slot) = target.cells.get_mut(start + cell) {
                        Arc::make_mut(slot).blocks.clone_from(&from.blocks);
                    }
                }
            }
        });
        true
    }
}

/// A place behind a range that is taken away, where it is then.
pub(super) fn shifted(position: &Position, gone: &TextRange, left: &Position) -> Position {
    if *position <= gone.start {
        return position.clone();
    }
    let mut moved = position.clone();
    if position.path == gone.end.path {
        moved.path = left.path.clone();
        moved.offset = left.offset + position.offset.saturating_sub(gone.end.offset);
    } else if position.path.is_beside(&gone.end.path) {
        let by = gone.end.path.index() - left.path.index();
        moved.path = position.path.with_index(position.path.index() - by);
    } else if gone.end.path.steps.is_empty() && position.path.block > gone.end.path.block {
        moved.path.block -= gone.end.path.block - left.path.block;
    }
    moved
}

/// Puts elements around all runs of a paragraph that are not in them.
fn surround(paragraph: &mut Paragraph, around: Option<Arc<Wrap>>) {
    let Some(around) = around else { return };
    let mut known: Vec<(Option<Arc<Wrap>>, Arc<Wrap>)> = Vec::new();
    for run in &mut paragraph.runs {
        let found = known.iter().find(|(old, _)| same_wrap(old, &run.wrap));
        let new = match found {
            Some((_, new)) => new.clone(),
            None => {
                // A link in a link is not possible; the inner one counts.
                let inner_link = Wrap::hyperlink(run.wrap.as_ref()).is_some();
                let mut new = if inner_link {
                    super::text::wrap_without(Some(around.clone()), &|kind| {
                        matches!(kind, WrapKind::Hyperlink(_))
                    })
                } else {
                    Some(around.clone())
                };
                for wrap in Wrap::outside_in(run.wrap.as_ref()) {
                    new = Some(Wrap::new(new, wrap.kind.clone()));
                }
                let Some(new) = new else { continue };
                known.push((run.wrap.clone(), new.clone()));
                new
            }
        };
        run.wrap = Some(new);
    }
}

/// Changes every paragraph of blocks.
pub(crate) fn change_paragraphs(blocks: &mut [Arc<Block>], change: &mut dyn FnMut(&mut Paragraph)) {
    for block in blocks {
        match Arc::make_mut(block) {
            Block::Paragraph(paragraph) => change(paragraph),
            Block::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut Arc::make_mut(row).cells {
                        change_paragraphs(&mut Arc::make_mut(cell).blocks, change);
                    }
                }
            }
            Block::Other(_) => {}
        }
    }
}

/// Gives text the looks of the text around it. Words that stand out keep what makes them so.
fn merge_looks(blocks: &mut [Arc<Block>], props: &Arc<ParagraphProps>, text: &Arc<RunProps>) {
    change_paragraphs(blocks, &mut |paragraph| {
        let list = paragraph.props.list;
        paragraph.props = if list.is_some() {
            Arc::new(ParagraphProps {
                list,
                ..(**props).clone()
            })
        } else {
            props.clone()
        };
        let length = paragraph.len();
        let share = |test: &dyn Fn(&RunProps) -> bool| {
            paragraph
                .runs
                .iter()
                .filter(|run| test(&run.props))
                .map(|run| run.length as usize)
                .sum::<usize>()
                * 2
                <= length
        };
        let bold = share(&|props| props.bold == Some(true));
        let italic = share(&|props| props.italic == Some(true));
        for run in &mut paragraph.runs {
            let mut new = (**text).clone();
            if bold && run.props.bold == Some(true) {
                new.bold = Some(true);
                new.bold_complex = Some(true);
            }
            if italic && run.props.italic == Some(true) {
                new.italic = Some(true);
                new.italic_complex = Some(true);
            }
            new.underline = run.props.underline.or(new.underline);
            new.vertical = run.props.vertical.or(new.vertical);
            if Wrap::hyperlink(run.wrap.as_ref()).is_some() {
                new.style.clone_from(&run.props.style);
            }
            run.props = Arc::new(new);
        }
        paragraph.mark = text.clone();
        paragraph.normalize();
    });
}

/// Marks all content as inserted or deleted. `keeps` leaves what has a revision as it is; without
/// it, the new one is the only one.
pub(crate) fn mark_revised(blocks: &mut [Arc<Block>], revision: &Revision, keeps: bool) {
    for block in blocks.iter_mut() {
        if let Block::Table(table) = Arc::make_mut(block) {
            for row in &mut table.rows {
                if keeps && (row.props.inserted.is_some() || row.props.deleted.is_some()) {
                    continue;
                }
                let props = Arc::make_mut(&mut Arc::make_mut(row).props);
                let author = Some(revision.author.clone());
                if revision.kind.removes() {
                    props.deleted = author;
                } else {
                    props.inserted = author;
                }
            }
        }
    }
    let mark = Arc::new(revision.clone());
    change_paragraphs(blocks, &mut |paragraph| {
        if !keeps || paragraph.mark_revisions.is_empty() {
            paragraph.mark_revisions = smallvec::smallvec![mark.clone()];
        }
        let mut known: Vec<(Option<Arc<Wrap>>, Arc<Wrap>)> = Vec::new();
        for run in &mut paragraph.runs {
            if keeps && Wrap::revisions(run.wrap.as_ref()).next().is_some() {
                continue;
            }
            let found = known.iter().find(|(old, _)| same_wrap(old, &run.wrap));
            let new = match found {
                Some((_, new)) => new.clone(),
                None => {
                    let plain = super::text::without_revisions(run.wrap.clone());
                    let new = Wrap::new(plain, WrapKind::Revision(revision.clone()));
                    known.push((run.wrap.clone(), new.clone()));
                    new
                }
            };
            run.wrap = Some(new);
        }
        paragraph.normalize();
    });
}

/// Takes the revisions out of content: what was deleted goes, what was inserted stays.
fn accept_all(blocks: &mut [Arc<Block>]) {
    let has = |block: &Arc<Block>| {
        let mut found = false;
        visit_paragraphs(std::slice::from_ref(block), &mut |paragraph| {
            found = found
                || !paragraph.mark_revisions.is_empty()
                || paragraph
                    .runs
                    .iter()
                    .any(|run| Wrap::revisions(run.wrap.as_ref()).next().is_some());
        });
        found
    };
    for block in blocks.iter_mut().filter(|block| has(block)) {
        change_paragraphs(std::slice::from_mut(block), &mut |paragraph| {
            paragraph.mark_revisions.clear();
            let mut offset = 0;
            let mut gone = Vec::new();
            for run in &mut paragraph.runs {
                let span = offset..offset + run.length as usize;
                offset = span.end;
                if Wrap::revisions(run.wrap.as_ref()).any(|revision| revision.kind.removes()) {
                    gone.push(span);
                } else {
                    run.wrap = super::text::without_revisions(run.wrap.take());
                }
            }
            for span in gone.into_iter().rev() {
                paragraph.remove(span);
            }
            paragraph.normalize();
        });
    }
}
