//! What a pointer does to the pages: setting the caret, selecting, dragging text and objects, and
//! drawing with the tools.

use super::chart::ChartDrag;
use super::ink::{force_of, Stroke};
use super::objects::ObjectDrag;
use super::outline::SectionDrag;
use super::table_marks::TableDrag;
use super::tables::EdgeDrag;
use super::target::Target;
use super::{Selecting, WordCanvas, WordTool};
use ferroui_base::input::{
    FocusChangedEventArgs, HoldingRoutedEventArgs, HoldingState, InputElementImpl,
    InputElementImplExt, Key, KeyEventArgs, KeyModifiers, MouseButton, PointerCaptureLostEventArgs,
    PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs, PointerType,
    StandardCursorType, TextInputEventArgs,
};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Point, Rect, Vector};
use ferroui_word_layout::TextHit;
use ferroui_word_model::edit::{Editor, Selection};
use ferroui_word_model::{Hyperlink, Path, Position, StoryId, TextRange};
use std::time::Duration;

/// How far the pointer moves before a press becomes a drag.
const DRAG_DISTANCE: f64 = 3.0;
/// How often the pages scroll while something is dragged out of the visible part.
const SCROLL: Duration = Duration::from_millis(30);

/// By what a selection of text grows while it is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grain {
    Character,
    Word,
    Sentence,
    Line,
    Paragraph,
}

/// What the pointer is doing. Points are in the control.
pub(super) enum Drag {
    None,
    Text {
        anchor: TextRange,
        grain: Grain,
    },
    /// A button went down on selected text, which is not dragged yet. Without that it sets the
    /// caret there.
    Press {
        start: Point,
        caret: Option<(Position, bool)>,
    },
    /// A part of the equation with the caret.
    Equation,
    MoveText {
        to: Option<Position>,
        copies: bool,
    },
    Object(Box<ObjectDrag>),
    Chart(Box<ChartDrag>),
    Edge(Box<EdgeDrag>),
    Table(Box<TableDrag>),
    Rows(StoryId, Path, usize),
    Columns(StoryId, Path, usize),
    Cells(StoryId, Path, (usize, usize)),
    /// A part of an outline.
    Section(SectionDrag),
    /// A finger that has done nothing yet, and may scroll the pages.
    Touch {
        start: Point,
        clicks: i32,
    },
    /// The grip at an end of the selection, or at the caret without another end.
    Grip {
        other: Option<Position>,
        to_line: Vector,
    },
    /// A stroke of a pen.
    Ink(Box<Stroke>),
    /// The eraser for strokes: where it was last, and how wide it is.
    Erase(Point, Option<u32>),
    /// A rectangle for something new.
    Draw {
        start: Point,
        now: Point,
    },
}

/// What of the keyboard changes a drag.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Keys {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
}

impl Keys {
    fn of(modifiers: KeyModifiers) -> Self {
        Self {
            shift: modifiers.contains(KeyModifiers::SHIFT),
            control: modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::META),
            alt: modifiers.contains(KeyModifiers::ALT),
        }
    }
}

