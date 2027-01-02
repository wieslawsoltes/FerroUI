//! What a pointer does to the sheet: selecting, moving, resizing and turning shapes, selecting text
//! and cells, and drawing with the tools.

use super::overlay::rect_of;
use super::target::{is_line, Handle, HandleKind, Target};
use super::{EditorTool, SlideCanvas};
use ferroui_base::input::{FocusChangedEventArgs, MouseButton};
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, KeyEventArgs, KeyModifiers, PointerCaptureLostEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs, StandardCursorType, TextInputEventArgs,
};
use ferroui_base::{Point, Rect, Vector};
use ferroui_drawingml::table::CellRange;
use ferroui_drawingml::text::{TextPosition, TextRange};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_openxml_math::{Position, Selection as EquationPart};
use ferroui_presentation::edit::{
    ConnectorEnd, Editor, ResizeHandle, ResizeOptions, Selection, SnapLine, Snapper, TextPlace, TextSelection,
};
use ferroui_presentation::model::ShapeLock;
use ferroui_presentation::render::LaidShape;
use std::rc::Rc;

/// How far the pointer moves before a press becomes a drag.
pub(super) const DRAG_DISTANCE: f64 = 3.0;

/// By what a selection of text grows while it is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grain {
    Character,
    Word,
    Paragraph,
}

/// What the pointer is doing. Points are on the sheet.
pub(super) enum Drag {
    None,
    /// A button went down on a shape, which is not moved yet. `then` is selected if it never is.
    Press {
        start: Point,
        then: Option<u32>,
    },
    Move {
        start: Point,
        snapper: Snapper,
        bounds: Rect,
        lines: Vec<SnapLine>,
    },
    Resize {
        start: Point,
        shape: u32,
        handle: ResizeHandle,
        snapper: Snapper,
        bounds: Rect,
        lines: Vec<SnapLine>,
    },
    Rotate {
        center: Point,
        start: f64,
        rotation: f64,
    },
    Adjust {
        shape: u32,
        handle: usize,
    },
    ConnectorEnd {
        shape: u32,
        is_end: bool,
    },
    Marquee {
        start: Point,
        now: Point,
        before: Vec<u32>,
    },
    /// Selecting in the equation with the caret.
    Equation {
        anchor: Position,
    },
    Text {
        place: TextPlace,
        anchor: TextRange,
        grain: Grain,
    },
    Cells {
        table: u32,
        anchor: (usize, usize),
    },
    ColumnLine {
        table: u32,
        column: usize,
        start: Point,
        width: i64,
    },
    RowLine {
        table: u32,
        row: usize,
        start: Point,
        height: i64,
    },
    /// A rectangle for a new shape.
    Draw {
        start: Point,
        now: Point,
    },
    Connect {
        start: ConnectorEnd,
        now: ConnectorEnd,
    },
    Stroke {
        points: Vec<Point>,
    },
    Crop(super::crop::CropDrag),
    Node(super::nodes::NodeDrag),
    /// Moving a part of a chart, or one of its sides.
    Chart(super::chart::ChartDrag),
}

/// What of the keyboard changes a drag.
#[derive(Clone, Copy, Default)]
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

impl InputElementImpl for SlideCanvas {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if e.handled() || this.session().is_none() {
            return;
        }
        this.focus();
        let point = e.get_current_point(Some(this));
        let keys = Keys::of(e.key_modifiers());
        if this.is_picking_color() {
            match point.properties.is_left_button_pressed {
                true => this.take_color(this.to_sheet(point.position)),
                false => this.stop_picking_color(),
            }
            e.set_handled(true);
            return;
        }
        if point.properties.is_right_button_pressed {
            this.press_right(point.position);
            e.set_handled(true);
        } else if point.properties.is_left_button_pressed {
            this.capture_pointer(e.pointer());
            this.press(point.position, e.click_count(), keys);
            e.set_handled(true);
        }
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        let at = e.get_position(Some(this));
        this.set_pointer(Some(this.to_sheet(at)));
        if matches!(&*this.drag.borrow(), Drag::None) {
            this.update_cursor_at(at);
            if !this.points.borrow().is_empty() || this.shows_sites() || this.is_picking_color() {
                this.overlay.invalidate_visual();
            }
            return;
        }
        this.drag_to(at, Keys::of(e.key_modifiers()));
        e.set_handled(true);
        // A finger on a shape moves the shape, and one beside the shapes moves the slide.
        if !matches!(&*this.drag.borrow(), Drag::Marquee { .. }) {
            e.prevent_gesture_recognition();
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        if e.initial_press_mouse_button() == MouseButton::Left && !matches!(&*this.drag.borrow(), Drag::None) {
            this.release(e.get_position(Some(this)), Keys::of(e.key_modifiers()));
            e.pointer().capture(None);
            e.set_handled(true);
        }
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_exited(this, e);
        this.set_pointer(None);
        if this.shows_sites() {
            this.overlay.invalidate_visual();
        }
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        this.cancel_drag();
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        if !e.handled() && this.key_down(e) {
            e.set_handled(true);
        }
    }

