//! What screen readers and other programs that help people find in a document: its text with the
//! caret and the selection, and the tables, pictures, shapes and equations in it.

use crate::canvas::WordCanvas;
use crate::session::{SessionChange, WordSession};
use ferroui_base::media::Color;
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::{Point, Rect, Ref, WeakRef};
use ferroui_controls::automation::peers::{AutomationControlType, AutomationPeer};
use ferroui_controls::automation::provider::{
    TextAttribute, TextAttributeRun, TextAttributeSet, TextAttributeValue,
};
use ferroui_controls_office::{
    AutomationParts, AutomationText, PartChoice, PartState, PartsAutomationPeer,
};
use ferroui_word_layout::equations::Math;
use ferroui_word_layout::{Reach, StoryReading, TextLook};
use ferroui_word_model::edit::{Editor, Selection};
use ferroui_word_model::{
    Document, Drawing, Justification, Object, Path, Position, StoryId, TextRange, UnderlineKind,
    VerticalPosition,
};
use rustc_hash::FxHasher;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

/// What is not text but has a place in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Part {
    Object(Position),
    Table(Path),
    Cell(Path, usize, usize),
}

impl Part {
    /// The key of the part: the same for the same place.
    fn key(&self, story: StoryId) -> u64 {
        let mut hasher = FxHasher::default();
        (story, self).hash(&mut hasher);
        hasher.finish()
    }
}

struct CanvasParts {
    canvas: WeakRef<WordCanvas>,
    /// The text as it was read last, of a version of the layout.
    reading: RefCell<Option<(u64, Rc<StoryReading>)>>,
}

/// The peer of a canvas.
pub(crate) fn canvas_peer(canvas: &WordCanvas) -> Ref<AutomationPeer> {
    let parts = CanvasParts {
        canvas: canvas.to_ref().downgrade(),
        reading: RefCell::default(),
    };
    let parts = Rc::new(Shared(Rc::new(parts)));
    PartsAutomationPeer::new(canvas, AutomationControlType::Document, parts).upcast()
}

/// Tells programs that parts are others now, when one of them asked for the canvas.
pub(crate) fn refresh(canvas: &WordCanvas) {
    PartsAutomationPeer::refresh(canvas);
}

/// The parts of the canvas and its text are one thing.
struct Shared(Rc<CanvasParts>);

impl CanvasParts {
    fn place(&self) -> Option<(Ref<WordCanvas>, Rc<WordSession>)> {
        let canvas = self.canvas.upgrade()?;
        let session = canvas.session()?;
        Some((canvas, session))
    }

    /// The text of the story with the caret.
    fn reading(&self, session: &WordSession) -> Rc<StoryReading> {
        session.locate(|editor, locator| {
            let story = editor.selection().focus.story;
            let version = locator.version();
            if let Some((known, reading)) = &*self.reading.borrow() {
                if *known == version && reading.story() == story {
                    return reading.clone();
                }
            }
            let reading = Rc::new(locator.reading(story));
            *self.reading.borrow_mut() = Some((version, reading.clone()));
            reading
        })
    }

    /// The text on a page.
    fn text_on(session: &WordSession, reading: &StoryReading, page: usize) -> Range<usize> {
        let length = reading.text().len();
        if reading.story() != StoryId::BODY {
            return 0..length;
        }
        session.locate(|_, locator| {
            let start = |page| locator.page_start(page).map(|at| reading.offset(&at));
            let from = start(page).unwrap_or(0);
            let to = (page + 1..locator.made_pages()).find_map(start);
            from..to.unwrap_or(length).max(from)
        })
    }

    /// The text of the pages that have a control.
    fn shown(
        canvas: &WordCanvas,
        session: &WordSession,
        reading: &StoryReading,
    ) -> Option<Range<usize>> {
        let pages = canvas.shown_pages();
        let first = Self::text_on(session, reading, *pages.first()?);
        let last = Self::text_on(session, reading, *pages.last()?);
        Some(first.start..last.end.max(first.end))
    }