impl InputElementImpl for WordCanvas {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if e.handled() || this.session.borrow().is_none() {
            return;
        }
        let point = e.get_current_point(Some(this));
        let keys = Keys::of(e.key_modifiers());
        if e.pointer().type_() == PointerType::Touch {
            if this.touch(point.position, e.click_count(), keys) {
                this.capture_pointer(e.pointer());
                this.pointer.set(Some(point.position));
                e.prevent_gesture_recognition();
                e.set_handled(true);
            }
            return;
        }
        // A pen selects as a mouse does, and the pages do not scroll with it.
        e.prevent_gesture_recognition();
        this.forget_touch();
        this.focus();
        if point.properties.is_right_button_pressed {
            this.press_right(point.position);
            e.set_handled(true);
        } else if point.properties.is_left_button_pressed {
            this.capture_pointer(e.pointer());
            this.pointer.set(Some(point.position));
            this.force.set(force_of(&point));
            let turned = point.properties.is_eraser || point.properties.is_inverted;
            match turned && !this.is_read_only() {
                // The other end of a pen wipes away, whatever the tool is.
                true => this.press_ink(&WordTool::InkEraser(this.ink_eraser()), point.position),
                false => this.press(point.position, e.click_count(), keys),
            }
            e.set_handled(true);
        }
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        if matches!(&*this.drag.borrow(), Drag::Touch { .. }) {
            return;
        }
        let at = e.get_position(Some(this));
        this.pointer.set(Some(at));
        let keys = Keys::of(e.key_modifiers());
        this.follows_links.set(keys.control);
        if matches!(&*this.drag.borrow(), Drag::None) {
            this.update_hovered(at);
            this.update_heading(Some(at));
            this.update_cursor();
            this.tell_selecting(Selecting::Moved(at));
            return;
        }
        e.prevent_gesture_recognition();
        e.set_handled(true);
        let draws = matches!(&*this.drag.borrow(), Drag::Ink(_));
        if draws {
            this.move_ink(&e.get_intermediate_points(Some(this)));
        } else {
            this.drag_to(at, keys);
            this.scroll_to_pointer(keys);
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        let touched = match &*this.drag.borrow() {
            Drag::Touch { start, clicks } => Some((*start, *clicks)),
            _ => None,
        };
        if let Some(touched) = touched {
            let keys = Keys::of(e.key_modifiers());
            this.lift(touched, e.get_position(Some(this)), keys);
            return;
        }
        let is_dragging = !matches!(&*this.drag.borrow(), Drag::None);
        if e.initial_press_mouse_button() == MouseButton::Left && is_dragging {
            this.release(e.get_position(Some(this)), Keys::of(e.key_modifiers()));
            e.pointer().capture(None);
            e.set_handled(true);
        }
    }

    fn on_holding(this: &Self, e: &HoldingRoutedEventArgs) {
        Self::parent_on_holding(this, e);
        if e.holding_state() == HoldingState::Started && this.hold() {
            e.set_handled(true);
        }
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_exited(this, e);
        this.pointer.set(None);
        this.update_tip(None);
        this.update_heading(None);
        this.add_mark.borrow_mut().take();
        if this.hovered.borrow_mut().take().is_some() {
            this.overlay.invalidate_visual();
        }
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        this.cancel_drag();
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        this.forget_touch();
        if !is_modifier(e.key) {
            this.tell_selecting(Selecting::Ended);
        }
        if !e.handled() && this.key_down(e) {
            e.set_handled(true);
        }
    }

    fn on_text_input(this: &Self, e: &TextInputEventArgs) {
        Self::parent_on_text_input(this, e);
        if e.handled() {
            return;
        }
        this.forget_touch();
        this.tell_selecting(Selecting::Ended);
        if let Some(text) = e.text.as_deref() {
            if this.type_text(text) {
                e.set_handled(true);
            }
        }
    }

    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);
        if let Some(editor) = this.find_ancestor_of_type::<crate::WordEditor>(false) {
            editor.canvas_got_focus(this);
        }
        this.update_caret(false);
    }

    fn on_lost_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_lost_focus(this, e);
        this.end_composition();
        this.update_caret(false);
        this.tell_selecting(Selecting::Left);
    }
}

pub(super) fn far(start: Point, at: Point) -> bool {
    (at.x - start.x).abs() >= DRAG_DISTANCE || (at.y - start.y).abs() >= DRAG_DISTANCE
}

impl WordCanvas {
    pub(super) fn start_drag(&self, drag: Drag) {
        *self.drag.borrow_mut() = drag;
        self.overlay.invalidate_visual();
    }

    /// Gives up what the pointer is doing.
    pub(super) fn cancel_drag(&self) -> bool {
        let drag = self.drag.replace(Drag::None);
        *self.scrolling.borrow_mut() = None;
        match drag {
            Drag::None => return false,
            Drag::Object(_) | Drag::Edge(_) => {
                self.edit(|editor| editor.cancel_gesture());
            }
            Drag::Chart(drag) if drag.is_moving => {
                self.edit(|editor| editor.cancel_gesture());
            }
            Drag::Table(drag) if drag.is_moving => {
                self.edit(|editor| editor.cancel_gesture());
            }
            Drag::Erase(..) => {
                self.edit(Editor::end_typing);
            }
            _ => {}
        }
        self.overlay.invalidate_visual();
        true
    }

