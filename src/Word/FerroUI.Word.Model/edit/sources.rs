//! Citations and the list of sources.

use super::fields::field_piece;
use super::update::FieldSource;
use super::{Action, Editor, Field, FieldUpdate, NoSource, Selection};
use crate::cite::{Citation, CitationStyle};
use crate::content::*;
use crate::props::*;
use crate::{Document, Path, Position, Sources, TextRange};
use std::sync::Arc;

/// The gallery that the content control around a bibliography names.
const BIBLIOGRAPHIES: &str = "Bibliographies";

impl Document {
    /// The tags of the sources in the order in which the text cites them.
    pub fn cited_tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = Vec::new();
        for id in self.shown_stories() {
            let Some(story) = self.story(id) else {
                continue;
            };
            for field in story.fields(id) {
                let Some(citation) = Citation::parse(&story.parsed_code(&field)) else {
                    continue;
                };
                for item in citation.items {
                    if !tags.contains(&item.tag) {
                        tags.push(item.tag);
                    }
                }
            }
        }
        tags
    }

    /// The citation around a place, with its field.
    pub fn citation_at(&self, position: &Position) -> Option<(Field, Citation)> {
        let story = self.story(position.story)?;
        let fields = story.fields_at(position);
        fields.into_iter().rev().find_map(|field| {
            let citation = Citation::parse(&story.parsed_code(&field))?;
            Some((field, citation))
        })
    }
}

impl Editor {
    /// Takes over the sources that the text of another document cites.
    pub(super) fn take_sources(&mut self, other: &Document) {
        if other.data_parts().is_empty() || other.data_parts() == self.document.data_parts() {
            return;
        }
        let (from, mut own) = (other.sources(), self.document.sources());
        let count = own.list.len();
        for tag in other.cited_tags() {
            if let (Some(source), None) = (from.get(&tag), own.get(&tag)) {
                own.list.push(source.clone());
            }
        }
        if own.list.len() > count {
            self.document.set_sources(&own);
        }
    }

    /// The paragraphs of a list of sources.
    pub(super) fn bibliography(
        &mut self,
        sources: &Sources,
        cited: &[String],
    ) -> Option<Vec<Arc<Block>>> {
        let style = sources.style?;
        let entries = sources.entries(cited);
        let plain: Arc<RunProps> = Arc::default();
        if entries.is_empty() {
            let mut paragraph = Paragraph::default();
            let props = RunProps {
                bold: Some(true),
                ..RunProps::default()
            };
            paragraph.push_text(
                "There are no sources in the current document.",
                &Arc::new(props),
            );
            return Some(vec![Arc::new(Block::Paragraph(paragraph))]);
        }
        // The names stand out at the left side, and so do the numbers.
        let hanging = match style {
            CitationStyle::Ieee => Some(480),
            CitationStyle::Harvard | CitationStyle::Iso690 | CitationStyle::Iso690Numbers => None,
            _ => Some(720),
        };
        let props = Arc::new(ParagraphProps {
            style: self.need_style("Bibliography"),
            indent_start: hanging,
            first_line: hanging.map(|width| -width),
            ..ParagraphProps::default()
        });
        let mut blocks: Vec<Arc<Block>> = entries
            .into_iter()
            .map(|(number, line)| {
                let mut paragraph = Paragraph {
                    props: props.clone(),
                    ..Paragraph::default()
                };
                let before = number.map(|number| match style {
                    CitationStyle::Ieee => format!("[{number}]\t"),
                    _ => format!("{number}. "),
                });
                paragraph.push_text(before.as_deref().unwrap_or_default(), &plain);
                for piece in line.pieces {
                    let props = RunProps {
                        bold: piece.bold.then_some(true),
                        italic: piece.italic.then_some(true),
                        ..RunProps::default()
                    };
                    paragraph.push_text(&piece.text, &Arc::new(props));
                }
                Arc::new(Block::Paragraph(paragraph))
            })
            .collect();
        blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
        Some(blocks)
    }

    /// Shows all citations and lists of sources as they are now.
    fn refresh_citations(&mut self) {
        for id in self.document.shown_stories() {
            let range = TextRange {
                start: self.document.start_of(id),
                end: self.document.end_of(id),
            };
            for turn in [1, 3] {
                self.update_turn(&range, turn, FieldUpdate::Citations, &NoSource);
            }
        }
    }

    /// Changes the sources or the style in which they are shown, and all that shows them.
    pub fn set_sources(&mut self, sources: &Sources) -> bool {
        if self.read_only || *sources == self.document.sources() {
            return false;
        }
        self.change(Action::Citation, |editor| {
            editor.document.set_sources(sources);
            editor.refresh_citations();
        });
        true
    }