    fn on_text_input(this: &Self, e: &TextInputEventArgs) {
        Self::parent_on_text_input(this, e);
        if e.handled() {
            return;
        }
        if let Some(text) = e.text.as_deref() {
            if this.type_text(text) {
                e.set_handled(true);
            }
        }
    }

    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);
        this.update_caret(false);
    }

    fn on_lost_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_lost_focus(this, e);
        this.end_composition();
        this.update_caret(false);
    }
}

impl SlideCanvas {
    pub(super) fn start_drag(&self, drag: Drag) {
        *self.drag.borrow_mut() = drag;
        self.overlay.invalidate_visual();
    }

    /// Gives up what the pointer is doing.
    pub(crate) fn cancel_drag(&self) -> bool {
        let drag = std::mem::replace(&mut *self.drag.borrow_mut(), Drag::None);
        if matches!(drag, Drag::None) {
            return false;
        }
        self.edit(|editor| editor.cancel_gesture());
        self.overlay.invalidate_visual();
        true
    }

    fn press(&self, at: Point, clicks: i32, keys: Keys) {
        self.end_composition();
        let point = self.to_sheet(at);
        if self.is_read_only.get() {
            return;
        }
        let tool = self.tool();
        if tool != EditorTool::Select && self.press_tool(&tool, point, clicks, keys) {
            return;
        }
        match self.target_at(at) {
            Target::Handle(handle) => self.press_handle(handle, point),
            Target::Crop(side) => self.press_crop(side, point),
            Target::Node(part) => self.press_node(part, point, keys),
            Target::ColumnLine(table, column) => {
                let width = self.table_lengths(table, true).get(column).copied().unwrap_or(0);
                self.edit(|editor| {
                    select_table(editor, table);
                    editor.begin_gesture();
                });
                self.start_drag(Drag::ColumnLine { table, column, start: point, width });
            }
            Target::RowLine(table, row) => {
                let height = self.table_lengths(table, false).get(row).copied().unwrap_or(0);
                self.edit(|editor| {
                    select_table(editor, table);
                    editor.begin_gesture();
                });
                self.start_drag(Drag::RowLine { table, row, start: point, height });
            }
            Target::Comment(id) => {
                let shape = self.read(|editor| {
                    editor.comments().iter().find(|comment| comment.id == *id).and_then(|comment| comment.shape)
                });
                if let Some(shape) = shape.flatten() {
                    self.edit(|editor| editor.select(Selection::shape(shape)));
                }
                let handler = self.comment_handler.borrow().clone();
                if let Some(handler) = handler {
                    handler(&id);
                }
            }
            Target::Shape(path) => self.press_shape(&path, point, clicks, keys),
            Target::Text(path, place) => {
                if keys.control || keys.shift && self.text_place() != Some(place) {
                    self.press_shape(&path, point, 1, keys);
                } else {
                    self.press_text(place, point, clicks, keys);
                }
            }
            Target::Nothing => {
                let before = self.read(|editor| editor.selection().shapes.clone()).unwrap_or_default();
                let before = if keys.shift || keys.control { before } else { Vec::new() };
                self.edit(|editor| {
                    editor.leave_text();
                    editor.select(Selection::shapes(before.clone()));
                });
                self.start_drag(Drag::Marquee { start: point, now: point, before });
            }
        }
    }

    /// The widths of the columns of a table, or the heights of its rows.
    fn table_lengths(&self, table: u32, is_columns: bool) -> Vec<i64> {
        self.read(|editor| {
            let laid = editor.laid();
            let layout = laid.shape(table)?.table.clone()?;
            let edges = if is_columns { &layout.columns } else { &layout.rows };
            Some(edges.windows(2).map(|pair| pixels_to_emu(pair[1] - pair[0])).collect())
        })
        .flatten()
        .unwrap_or_default()
    }