    pub(super) fn press(&self, at: Point, clicks: i32, keys: Keys) {
        self.update_tip(None);
        self.tell_selecting(Selecting::Ended);
        self.end_composition();
        if !keys.shift {
            self.extends.set(false);
        }
        let tool = self.tool();
        if matches!(tool, WordTool::Pen(_) | WordTool::InkEraser(_)) {
            return self.press_ink(&tool, at);
        }
        if !matches!(tool, WordTool::Select | WordTool::FormatPainter { .. }) {
            self.start_drag(Drag::Draw { start: at, now: at });
            return;
        }
        self.leave_form_for(at);
        match self.target_at(at) {
            Target::Handle(handle) => {
                let object = self.selected_place();
                let drag = object.and_then(|object| self.start_object(&object, Some(handle), at));
                if let Some(drag) = drag {
                    self.start_drag(Drag::Object(Box::new(drag)));
                }
            }
            Target::ChartHandle(x, y) => self.press_chart_handle((x, y), at),
            Target::Table(story, table) => {
                if let Some(drag) = self.press_table(story, &table, at) {
                    self.start_drag(Drag::Table(Box::new(drag)));
                }
            }
            Target::TableCorner => {
                let hovered = self.hovered.borrow().clone();
                let drag = hovered.and_then(|table| self.start_table(&table, true, at));
                if let Some(drag) = drag {
                    self.start_drag(Drag::Table(Box::new(drag)));
                }
            }
            Target::Add => {
                let mark = self.add_mark.borrow_mut().take();
                if let Some(mark) = mark {
                    self.add_at_mark(&mark);
                    self.update_hovered(at);
                }
            }
            Target::TableEdge(page, edge) => {
                if let Some(drag) = self.start_edge(page, &edge, at) {
                    self.start_drag(Drag::Edge(Box::new(drag)));
                }
            }
            Target::Row(story, table, row) => {
                self.select_rows(story, &table, row, row);
                self.start_drag(Drag::Rows(story, table, row));
            }
            Target::Column(story, table, cell) => {
                self.select_columns(story, &table, cell, cell);
                self.start_drag(Drag::Columns(story, table, cell));
            }
            Target::Cell(story, table, row, cell) => {
                if clicks == 2 {
                    self.select_rows(story, &table, row, row);
                    return;
                }
                self.select_cells(story, &table, (row, cell), (row, cell));
                self.start_drag(Drag::Cells(story, table, (row, cell)));
            }
            Target::Object(object) => {
                let follows = clicks <= 1 && (keys.control || self.is_read_only());
                let link = follows.then(|| self.link_of(&object, at)).flatten();
                if link.is_some_and(|link| self.follow(&link)) {
                    return;
                }
                let adds = (keys.shift || keys.control) && object.floating;
                let is_part = !adds
                    && (self.press_chart(&object, at, clicks)
                        || self.press_diagram(&object, at, clicks));
                if is_part {
                    return;
                }
                if clicks == 2 {
                    self.open_object(&object, at);
                    return;
                }
                self.press_object(&object, at, keys);
            }
            Target::Edge(page, footer) if clicks == 2 => {
                self.open_edge_at(page, footer, at);
            }
            Target::Body if clicks == 2 => {
                self.leave_edge();
                if let Some((_, hit)) = self.text_at(at) {
                    self.select_to(hit.position, hit.trailing, false);
                }
            }
            Target::Body | Target::Nothing => {}
            Target::Edge(..) => {
                if let Some((page, hit)) = self.text_at(at) {
                    self.press_text(page, &hit, at, clicks, keys);
                }
            }
            Target::Text(page, hit) => self.press_text(page, &hit, at, clicks, keys),
            Target::Margin(hit) => {
                let grain = match clicks {
                    _ if keys.control => return self.select_all(),
                    0 | 1 => Grain::Line,
                    2 => Grain::Paragraph,
                    _ => return self.select_all(),
                };
                self.press_grain(&hit, grain, keys);
            }
            Target::Control => self.open_control(),
            Target::Mark(place) => self.press_mark(&place, at, clicks),
        }
    }

