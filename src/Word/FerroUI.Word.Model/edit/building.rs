//! Building blocks: ready-made content that goes to places of its own, such as a cover page.

use super::{Action, Editor, Fragment, PasteMode, Selection, ShapeLook};
use crate::content::*;
use crate::props::*;
use crate::{chars, DocumentProperty, Path, Position, TextRange};
use std::sync::Arc;

/// The gallery that the content control around a cover page names.
const COVERS: &str = "Cover Pages";

fn is_cover(block: &Block) -> bool {
    Wrap::control(block.wrap()).is_some_and(|(_, control)| {
        matches!(&control.kind, ControlKind::Gallery { gallery: Some(name), .. } if &**name == COVERS)
    })
}

/// A property of the document that is put into a building block.
#[derive(Clone, Copy, Debug)]
pub struct PropertyPrompt<'a> {
    pub property: DocumentProperty,
    /// The words that ask for it while it has no value.
    pub words: &'a str,
    /// The value it gets where it has none yet. A date is such as `2024-05-06`.
    pub usual: Option<&'a str>,
    /// The form of a date.
    pub picture: Option<&'a str>,
}

impl<'a> PropertyPrompt<'a> {
    pub fn new(property: DocumentProperty, words: &'a str) -> Self {
        Self {
            property,
            words,
            usual: None,
            picture: None,
        }
    }
}

impl Editor {
    /// Puts a shape with text on the page and the caret into it. `look` is what the shape looks
    /// like; it gets a text of its own. In a box it goes into the line.
    pub fn insert_box(
        &mut self,
        (geometry, name): (&str, &str),
        size: (i64, i64),
        anchor: &Anchor,
        look: &ShapeLook,
    ) -> Option<StoryId> {
        if !self.can_edit_selection() {
            return None;
        }
        let in_box = self.story().kind == StoryKind::TextBox;
        self.change(Action::InsertShape, |editor| {
            let story = editor.document.add_story(Story::empty(StoryKind::TextBox));
            let look = ShapeLook {
                story: Some(story),
                ..look.clone()
            };
            let mut drawing = Drawing::shape(geometry, size, name, &look);
            if !in_box {
                drawing.set_anchor(Some(anchor));
            }
            if !editor.insert_drawing(drawing, Action::InsertShape) {
                return None;
            }
            editor.selection = Selection::at(Position::new(story, Path::top(0), 0));
            Some(story)
        })
    }

    /// Puts words at the caret that ask for a text: they are replaced when something is typed
    /// there later. What follows goes behind them.
    pub fn insert_prompt(&mut self, title: &str, words: &str) -> bool {
        self.change(Action::Control, |editor| {
            let start = editor.selection.range().start;
            if !editor.insert_text(words) {
                return false;
            }
            let end = editor.selection.focus.clone();
            editor.selection = Selection::new(start.clone(), end.clone());
            let is_done = editor.insert_control(ControlKind::Text { multi_line: false });
            if let Some(placed) = editor.document.control_at(&start) {
                editor.change_control(&placed, |control| {
                    control.title = Some(title.into());
                    control.shows_placeholder = true;
                });
            }
            editor.selection = Selection::at(end.clone());
            editor.behind = Some(end);
            is_done
        })
    }

    /// Puts a property of the document at the caret. It is the same wherever it is shown. What
    /// follows goes behind it.
    pub fn insert_property_prompt(&mut self, prompt: &PropertyPrompt) -> bool {
        let property = prompt.property;
        self.change(Action::Control, |editor| {
            let start = editor.selection.range().start;
            editor.document.need_cover(property);
            let binding = property.binding();
            if let (Some(place), Some(usual)) = (editor.document.data_place(&binding), prompt.usual)
            {
                if editor
                    .document
                    .data_at(&place)
                    .is_none_or(|known| known.is_empty())
                {
                    editor.document.set_data_at(&place, usual);
                }
            }
            if !editor.insert_prompt(property.title(), prompt.words) {
                return false;
            }
            let placed = |editor: &Self| editor.document.control_at(&start);
            if let Some(own) = placed(editor) {
                let mut kind = property.kind();
                if let (ControlKind::Date(date), Some(picture)) = (&mut kind, prompt.picture) {
                    date.format = Some(picture.into());
                }
                editor.change_control(&own, |control| control.kind = kind);
            }
            if let Some(own) = placed(editor) {
                editor.bind_control(&own, Some(&binding));
            }
            if let Some(own) = placed(editor) {
                let end = own.range.end;
                editor.selection = Selection::at(end.clone());
                editor.behind = Some(end);
            }
            true
        })
    }

