//! Comments and the threads they make.

use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{Comment, Document, Path, Position, ProtectionKind, TextRange};
use std::sync::Arc;

impl Document {
    /// The comments in a story with the text each is about, in the order of the text.
    pub fn commented(&self, story: StoryId) -> Vec<(u32, TextRange)> {
        let Some(content) = self.story(story) else {
            return Vec::new();
        };
        let mut found: Vec<(u32, TextRange)> = Vec::new();
        for (path, paragraph) in content.paragraphs(&content.first(), &content.last()) {
            let place = |offset: usize| Position::new(story, path.clone(), offset);
            for point in &paragraph.points {
                let place = place(point.offset as usize);
                match point.kind {
                    PointKind::CommentStart { id } => found.push((id, TextRange::at(place))),
                    PointKind::CommentEnd { id } => {
                        if let Some((_, range)) = found.iter_mut().rev().find(|(own, _)| *own == id)
                        {
                            range.end = place;
                        }
                    }
                    _ => {}
                }
            }
            for (start, run) in paragraph.spans() {
                if let Some(Object::Comment { id }) = run.content.object().map(|object| &**object) {
                    // A comment without a range is about the place of its mark.
                    if !found.iter().any(|(own, _)| own == id) {
                        found.push((*id, TextRange::at(place(start))));
                    }
                }
            }
        }
        found
    }

    /// The comment that a thread begins with.
    pub fn thread_of(&self, id: u32) -> Option<&Comment> {
        let mut comment = self.comment(id)?;
        for _ in 0..self.comments.len() {
            match comment.parent.and_then(|parent| self.comment(parent)) {
                Some(parent) => comment = parent,
                None => break,
            }
        }
        Some(comment)
    }
}

impl Editor {
    /// Whether the document takes comments.
    pub fn can_comment(&self) -> bool {
        !self.read_only
            && !matches!(
                self.protection(),
                ProtectionKind::ReadOnly | ProtectionKind::Forms
            )
    }

    /// Adds a comment about the selected text, or about the word at the caret, and returns its
    /// number.
    pub fn add_comment(&mut self, text: &str) -> Option<u32> {
        let mut range = self.selection.range();
        let kind = self.document.story(range.start.story)?.kind;
        if !self.can_comment() || kind == StoryKind::Comment {
            return None;
        }
        if range.is_empty() {
            range = self.word_at(&range.start).unwrap_or(range);
        }
        if range.end.offset == 0 && range.end.path != range.start.path {
            // The mark of a paragraph is not shown, so the comment ends before it.
            let before = self
                .document
                .story(range.start.story)?
                .previous(&range.end.path)?;
            let length = self
                .document
                .story(range.start.story)?
                .paragraph(&before)
                .map_or(0, Paragraph::len);
            range.end = Position::new(range.start.story, before, length);
        }
        self.change(Action::Comment, |editor| {
            let id = editor.new_comment(text, None);
            editor.mark_comment(&range, id);
            Some(id)
        })
    }

    /// Answers a comment. The answer is about the same text.
    pub fn reply(&mut self, to: u32, text: &str) -> Option<u32> {
        if !self.can_comment() {
            return None;
        }
        let parent = self.document.thread_of(to)?.id;
        let (story, _) = self.place_of_comment(parent)?;
        self.change(Action::Comment, |editor| {
            let id = editor.new_comment(text, Some(parent));
            let range = editor
                .document
                .commented(story)
                .into_iter()
                .find(|(own, _)| *own == parent)
                .map(|(_, range)| range)?;
            editor.mark_comment(&range, id);
            Some(id)
        })
    }

    /// The text of a comment without its formatting.
    pub fn comment_text(&self, id: u32) -> Option<String> {
        let comment = self.document.comment(id)?;
        let text = self.document.story(comment.story)?.plain_text();
        Some(text.trim_end_matches('\n').to_owned())
    }

    /// Writes other text into a comment.
    pub fn set_comment_text(&mut self, id: u32, text: &str) -> bool {
        if !self.can_comment() || self.comment_text(id).is_none_or(|old| old == text) {
            return false;
        }
        self.change(Action::Comment, |editor| {
            // A new comment with the text, whose story the old one takes.
            let new = editor.new_comment(text, None);
            let comments = Arc::make_mut(&mut editor.document.comments);
            let story = comments
                .iter()
                .find(|comment| comment.id == new)
                .map(|comment| comment.story);
            comments.retain(|comment| comment.id != new);
            let comment = comments.iter_mut().find(|comment| comment.id == id);
            if let Some((comment, story)) = comment.zip(story) {
                comment.story = story;
            }
        });
        true
    }