    fn press_text(&self, _page: usize, hit: &TextHit, at: Point, clicks: i32, keys: Keys) {
        if let Some(place) = &hit.equation {
            // A selection of the text goes on over the equation.
            let extends = keys.shift && !self.is_in_equation();
            if !extends && self.press_equation(place, clicks, keys) {
                self.start_drag(Drag::Equation);
                return;
            }
        }
        let follows = keys.control || self.is_read_only();
        if clicks <= 1 && follows && self.follow_link(hit.character.as_ref()) {
            return;
        }
        if let Some(character) = hit.character.as_ref().filter(|_| clicks == 2) {
            // The number of a note leads to its text, and back.
            let is_followed = self.edit(|editor| {
                let old = editor.selection().clone();
                editor.set_caret(character.clone());
                let is_followed = editor.follow_note();
                if !is_followed {
                    editor.select(old);
                }
                is_followed
            });
            if is_followed == Some(true) {
                return;
            }
        }
        if let Some(character) = hit.character.as_ref().filter(|_| !keys.shift) {
            if clicks <= 1 && self.toggle_check_at(character) {
                return;
            }
            if self.press_form(character, clicks) {
                return;
            }
        }
        let grain = match clicks {
            0 | 1 if keys.control => Grain::Sentence,
            0 | 1 => Grain::Character,
            2 => Grain::Word,
            _ => Grain::Paragraph,
        };
        let is_selected = |editor: &Editor| {
            !editor.selection().is_caret()
                && editor
                    .selection()
                    .ranges(editor.document())
                    .iter()
                    .any(|range| range.start <= hit.position && hit.position < range.end)
        };
        let can_move = grain == Grain::Character && !keys.shift && !self.is_read_only();
        if can_move && hit.character.is_some() && self.read(is_selected) == Some(true) {
            let caret = Some((hit.position.clone(), hit.trailing));
            self.start_drag(Drag::Press { start: at, caret });
            return;
        }
        self.press_grain(hit, grain, keys);
    }

    /// Begins to select text letter by letter, or by larger parts.
    fn press_grain(&self, hit: &TextHit, grain: Grain, keys: Keys) {
        let selection = self.read(|editor| editor.selection().clone());
        let same = selection.filter(|known| keys.shift && known.anchor.story == hit.position.story);
        let anchor = match same {
            Some(known) => TextRange::at(known.anchor),
            None => self.grow(&hit.position, hit.trailing, grain),
        };
        self.select_from(&anchor, grain, hit);
        self.start_drag(Drag::Text { anchor, grain });
    }

    /// The part of the text around a place.
    fn grow(&self, at: &Position, trailing: bool, grain: Grain) -> TextRange {
        let none = || TextRange::at(at.clone());
        let Some(session) = self.session() else {
            return none();
        };
        session.locate(|editor, locator| match grain {
            Grain::Character => none(),
            Grain::Word => locator.word(at).map_or_else(none, |(word, _)| word),
            Grain::Sentence => locator.sentence(at).unwrap_or_else(none),
            Grain::Line => locator
                .line(at, trailing)
                .map_or_else(none, |(start, end)| {
                    TextRange::new(start, with_mark(editor, end))
                }),
            Grain::Paragraph => {
                let Some(paragraph) = editor.document().paragraph(at) else {
                    return none();
                };
                let end = with_mark(editor, at.with_offset(paragraph.len()));
                TextRange::new(at.with_offset(0), end)
            }
        })
    }

    /// Selects from the part the selection began with to the one at a place.
    fn select_from(&self, anchor: &TextRange, grain: Grain, hit: &TextHit) {
        if anchor.start.story != hit.position.story {
            return;
        }
        let here = self.grow(&hit.position, hit.trailing, grain);
        self.column.set(None);
        self.edit(|editor| {
            let back = here.start < anchor.start;
            let mut selection = if back {
                Selection::new(anchor.end.clone(), here.start)
            } else {
                Selection::new(anchor.start.clone(), here.end.max(anchor.end.clone()))
            };
            selection.trailing = grain == Grain::Character && hit.trailing;
            editor.select(selection);
            if grain == Grain::Character && anchor.is_empty() {
                editor.select_placeholder();
            }
        });
    }

    pub(super) fn press_right(&self, at: Point) {
        self.end_composition();
        self.cancel_drag();
        let target = self.target_at(at);
        match &target {
            Target::Object(object) => {
                self.press_chart(object, at, 2);
                self.press_diagram(object, at, 2);
                let end = object
                    .position
                    .with_offset(object.position.offset as usize + 1);
                self.edit(|editor| editor.select(Selection::new(object.position.clone(), end)));
            }
            Target::Table(story, table) => {
                self.select_table(*story, table);
            }
            Target::Mark(place) => {
                let end = Position::new(StoryId::BODY, Path::top(place.block), 0);
                self.select_to(end, false, false);
            }
            Target::Text(_, hit) | Target::Margin(hit) if !self.is_in_selection(&hit.position) => {
                self.select_to(hit.position.clone(), hit.trailing, false);
            }
            _ => {}
        }
        let handler = self.menu_handler.borrow().clone();
        if let Some(handler) = handler {
            handler(at);
        }
    }