    /// The parts in some text that are not in others, with their places in the text.
    fn parts_of(reading: &StoryReading, range: &Range<usize>) -> Vec<(Part, Range<usize>)> {
        let mut parts: Vec<(Part, Range<usize>)> = Vec::new();
        for (path, place) in reading.tables() {
            let is_there = place.start < range.end && range.start < place.end;
            if is_there && path.steps.is_empty() {
                parts.push((Part::Table(path.clone()), place.clone()));
            }
        }
        let tables = parts.len();
        for (at, position) in reading.objects(range.clone()) {
            let is_in_table = parts[..tables].iter().any(|(_, place)| place.contains(&at));
            if !is_in_table {
                parts.push((Part::Object(position), at..at + 1));
            }
        }
        parts.sort_by_key(|(_, place)| place.start);
        parts
    }

    /// The part with a key, and its place in the text.
    fn find(&self, key: u64) -> Option<(Part, Range<usize>)> {
        let (canvas, session) = self.place()?;
        let reading = self.reading(&session);
        let story = reading.story();
        let shown = Self::shown(&canvas, &session, &reading)?;
        let parts = Self::parts_of(&reading, &shown);
        if let Some(found) = parts.iter().find(|(part, _)| part.key(story) == key) {
            return Some(found.clone());
        }
        let document = session.document();
        for (part, place) in parts {
            let Part::Table(path) = part else { continue };
            let cells = cells(&document, story, &path);
            if let Some(cell) = cells.into_iter().find(|cell| cell.key(story) == key) {
                return Some((cell, place));
            }
        }
        None
    }

    fn bounds(&self, part: &Part) -> Rect {
        let Some((canvas, session)) = self.place() else {
            return Rect::default();
        };
        let pages = canvas.shown_pages();
        session.locate(|editor, locator| {
            let story = editor.selection().focus.story;
            let mut all: Option<Rect> = None;
            let mut add = |page: usize, bounds: Rect| {
                let bounds = canvas.to_canvas_rect(page, bounds);
                all = Some(all.map_or(bounds, |all| all.union(bounds)));
            };
            match part {
                Part::Object(at) => {
                    let near = pages.first().copied().unwrap_or(0);
                    if let Some(place) = locator.object(at, near) {
                        add(place.page, place.place.bounds());
                    } else if let Some(place) = locator.equation(at, near) {
                        for (page, area) in place.areas() {
                            add(page, area.bounds());
                        }
                    }
                }
                Part::Table(path) => {
                    for page in pages {
                        for (own, place) in locator.tables(page, story) {
                            if own == *path {
                                add(page, place.bounds());
                            }
                        }
                    }
                }
                Part::Cell(path, row, cell) => {
                    for page in pages {
                        for place in locator.cells(page, story, path) {
                            if (place.row, place.cell) == (*row, *cell) {
                                add(page, place.place.bounds());
                            }
                        }
                    }
                }
            }
            all.unwrap_or_default()
        })
    }

    fn state(&self, key: u64) -> Option<PartState> {
        let (_, session) = self.place()?;
        let (part, _) = self.find(key)?;
        let bounds = self.bounds(&part);
        session.read(|editor| {
            let (document, story) = (editor.document(), editor.selection().focus.story);
            let state = |kind, name: String| PartState {
                kind,
                name,
                description: None,
                value: None,
                bounds,
                is_selected: None,
            };
            Some(match &part {
                Part::Object(at) => {
                    let object = document.paragraph(at)?.object_at(at.offset as usize)?;
                    let is_selected = editor.selection().range().start == *at
                        && editor.selection().range().end == at.with_offset(at.offset as usize + 1);
                    let state = match &**object {
                        Object::Drawing(drawing) => {
                            let (kind, name) = describe(drawing);
                            let text = text_in(document, drawing);
                            PartState {
                                value: text,
                                ..state(kind, name)
                            }
                        }
                        Object::Equation(equation) => {
                            let linear = Math::read(&equation.element).to_linear();
                            PartState {
                                value: Some(linear.clone()),
                                ..state(AutomationControlType::Text, linear)
                            }
                        }
                        _ => return None,
                    };
                    PartState {
                        is_selected: Some(is_selected),
                        ..state
                    }
                }
                Part::Table(path) => {
                    let table = document.story(story)?.table(path)?;
                    let columns = table.rows.iter().map(|row| row.cells.len()).max();
                    let size = format!("{} × {}", table.rows.len(), columns.unwrap_or(0));
                    let caption = table.props.caption.as_deref().unwrap_or_default();
                    let name = match caption.trim() {
                        "" => format!("Table {size}"),
                        caption => caption.to_owned(),
                    };
                    PartState {
                        description: Some(size),
                        ..state(AutomationControlType::Table, name)
                    }
                }
                Part::Cell(path, row, cell) => {
                    let text = text_of_cell(document, story, path, *row, *cell)?;
                    let place = format!("Row {}, Column {}", row + 1, cell + 1);
                    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    PartState {
                        name: if name.is_empty() { place.clone() } else { name },
                        description: Some(place),
                        value: Some(text),
                        ..state(AutomationControlType::DataItem, String::new())
                    }
                }
            })
        })
    }