    fn press_handle(&self, handle: Handle, point: Point) {
        if let HandleKind::ChartPart(side) = handle.kind {
            return self.press_chart_handle(side, point);
        }
        let Some(laid) = self.laid() else { return };
        let Some(shape) = laid.shape(handle.shape) else { return };
        let snap = self.snapper();
        self.edit(|editor| {
            editor.leave_text();
            editor.begin_gesture();
        });
        let drag = match handle.kind {
            HandleKind::Resize(side) | HandleKind::ChartPart(side) => Drag::Resize {
                start: point,
                shape: handle.shape,
                handle: side,
                snapper: snap,
                bounds: shape.bounds(),
                lines: Vec::new(),
            },
            HandleKind::Rotate => {
                let center = shape.bounds().center();
                let rotation = f64::from(shape.transform.rotation) / 60_000.0;
                Drag::Rotate { center, start: direction(center, point), rotation }
            }
            HandleKind::Adjust(index) => Drag::Adjust { shape: handle.shape, handle: index },
            HandleKind::ConnectorEnd { is_end, .. } => Drag::ConnectorEnd { shape: handle.shape, is_end },
        };
        self.start_drag(drag);
    }

    fn snapper(&self) -> Snapper {
        let mut options = self.session().map(|session| session.snap_options()).unwrap_or_default();
        options.tolerance = self.on_sheet(6.0);
        let snapper = self.read(|editor| editor.snapper(options));
        snapper.unwrap_or_else(|| unreachable!("a drag begins with a session"))
    }

    fn press_shape(&self, path: &[Rc<LaidShape>], point: Point, clicks: i32, keys: Keys) {
        let selected = self.read(|editor| editor.selection().shapes.clone()).unwrap_or_default();
        let (level, then) = level_in(path, &selected);
        let id = path[level].shape.id;
        if keys.shift || keys.control {
            let mut shapes = selected.clone();
            match shapes.iter().position(|shape| *shape == id) {
                // With Control the shape is copied when it is dragged, so it stays selected until
                // the button goes up.
                Some(place) if keys.shift => {
                    shapes.remove(place);
                }
                Some(_) => {}
                None => shapes.push(id),
            }
            self.edit(|editor| {
                editor.leave_text();
                editor.select(Selection::shapes(shapes));
            });
            self.start_drag(Drag::Press { start: point, then: None });
            return;
        }
        let is_chart = self.read(|editor| editor.selected_chart() == Some(id)).unwrap_or(false);
        if is_chart && self.press_chart(point, clicks) {
            return;
        }
        if clicks == 2 {
            if let Some(shape) = path.last().filter(|laid| laid.shape.can_have_text() && laid.table.is_none()) {
                if !shape.shape.is_locked(ShapeLock::TextEdit) && !is_line(shape) {
                    let place = TextPlace { shape: shape.shape.id, cell: None };
                    self.edit(|editor| editor.edit_shape(place, false));
                    return;
                }
            }
            let handler = self.open_handler.borrow().clone();
            if let Some(handler) = handler {
                handler(path[path.len() - 1].shape.id);
            }
            return;
        }
        if selected.contains(&id) {
            // Already selected: it may be dragged. A click without that goes into a group.
            self.edit(|editor| {
                if editor.selection().text.is_some() || editor.selection().cells.is_some() {
                    editor.leave_text();
                    editor.select(Selection::shape(id));
                }
            });
            let then = then.or_else(|| (selected.len() > 1).then_some(id));
            self.start_drag(Drag::Press { start: point, then });
        } else {
            self.edit(|editor| {
                editor.leave_text();
                editor.select(Selection::shape(id));
            });
            self.start_drag(Drag::Press { start: point, then: None });
        }
    }