    /// Whether a place is in the selected text or at its ends.
    pub(super) fn is_in_selection(&self, at: &Position) -> bool {
        let is_in = |editor: &Editor| {
            let selection = editor.selection();
            let ranges = selection.ranges(editor.document());
            let mut ranges = ranges.iter();
            !selection.is_caret() && ranges.any(|range| range.start <= *at && *at <= range.end)
        };
        self.read(is_in) == Some(true)
    }

    /// Selects from a place to the text at another one.
    pub(super) fn select_between(&self, from: &Position, to: &TextHit) {
        self.select_from(&TextRange::at(from.clone()), Grain::Character, to);
    }

    /// Opens the menu for what is selected under it or under the caret.
    pub(super) fn open_menu_at_caret(&self) -> bool {
        let at = match (self.selected_object(), self.caret_line()) {
            (Some(object), _) => {
                let (rect, matrix) = (object.place.rect, object.place.matrix);
                self.to_canvas(object.page, matrix.transform(rect.center()))
            }
            (None, Some((_, bottom))) => bottom,
            (None, None) => return false,
        };
        let handler = self.menu_handler.borrow().clone();
        let Some(handler) = handler else { return false };
        handler(at);
        true
    }

    fn drag_to(&self, at: Point, keys: Keys) {
        // Taken out, as the handlers of changes may look at it.
        let mut drag = self.drag.replace(Drag::None);
        match &mut drag {
            Drag::None => {}
            Drag::Text { anchor, grain } => {
                if let Some((_, hit)) = self.text_at(at) {
                    self.select_from(anchor, *grain, &hit);
                }
            }
            Drag::Equation => {
                if let Some(from) = self.drag_in_equation(at) {
                    drag = Drag::Text {
                        anchor: TextRange::new(
                            from.clone(),
                            from.with_offset(from.offset as usize + 1),
                        ),
                        grain: Grain::Character,
                    };
                }
            }
            Drag::Press { start, .. } => {
                if far(*start, at) {
                    let can_move = self.read(|editor| {
                        editor.selection().cell_range(editor.document()).is_none()
                            && !editor.selection().is_caret()
                    });
                    drag = match can_move {
                        Some(true) => Drag::MoveText {
                            to: None,
                            copies: keys.control,
                        },
                        _ => Drag::None,
                    };
                }
            }
            Drag::MoveText { to, copies } => {
                *copies = keys.control;
                *to = self.text_at(at).map(|(_, hit)| hit.position);
                self.set_cursor_type(if *copies {
                    StandardCursorType::DragCopy
                } else {
                    StandardCursorType::DragMove
                });
            }
            Drag::Object(object) => {
                object.is_moving |= object.is_far(at);
                if object.is_moving {
                    self.drag_object(object, at, keys);
                    if object.moves() {
                        self.set_cursor_type(if keys.control {
                            StandardCursorType::DragCopy
                        } else {
                            StandardCursorType::SizeAll
                        });
                    }
                }
            }
            Drag::Chart(chart) => {
                if !chart.is_moving && chart.is_far(at) {
                    chart.is_moving = true;
                    self.edit(|editor| editor.begin_gesture());
                }
                if chart.is_moving {
                    self.drag_chart(chart, at, keys);
                }
            }
            Drag::Edge(edge) => {
                edge.is_moving |= edge.is_far(at);
                if edge.is_moving {
                    self.drag_edge(edge, at, keys);
                }
            }
            Drag::Table(table) => {
                if !table.is_moving && table.is_far(at) {
                    table.is_moving = true;
                    self.edit(|editor| editor.begin_gesture());
                }
                if table.is_moving {
                    self.drag_table(table, at, keys);
                }
            }
            Drag::Rows(story, table, row) => {
                if let Some((to, _)) = self.cell_near(*story, table, at) {
                    self.select_rows(*story, table, *row, to);
                }
            }
            Drag::Columns(story, table, cell) => {
                if let Some(to) = self.first_cell_near(*story, table, at) {
                    self.select_columns(*story, table, (*cell).min(to), (*cell).max(to));
                }
            }
            Drag::Cells(story, table, cell) => {
                if let Some(to) = self.cell_near(*story, table, at) {
                    self.select_cells(*story, table, *cell, to);
                }
            }
            Drag::Section(section) => self.drag_section(section, at),
            Drag::Draw { now, .. } => *now = at,
            Drag::Ink(_) => {}
            Drag::Erase(last, width) => {
                self.erase_between(*last, at, *width);
                *last = at;
            }
            Drag::Touch { .. } => {}
            Drag::Grip { other, to_line } => {
                self.drag_grip(
                    other.as_ref(),
                    Point::new(at.x + to_line.x, at.y + to_line.y),
                );
            }
        }
        *self.drag.borrow_mut() = drag;
        self.overlay.invalidate_visual();
    }