    /// The text that a part has: the one of a box or of a cell.
    fn text_range(editor: &Editor, part: &Part) -> Option<TextRange> {
        let document = editor.document();
        match part {
            Part::Object(at) => {
                let stories = &document.drawing_at(at)?.stories;
                let story = *stories.first()?;
                Some(TextRange::new(
                    document.start_of(story),
                    document.end_of(story),
                ))
            }
            Part::Table(_) => None,
            Part::Cell(path, row, cell) => {
                let id = editor.selection().focus.story;
                let story = document.story(id)?;
                let blocks = &story.table(path)?.rows.get(*row)?.cells.get(*cell)?.blocks;
                let edge = |block: usize| path.inside(*row, *cell, block);
                let first = story.first_in(&edge(0))?;
                let last = story.last_in(&edge(blocks.len().checked_sub(1)?))?;
                let length = story.paragraph(&last)?.len();
                Some(TextRange::new(
                    Position::new(id, first, 0),
                    Position::new(id, last, length),
                ))
            }
        }
    }
}

fn cells(document: &Document, story: StoryId, path: &Path) -> Vec<Part> {
    let table = document.story(story).and_then(|story| story.table(path));
    let rows = table.iter().flat_map(|table| table.rows.iter().enumerate());
    rows.flat_map(|(row, cells)| {
        (0..cells.cells.len()).map(move |cell| Part::Cell(path.clone(), row, cell))
    })
    .collect()
}

fn text_of_cell(
    document: &Document,
    story: StoryId,
    path: &Path,
    row: usize,
    cell: usize,
) -> Option<String> {
    let table = document.story(story)?.table(path)?;
    let mut text = String::new();
    let blocks = &table.rows.get(row)?.cells.get(cell)?.blocks;
    ferroui_word_model::visit_paragraphs(blocks, &mut |paragraph| {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&paragraph.plain_text());
    });
    Some(text)
}

/// What a drawing is, and how it is called: by what describes it, or by its name.
fn describe(drawing: &Drawing) -> (AutomationControlType, String) {
    let kind = match drawing.stories.is_empty() {
        true => AutomationControlType::Image,
        false => AutomationControlType::Edit,
    };
    let named = [&drawing.description, &drawing.name];
    let name = named.into_iter().find(|name| !name.trim().is_empty());
    (kind, name.map_or("Picture", |name| name).to_owned())
}

fn text_in(document: &Document, drawing: &Drawing) -> Option<String> {
    let story = document.story(*drawing.stories.first()?)?;
    Some(story.plain_text().trim_end().to_owned())
}

