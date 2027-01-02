//! Fields in the text: their marks can lie in different paragraphs.

use crate::content::*;
use crate::{FieldCode, Path, Position, TextRange};
use smallvec::SmallVec;
use std::sync::Arc;

/// A field with the places of its marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// The place of the mark at its start.
    pub begin: Position,
    /// The place of the mark between the code and the result; absent for a field without one.
    pub separator: Option<Position>,
    /// The place of the mark at its end.
    pub end: Position,
    /// The fields around it.
    pub depth: usize,
}

impl Field {
    /// The whole field with its marks.
    pub fn range(&self) -> TextRange {
        TextRange {
            start: self.begin.clone(),
            end: self.end.with_offset(self.end.offset as usize + 1),
        }
    }

    /// The text that the field shows.
    pub fn result(&self) -> Option<TextRange> {
        let separator = self.separator.as_ref()?;
        Some(TextRange {
            start: separator.with_offset(separator.offset as usize + 1),
            end: self.end.clone(),
        })
    }

    /// The place behind the code.
    pub fn code_end(&self) -> &Position {
        self.separator.as_ref().unwrap_or(&self.end)
    }
}

/// The mark of a field at an offset of a paragraph.
fn mark(run: &Run) -> Option<&Object> {
    match run.content.object().map(|object| &**object) {
        Some(mark @ (Object::FieldBegin(_) | Object::FieldSeparator | Object::FieldEnd)) => {
            Some(mark)
        }
        _ => None,
    }
}

/// Collects the fields of paragraphs that are read in their order.
#[derive(Default)]
struct FieldReader {
    open: Vec<(Position, Option<Position>)>,
    found: Vec<Field>,
}

impl FieldReader {
    fn read(&mut self, story: StoryId, path: &Path, paragraph: &Paragraph) {
        for (start, run) in paragraph.spans() {
            let Some(mark) = mark(run) else { continue };
            let place = || Position::new(story, path.clone(), start);
            match mark {
                Object::FieldBegin(_) => self.open.push((place(), None)),
                Object::FieldSeparator => {
                    if let Some((_, separator)) = self.open.last_mut() {
                        separator.get_or_insert_with(place);
                    }
                }
                _ => {
                    if let Some((begin, separator)) = self.open.pop() {
                        self.found.push(Field {
                            begin,
                            separator,
                            end: place(),
                            depth: self.open.len(),
                        });
                    }
                }
            }
        }
    }
}

impl Story {
    /// The fields of the story, in the order of their starts.
    pub fn fields(&self, story: StoryId) -> Vec<Field> {
        let mut reader = FieldReader::default();
        let mut next = Some(self.first());
        while let Some(path) = next {
            if let Some(paragraph) = self.paragraph(&path) {
                reader.read(story, &path, paragraph);
            }
            next = self.next(&path);
        }
        reader.found.sort_by(|one, two| one.begin.cmp(&two.begin));
        reader.found
    }

    /// The fields around a place, the innermost first.
    pub fn fields_at(&self, position: &Position) -> Vec<Field> {
        let mut around = Vec::new();
        let mut from = position.clone();
        while let Some(begin) = self.field_begin_before(&from) {
            let Some(field) = self.field_from(&begin) else {
                break;
            };
            if field.end >= *position {
                around.push(field);
            }
            from = begin;
        }
        around
    }

