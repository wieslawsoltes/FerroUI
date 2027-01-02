//! Typing into a shape: where the caret is in its text, what the keys and the pointer do to it, and
//! the changes of the text. The shape is drawn as it will be all the time.

use super::keyboard::platform_keys;
use super::pointer::{Drag, Keys};
use super::SpreadsheetGrid;
use crate::charts::object_of;
use ferroui_base::input::platform::{ClipboardExtensions, PlatformHotkeyConfiguration};
use ferroui_base::input::{Key, KeyEventArgs, KeyGesture, KeyModifiers};
use ferroui_base::media::DrawingContext;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Matrix, Point};
use ferroui_drawingml::text::{Autofit, CharacterProperties, Paragraph, TextBody, TextPosition, TextRange};
use ferroui_openxml_charts::figure::FigureText;
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_rendering::Hit;
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

ferroui_base::ferro_thread_local! {
    /// The text that was copied last from a shape, with its look.
    static COPIED: RefCell<Option<(String, Vec<Arc<Paragraph>>)>> = const { RefCell::new(None) };
}

/// A shape whose size is as near as this to what its text needs stays as it is, in pixels.
const NEAR: f64 = 0.5;
/// How much of the room for a text belongs to the edge of its shape, by which that is moved.
const BORDER: f64 = 5.0;

/// The place in the text of a shape where the keys type.
#[derive(Clone, Debug)]
pub(crate) struct ShapeCaret {
    pub id: u32,
    /// Where the selection begins, and where the caret is.
    pub anchor: TextPosition,
    pub focus: TextPosition,
    /// At the end of a line that wraps: on that line and not on the next one.
    trailing: bool,
    /// Where the caret wants to be when it goes up or down.
    column: Option<f64>,
    /// The look of what is typed next, when a command gave it one.
    pub typed: Option<Arc<CharacterProperties>>,
    /// What an input method has until now, and the caret before it.
    composed: Option<(TextRange, Box<ShapeCaret>)>,
    /// Steps with the same number are taken back together.
    step: u32,
}

impl ShapeCaret {
    fn new(id: u32, range: TextRange) -> Self {
        let (anchor, focus) = (range.start, range.end);
        Self { id, anchor, focus, trailing: false, column: None, typed: None, composed: None, step: 0 }
    }

    pub fn range(&self) -> TextRange {
        TextRange::new(self.anchor, self.focus)
    }

    fn go(&mut self, to: TextPosition, trailing: bool, extends: bool) {
        (self.focus, self.trailing) = (to, trailing);
        if !extends {
            self.anchor = to;
        }
        self.typed = None;
        // What is typed elsewhere is another step.
        self.step += 1;
    }
}

/// The text of a shape as it is on the screen.
struct ShownText {
    text: Rc<FigureText>,
    /// From the coordinates of the text to those of the grid.
    to_grid: Matrix,
}

impl ShownText {
    fn to_text(&self, at: Point) -> Point {
        self.to_grid.try_invert().map_or(at, |inverse| at * inverse)
    }
}

/// What moves the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Character,
    Word,
    Line,
    Paragraph,
    LineEdge,
    Text,
}

impl SpreadsheetGrid {
    /// Where the keys type in the selected shape.
    pub(crate) fn shape_caret(&self) -> Option<ShapeCaret> {
        self.shape_caret.borrow().clone()
    }

    pub fn is_typing_in_shape(&self) -> bool {
        self.shape_caret.borrow().is_some()
    }

    /// Gives what is typed next a look.
    pub(crate) fn set_typed_characters(&self, characters: Arc<CharacterProperties>) {
        if let Some(caret) = self.shape_caret.borrow_mut().as_mut() {
            caret.typed = Some(characters);
        }
        self.raise_state();
    }