    /// Puts the caret into an equation at a point, or selects in it.
    fn press_equation(&self, place: TextPlace, point: Point, clicks: i32, keys: Keys) -> bool {
        let Some((at, position)) = self.read(|editor| editor.equation_hit(place, point)).flatten() else {
            return false;
        };
        let known = self.read(|editor| {
            let is_same = editor.text_place() == Some(place);
            editor.selection().equation().filter(|known| is_same && known.at == at).cloned()
        });
        let anchor = match known.flatten() {
            Some(known) if keys.shift => known.part.anchor,
            _ => position.clone(),
        };
        self.edit(|editor| {
            if editor.text_place() != Some(place) {
                editor.leave_text();
            }
            editor.enter_equation(place, at, EquationPart { anchor: anchor.clone(), focus: position });
            match clicks {
                0 | 1 => {}
                2 => editor.select_argument(),
                _ => editor.select_all(),
            }
        });
        if clicks < 2 {
            self.start_drag(Drag::Equation { anchor });
        }
        true
    }

    fn press_text(&self, place: TextPlace, point: Point, clicks: i32, keys: Keys) {
        if self.press_equation(place, point, clicks, keys) {
            return;
        }
        let Some((position, trailing)) = self.read(|editor| editor.position_at(place, point)).flatten() else {
            // A text with nothing in it yet.
            self.edit(|editor| editor.edit_shape(place, false));
            return;
        };
        let edited = self.read(|editor| editor.edited_text().map(|(place, text, _)| (place, text))).flatten();
        if let (true, Some((known, text))) = (keys.shift && clicks == 1, edited) {
            if known == place {
                let text = TextSelection { focus: position, trailing, column: None, ..text };
                self.edit(|editor| editor.set_text_selection(text));
                let anchor = TextRange::new(text.anchor, text.anchor);
                self.start_drag(Drag::Text { place, anchor, grain: Grain::Character });
                return;
            }
        }
        let grain = match clicks {
            0 | 1 => Grain::Character,
            2 => Grain::Word,
            _ => Grain::Paragraph,
        };
        let anchor = self.grow(place, position, grain);
        let text = match grain {
            Grain::Character => TextSelection { trailing, ..TextSelection::caret(position) },
            _ => TextSelection::range(anchor),
        };
        self.edit(|editor| {
            if editor.text_place() != Some(place) {
                editor.leave_text();
            }
            // An empty text box that was left is gone now.
            if editor.text_body(place).is_some() {
                editor.select(Selection::text(place, text));
            }
        });
        self.start_drag(Drag::Text { place, anchor, grain });
    }

    /// The word or the paragraph at a place.
    fn grow(&self, place: TextPlace, at: TextPosition, grain: Grain) -> TextRange {
        let body = self.read(|editor| editor.text_body(place)).flatten();
        match (grain, body) {
            (Grain::Word, Some(body)) => body.word_at(at),
            (Grain::Paragraph, Some(body)) => {
                let length = body.paragraphs.get(at.paragraph).map_or(0, |paragraph| paragraph.len());
                TextRange::new(TextPosition::new(at.paragraph, 0), TextPosition::new(at.paragraph, length))
            }
            _ => TextRange::new(at, at),
        }
    }

    fn press_right(&self, at: Point) {
        if self.is_read_only.get() {
            return;
        }
        self.set_tool(EditorTool::Select);
        let point = self.to_sheet(at);
        match self.target_at(at) {
            _ if self.press_node_menu(at) => {}
            Target::Text(_, place) => {
                let inside = self.read(|editor| {
                    if let Some(equation) = editor.selection().equation() {
                        let (at, _) = editor.equation_hit(place, point)?;
                        return Some(editor.text_place() == Some(place) && equation.at == at);
                    }
                    let (known, text, _) = editor.edited_text()?;
                    let (position, _) = editor.position_at(place, point)?;
                    let range = text.to_range();
                    Some(known == place && (range.start..=range.end).contains(&position))
                });
                let in_cells = self.read(|editor| {
                    let cells = editor.selection().cells.filter(|_| editor.selection().single() == Some(place.shape));
                    cells.zip(place.cell).is_some_and(|(cells, (row, column))| {
                        editor.selection().text.is_none() && cells.contains(row, column)
                    })
                });
                if inside.flatten() != Some(true) && in_cells != Some(true) {
                    self.press_text(place, point, 1, Keys::default());
                    *self.drag.borrow_mut() = Drag::None;
                }
            }
            Target::Shape(path) => {
                let selected = self.read(|editor| editor.selection().shapes.clone()).unwrap_or_default();
                let (level, _) = level_in(&path, &selected);
                let id = path[level].shape.id;
                self.edit(|editor| {
                    editor.leave_text();
                    if !selected.contains(&id) {
                        editor.select(Selection::shape(id));
                    }
                });
            }
            Target::Nothing => {
                self.edit(|editor| {
                    editor.leave_text();
                    editor.select(Selection::default());
                });
            }
            _ => {}
        }
        let handler = self.menu_handler.borrow().clone();
        if let Some(handler) = handler {
            handler(at);
        }
    }