    /// Replaces the headers or footers of the selected sections. `fill` writes each of them, with
    /// the caret in the empty one.
    pub fn fill_header(&mut self, footer: bool, fill: &mut dyn FnMut(&mut Self)) -> bool {
        if self.read_only {
            return false;
        }
        let (before, sections) = (self.selection.clone(), self.selected_sections());
        self.change(Action::Header, |editor| {
            let mut done: Vec<StoryId> = Vec::new();
            for section in sections {
                let (has_first, has_even) = {
                    let first = editor.document.sections()[section].1.title_page;
                    let even = editor.document.settings.even_and_odd_headers();
                    (first == Some(true), even)
                };
                let kinds = [
                    (PageKind::Default, true),
                    (PageKind::First, has_first),
                    (PageKind::Even, has_even),
                ];
                for (kind, _) in kinds.into_iter().filter(|(_, is_shown)| *is_shown) {
                    let Some(story) = editor.open_header(section, footer, kind) else {
                        continue;
                    };
                    if done.contains(&story) {
                        continue;
                    }
                    done.push(story);
                    editor.clear_story(story);
                    fill(editor);
                }
            }
            if before.focus.story == StoryId::BODY {
                editor.selection = before.valid(&editor.document);
            }
        });
        true
    }

    /// Leaves one empty paragraph of a header, in its style, with the caret in it.
    fn clear_story(&mut self, story: StoryId) {
        let Some(content) = self.document.story(story) else {
            return;
        };
        let (count, footer) = (content.blocks.len(), content.kind == StoryKind::Footer);
        let style = self.header_style(footer);
        let empty = Block::Paragraph(Paragraph {
            props: Arc::new(ParagraphProps {
                style,
                ..ParagraphProps::default()
            }),
            ..Paragraph::default()
        });
        let top = Path::top(0);
        self.replace_blocks(story, &top, count, vec![Arc::new(empty)]);
        self.selection = Selection::at(Position::new(story, top, 0));
        self.typing = None;
    }

    /// Whether the document begins with a cover page of the gallery.
    pub fn has_cover(&self) -> bool {
        self.document
            .body()
            .blocks
            .first()
            .is_some_and(|block| is_cover(block))
    }

    /// Puts a page before all others, in the place of one that was put there before, or only
    /// takes that away. The caret goes to the start of the text behind it.
    pub fn set_cover(&mut self, cover: Option<&Fragment>) -> bool {
        if self.read_only {
            return false;
        }
        let blocks = &self.document.body().blocks;
        let known = blocks.iter().take_while(|block| is_cover(block)).count();
        if known == 0 && cover.is_none() {
            return false;
        }
        let empty = |char: Option<u16>| {
            let mut paragraph = Paragraph::default();
            paragraph.text.extend(char);
            let length = paragraph.text.len();
            paragraph.push_run(length, &Arc::default(), Content::Text, None);
            Arc::new(Block::Paragraph(paragraph))
        };
        self.change(Action::InsertObject, |editor| {
            let (body, top) = (StoryId::BODY, Path::top(0));
            let rest = editor.document.body().blocks.len() - known;
            let Some(cover) = cover else {
                let with = if rest == 0 {
                    vec![empty(None)]
                } else {
                    Vec::new()
                };
                editor.replace_blocks(body, &top, known, with);
                editor.selection = Selection::at(editor.document.start_of(body));
                return;
            };
            editor.replace_blocks(body, &top, known, vec![empty(None), empty(None)]);
            editor.selection = Selection::at(Position::new(body, top.clone(), 0));
            editor.paste(cover, PasteMode::KeepSource);
            // The page ends with the paragraph behind what was put in.
            let count = editor.document.body().blocks.len() - rest;
            let page_end = vec![empty(Some(chars::PAGE_BREAK))];
            editor.replace_blocks(body, &Path::top(count - 1), 1, page_end);
            let kind = ControlKind::Gallery {
                list: false,
                gallery: Some(COVERS.into()),
                category: None,
                unique: true,
            };
            let wrap = Wrap::new(
                None,
                WrapKind::Control(Control {
                    kind,
                    ..Control::default()
                }),
            );
            let blocks = editor.document.body().blocks[..count].iter().map(|block| {
                let mut block = (**block).clone();
                let own = wrapped(block.wrap(), &wrap);
                block.set_wrap(Some(own));
                Arc::new(block)
            });
            let blocks = blocks.collect();
            editor.replace_blocks(body, &top, count, blocks);
            if rest == 0 {
                let end = Path::top(count);
                editor.replace_blocks(body, &end, 0, vec![empty(None)]);
            }
            editor.selection = Selection::at(Position::new(body, Path::top(count), 0));
        });
        true
    }

    /// The text of the selection in one line, for building blocks that are made of it.
    pub fn selected_line(&self) -> String {
        let range: TextRange = self.selection.range();
        let text = self.document.text_of(&range);
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// What is around a block, inside of something else.
fn wrapped(own: Option<&Arc<Wrap>>, outer: &Arc<Wrap>) -> Arc<Wrap> {
    let mut all = outer.clone();
    for wrap in Wrap::outside_in(own) {
        all = Wrap::new(Some(all), wrap.kind.clone());
    }
    all
}