    /// The object of a shape with its text. A shape that shows a cell has no text of its own.
    fn shape_text(&self, id: u32) -> Option<(DrawingObject, TextBody)> {
        let object = self.read(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).and_then(object_of).cloned());
        let object = object.flatten()?;
        let is_linked = object.content().attr("textlink").is_some_and(|link| !link.is_empty());
        let body = object.text().filter(|_| !is_linked)?;
        Some((object, body))
    }

    fn shown_text(&self, id: u32) -> Option<ShownText> {
        let mut borrowed = self.scene.borrow_mut();
        let scene = borrowed.as_mut()?;
        let text = scene.painted(id)?.text.clone()?;
        let place = scene.drawing_places().iter().find(|place| place.id == id)?.matrix;
        let unit = scene.view()?.unit();
        // Only the place in the grid depends on the pane that the drawing is in.
        let corner = Point::new(place.m31, place.m32);
        let linear = Matrix { m31: 0.0, m32: 0.0, ..place } * Matrix::create_scale(unit, unit);
        drop(borrowed);
        let corner = self.place_in_grid(corner)?;
        let to_grid = text.transform * linear * Matrix::create_translation(corner.x, corner.y);
        Some(ShownText { to_grid, text })
    }

    /// Begins to type into a shape: with everything selected, at a point of the grid, or at the end.
    pub(crate) fn type_in_shape(&self, id: u32, selects_all: bool, at: Option<Point>) -> bool {
        if self.is_read_only.get() || self.selected_drawings() != [id] {
            return false;
        }
        let Some((_, body)) = self.shape_text(id) else { return false };
        let is_known = self.shape_caret.borrow().as_ref().is_some_and(|caret| caret.id == id);
        if !is_known {
            let end = body.end();
            let all = TextRange { start: if selects_all { body.start() } else { end }, end };
            *self.shape_caret.borrow_mut() = Some(ShapeCaret::new(id, all));
            self.set_edited_shape(Some(id));
        }
        if let Some(at) = at {
            self.put_caret(at, false);
        }
        self.shape_view.focus();
        self.on_caret_moved(true);
        true
    }

    /// Tells the scene which shape is typed into.
    fn set_edited_shape(&self, id: Option<u32>) {
        if let Some(scene) = self.scene.borrow_mut().as_mut() {
            scene.set_edited_drawing(id);
        }
        self.refresh();
    }

    /// Leaves the text. The shape stays selected.
    pub(crate) fn end_shape_text(&self) -> bool {
        self.end_composition();
        if self.shape_caret.take().is_none() {
            return false;
        }
        self.set_edited_shape(None);
        self.shape_view.update(None, 0);
        self.update_overlay();
        if self.shape_view.is_focused() {
            self.focus_cells();
        }
        self.raise_state();
        true
    }

    /// Keeps the caret in the text after a change of the workbook.
    pub(super) fn keep_shape_caret(&self) {
        let Some(mut caret) = self.shape_caret() else { return };
        let Some((_, body)) = self.shape_text(caret.id).filter(|_| self.selected_drawings() == [caret.id]) else {
            self.end_shape_text();
            return;
        };
        (caret.anchor, caret.focus) = (body.clamp(caret.anchor), body.clamp(caret.focus));
        *self.shape_caret.borrow_mut() = Some(caret);
        self.on_caret_moved(false);
    }

    /// Shows the caret where it is now, and scrolls to it with `shows`.
    fn on_caret_moved(&self, shows: bool) {
        let line = self.caret_line();
        let color = self.shape_caret().and_then(|caret| {
            let shown = self.shown_text(caret.id)?;
            self.scene.borrow().as_ref()?.text_color(&shown.text, caret.focus.paragraph)
        });
        self.shape_view.update(line, color.unwrap_or(0xFF00_0000));
        self.update_overlay();
        if let Some((from, to)) = line.filter(|_| shows) {
            let size = self.bounds().size();
            let is_seen = |at: Point| (0.0..=size.width).contains(&at.x) && (0.0..=size.height).contains(&at.y);
            if !is_seen(from) || !is_seen(to) {
                if let Some(Hit::Cell { cell, .. }) = self.hit(to) {
                    self.show_range(RangeRef::cell(cell));
                }
            }
        }
        self.shape_view.notify_client();
        self.raise_state();
    }

    /// The ends of the caret in the grid.
    pub(crate) fn caret_line(&self) -> Option<(Point, Point)> {
        let caret = self.shape_caret()?;
        let shown = self.shown_text(caret.id)?;
        let (from, to) = shown.text.layout.caret(caret.focus, caret.trailing)?;
        Some((from * shown.to_grid, to * shown.to_grid))
    }

    /// Changes the text of the shape and the caret as one step. Says whether something was changed.
    fn edit_shape_text(
        &self,
        name: &'static str,
        is_typed: bool,
        change: impl FnOnce(&mut TextBody, &mut ShapeCaret) -> bool,
    ) -> bool {
        self.end_composition();
        let (Some(session), Some(mut caret)) = (self.session(), self.shape_caret()) else { return false };
        let Some((object, mut body)) = self.shape_text(caret.id) else { return false };
        if self.is_read_only.get() || !change(&mut body, &mut caret) {
            return false;
        }
        if !is_typed {
            caret.step += 1;
        }
        let (id, sheet, step) = (caret.id, session.active_sheet(), format!("text {} {}", caret.id, caret.step));
        let content = DrawingContent::Other(Arc::new(object.with_text(&body)));
        caret.column = None;
        *self.shape_caret.borrow_mut() = Some(caret);
        let is_done = session
            .edit_joined(name, &step, |workbook| {
                workbook.change_drawings(sheet, &[id], |drawing| drawing.content = content.clone())
            })
            .is_some();
        if is_done {
            self.fit_shape(id, name, &step);
            self.on_caret_moved(true);
        } else {
            self.keep_shape_caret();
        }
        is_done
    }

    /// Makes a shape as high as its text, where it says so, or also as wide.
    fn fit_shape(&self, id: u32, name: &'static str, step: &str) {
        let (Some(shown), Some(size)) = (self.shown_text(id), self.size_of(id)) else { return };
        let text = &shown.text;
        if text.properties.autofit != Some(Autofit::Shape) {
            return;
        }
        // The room around the text belongs to the form of the shape.
        let needed = text.layout.needed_size(&text.properties);
        let (extra_width, extra_height) = (size.width - text.area.width, size.height - text.area.height);
        let width = if text.properties.wraps() { size.width } else { needed.width + extra_width };
        let height = needed.height + extra_height;
        if (width - size.width).abs() < NEAR && (height - size.height).abs() < NEAR {
            return;
        }
        self.resize_joined(id, name, step, ferroui_base::Size::new(width, height));
    }

    // Typing

    /// Whether what is typed goes into a shape: the one that is typed into, or the one that is
    /// selected, at the end of its text.
    pub(super) fn takes_shape_text(&self) -> bool {
        match self.selected_drawings()[..] {
            [id] => self.is_typing_in_shape() || self.type_in_shape(id, false, None),
            _ => false,
        }
    }

    /// Types a text that is not from an input method any more.
    pub(super) fn type_shape_text(&self, text: &str) -> bool {
        let text: String = text.chars().filter(|character| !character.is_control()).collect();
        if text.is_empty() {
            return false;
        }
        self.insert_in_shape("Typing", true, &text)
    }

    fn insert_in_shape(&self, name: &'static str, is_typed: bool, text: &str) -> bool {
        self.edit_shape_text(name, is_typed, |body, caret| {
            let range = caret.range();
            let is_replaced = !range.is_empty();
            // What takes the place of a selection looks like its first character.
            let look = is_replaced.then(|| {
                let first = TextPosition { offset: range.start.offset + 1, ..range.start };
                body.paragraphs[range.start.paragraph].properties_at(body.clamp(first).offset)
            });
            let at = if is_replaced { body.delete(range) } else { range.start };
            let end = body.insert(at, text, caret.typed.clone().or(look));
            (caret.anchor, caret.focus, caret.trailing) = (end, end, true);
            true
        })
    }

    fn delete_in_shape(&self, forward: bool, by_word: bool) -> bool {
        let is_typed = self.shape_caret().is_some_and(|caret| caret.range().is_empty());
        self.edit_shape_text("Delete", is_typed, |body, caret| {
            let mut range = caret.range();
            if range.is_empty() {
                let other = match by_word {
                    true => body.next_word(caret.focus, forward),
                    false => body.next_caret(caret.focus, forward),
                };
                range = TextRange::new(caret.focus, other);
            }
            if range.is_empty() {
                return false;
            }
            let at = body.delete(range);
            (caret.anchor, caret.focus, caret.trailing, caret.typed) = (at, at, false, None);
            true
        });
        true
    }

    /// Selects all of the text. Says whether a shape is typed into.
    pub(super) fn select_all_in_shape(&self) -> bool {
        let text = self.shape_caret().and_then(|caret| self.shape_text(caret.id));
        if let Some((_, body)) = &text {
            self.select_shape_text(body.all());
        }
        text.is_some()
    }

    fn select_shape_text(&self, range: TextRange) {
        if let Some(caret) = self.shape_caret.borrow_mut().as_mut() {
            (caret.anchor, caret.focus, caret.trailing, caret.column) = (range.start, range.end, true, None);
            caret.typed = None;
            caret.step += 1;
        }
        self.on_caret_moved(false);
    }

    fn move_shape_caret(&self, motion: Motion, forward: bool, extends: bool) {
        let Some(mut caret) = self.shape_caret() else { return };
        let (Some((_, body)), Some(shown)) = (self.shape_text(caret.id), self.shown_text(caret.id)) else { return };
        let (range, layout) = (caret.range(), &shown.text.layout);
        let mut column = None;
        let (to, trailing) = match motion {
            // Without Shift the arrows leave a selection at its edge.
            Motion::Character if !extends && !range.is_empty() => {
                if forward {
                    (range.end, true)
                } else {
                    (range.start, false)
                }
            }
            Motion::Character => (body.next_caret(caret.focus, forward), forward),
            Motion::Word => (body.next_word(caret.focus, forward), false),
            Motion::Line => {
                let wanted = caret.column.unwrap_or_else(|| layout.column(caret.focus, caret.trailing));
                column = Some(wanted);
                let next = layout.line_down(caret.focus, caret.trailing, wanted, if forward { 1 } else { -1 });
                next.unwrap_or((if forward { body.end() } else { body.start() }, false))
            }
            Motion::Paragraph => {
                let at = caret.focus.paragraph;
                let to = match forward {
                    true if at + 1 < body.paragraphs.len() => TextPosition::new(at + 1, 0),
                    true => body.end(),
                    false if caret.focus.offset > 0 => TextPosition::new(at, 0),
                    false => TextPosition::new(at.saturating_sub(1), 0),
                };
                (to, false)
            }
            Motion::LineEdge => layout.line_edge(caret.focus, caret.trailing, forward).unwrap_or((caret.focus, false)),
            Motion::Text => (if forward { body.end() } else { body.start() }, false),
        };
        caret.go(to, trailing, extends);
        caret.column = column;
        *self.shape_caret.borrow_mut() = Some(caret);
        self.on_caret_moved(true);
    }

    /// What a key does while a shape is typed into.
    pub(super) fn shape_key(&self, e: &KeyEventArgs) -> bool {
        let Some(caret) = self.shape_caret() else { return false };
        if caret.composed.is_some() {
            // The input method has the keys.
            return matches!(e.key, Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down);
        }
        let keys = platform_keys();
        let matches = |gestures: &[KeyGesture]| gestures.iter().any(|gesture| gesture.matches(Some(e)));
        if matches(&keys.copy) {
            return self.copy();
        }
        if matches(&keys.cut) {
            return self.cut();
        }
        if matches(&keys.paste) {
            self.paste(Default::default());
            return true;
        }
        if matches(&keys.undo) {
            return self.session().is_some_and(|session| session.undo());
        }
        if matches(&keys.redo) {
            return self.session().is_some_and(|session| session.redo());
        }
        if matches(&keys.select_all) {
            self.select_all();
            return true;
        }
        if self.caret_key(e, &keys) {
            return true;
        }
        let command = e.key_modifiers.intersects(keys.command_modifiers);
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let word = e.key_modifiers.intersects(keys.whole_word_text_action_modifiers);
        match e.key {
            Key::Escape => self.end_shape_text(),
            Key::Back => self.delete_in_shape(false, word),
            Key::Delete if !shift => self.delete_in_shape(true, word),
            Key::Enter if !command => self.insert_in_shape("Typing", true, if shift { "\u{B}" } else { "\n" }),
            Key::Tab if !command => self.insert_in_shape("Typing", true, "\t"),
            // The cells behind the shape stay as they are.
            Key::PageUp | Key::PageDown if !command => true,
            _ => false,
        }
    }

    /// The keys that move the caret, with Shift also the end of the selection.
    fn caret_key(&self, e: &KeyEventArgs, keys: &PlatformHotkeyConfiguration) -> bool {
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let word = e.key_modifiers.intersects(keys.whole_word_text_action_modifiers);
        let matches = |gestures: &[KeyGesture]| gestures.iter().any(|gesture| gesture.matches(Some(e)));
        let edges = [
            (&keys.move_cursor_to_the_start_of_document, Motion::Text, false, false),
            (&keys.move_cursor_to_the_end_of_document, Motion::Text, true, false),
            (&keys.move_cursor_to_the_start_of_document_with_selection, Motion::Text, false, true),
            (&keys.move_cursor_to_the_end_of_document_with_selection, Motion::Text, true, true),
            (&keys.move_cursor_to_the_start_of_line, Motion::LineEdge, false, false),
            (&keys.move_cursor_to_the_end_of_line, Motion::LineEdge, true, false),
            (&keys.move_cursor_to_the_start_of_line_with_selection, Motion::LineEdge, false, true),
            (&keys.move_cursor_to_the_end_of_line_with_selection, Motion::LineEdge, true, true),
        ];
        let edge = edges.into_iter().find(|(gestures, ..)| matches(gestures));
        let (motion, forward, extends) = match (edge, e.key) {
            (Some((_, motion, forward, extends)), _) => (motion, forward, extends),
            (None, Key::Left | Key::Right) => {
                let forward = (e.key == Key::Right) != self.is_caret_mirrored();
                (if word { Motion::Word } else { Motion::Character }, forward, shift)
            }
            (None, Key::Up | Key::Down) => (if word { Motion::Paragraph } else { Motion::Line }, e.key == Key::Down, shift),
            _ => return false,
        };
        self.move_shape_caret(motion, forward, extends);
        true
    }

    /// Whether the text at the caret goes from right to left.
    fn is_caret_mirrored(&self) -> bool {
        let caret = self.shape_caret();
        let shown = caret.as_ref().and_then(|caret| self.shown_text(caret.id));
        shown.zip(caret).is_some_and(|(shown, caret)| {
            let paragraph = shown.text.layout.paragraphs.get(caret.focus.paragraph);
            paragraph.is_some_and(|paragraph| paragraph.shaped.is_right_to_left())
        })
    }

    // The clipboard

    pub(super) fn copy_shape_text(&self, is_cut: bool) -> bool {
        let Some(caret) = self.shape_caret().filter(|caret| !caret.range().is_empty()) else { return true };
        let Some((_, body)) = self.shape_text(caret.id) else { return true };
        let (text, parts) = (body.text_in(caret.range()).replace('\u{B}', "\n"), body.slice(caret.range()));
        COPIED.with_borrow_mut(|copied| *copied = Some((text.clone(), parts)));
        self.put_text(text);
        if is_cut {
            self.delete_in_shape(true, false);
        }
        true
    }

    pub(super) fn paste_in_shape(&self) {
        let Some(clipboard) = self.clipboard() else {
            let text = COPIED.with_borrow(|copied| copied.as_ref().map(|(text, _)| text.clone()));
            self.paste_shape_text(&text.unwrap_or_default());
            return;
        };
        let weak = self.to_ref().downgrade();
        Dispatcher::ui_thread().spawn_local(async move {
            let text = clipboard.try_get_text_async().await.ok().flatten().unwrap_or_default();
            if let Some(this) = weak.upgrade() {
                this.paste_shape_text(&text);
            }
        });
    }

    fn paste_shape_text(&self, text: &str) {
        let text = text.replace("\r\n", "\n");
        let text = text.strip_suffix('\n').unwrap_or(&text);
        if text.is_empty() {
            return;
        }
        // What was copied in a shape keeps its look.
        let own = COPIED.with_borrow(|copied| {
            copied.as_ref().filter(|(known, _)| known.trim_end_matches('\n') == text).map(|(_, parts)| parts.clone())
        });
        let Some(parts) = own else {
            self.insert_in_shape("Paste", false, text);
            return;
        };
        self.edit_shape_text("Paste", false, |body, caret| {
            let at = body.delete(caret.range());
            let end = body.insert_paragraphs(at, &parts);
            (caret.anchor, caret.focus, caret.trailing, caret.typed) = (end, end, true, None);
            true
        });
    }

    // The pointer

    /// Whether a point is on the text of a shape, or in the room for it while it is typed into.
    fn is_on_shape_text(&self, id: u32, at: Point) -> bool {
        if self.is_read_only.get() {
            return false;
        }
        let Some(shown) = self.shown_text(id) else { return false };
        let at = shown.to_text(at);
        let is_edited = self.shape_caret.borrow().as_ref().is_some_and(|caret| caret.id == id);
        let layout = &shown.text.layout;
        match is_edited {
            true => shown.text.area.deflate(BORDER / self.cells_zoom()).contains(at),
            false => layout.bounds().contains(at) && layout.hit(at).is_some_and(|hit| hit.2) && self.shape_text(id).is_some(),
        }
    }

    /// What a press does to the text of the drawing under the pointer. Says whether it was on it.
    pub(super) fn press_shape_text(&self, id: u32, at: Point, clicks: i32, keys: Keys) -> bool {
        if keys.command || !self.is_on_shape_text(id, at) {
            return false;
        }
        let is_edited = self.shape_caret.borrow().as_ref().is_some_and(|caret| caret.id == id);
        if !is_edited {
            if keys.shift {
                return false;
            }
            self.select_drawings(&[id]);
            if !self.type_in_shape(id, false, None) {
                return false;
            }
        }
        self.shape_view.focus();
        match clicks {
            1 => self.put_caret(at, keys.shift && is_edited),
            clicks => {
                if let Some((caret, (_, body))) = self.shape_caret().zip(self.shape_text(id)) {
                    let range = match clicks {
                        2 => body.word_at(caret.focus),
                        _ => {
                            let line = caret.focus.paragraph;
                            TextRange {
                                start: TextPosition::new(line, 0),
                                end: TextPosition::new(line, body.paragraphs[line].len()),
                            }
                        }
                    };
                    self.select_shape_text(range);
                }
            }
        }
        self.start_drag(Drag::Text { now: at });
        true
    }

    /// Puts the caret at a point of the grid, or only the end of the selection.
    pub(super) fn put_caret(&self, at: Point, extends: bool) {
        let Some(mut caret) = self.shape_caret() else { return };
        let Some(shown) = self.shown_text(caret.id) else { return };
        let Some((to, trailing, _)) = shown.text.layout.hit(shown.to_text(at)) else { return };
        self.end_composition();
        caret.composed = None;
        caret.go(to, trailing, extends);
        caret.column = None;
        *self.shape_caret.borrow_mut() = Some(caret);
        self.on_caret_moved(false);
    }

    pub(super) fn has_text_cursor(&self, id: u32, at: Point) -> bool {
        self.is_on_shape_text(id, at)
    }

    /// Draws what is selected of the text, and a line below what an input method has until now.
    pub(super) fn draw_shape_text(&self, context: &mut DrawingContext, accent: u32) {
        let Some(caret) = self.shape_caret() else { return };
        let Some(shown) = self.shown_text(caret.id) else { return };
        let fill = crate::util::brush(accent & 0x00FF_FFFF | 0x5000_0000);
        let state = context.push_transform(shown.to_grid);
        for rect in shown.text.layout.selection(caret.range()) {
            context.draw_rectangle(Some(&fill), None, rect, 0.0, 0.0, &Default::default());
        }
        if let Some((range, _)) = &caret.composed {
            let pen = crate::util::pen(accent, 1.0);
            for rect in shown.text.layout.selection(*range) {
                context.draw_line(&pen, rect.bottom_left(), rect.bottom_right());
            }
        }
        context.pop(state);
    }

    // Input methods

    /// The paragraph with the caret, and the selection in it.
    pub(super) fn surrounding_text(&self) -> Option<(String, TextPosition, TextPosition)> {
        let caret = self.shape_caret()?;
        let (_, body) = self.shape_text(caret.id)?;
        Some((body.paragraphs.get(caret.focus.paragraph)?.text(), caret.anchor, caret.focus))
    }

    pub(super) fn select_surrounding(&self, from: usize, to: usize) {
        let Some(paragraph) = self.shape_caret().map(|caret| caret.focus.paragraph) else { return };
        let (anchor, focus) = (TextPosition::new(paragraph, from), TextPosition::new(paragraph, to));
        if let Some(caret) = self.shape_caret.borrow_mut().as_mut() {
            (caret.anchor, caret.focus) = (anchor, focus);
        }
        self.keep_shape_caret();
    }

    /// Shows what an input method has until now in the text, without changing the workbook.
    pub(super) fn compose_in_shape(&self, text: Option<&str>) {
        self.end_composition();
        let (Some(text), Some(session), Some(before)) = (text, self.session(), self.shape_caret()) else { return };
        let Some((object, mut body)) = self.shape_text(before.id).filter(|_| !self.is_read_only.get()) else { return };
        let at = body.delete(before.range());
        let end = body.insert(at, text, before.typed.clone());
        let (id, sheet) = (before.id, session.active_sheet());
        let content = DrawingContent::Other(Arc::new(object.with_text(&body)));
        let composed = Some((TextRange::new(at, end), Box::new(before.clone())));
        *self.shape_caret.borrow_mut() = Some(ShapeCaret { anchor: end, focus: end, trailing: true, composed, ..before });
        session.preview(Some(&|workbook| workbook.change_drawings(sheet, &[id], |drawing| drawing.content = content.clone())));
        self.on_caret_moved(true);
    }

    /// Takes back what an input method had. When it is finished, it comes again as typed text.
    fn end_composition(&self) {
        let before = self.shape_caret.borrow_mut().as_mut().and_then(|caret| caret.composed.take()).map(|(_, before)| *before);
        if let Some(before) = before {
            *self.shape_caret.borrow_mut() = Some(before);
            if let Some(session) = self.session() {
                session.preview(None);
            }
        }
    }
}