    fn drag_to(&self, at: Point, keys: Keys) {
        let point = self.to_sheet(at);
        // A drag is taken out while it runs: what it changes can ask for it again.
        let mut drag = std::mem::replace(&mut *self.drag.borrow_mut(), Drag::None);
        match &mut drag {
            Drag::None => {}
            Drag::Press { start, .. } => {
                let distance = (point.x - start.x).hypot(point.y - start.y) * self.zoom();
                if distance >= DRAG_DISTANCE && self.can_move() {
                    let snapper = self.snapper();
                    let bounds = self.read(bounds_of).flatten().unwrap_or_default();
                    self.edit(|editor| editor.begin_gesture());
                    drag = Drag::Move { start: *start, snapper, bounds, lines: Vec::new() };
                    *self.drag.borrow_mut() = drag;
                    self.drag_to(at, keys);
                    return;
                }
            }
            Drag::Move { start, snapper, bounds, lines } => {
                let (mut x, mut y) = (point.x - start.x, point.y - start.y);
                if keys.shift {
                    // Along one of the axes.
                    if x.abs() > y.abs() {
                        y = 0.0;
                    } else {
                        x = 0.0;
                    }
                }
                lines.clear();
                if !keys.alt {
                    let snap = snapper.moved(bounds.translate(Vector::new(x, y)));
                    let (free_x, free_y) = (!keys.shift || x != 0.0, !keys.shift || y != 0.0);
                    x += if free_x { snap.x } else { 0.0 };
                    y += if free_y { snap.y } else { 0.0 };
                    *lines = snap.lines;
                }
                let (corner, copies) = (bounds.position(), keys.control);
                self.edit(|editor| {
                    editor.update_gesture(|editor| {
                        let mut by = Vector::new(x, y);
                        if copies && editor.duplicate() {
                            // The copies are beside the shapes: they go to where the pointer is.
                            let now = bounds_of(editor).map_or(corner, |bounds| bounds.position());
                            by = Vector::new(corner.x + x - now.x, corner.y + y - now.y);
                        }
                        let (x, y) = Self::move_by(by);
                        editor.move_shapes(x, y);
                    })
                });
            }
            Drag::Resize { start, shape, handle, snapper, bounds, lines } => {
                let mut moved = (point.x - start.x, point.y - start.y);
                lines.clear();
                let laid = self.laid();
                let laid = laid.as_ref().and_then(|laid| laid.shape(*shape));
                let is_upright = laid.is_some_and(|laid| laid.transform.rotation % 5_400_000 == 0);
                let keeps = laid.is_some_and(|laid| laid.shape.is_locked(ShapeLock::ChangeAspect)) != keys.shift;
                let is_turned = laid.is_some_and(|laid| laid.transform.rotation != 0);
                if !keys.alt && is_upright && !is_turned {
                    let grown = grown(*bounds, *handle, moved);
                    let snap = snapper.resized(grown, handle.x, handle.y);
                    moved = (moved.0 + snap.x, moved.1 + snap.y);
                    *lines = snap.lines;
                }
                let options =
                    ResizeOptions { keeps_ratio: keeps && handle.x != 0 && handle.y != 0, from_center: keys.control };
                let (shape, handle) = (*shape, *handle);
                self.edit(|editor| {
                    editor.update_gesture(|editor| {
                        editor.resize_shapes(shape, handle, moved, options);
                    })
                });
            }
            Drag::Rotate { center, start, rotation } => {
                let mut angle = *rotation + direction(*center, point) - *start;
                if keys.shift {
                    angle = (angle / 15.0).round() * 15.0;
                } else {
                    // It stays upright when it nearly is.
                    let upright = (angle / 90.0).round() * 90.0;
                    angle = if (angle - upright).abs() < 1.5 && !keys.alt { upright } else { angle.round() };
                }
                let by = angle - *rotation;
                self.edit(|editor| {
                    editor.update_gesture(|editor| {
                        editor.rotate_shapes(by);
                    })
                });
            }
            Drag::Adjust { shape, handle } => {
                let (shape, handle) = (*shape, *handle);
                self.edit(|editor| {
                    editor.update_gesture(|editor| {
                        editor.drag_adjust(shape, handle, point);
                    })
                });
            }
            Drag::ConnectorEnd { shape, is_end } => {
                let end = self.connector_end(point, Some(*shape), keys);
                let (shape, is_end) = (*shape, *is_end);
                self.edit(|editor| {
                    editor.update_gesture(|editor| {
                        editor.move_connector_end(shape, is_end, end);
                    })
                });
            }
            Drag::Marquee { start, now, before } => {
                *now = point;
                let area = rect_of(*start, *now);
                let before = before.clone();
                self.edit(|editor| {
                    let inside = editor.renderer().inside(&editor.laid(), area);
                    let mut shapes: Vec<u32> = before.iter().copied().filter(|id| !inside.contains(id)).collect();
                    shapes.extend(inside.iter().filter(|id| !before.contains(id)));
                    editor.select(Selection::shapes(shapes));
                });
            }
            Drag::Text { place, anchor, grain } => {
                let (place, anchor, grain) = (*place, *anchor, *grain);
                if let Some(cell) = place.cell.and_then(|cell| self.other_cell(place.shape, cell, point)) {
                    // Out of the cell: whole cells are selected.
                    let (Some(from), table) = (place.cell, place.shape) else { return };
                    self.edit(|editor| editor.select_cells(table, CellRange::between(from, cell)));
                    drag = Drag::Cells { table, anchor: from };
                } else if let Some((position, trailing)) =
                    self.read(|editor| editor.position_at(place, point)).flatten()
                {
                    let range = self.grow(place, position, grain);
                    let text = if range.start < anchor.start {
                        TextSelection { anchor: anchor.end, focus: range.start, trailing, column: None }
                    } else {
                        TextSelection { anchor: anchor.start, focus: range.end, trailing, column: None }
                    };
                    self.edit(|editor| editor.select(Selection::text(place, text)));
                }
            }
            Drag::Equation { anchor } => {
                if let Some(focus) = self.read(|editor| editor.equation_position(point)).flatten() {
                    let part = EquationPart { anchor: anchor.clone(), focus };
                    self.edit(|editor| editor.select_in_equation(part));
                }
            }
            Drag::Cells { table, anchor } => {
                let (table, anchor) = (*table, *anchor);
                if let Some(cell) = self.cell_near(table, point) {
                    self.edit(|editor| editor.select_cells(table, CellRange::between(anchor, cell)));
                }
            }
            Drag::ColumnLine { table, column, start, width } => {
                let by = self.along_table(*table, *start, point).0;
                let (column, width) = (*column, (*width + pixels_to_emu(by)).max(pixels_to_emu(8.0)));
                self.edit(|editor| {
                    editor.update_gesture(|editor| {
                        editor.move_column_line(column, width, !keys.shift);
                    })
                });
            }
            Drag::RowLine { table, row, start, height } => {
                let by = self.along_table(*table, *start, point).1;
                let (row, height) = (*row, (*height + pixels_to_emu(by)).max(pixels_to_emu(4.0)));
                self.edit(|editor| {
                    editor.update_gesture(|editor| {
                        editor.set_row_height(row, height);
                    })
                });
            }
            Drag::Draw { start, now } => *now = self.drawn_corner(*start, point, keys),
            Drag::Connect { start, now } => *now = self.connector_end_from(start.point, point, keys),
            Drag::Stroke { points } => {
                let last = points.last().copied().unwrap_or(point);
                if (point.x - last.x).hypot(point.y - last.y) * self.zoom() >= 1.5 {
                    points.push(point);
                }
            }
            Drag::Crop(crop) => self.drag_crop(crop, point, keys),
            Drag::Node(node) => self.drag_node(node, point, keys),
            Drag::Chart(chart) => self.drag_chart(chart, point, keys),
        }
        *self.drag.borrow_mut() = drag;
        self.overlay.invalidate_visual();
    }