    /// The cell of a table that is nearest to a point.
    fn cell_near(&self, story: StoryId, table: &Path, at: Point) -> Option<(usize, usize)> {
        let page = self.page_at(at)?;
        let point = self.to_page(page, at);
        let cells = self
            .session()?
            .locate(|_, locator| locator.cells(page, story, table));
        let away = |area: Rect| {
            let x = (area.x - point.x).max(point.x - area.right()).max(0.0);
            let y = (area.y - point.y).max(point.y - area.bottom()).max(0.0);
            x * x + y * y
        };
        let nearest = cells
            .iter()
            .min_by(|one, two| away(one.place.bounds()).total_cmp(&away(two.place.bounds())))?;
        Some((nearest.row, nearest.cell))
    }

    /// The cell of the first row above or below a point.
    fn first_cell_near(&self, story: StoryId, table: &Path, at: Point) -> Option<usize> {
        let (row, cell) = self.cell_near(story, table, at)?;
        self.read(|editor| {
            let table = editor.document().story(story)?.table(table)?;
            let column = table.column_of(row, cell);
            (0..table.rows[0].cells.len())
                .rev()
                .find(|cell| table.column_of(0, *cell) <= column)
        })
        .flatten()
    }

    pub(super) fn release(&self, at: Point, keys: Keys) {
        let drag = self.drag.replace(Drag::None);
        *self.scrolling.borrow_mut() = None;
        match drag {
            Drag::Press {
                caret: Some((position, trailing)),
                ..
            } => {
                self.select_to(position, trailing, false);
            }
            Drag::MoveText { to: Some(to), .. } => {
                self.edit(|editor| editor.move_text(&to, keys.control));
            }
            Drag::Object(object) => self.release_object(&object),
            Drag::Edge(_) => {
                self.edit(|editor| editor.end_gesture());
            }
            Drag::Table(drag) if drag.is_moving => {
                self.edit(|editor| editor.end_gesture());
                self.update_hovered(at);
            }
            Drag::Chart(chart) => self.release_chart(&chart),
            Drag::Section(section) => self.drop_section(&section),
            Drag::Draw { start, .. } => self.draw(start, at, keys),
            Drag::Ink(drawn) => self.release_ink(*drawn),
            Drag::Erase(..) => {
                self.edit(Editor::end_typing);
            }
            Drag::Text { .. } | Drag::Rows(..) | Drag::Columns(..) | Drag::Cells(..)
                if self.tool() == WordTool::Select =>
            {
                self.tell_selecting(Selecting::Done(at));
            }
            _ => {}
        }
        if matches!(self.tool(), WordTool::FormatPainter { .. }) {
            self.paint_format();
        }
        self.overlay.invalidate_visual();
        self.update_cursor();
    }

    // ----- Scrolling while something is dragged -----

    /// How far the pointer is beside the visible part.
    fn overshoot(&self) -> Point {
        let (Some(at), seen) = (self.pointer.get(), self.viewport.get()) else {
            return Point::default();
        };
        let beyond = |at: f64, from: f64, to: f64| (at - to).max(0.0) + (at - from).min(0.0);
        let x = beyond(at.x, seen.x, seen.right());
        let y = beyond(at.y, seen.y, seen.bottom());
        Point::new(x.clamp(-60.0, 60.0), y.clamp(-60.0, 60.0))
    }