    /// The field whose mark at the start is at a place.
    pub fn field_from(&self, begin: &Position) -> Option<Field> {
        let last = self.last();
        let mut depth = 0_usize;
        let mut separator = None;
        for (path, paragraph) in self.paragraphs(&begin.path, &last) {
            let first = if path == begin.path {
                begin.offset as usize
            } else {
                0
            };
            for (start, run) in paragraph.spans().filter(|(start, _)| *start >= first) {
                let Some(mark) = mark(run) else { continue };
                match mark {
                    Object::FieldBegin(_) => depth += 1,
                    Object::FieldSeparator if depth == 1 => {
                        separator = Some(Position::new(begin.story, path.clone(), start));
                    }
                    Object::FieldEnd => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            return Some(Field {
                                begin: begin.clone(),
                                separator,
                                end: Position::new(begin.story, path, start),
                                depth: 0,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    /// The start of the field that a place is in.
    fn field_begin_before(&self, position: &Position) -> Option<Position> {
        let mut closed = 0_usize;
        let mut path = position.path.clone();
        let mut limit = position.offset as usize;
        loop {
            let paragraph = self.paragraph(&path)?;
            let marks: SmallVec<[(usize, &Run); 8]> = paragraph
                .spans()
                .filter(|(start, run)| *start < limit && mark(run).is_some())
                .collect();
            for (start, run) in marks.into_iter().rev() {
                match mark(run) {
                    Some(Object::FieldEnd) => closed += 1,
                    Some(Object::FieldBegin(_)) => {
                        if closed == 0 {
                            return Some(Position::new(position.story, path, start));
                        }
                        closed -= 1;
                    }
                    _ => {}
                }
            }
            path = self.previous(&path)?;
            limit = usize::MAX;
        }
    }

    /// A range that holds the start and the end of each field it has a mark of.
    pub(crate) fn with_whole_fields(&self, range: &TextRange) -> TextRange {
        // The fields that begin in the range and do not end in it, and the other way round. A
        // mark between code and result alone belongs to a field around the range.
        let (mut open, mut closed, mut bare) = (0_usize, 0_usize, false);
        for (path, paragraph) in self.paragraphs(&range.start.path, &range.end.path) {
            let Some((from, to, _)) = range.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            for (start, run) in paragraph.spans() {
                if start < from || start >= to {
                    continue;
                }
                match mark(run) {
                    Some(Object::FieldBegin(_)) => open += 1,
                    Some(Object::FieldEnd) if open > 0 => open -= 1,
                    Some(Object::FieldEnd) => closed += 1,
                    Some(_) => bare |= open == 0,
                    None => {}
                }
            }
        }
        if bare && closed == 0 {
            // The code and the result belong together.
            closed = 1;
            open = open.max(1);
        }
        let mut whole = range.clone();
        for _ in 0..closed {
            match self.field_begin_before(&whole.start) {
                Some(begin) => whole.start = begin,
                None => break,
            }
        }
        if open > 0 {
            // The end of the outermost field that is open at the end of the range.
            if let Some(field) = self.fields_at(&whole.end).into_iter().nth(open - 1) {
                let end = field.end.with_offset(field.end.offset as usize + 1);
                whole.end = whole.end.max(end);
            }
        }
        whole
    }

    /// The code of a field, without the codes of fields in it.
    pub fn field_code(&self, field: &Field) -> String {
        let end = field.code_end();
        let mut code = Vec::new();
        let range = TextRange {
            start: field.begin.clone(),
            end: end.clone(),
        };
        // Of a field in the code the result counts.
        let mut inner: Vec<bool> = Vec::new();
        for (path, paragraph) in self.paragraphs(&field.begin.path, &end.path) {
            let Some((from, to, _)) = range.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            for (start, run) in paragraph.spans() {
                let (first, last) = (start.max(from), (start + run.length as usize).min(to));
                if first >= last {
                    continue;
                }
                match mark(run) {
                    Some(Object::FieldBegin(_)) => inner.push(true),
                    Some(Object::FieldSeparator) => {
                        if let Some(in_code) = inner.last_mut() {
                            *in_code = false;
                        }
                    }
                    Some(_) => {
                        inner.pop();
                    }
                    None if inner.iter().skip(1).any(|in_code| *in_code) => {}
                    None if run.content.object().is_none() => {
                        code.extend_from_slice(&paragraph.text[first..last]);
                    }
                    None => {}
                }
            }
        }
        String::from_utf16_lossy(&code)
    }

    /// The code of a field with what `inner` says in the place of each field in it, or what that
    /// field shows. It is in quotation marks where it would fall apart without them.
    pub(crate) fn code_with(
        &self,
        field: &Field,
        inner: &mut dyn FnMut(&Field) -> Option<String>,
    ) -> String {
        let end = field.code_end();
        let mut code = String::new();
        let (mut is_quoted, mut is_escaped) = (false, false);
        let mut from = field.begin.with_offset(field.begin.offset as usize + 1);
        for (path, paragraph) in self.paragraphs(&field.begin.path, &end.path) {
            for (start, run) in paragraph.spans() {
                let place = Position::new(field.begin.story, path.clone(), start);
                if place < from {
                    continue;
                }
                if place >= *end {
                    break;
                }
                if let Some(Object::FieldBegin(_)) = mark(run) {
                    let Some(part) = self.field_from(&place) else {
                        continue;
                    };
                    from = part.end.with_offset(part.end.offset as usize + 1);
                    let text = inner(&part).unwrap_or_else(|| self.shown_by(&part));
                    let plain = || text.replace('\\', "\\\\").replace('"', "\\\"");
                    let is_formula = code.trim_start().starts_with('=');
                    let falls_apart =
                        text.is_empty() || text.contains([' ', '\t', '\n', '"', '\\']);
                    if is_quoted {
                        code.push_str(&plain());
                    } else if falls_apart && !is_formula {
                        code.push('"');
                        code.push_str(&plain());
                        code.push('"');
                    } else {
                        code.push_str(&text);
                    }
                } else if run.content.object().is_none() {
                    let last = start + run.length as usize;
                    let text = String::from_utf16_lossy(&paragraph.text[start..last]);
                    for char in text.chars() {
                        let is_mark = matches!(char, '"' | '\u{201C}' | '\u{201D}');
                        if is_mark && !is_escaped {
                            is_quoted = !is_quoted;
                        }
                        is_escaped = is_quoted && char == '\\' && !is_escaped;
                    }
                    code.push_str(&text);
                }
            }
        }
        code
    }

    /// The text that a field shows.
    fn shown_by(&self, field: &Field) -> String {
        let Some(result) = field.result() else {
            return String::new();
        };
        let mut text = Vec::new();
        // Of a field in it only what it shows counts.
        let mut inner: Vec<bool> = Vec::new();
        for (path, paragraph) in self.paragraphs(&result.start.path, &result.end.path) {
            let Some((from, to, _)) = result.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            for (start, run) in paragraph.spans() {
                let (first, last) = (start.max(from), (start + run.length as usize).min(to));
                if first >= last {
                    continue;
                }
                match mark(run) {
                    Some(Object::FieldBegin(_)) => inner.push(true),
                    Some(Object::FieldSeparator) => {
                        if let Some(in_code) = inner.last_mut() {
                            *in_code = false;
                        }
                    }
                    Some(_) => {
                        inner.pop();
                    }
                    None if inner.contains(&true) || run.content.object().is_some() => {}
                    None => text.extend_from_slice(&paragraph.text[first..last]),
                }
            }
        }
        String::from_utf16_lossy(&text)
    }

    pub fn parsed_code(&self, field: &Field) -> FieldCode {
        FieldCode::parse(&self.code_with(field, &mut |_| None))
    }
}

/// The marks and the code of a field around a result, as the text of a paragraph.
pub(crate) fn field_piece(
    code: &str,
    result: &str,
    props: &Arc<crate::RunProps>,
    wrap: Option<Arc<Wrap>>,
) -> Paragraph {
    let mut piece = Paragraph::default();
    piece.push_object(
        Object::FieldBegin(FieldMark::default()),
        props,
        wrap.clone(),
    );
    piece.push_units(code, props, Content::Code, wrap.clone());
    piece.push_object(Object::FieldSeparator, props, wrap.clone());
    piece.push_units(result, props, Content::Text, wrap.clone());
    piece.push_object(Object::FieldEnd, props, wrap);
    piece
}