impl AutomationParts for Shared {
    fn name(&self) -> Option<String> {
        let (_, session) = self.0.place()?;
        let path = session.path()?;
        Some(path.file_stem()?.to_string_lossy().into_owned())
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        let Some((canvas, session)) = self.0.place() else {
            return Vec::new();
        };
        let reading = self.0.reading(&session);
        let story = reading.story();
        let parts = match of {
            None => {
                let shown = CanvasParts::shown(&canvas, &session, &reading);
                let parts = shown.map(|shown| CanvasParts::parts_of(&reading, &shown));
                parts
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(part, _)| part)
                    .collect()
            }
            Some(of) => match self.0.find(of) {
                Some((Part::Table(path), _)) => cells(&session.document(), story, &path),
                _ => Vec::new(),
            },
        };
        parts.iter().map(|part: &Part| part.key(story)).collect()
    }

    fn state(&self, part: u64) -> Option<PartState> {
        self.0.state(part)
    }

    fn choose(&self, part: u64, choice: PartChoice) -> bool {
        let Some((_, session)) = self.0.place() else {
            return false;
        };
        let Some((part, _)) = self.0.find(part) else {
            return false;
        };
        session.edit(|editor| {
            let selection = match (&part, choice) {
                (Part::Object(at), PartChoice::Remove) => Some(Selection::at(at.clone())),
                (_, PartChoice::Remove) => None,
                (Part::Object(at), _) => {
                    let end = at.with_offset(at.offset as usize + 1);
                    Some(Selection::new(at.clone(), end))
                }
                (Part::Table(path), _) => {
                    let story = editor.selection().focus.story;
                    Selection::of_table(editor.document(), story, path)
                }
                (Part::Cell(path, row, cell), _) => {
                    let (story, at) = (editor.selection().focus.story, (*row, *cell));
                    Selection::of_cells(editor.document(), story, path, at, at)
                }
            };
            let Some(selection) = selection else {
                return false;
            };
            editor.select(selection);
            true
        })
    }

    fn can_set_value(&self, part: u64) -> bool {
        let found = self.0.place().zip(self.0.find(part));
        found.is_some_and(|((canvas, session), (part, _))| {
            !canvas.is_read_only()
                && session.read(|editor| {
                    let range = CanvasParts::text_range(editor, &part);
                    range.is_some_and(|range| editor.can_edit(&range))
                })
        })
    }

    fn set_value(&self, part: u64, value: &str) -> bool {
        let found = self.0.place().zip(self.0.find(part));
        let Some(((canvas, session), (part, _))) = found else {
            return false;
        };
        let range = session.read(|editor| CanvasParts::text_range(editor, &part));
        range.is_some_and(|range| replace(&canvas, &session, range, value))
    }

    fn bring_into_view(&self, part: u64) {
        if let (Some((canvas, _)), Some((part, _))) = (self.0.place(), self.0.find(part)) {
            canvas.bring_into_view_rect(self.0.bounds(&part));
        }
    }

    fn text(&self) -> Option<Rc<dyn AutomationText>> {
        Some(self.0.clone())
    }
}

/// Puts text in place of other text as one step. The caret is behind it then.
fn replace(canvas: &WordCanvas, session: &WordSession, range: TextRange, text: &str) -> bool {
    if canvas.is_read_only() || !session.read(|editor| editor.can_edit(&range)) {
        return false;
    }
    if range.is_empty() && text.is_empty() {
        return true;
    }
    session.edit(|editor| {
        editor.select_range(range);
        if text.is_empty() {
            editor.delete_backward(None)
        } else {
            editor.insert_text(text)
        }
    })
}

impl CanvasParts {
    /// Calls a handler after changes of one kind, for as long as the result is kept.
    fn observe(
        &self,
        handler: Rc<dyn Fn()>,
        is_meant: fn(SessionChange) -> bool,
    ) -> Rc<dyn IDisposable> {
        match self.canvas.upgrade() {
            Some(canvas) => canvas
                .changed(move |change| {
                    if is_meant(change) {
                        handler();
                    }
                })
                .detach(),
            None => Disposable::create(|| ()),
        }
    }
}

impl AutomationText for CanvasParts {
    fn text(&self) -> Rc<[u16]> {
        match self.place() {
            Some((_, session)) => self.reading(&session).text().clone(),
            None => Rc::new([]),
        }
    }

    fn selection(&self) -> Range<usize> {
        let Some((_, session)) = self.place() else {
            return 0..0;
        };
        let reading = self.reading(&session);
        let range = session.read(|editor| editor.selection().range());
        let start = reading.offset(&range.start);
        start..reading.offset(&range.end).max(start)
    }

    fn caret(&self) -> usize {
        let Some((_, session)) = self.place() else {
            return 0;
        };
        let focus = session.read(|editor| editor.selection().focus.clone());
        self.reading(&session).offset(&focus)
    }