    fn scroll_to_pointer(&self, keys: Keys) {
        if self.overshoot() == Point::default() {
            *self.scrolling.borrow_mut() = None;
            return;
        }
        if self.scrolling.borrow().is_some() {
            return;
        }
        let weak = self.to_ref().downgrade();
        let scroll = move || {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            this.scroll_step(keys);
            true
        };
        *self.scrolling.borrow_mut() = Some(DispatcherTimer::run(
            scroll,
            SCROLL,
            DispatcherPriority::INPUT,
        ));
    }

    fn scroll_step(&self, keys: Keys) {
        let (over, Some(at)) = (self.overshoot(), self.pointer.get()) else {
            return;
        };
        let old = self.viewport.get();
        let x = if over.x > 0.0 {
            old.right() + over.x
        } else {
            old.x + over.x
        };
        let y = if over.y > 0.0 {
            old.bottom() + over.y
        } else {
            old.y + over.y
        };
        let x = if over.x == 0.0 {
            old.x + old.width / 2.0
        } else {
            x
        };
        let y = if over.y == 0.0 {
            old.y + old.height / 2.0
        } else {
            y
        };
        self.bring_into_view_rect(Rect::new(x, y, 0.1, 0.1));
        self.update_layout();
        let new = self.viewport.get();
        let at = Point::new(at.x + new.x - old.x, at.y + new.y - old.y);
        self.pointer.set(Some(at));
        self.drag_to(at, keys);
    }

    // ----- Links -----

    /// Goes to where the link at a place leads.
    fn follow_link(&self, character: Option<&Position>) -> bool {
        let link = character.and_then(|at| self.link_of_text(at));
        link.is_some_and(|(_, link)| self.follow(&link))
    }

    fn follow(&self, link: &Hyperlink) -> bool {
        match (&link.target, &link.anchor) {
            (None, Some(anchor)) if &**anchor == "_top" => {
                self.edit(|editor| {
                    let start = editor.document().start_of(StoryId::BODY);
                    editor.set_caret(start);
                });
                true
            }
            (None, Some(anchor)) => self
                .edit(|editor| editor.go_to_bookmark(anchor))
                .unwrap_or(false),
            (Some(target), anchor) => {
                let address = match anchor {
                    Some(anchor) => format!("{target}#{anchor}"),
                    None => target.to_string(),
                };
                let handler = self.link_handler.borrow().clone();
                match handler {
                    Some(handler) => {
                        handler(&address);
                        true
                    }
                    None => crate::files::open_address(self, &address),
                }
            }
            (None, None) => false,
        }
    }

    /// Follows the link at the caret.
    pub(crate) fn open_link_here(&self) -> bool {
        let link = self.read(Editor::link_here).flatten();
        link.is_some_and(|link| self.follow(&link))
    }

    /// Puts the caret at a point, for what is dropped there.
    pub(crate) fn caret_at(&self, at: Point) {
        if let Some((_, hit)) = self.text_at(at) {
            let entered = hit.equation.as_ref();
            if entered.is_some_and(|place| self.press_equation(place, 1, Keys::default())) {
                return;
            }
            self.select_to(hit.position, hit.trailing, false);
        }
    }

    pub(super) fn update_cursor(&self) {
        let Some(at) = self.pointer.get() else { return };
        if !matches!(&*self.drag.borrow(), Drag::None) {
            return;
        }
        let (cursor, target) = match self.tool().cursor() {
            Some(cursor) => (cursor, None),
            None => {
                let target = self.target_at(at);
                (self.cursor_of(&target, at), Some(target))
            }
        };
        self.update_tip(target.as_ref().map(|target| (target, at)));
        self.set_cursor_type(cursor);
    }
}

/// A key that does nothing alone.
fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::LeftCtrl
            | Key::RightCtrl
            | Key::LeftShift
            | Key::RightShift
            | Key::LeftAlt
            | Key::RightAlt
            | Key::LWin
            | Key::RWin
    )
}

/// The start of the next paragraph, so that the mark of this one is selected too. Before a table
/// and at the end of the text there is no such place.
fn with_mark(editor: &Editor, end: Position) -> Position {
    let Some(story) = editor.document().story(end.story) else {
        return end;
    };
    let is_last = story
        .paragraph(&end.path)
        .is_some_and(|known| known.len() == end.offset as usize);
    match story
        .next(&end.path)
        .filter(|next| is_last && next.is_beside(&end.path))
    {
        Some(next) => Position::new(end.story, next, 0),
        None => end,
    }
}