    /// Cites a source at the caret. A citation that the caret is in gets one more source.
    pub fn insert_citation(&mut self, tag: &str) -> bool {
        let range = self.selection.range();
        if let Some((field, mut citation)) = self.document.citation_at(&range.start) {
            citation.items.extend(Citation::new(tag).items);
            return self.set_citation(&field, &citation);
        }
        if !self.can_edit_selection() {
            return false;
        }
        let props = self.typing_props();
        self.change(Action::Citation, |editor| {
            editor.delete_selected();
            let at = editor.selection.focus.clone();
            // The sign before the citation is no part of it.
            let needs_space = editor.paragraph_at(&at).is_some_and(|paragraph| {
                let before = (at.offset as usize).checked_sub(1);
                before
                    .and_then(|before| paragraph.text.get(before))
                    .and_then(|unit| char::from_u32(u32::from(*unit)))
                    .is_some_and(|char| char.is_alphanumeric() || ".,;:?!)".contains(char))
            });
            if needs_space {
                editor.insert_text(" ");
            }
            let at = editor.selection.focus.clone();
            let control = Control {
                kind: ControlKind::Citation,
                id: Some(editor.free_control()),
                ..Control::default()
            };
            let wrap = Wrap::new(editor.wrap_at(&at), WrapKind::Control(control));
            let code = format!(" {} ", Citation::new(tag).to_code());
            let piece = field_piece(&code, "", &props, Some(wrap));
            editor.put_piece(&at, &piece);
            editor.refresh_citations();
            let end = editor
                .document
                .story(at.story)
                .and_then(|story| story.field_from(&at))
                .map(|field| field.end.with_offset(field.end.offset as usize + 1));
            editor.selection = Selection::at(end.unwrap_or(at));
        });
        true
    }

    /// Changes what a citation says. One without sources is taken out.
    pub fn set_citation(&mut self, field: &Field, citation: &Citation) -> bool {
        if !self.can_edit(&field.range()) {
            return false;
        }
        self.change(Action::Citation, |editor| {
            if citation.items.is_empty() {
                let at = editor.erase(&field.range()).start;
                editor.selection = Selection::at(at);
            } else {
                editor.set_code(field, &format!(" {} ", citation.to_code()));
                let end = editor
                    .document
                    .story(field.begin.story)
                    .and_then(|story| story.field_from(&field.begin));
                if let Some(field) = end {
                    editor.selection = Selection::at(field.end);
                }
            }
            let place = editor.selection.focus.clone();
            editor.refresh_citations();
            // What is before the place did not change its length, except for the citation itself.
            let inside = editor.document.citation_at(&field.begin);
            let place = inside.map_or(place, |(field, _)| field.end);
            editor.selection = Selection::at(place);
        });
        true
    }

    /// Puts the code of a field in the place of the one it has.
    fn set_code(&mut self, field: &Field, code: &str) {
        let Some(paragraph) = self.paragraph_at(&field.begin) else {
            return;
        };
        let start = field.begin.offset as usize + 1;
        let (props, wrap) = paragraph
            .run_of(start)
            .map(|run| (run.props.clone(), run.wrap.clone()))
            .unwrap_or_default();
        let range = TextRange {
            start: field.begin.with_offset(start),
            end: field.code_end().clone(),
        };
        self.untracked += 1;
        let at = self.erase(&range).start;
        let mut piece = Paragraph::default();
        piece.push_units(code, &props, Content::Code, wrap);
        self.put_piece(&at, &piece);
        self.untracked -= 1;
    }

    /// Puts a list of all sources before the paragraph with the caret.
    pub fn insert_bibliography(&mut self, title: Option<&str>, source: &dyn FieldSource) -> bool {
        let place = self.selection.range().start;
        if !self.can_edit(&TextRange::at(place.clone())) {
            return false;
        }
        self.change(Action::InsertField, |editor| {
            let gallery = Control {
                kind: ControlKind::Gallery {
                    list: false,
                    gallery: Some(BIBLIOGRAPHIES.into()),
                    category: None,
                    unique: true,
                },
                id: Some(editor.free_control()),
                ..Control::default()
            };
            let outer = title.map(|_| Wrap::new(None, WrapKind::Control(gallery)));
            let mut blocks = Vec::new();
            if let Some(title) = title {
                let mut heading = Paragraph {
                    props: Arc::new(ParagraphProps {
                        style: editor.need_style("heading 1"),
                        ..ParagraphProps::default()
                    }),
                    wrap: outer.clone(),
                    ..Paragraph::default()
                };
                heading.push_text(title, &Arc::default());
                blocks.push(Arc::new(Block::Paragraph(heading)));
            }
            let own = Control {
                kind: ControlKind::Bibliography,
                id: Some(editor.free_control() + 1),
                ..Control::default()
            };
            let mut list = field_piece(" BIBLIOGRAPHY ", "", &Arc::default(), None);
            list.wrap = Some(Wrap::new(outer, WrapKind::Control(own)));
            blocks.push(Arc::new(Block::Paragraph(list)));
            editor.put_list(&place, blocks, source);
        });
        true
    }

    /// Puts paragraphs, the last of which is a field with a list, before the paragraph of a place
    /// and lets the field show its list.
    pub(super) fn put_list(
        &mut self,
        place: &Position,
        blocks: Vec<Arc<Block>>,
        source: &dyn FieldSource,
    ) {
        let (story, path) = (place.story, place.path.clone());
        let count = blocks.len();
        self.untracked += 1;
        self.replace_blocks(story, &path, 0, blocks);
        let first: Path = path.with_index(path.index() + count - 1);
        let range = TextRange::at(Position::new(story, first, 0));
        let length = |editor: &Self| {
            let blocks = editor
                .document
                .story(story)
                .and_then(|content| content.blocks_beside(&path));
            blocks.map_or(0, Vec::len)
        };
        let behind = length(self) - (path.index() + count);
        self.refresh_fields(&range, source);
        self.untracked -= 1;
        let next = path.with_index(length(self) - behind);
        self.selection = Selection::at(Position::new(story, next, place.offset as usize));
    }
}