    fn select(&self, range: Range<usize>) -> bool {
        let Some((_, session)) = self.place() else {
            return false;
        };
        let range = self.reading(&session).range(range);
        range.is_some_and(|range| {
            session.edit(|editor| editor.select(Selection::new(range.start, range.end)));
            true
        })
    }

    fn replace(&self, range: Range<usize>, text: &str) -> bool {
        let Some((canvas, session)) = self.place() else {
            return false;
        };
        let range = self.reading(&session).range(range);
        range.is_some_and(|range| replace(&canvas, &session, range, text))
    }

    fn line(&self, at: usize) -> Option<Range<usize>> {
        let (_, session) = self.place()?;
        let reading = self.reading(&session);
        let position = reading.position(at, true)?;
        let (start, end) = session.locate(|_, locator| locator.line(&position, false))?;
        let (start, mut end) = (reading.offset(&start), reading.offset(&end));
        // The number of a list is on the first line, and the end of the paragraph on the last.
        let text = reading.text();
        let before = text[..start].iter().rposition(|unit| *unit == 0x0A);
        let begin = before.map_or(0, |index| index + 1);
        let first = reading.position(begin, false)?;
        let is_first = first.offset == 0 && reading.offset(&first) == start;
        let start = if is_first { begin } else { start };
        if text
            .get(end)
            .is_some_and(|unit| matches!(unit, 0x0A..=0x0E))
        {
            end += 1;
        }
        Some(start..end)
    }

    fn page(&self, at: usize) -> Option<Range<usize>> {
        let (_, session) = self.place()?;
        let reading = self.reading(&session);
        let position = reading.position(at, true)?;
        let page = session.page_of(&position, 0)?;
        Some(Self::text_on(&session, &reading, page))
    }

    fn looks(&self, at: usize) -> TextAttributeRun {
        let found = self.place().and_then(|(canvas, session)| {
            let reading = self.reading(&session);
            let position = reading.position(at, true)?;
            let (look, same) = session.locate(|_, locator| locator.look(&position))?;
            let place = |offset: usize| reading.offset(&position.with_offset(offset));
            let (start, end) = (place(same.start).min(at), place(same.end).max(at + 1));
            Some(TextAttributeRun {
                range: start..end,
                attributes: attributes(&look, canvas.is_read_only()),
            })
        });
        found.unwrap_or(TextAttributeRun {
            range: at..at + 1,
            attributes: Vec::new(),
        })
    }

    fn bounds(&self, range: Range<usize>) -> Vec<Rect> {
        let Some((canvas, session)) = self.place() else {
            return Vec::new();
        };
        let Some(range) = self.reading(&session).range(range) else {
            return Vec::new();
        };
        let pages = canvas.shown_pages();
        session.locate(|_, locator| {
            let lines = pages.into_iter().flat_map(|page| {
                let lines = locator.selection(page, &range).into_iter();
                lines.map(move |line| (page, line.bounds()))
            });
            lines
                .map(|(page, line)| canvas.to_canvas_rect(page, line))
                .collect()
        })
    }

    fn place_at(&self, point: Point) -> Option<usize> {
        let (canvas, session) = self.place()?;
        let reading = self.reading(&session);
        let page = canvas.page_at(point)?;
        let on_page = canvas.to_page(page, point);
        let hit =
            session.locate(|_, locator| locator.hit(page, (on_page.x, on_page.y), Reach::All))?;
        (hit.position.story == reading.story()).then(|| reading.offset(&hit.position))
    }

    fn visible(&self) -> Vec<Range<usize>> {
        let Some((canvas, session)) = self.place() else {
            return Vec::new();
        };
        let reading = self.reading(&session);
        let seen = canvas.viewport();
        let pages = canvas.shown_pages().into_iter().filter_map(|page| {
            let on_screen = canvas.page_rect(page)?.intersect(seen);
            if on_screen.is_empty() {
                return None;
            }
            let all = Self::text_on(&session, &reading, page);
            // From the first line to the last one that is at least partly seen.
            let text = |point: Point| {
                let place = self.place_at(point).filter(|place| all.contains(place))?;
                self.line(place)
            };
            let first = text(on_screen.top_left()).map_or(all.start, |line| line.start);
            let last = text(on_screen.bottom_right()).map_or(all.end, |line| line.end);
            (first < last).then_some(first..last)
        });
        let mut visible: Vec<Range<usize>> = Vec::new();
        for range in pages {
            match visible.last_mut() {
                Some(last) if last.end >= range.start => last.end = last.end.max(range.end),
                _ => visible.push(range),
            }
        }
        visible
    }