    /// Notes that a thread is done, or that it is open again.
    pub fn set_comment_done(&mut self, id: u32, done: bool) -> bool {
        let Some(id) = self.document.thread_of(id).map(|comment| comment.id) else {
            return false;
        };
        if !self.can_comment() {
            return false;
        }
        self.change(Action::Comment, |editor| {
            for comment in Arc::make_mut(&mut editor.document.comments) {
                if comment.id == id || comment.parent == Some(id) {
                    comment.done = done;
                }
            }
        });
        true
    }

    /// Deletes a comment; with the first one of a thread its answers go too.
    pub fn delete_comment(&mut self, id: u32) -> bool {
        let gone: Vec<u32> = self
            .document
            .comments
            .iter()
            .filter(|comment| comment.id == id || comment.parent == Some(id))
            .map(|comment| comment.id)
            .collect();
        self.delete_comments(&gone)
    }

    /// Deletes all comments.
    pub fn delete_all_comments(&mut self) -> bool {
        let gone: Vec<u32> = self
            .document
            .comments
            .iter()
            .map(|comment| comment.id)
            .collect();
        self.delete_comments(&gone)
    }

    fn delete_comments(&mut self, gone: &[u32]) -> bool {
        if gone.is_empty() || !self.can_comment() {
            return false;
        }
        self.change(Action::Comment, |editor| {
            let stories = editor.document.shown_stories();
            for story in stories {
                editor.remove_comment_places(story, gone);
            }
            Arc::make_mut(&mut editor.document.comments)
                .retain(|comment| !gone.contains(&comment.id));
        });
        true
    }

    fn remove_comment_places(&mut self, story: StoryId, gone: &[u32]) {
        let Some(content) = self.document.story(story) else {
            return;
        };
        let is_gone =
            |object: &Object| matches!(object, Object::Comment { id } if gone.contains(id));
        let has = |paragraph: &Paragraph| {
            paragraph.points.iter().any(|point| {
                matches!(&point.kind, PointKind::CommentStart { id } | PointKind::CommentEnd { id }
                    if gone.contains(id))
            }) || paragraph
                .runs
                .iter()
                .filter_map(|run| run.content.object())
                .any(|object| is_gone(object))
        };
        let paths: Vec<Path> = content
            .paragraphs(&content.first(), &content.last())
            .filter(|(_, paragraph)| has(paragraph))
            .map(|(path, _)| path)
            .collect();
        for path in paths {
            let mut removed = Vec::new();
            self.update_paragraph(story, &path, |paragraph| {
                paragraph.points.retain(|point| {
                    !matches!(&point.kind, PointKind::CommentStart { id } | PointKind::CommentEnd { id }
                        if gone.contains(id))
                });
                removed = paragraph
                    .spans()
                    .filter(|(_, run)| run.content.object().is_some_and(|object| is_gone(object)))
                    .map(|(start, _)| start)
                    .collect::<Vec<_>>();
                for start in removed.iter().rev() {
                    paragraph.remove(*start..start + 1);
                }
            });
            let moved = |mut position: Position| {
                if position.story == story && position.path == path {
                    let before = removed
                        .iter()
                        .filter(|start| **start < position.offset as usize);
                    position.offset -= before.count() as u32;
                }
                position
            };
            if self.selection.focus.path == path || self.selection.anchor.path == path {
                self.selection = Selection::new(
                    moved(self.selection.anchor.clone()),
                    moved(self.selection.focus.clone()),
                );
            }
        }
    }