    /// How far a point moved along the columns and the rows of a table.
    fn along_table(&self, table: u32, from: Point, to: Point) -> (f64, f64) {
        let back = self.laid().and_then(|laid| laid.shape(table)?.to_sheet().try_invert());
        let Some(back) = back else { return (0.0, 0.0) };
        let (from, to) = (from * back, to * back);
        (to.x - from.x, to.y - from.y)
    }

    fn cell_near(&self, table: u32, point: Point) -> Option<(usize, usize)> {
        let laid = self.laid()?;
        let shape = laid.shape(table)?;
        let cell = shape.table.as_ref()?.nearest(point * shape.to_sheet().try_invert()?)?;
        Some((cell.range.row_range().start, cell.range.column_range().start))
    }

    /// The cell at a point, when it is not the one a drag began in.
    fn other_cell(&self, table: u32, from: (usize, usize), point: Point) -> Option<(usize, usize)> {
        self.cell_near(table, point).filter(|cell| *cell != from)
    }

    fn can_move(&self) -> bool {
        let Some(laid) = self.laid() else { return false };
        self.read(|editor| {
            let mut shapes = editor.selection().shapes.iter().filter_map(|id| laid.shape(*id)).peekable();
            shapes.peek().is_some() && shapes.all(|laid| !laid.shape.is_locked(ShapeLock::Move))
        })
        .unwrap_or(false)
    }