    fn show(&self, range: Range<usize>) -> bool {
        let Some((canvas, session)) = self.place() else {
            return false;
        };
        let range = self.reading(&session).range(range);
        range.is_some_and(|range| {
            canvas.show_range(&range);
            true
        })
    }

    fn parts_in(&self, range: Range<usize>) -> Vec<u64> {
        let Some((_, session)) = self.place() else {
            return Vec::new();
        };
        let reading = self.reading(&session);
        let parts = Self::parts_of(&reading, &range);
        let inside = parts.iter().filter(|(_, place)| range.start <= place.start);
        inside.map(|(part, _)| part.key(reading.story())).collect()
    }

    fn range_of_part(&self, part: u64) -> Option<Range<usize>> {
        self.find(part).map(|(_, place)| place)
    }

    fn text_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.observe(handler, |change| change.document || change.reset)
    }

    fn selection_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.observe(handler, |change| change.selection || change.reset)
    }
}

/// How text looks, in the words of the platforms.
fn attributes(look: &TextLook, is_read_only: bool) -> TextAttributeSet {
    use TextAttribute as A;
    use TextAttributeValue as V;
    let (props, paragraph) = (&look.props, &look.paragraph.props);
    let on = |value: Option<bool>| value == Some(true);
    let color = |[red, green, blue]: [u8; 3]| V::Color(Color::from_rgb(red, green, blue));
    let points = |twips: Option<i32>| V::Number(f64::from(twips.unwrap_or(0)) / 20.0);
    let is_mirrored = on(paragraph.right_to_left);
    let align = match paragraph.justification {
        Some(Justification::Center) => 1,
        Some(Justification::End) => i32::from(!is_mirrored) * 2,
        Some(Justification::Start | Justification::NumTab) | None => i32::from(is_mirrored) * 2,
        Some(_) => 3,
    };
    let line = |is_there: bool| V::Integer(i32::from(is_there));
    let mut set = vec![
        (A::FontName, V::String(look.font.to_string())),
        (A::FontSize, V::Number(look.size)),
        (
            A::FontWeight,
            V::Integer(if on(props.bold) { 700 } else { 400 }),
        ),
        (
            A::FontStyle,
            V::String(if on(props.italic) { "italic" } else { "normal" }.to_owned()),
        ),
        (A::IsItalic, V::Bool(on(props.italic))),
        (A::IsReadOnly, V::Bool(is_read_only)),
        (A::IsHidden, V::Bool(on(props.vanish))),
        (A::ForegroundColor, color(look.color.unwrap_or_default())),
        (
            A::UnderlineStyle,
            V::Integer(match look.underline {
                None => 0,
                Some(UnderlineKind::Words) => 2,
                Some(UnderlineKind::Double) => 3,
                Some(UnderlineKind::Dotted) => 4,
                Some(UnderlineKind::Dash) => 5,
                Some(_) => 1,
            }),
        ),
        (
            A::StrikethroughStyle,
            line(on(props.strike) || on(props.double_strike)),
        ),
        (
            A::IsSubscript,
            V::Bool(props.vertical == Some(VerticalPosition::Subscript)),
        ),
        (
            A::IsSuperscript,
            V::Bool(props.vertical == Some(VerticalPosition::Superscript)),
        ),
        (A::HorizontalTextAlignment, V::Integer(align)),
        (A::IndentationFirstLine, points(paragraph.first_line)),
        (A::IndentationLeading, points(paragraph.indent_start)),
        (A::IndentationTrailing, points(paragraph.indent_end)),
        (A::MarginTop, points(paragraph.before)),
        (A::MarginBottom, points(paragraph.after)),
        (A::TextFlowDirections, V::Integer(i32::from(is_mirrored))),
    ];
    if let Some(ground) = look.ground {
        set.push((A::BackgroundColor, color(ground)));
    }
    set
}