    /// Makes a comment with its own text and returns its number.
    fn new_comment(&mut self, text: &str, parent: Option<u32>) -> u32 {
        let id = self
            .document
            .comments
            .iter()
            .map(|comment| comment.id + 1)
            .max()
            .unwrap_or(0);
        let style = self.need_style("annotation text");
        let mark = self.need_style("annotation reference");
        let props = Arc::new(ParagraphProps {
            style,
            ..ParagraphProps::default()
        });
        let blocks = text
            .split('\n')
            .enumerate()
            .map(|(index, line)| {
                let mut paragraph = Paragraph {
                    props: props.clone(),
                    ..Paragraph::default()
                };
                if index == 0 {
                    let props = Arc::new(RunProps {
                        style: mark.clone(),
                        ..RunProps::default()
                    });
                    paragraph.push_object(Object::CommentNumber, &props, None);
                }
                paragraph.push_text(line.trim_end_matches('\r'), &Arc::default());
                Arc::new(Block::Paragraph(paragraph))
            })
            .collect();
        let story = self.document.add_story(Story {
            kind: StoryKind::Comment,
            blocks,
        });
        let comment = Comment {
            id,
            author: self.now(),
            initials: Some(self.initials.clone()).filter(|initials| !initials.is_empty()),
            story,
            parent,
            done: false,
            durable_id: None,
        };
        Arc::make_mut(&mut self.document.comments).push(comment);
        id
    }

    /// Puts the marks of a comment around a range.
    fn mark_comment(&mut self, range: &TextRange, id: u32) {
        let story = range.start.story;
        let style = self.need_style("annotation reference");
        let props = Arc::new(RunProps {
            style,
            ..RunProps::default()
        });
        let end = range.end.offset as usize;
        self.update_paragraph(story, &range.end.path, |paragraph| {
            // The marks of a thread stand in the order of its comments.
            let mut at = end;
            while paragraph
                .object_at(at)
                .is_some_and(|object| matches!(&**object, Object::Comment { .. }))
            {
                at += 1;
            }
            let wrap = super::text::wrap_between(paragraph, at);
            let mut piece = Paragraph::default();
            piece.push_object(Object::Comment { id }, &props, wrap);
            paragraph.add_point(end, PointKind::CommentEnd { id });
            paragraph.insert(at, &piece);
        });
        self.update_paragraph(story, &range.start.path, |paragraph| {
            paragraph.add_point(range.start.offset as usize, PointKind::CommentStart { id });
            // A start goes before an end at the same place.
            paragraph.points.sort_by_key(|point| {
                let closes = matches!(point.kind, PointKind::CommentEnd { id: own } if own == id);
                (point.offset, closes)
            });
        });
    }

    /// The story a comment is in and the text it is about.
    pub fn place_of_comment(&self, id: u32) -> Option<(StoryId, TextRange)> {
        self.document.shown_stories().into_iter().find_map(|story| {
            let places = self.document.commented(story);
            let (_, range) = places.into_iter().find(|(own, _)| *own == id)?;
            Some((story, range))
        })
    }

    /// Goes to the next or the previous comment and returns it. The text it is about is selected.
    pub fn go_to_comment(&mut self, forward: bool) -> Option<u32> {
        let selected = self.selection.range();
        let mut places: Vec<(u32, TextRange)> = Vec::new();
        for story in self.document.shown_stories() {
            places.extend(
                self.document
                    .commented(story)
                    .into_iter()
                    .filter(|(id, _)| {
                        self.document
                            .comment(*id)
                            .is_some_and(|comment| comment.parent.is_none())
                    }),
            );
        }
        let here = |range: &TextRange| range.start.story == selected.start.story;
        let index = if forward {
            places
                .iter()
                .position(|(_, range)| {
                    here(range)
                        && *range != selected
                        && range.start >= selected.start
                        && (range.start > selected.start || range.end > selected.end)
                })
                .unwrap_or(0)
        } else {
            places
                .iter()
                .rposition(|(_, range)| here(range) && range.start < selected.start)
                .unwrap_or(places.len().saturating_sub(1))
        };
        let (id, range) = places.get(index)?.clone();
        self.select_range(range);
        Some(id)
    }

    /// The word around a place.
    pub(crate) fn word_at(&self, position: &Position) -> Option<TextRange> {
        let paragraph = self.paragraph_at(position)?;
        let at = (position.offset as usize).min(paragraph.len());
        let inside = |index: usize| {
            crate::pattern::is_word(paragraph.text[index])
                && paragraph
                    .run_of(index)
                    .is_some_and(|run| matches!(run.content, Content::Text))
        };
        let start = (0..at).rev().take_while(|index| inside(*index)).last();
        let end = (at..paragraph.len())
            .take_while(|index| inside(*index))
            .last()
            .map(|index| index + 1);
        let (start, end) = (start.unwrap_or(at), end.unwrap_or(at));
        (start < end).then(|| TextRange {
            start: position.with_offset(start),
            end: position.with_offset(end),
        })
    }
}