    fn release(&self, at: Point, keys: Keys) {
        let point = self.to_sheet(at);
        let drag = std::mem::replace(&mut *self.drag.borrow_mut(), Drag::None);
        match drag {
            Drag::None | Drag::Text { .. } | Drag::Equation { .. } | Drag::Cells { .. } | Drag::Marquee { .. } => {}
            Drag::Press { then, .. } => {
                if let Some(then) = then {
                    self.edit(|editor| editor.select(Selection::shape(then)));
                }
            }
            Drag::Move { .. } => self.end_gesture("Move Shape"),
            Drag::Resize { .. } => self.end_gesture("Resize Shape"),
            Drag::Rotate { .. } => self.end_gesture("Rotate Shape"),
            Drag::Adjust { .. } => self.end_gesture("Adjust Shape"),
            Drag::ConnectorEnd { .. } => self.end_gesture("Move Connector"),
            Drag::ColumnLine { .. } => self.end_gesture("Column Width"),
            Drag::RowLine { .. } => self.end_gesture("Row Height"),
            Drag::Draw { start, .. } => {
                let corner = self.drawn_corner(start, point, keys);
                self.finish_shape(start, corner);
            }
            Drag::Connect { start, .. } => {
                let end = self.connector_end_from(start.point, point, keys);
                self.finish_connector(start, end);
            }
            Drag::Stroke { points } => self.finish_stroke(&points),
            Drag::Crop(_) => self.end_gesture("Crop"),
            Drag::Node(node) => self.release_node(&node),
            Drag::Chart(chart) => self.release_chart(&chart),
        }
        self.refresh();
        self.update_cursor_at(at);
    }

    pub(super) fn end_gesture(&self, name: &'static str) {
        self.edit(|editor| editor.end_gesture(name));
    }

    pub(super) fn update_cursor(&self) {
        if let Some(pointer) = self.pointer.get() {
            self.update_cursor_at(self.to_canvas(pointer));
        }
    }

    fn update_cursor_at(&self, at: Point) {
        let cursor = if self.is_read_only.get() {
            StandardCursorType::Arrow
        } else if self.is_picking_color() {
            StandardCursorType::Cross
        } else {
            self.tool().cursor().unwrap_or_else(|| match self.target_at(at) {
                Target::Shape(_) if self.is_on_chart_part(self.to_sheet(at)) => StandardCursorType::Arrow,
                target => self.cursor_of(&target),
            })
        };
        self.set_cursor_type(cursor);
    }

    fn cursor_of(&self, target: &Target) -> StandardCursorType {
        match target {
            Target::Handle(handle) => match handle.kind {
                HandleKind::Resize(side) => {
                    let rotation = self.laid().and_then(|laid| Some(laid.shape(handle.shape)?.transform.rotation));
                    resize_cursor(side, f64::from(rotation.unwrap_or(0)) / 60_000.0)
                }
                HandleKind::ChartPart(side) => resize_cursor(side, 0.0),
                HandleKind::Rotate => StandardCursorType::Hand,
                HandleKind::Adjust(_) => StandardCursorType::Arrow,
                HandleKind::ConnectorEnd { .. } => StandardCursorType::Cross,
            },
            Target::Crop(Some(side)) => resize_cursor(*side, 0.0),
            Target::Crop(None) | Target::Shape(_) => StandardCursorType::SizeAll,
            Target::Node(super::nodes::NodePart::Segment(..)) => StandardCursorType::Cross,
            Target::Node(_) => StandardCursorType::Hand,
            Target::ColumnLine(..) => StandardCursorType::SizeWestEast,
            Target::RowLine(..) => StandardCursorType::SizeNorthSouth,
            Target::Text(..) => StandardCursorType::Ibeam,
            Target::Comment(_) => StandardCursorType::Hand,
            Target::Nothing => StandardCursorType::Arrow,
        }
    }
}

fn select_table(editor: &mut Editor, table: u32) {
    if editor.selection().single() != Some(table) {
        editor.leave_text();
        editor.select(Selection::shape(table));
    }
}

/// Which shape of a path a click is for, and the one that a click is for when this one is already
/// selected: the outermost group first, and then what is in it. A shape of a diagram is there
/// without a click for the diagram, which is selected beside its shapes.
fn level_in(path: &[Rc<LaidShape>], selected: &[u32]) -> (usize, Option<u32>) {
    let (level, then) = group_level_in(path, selected);
    let inner = |level: usize| path.get(level + 1).filter(|_| path[level].shape.diagram().is_some());
    if inner(level).is_some() {
        return (level + 1, None);
    }
    let then = then.map(|id| inner(level + 1).map_or(id, |laid| laid.shape.id));
    (level, then)
}

fn group_level_in(path: &[Rc<LaidShape>], selected: &[u32]) -> (usize, Option<u32>) {
    let is_selected = |laid: &Rc<LaidShape>| selected.contains(&laid.shape.id);
    for level in (0..path.len()).rev() {
        if is_selected(&path[level]) {
            return (level, path.get(level + 1).map(|laid| laid.shape.id));
        }
        // A shape beside this one is selected, so the click is for the same level.
        if level > 0 && path[level - 1].children.iter().any(is_selected) {
            return (level, None);
        }
    }
    (0, None)
}

/// The rectangle around the selected shapes.
fn bounds_of(editor: &Editor) -> Option<Rect> {
    let laid = editor.laid();
    let shapes = editor.selection().shapes.iter().filter_map(|id| laid.shape(*id)).map(|laid| laid.bounds());
    shapes.reduce(|one, two| one.union(two))
}

/// The direction from one point to another in degrees, clockwise.
fn direction(from: Point, to: Point) -> f64 {
    (to.y - from.y).atan2(to.x - from.x).to_degrees()
}

/// A rectangle with one of its handles moved.
fn grown(bounds: Rect, handle: ResizeHandle, moved: (f64, f64)) -> Rect {
    let (mut left, mut top, mut right, mut bottom) = (bounds.x, bounds.y, bounds.right(), bounds.bottom());
    match handle.x {
        1.. => right += moved.0,
        0 => {}
        _ => left += moved.0,
    }
    match handle.y {
        1.. => bottom += moved.1,
        0 => {}
        _ => top += moved.1,
    }
    Rect::new(left.min(right), top.min(bottom), (right - left).abs(), (bottom - top).abs())
}

/// The cursor for a side of a shape that is turned.
fn resize_cursor(side: ResizeHandle, rotation: f64) -> StandardCursorType {
    let angle = f64::from(side.y).atan2(f64::from(side.x)).to_degrees() + rotation;
    match ((angle / 45.0).round() as i32).rem_euclid(4) {
        0 => StandardCursorType::SizeWestEast,
        1 => StandardCursorType::BottomRightCorner,
        2 => StandardCursorType::SizeNorthSouth,
        _ => StandardCursorType::BottomLeftCorner,
    }
}

/// An area of the sheet in EMU.
pub(super) fn to_emu(rect: Rect) -> ferroui_drawingml::transform::EmuRect {
    ferroui_drawingml::transform::EmuRect::new(
        pixels_to_emu(rect.x),
        pixels_to_emu(rect.y),
        pixels_to_emu(rect.width),
        pixels_to_emu(rect.height),
    )
}

/// The smallest step of the arrow keys, in pixels of the sheet.
pub(super) const NUDGE: f64 = 2.0;

/// The size of a shape that is made with a click and not with a drag.
pub(super) fn default_size() -> (f64, f64) {
    (emu_to_pixels(914_400), emu_to_pixels(914_400))
}
