//! What a pointer does to the cells: selecting, filling, moving, sizing rows and columns, and naming
//! cells in a formula.

use super::charts::ChartDrag;
use super::controls::ControlDrag;
use super::diagrams::NodeDrag;
use super::drawings::DrawingHandle;
use super::editing::CellEditMode;
use super::keyboard::{platform_keys, rows_of};
use super::selection::between;
use super::slicers::SlicerDrag;
use super::{Extends, GridMenu, GridRequest, SpreadsheetGrid, MAX_ZOOM, MIN_ZOOM, WHEEL_STEP, WHEEL_ZOOM_STEP};
use ferroui_base::input::{
    InputElement, KeyModifiers, MouseButton, PinchEventArgs, PointerCaptureLostEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs, PointerType, PointerWheelEventArgs, StandardCursorType,
};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Point, Rect, Vector};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use ferroui_spreadsheet_core::edit::{Clip, FillMode, PasteOptions, PasteWhat, Shift};
use ferroui_spreadsheet_core::navigate::Direction;
use ferroui_spreadsheet_core::pivot::{PivotButton, PivotPart};
use ferroui_spreadsheet_core::validation::ValidationKind;
use ferroui_spreadsheet_core::worksheet::{AxisEntry, Worksheet};
use ferroui_spreadsheet_rendering::{expand_button, fill_handle, filter_button, Frame, Hit, PageEdge, ViewLayout};
use std::time::Duration;

/// How far the pointer moves before a press becomes a drag.
pub(super) const DRAG_DISTANCE: f64 = 4.0;
/// How near to the edge of the selection the pointer has to be to move the cells.
const BORDER: f64 = 3.0;
/// The time between two steps of scrolling while something is dragged beyond the edge.
const SCROLL_TIME: Duration = Duration::from_millis(40);

/// What a press on a heading or a cell selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Cells,
    Rows,
    Columns,
}

/// What the pointer is doing.
pub(super) enum Drag {
    None,
    Select {
        line: Line,
        /// The cell of a link that a click without a drag follows.
        link: Option<CellRef>,
        start: Point,
    },
    /// The line behind a row or a column.
    Resize {
        is_rows: bool,
        index: u32,
        start: Point,
        /// In device pixels.
        size: i32,
        now: i32,
    },
    /// The lines that split the window: that between columns, and that between rows.
    Split {
        columns: bool,
        rows: bool,
    },
    /// A line between pages, in front of a row or column.
    Page {
        edge: PageEdge,
        from: u32,
        to: u32,
    },
    Fill {
        source: RangeRef,
        target: RangeRef,
        is_moved: bool,
    },
    Move {
        source: RangeRef,
        grab: CellRef,
        target: RangeRef,
        copies: bool,
        inserts: bool,
    },
    /// A drawing whose macro runs when the button is released over it.
    Macro(u32),
    /// Cells are written into a formula.
    Point {
        line: Line,
        start: CellRef,
    },
    /// A reference of the formula is moved, or one of its corners.
    Reference {
        at: usize,
        before: RangeRef,
        grab: CellRef,
        /// Whether the corner is at the right and at the bottom; `None` for the whole frame.
        corner: Option<(bool, bool)>,
    },
    Drawings {
        start: Point,
        now: Point,
        is_moved: bool,
        copies: bool,
        /// Selected alone when nothing was dragged.
        then: Option<u32>,
    },
    Drawing {
        handle: DrawingHandle,
        start: Point,
        now: Point,
        keeps_shape: bool,
        is_centered: bool,
    },
    /// A part of the selected chart.
    Chart(ChartDrag),
    /// A node of the selected SmartArt graphic.
    Node(NodeDrag),
    /// Buttons of a slicer, or its scroll bar.
    Slicer(SlicerDrag),
    /// A form control that is used.
    Control(ControlDrag),
    /// The end of the selection in the text of a shape.
    Text {
        now: Point,
    },
    /// A rectangle that selects drawings.
    Marquee {
        start: Point,
        now: Point,
    },
    /// A new shape, from one corner to the other.
    Place {
        start: Point,
        now: Point,
        /// Whether it is as wide as it is high.
        is_even: bool,
    },
    /// A finger went down; what it does is known when it goes up.
    Touch(Point),
}

#[derive(Clone, Copy, Default)]
pub(super) struct Keys {
    pub shift: bool,
    pub command: bool,
}

impl Keys {
    fn of(modifiers: KeyModifiers) -> Self {
        Self {
            shift: modifiers.contains(KeyModifiers::SHIFT),
            command: modifiers.intersects(platform_keys().command_modifiers | KeyModifiers::CONTROL),
        }
    }
}

pub(super) fn register() {
    InputElement::pointer_pressed_event().add_class_handler::<SpreadsheetGrid>(|grid, e| grid.pressed(e)).detach();
    InputElement::pointer_moved_event().add_class_handler::<SpreadsheetGrid>(|grid, e| grid.moved(e)).detach();
    InputElement::pointer_released_event().add_class_handler::<SpreadsheetGrid>(|grid, e| grid.released(e)).detach();
    InputElement::pointer_exited_event()
        .add_class_handler::<SpreadsheetGrid>(|grid, _| {
            grid.close_note();
            grid.hover_slicer(None);
        })
        .detach();
    InputElement::pointer_capture_lost_event()
        .add_class_handler::<SpreadsheetGrid>(|grid, _: &PointerCaptureLostEventArgs| {
            grid.cancel_drag();
        })
        .detach();
    InputElement::pointer_wheel_changed_event().add_class_handler::<SpreadsheetGrid>(|grid, e| grid.wheel(e)).detach();
    InputElement::scroll_gesture_event()
        .add_class_handler::<SpreadsheetGrid>(|grid, e| {
            // A finger that scrolls selects nothing.
            *grid.drag.borrow_mut() = Drag::None;
            let at = grid.pointer.get();
            let is_scrolled = match at {
                Some(at) => grid.scroll_by_at(e.delta(), at),
                None => grid.scroll_by(e.delta()),
            };
            e.set_handled(true);
            e.set_should_end_scroll_gesture(!is_scrolled && e.is_inertial());
        })
        .detach();
    InputElement::pinch_event()
        .add_class_handler::<SpreadsheetGrid>(|grid, e: &PinchEventArgs| {
            let before = grid.pinch.get();
            if before == 1.0 {
                grid.pinch_start.set(grid.zoom() * 100.0);
            }
            grid.pinch.set(e.scale());
            grid.zoom_at(grid.pinch_start.get() * e.scale(), e.scale_origin());
            e.set_handled(true);
        })
        .detach();
    InputElement::pinch_ended_event().add_class_handler::<SpreadsheetGrid>(|grid, _| grid.pinch.set(1.0)).detach();
    InputElement::pointer_touch_pad_gesture_magnify_event()
        .add_class_handler::<SpreadsheetGrid>(|grid, e| {
            let percent = grid.zoom() * 100.0 * (1.0 + e.delta().x.max(-0.5));
            grid.zoom_at(percent, e.get_position(Some(grid)));
            e.set_handled(true);
        })
        .detach();
}

impl SpreadsheetGrid {
    fn wheel(&self, e: &PointerWheelEventArgs) {
        if e.handled() || self.session().is_none() {
            return;
        }
        let keys = Keys::of(e.key_modifiers());
        let delta = e.delta();
        if keys.command {
            if delta.y != 0.0 {
                let percent = f64::from(self.zoom_percent());
                let step = delta.y * WHEEL_ZOOM_STEP;
                // Whole steps with a wheel, and as fine as it is with a touch pad.
                let to = if delta.y.fract() == 0.0 {
                    ((percent + step) / WHEEL_ZOOM_STEP).round() * WHEEL_ZOOM_STEP
                } else {
                    percent + step
                };
                self.zoom_at(to.clamp(f64::from(MIN_ZOOM), f64::from(MAX_ZOOM)), e.get_position(Some(self)));
            }
        } else {
            let at = e.get_position(Some(self));
            if self.wheel_slicer(at, delta) || self.wheel_control(at, delta) {
                e.set_handled(true);
                return;
            }
            let delta = if keys.shift && delta.x == 0.0 { Vector::new(delta.y, 0.0) } else { delta };
            self.scroll_by_at(Vector::new(-delta.x * WHEEL_STEP, -delta.y * WHEEL_STEP), e.get_position(Some(self)));
        }
        self.close_note();
        e.set_handled(true);
    }

    fn pressed(&self, e: &PointerPressedEventArgs) {
        if e.handled() || self.session().is_none() {
            return;
        }
        let point = e.get_current_point(Some(self));
        let keys = Keys::of(e.key_modifiers());
        let is_touch = e.pointer().type_() == PointerType::Touch;
        self.is_touched.set(is_touch);
        self.close_note();
        if self.edited_area().is_some_and(|area| area.contains(point.position)) {
            // The room around the text belongs to it.
            self.cell_box.focus();
            e.set_handled(true);
            return;
        }
        if point.properties.is_right_button_pressed {
            self.press_right(point.position);
            e.set_handled(true);
        } else if is_touch {
            if e.click_count() == 2 {
                self.press(point.position, 1, keys);
                self.release(point.position, keys);
                self.is_touched.set(false);
                self.press(point.position, 2, keys);
            } else {
                *self.drag.borrow_mut() = Drag::Touch(point.position);
            }
            // The gestures need the event, too.
        } else if point.properties.is_left_button_pressed {
            self.press(point.position, e.click_count(), keys);
            if !matches!(&*self.drag.borrow(), Drag::None) {
                e.pointer().capture(Some(&self.to_ref().upcast()));
            }
            e.set_handled(true);
        }
    }

    fn moved(&self, e: &PointerEventArgs) {
        if self.session().is_none() {
            return;
        }
        let at = e.get_position(Some(self));
        self.pointer.set(Some(at));
        match &*self.drag.borrow() {
            Drag::None => {
                self.update_cursor_at(at, Keys::of(e.key_modifiers()));
                self.hover_slicer(Some(at));
                self.hover(at);
                return;
            }
            Drag::Touch(_) => return,
            _ => {}
        }
        self.drag_to(at, Keys::of(e.key_modifiers()));
        self.scroll_while_dragging(at);
        e.set_handled(true);
    }

    fn released(&self, e: &PointerReleasedEventArgs) {
        let at = e.get_position(Some(self));
        let keys = Keys::of(e.key_modifiers());
        let touched = match &*self.drag.borrow() {
            Drag::Touch(start) => Some(*start),
            _ => None,
        };
        if let Some(start) = touched {
            *self.drag.borrow_mut() = Drag::None;
            if Point::distance(at, start) < 2.0 * DRAG_DISTANCE {
                self.press(start, 1, keys);
                self.release(start, keys);
            }
            return;
        }
        if e.initial_press_mouse_button() == MouseButton::Left && !matches!(&*self.drag.borrow(), Drag::None) {
            self.release(at, keys);
            e.pointer().capture(None);
            e.set_handled(true);
        }
    }

    /// Gives up what the pointer is doing.
    pub(super) fn cancel_drag(&self) -> bool {
        *self.auto_scroll.borrow_mut() = None;
        let drag = std::mem::replace(&mut *self.drag.borrow_mut(), Drag::None);
        match drag {
            Drag::None => return false,
            Drag::Reference { at, before, .. } => self.move_reference(at, before),
            Drag::Slicer(drag) => self.end_slicer_drag(&drag),
            Drag::Control(drag) => self.end_control_drag(&drag),
            _ => {}
        }
        self.update_overlay();
        true
    }

    pub(super) fn start_drag(&self, drag: Drag) {
        *self.drag.borrow_mut() = drag;
        self.update_overlay();
    }

    /// The cell that a drag is at: the nearest one where the pointer is beside the cells.
    fn cell_at(&self, at: Point) -> Option<CellRef> {
        let scene = self.scene.borrow();
        let (view, scene) = (scene.as_ref()?.view()?, scene.as_ref()?);
        let unit = view.unit();
        let (left, top) = (view.headings.0 as f64 * unit, view.headings.1 as f64 * unit);
        let (right, bottom) = (view.size.0 as f64 * unit - 1.0, view.size.1 as f64 * unit - 1.0);
        let is_mirrored = view.sheet.is_mirrored;
        let x = if is_mirrored { at.x.clamp(0.0, (right - left).max(0.0)) } else { at.x.clamp(left.min(right), right) };
        let inside = Point::new(x, at.y.clamp(top.min(bottom), bottom));
        let (x, y) = scene.to_sheet(inside)?;
        Some(view.sheet.cell_at(x, y))
    }

    // A press

    fn press(&self, at: Point, clicks: i32, keys: Keys) {
        self.close_control_list();
        if self.press_split(at, clicks) {
            return;
        }
        self.enter_part(at);
        let Some(hit) = self.hit(at) else { return };
        if self.press_new(at) || self.press_drawing(at, clicks, keys) {
            return;
        }
        if self.edit_mode().is_some() {
            if self.press_while_typing(at, hit, keys) {
                return;
            }
            if !self.finish_edit() {
                return;
            }
        }
        self.focus_cells();
        if self.press_page(at) || self.press_fill_handle(at, clicks) || self.press_button(at) {
            return;
        }
        match hit {
            Hit::Cell { cell, is_inside } => {
                if !is_inside && !self.is_read_only.get() {
                    return;
                }
                // With Control the cells are copied.
                if !keys.shift && self.press_border(at, cell, clicks) {
                    return;
                }
                if clicks == 2 && !keys.shift && !keys.command && self.follow_arrow(at) {
                    return;
                }
                if clicks == 2 && !self.is_read_only.get() && self.is_pivot_value(cell) {
                    self.request(&GridRequest::PivotDetails(cell));
                    return;
                }
                if clicks == 2 && !keys.shift && !keys.command {
                    self.ask_to_edit(cell, at);
                    return;
                }
                self.press_cells(Line::Cells, cell, cell, at, keys);
            }
            Hit::ColumnHeading(column) => {
                let first = self.first_cell();
                self.press_cells(Line::Columns, CellRef::new(first.row, column), CellRef::new(first.row, column), at, keys);
            }
            Hit::RowHeading(row) => {
                let first = self.first_cell();
                self.press_cells(Line::Rows, CellRef::new(row, first.column), CellRef::new(row, first.column), at, keys);
            }
            Hit::Corner => {
                let active = self.first_cell();
                self.set_selection(vec![RangeRef::ALL], active, None);
            }
            Hit::ColumnEdge(index) => self.press_edge(false, index, at, clicks),
            Hit::RowEdge(index) => self.press_edge(true, index, at, clicks),
            Hit::RowOutline(level, index) => self.press_outline(true, level, index),
            Hit::ColumnOutline(level, index) => self.press_outline(false, level, index),
            Hit::RowLevel(level) => self.show_level(true, level),
            Hit::ColumnLevel(level) => self.show_level(false, level),
        }
    }

    /// The first cell that is seen, which is active when whole rows or columns are selected.
    fn first_cell(&self) -> CellRef {
        let Some(view) = self.layout() else {
            return CellRef::new(0, 0);
        };
        let seen = view.visible(0, 0);
        seen.start
    }

    /// The range that a heading or a cell stands for.
    fn range_of(&self, line: Line, start: CellRef, end: CellRef) -> RangeRef {
        match line {
            Line::Cells => self.read(|_, sheet| between(sheet, start, end)).unwrap_or(RangeRef::new(start, end)),
            Line::Rows => RangeRef::rows(start.row.min(end.row), start.row.max(end.row)),
            Line::Columns => RangeRef::columns(start.column.min(end.column), start.column.max(end.column)),
        }
    }

    fn press_cells(&self, line: Line, start: CellRef, cell: CellRef, at: Point, keys: Keys) {
        let Some(session) = self.session() else {
            return;
        };
        self.tab_start.set(None);
        let extends = self.extends.get();
        if keys.shift || extends == Extends::Last {
            self.extend_line(line, cell);
        } else {
            let range = self.range_of(line, start, cell);
            // The active cell of a merged range is its first one.
            let active = if line == Line::Cells { range.start } else { start };
            if keys.command || extends == Extends::Another {
                let mut ranges = session.selection();
                ranges.push(range);
                self.set_selection(ranges, active, None);
            } else {
                self.set_selection(vec![range], active, None);
            }
        }
        let is_plain = !keys.shift && !keys.command;
        let link = (line == Line::Cells && is_plain).then(|| self.link_at(at)).flatten();
        self.start_drag(Drag::Select { line, link, start: at });
    }

    fn extend_line(&self, line: Line, cell: CellRef) {
        let Some(session) = self.session() else {
            return;
        };
        if line == Line::Cells {
            self.extend_to(cell);
            return;
        }
        let active = session.active_cell();
        let mut ranges = session.selection();
        let range = self.range_of(line, active, cell);
        match ranges.last_mut() {
            Some(last) => *last = range,
            None => ranges.push(range),
        }
        self.set_selection(ranges, active, None);
    }

    fn ask_to_edit(&self, _cell: CellRef, at: Point) {
        #[cfg(feature = "macros")]
        if let Some(gate) = self.edit_gate.borrow().clone() {
            let this = self.to_ref();
            return gate(_cell, Box::new(move || this.edit_at(at)));
        }
        self.edit_at(at);
    }

    /// Begins to type into a cell, with the caret where the pointer is.
    fn edit_at(&self, at: Point) {
        if !self.begin_edit(CellEditMode::Edit, None) {
            return;
        }
        self.update_layout();
        let bounds = self.cell_box.bounds();
        let place = self.cell_box.hit_test_text_position(Point::new(at.x - bounds.x, at.y - bounds.y));
        self.cell_box.select(place, place);
    }

    fn press_right(&self, at: Point) {
        self.enter_part(at);
        if self.edit_mode().is_some() && !self.finish_edit() {
            return;
        }
        let Some(session) = self.session() else {
            return;
        };
        self.focus_cells();
        if let Some(id) = self.drawing_under(at) {
            if !self.selected_drawings().contains(&id) {
                self.select_drawings(&[id]);
            }
            self.press_chart_right(at);
            self.press_diagram_right(at);
            self.request(&GridRequest::Menu(GridMenu::Drawings, at));
            return;
        }
        if self.shows_chart_sheet() {
            return;
        }
        let (line, cell, menu) = match self.hit(at) {
            Some(Hit::Cell { cell, .. }) => (Line::Cells, cell, GridMenu::Cells),
            Some(Hit::ColumnHeading(column) | Hit::ColumnEdge(column)) => {
                (Line::Columns, CellRef::new(self.first_cell().row, column), GridMenu::Columns)
            }
            Some(Hit::RowHeading(row) | Hit::RowEdge(row)) => {
                (Line::Rows, CellRef::new(row, self.first_cell().column), GridMenu::Rows)
            }
            _ => return,
        };
        let is_selected = session.selection().iter().any(|range| match line {
            Line::Cells => range.contains(cell),
            Line::Rows => range.is_whole_rows() && (range.start.row..=range.end.row).contains(&cell.row),
            Line::Columns => range.is_whole_columns() && (range.start.column..=range.end.column).contains(&cell.column),
        });
        if !is_selected || !self.selected_drawings().is_empty() {
            let range = self.range_of(line, cell, cell);
            self.set_selection(vec![range], if line == Line::Cells { range.start } else { cell }, None);
        }
        let has_lines = |is: fn(&RangeRef) -> bool| session.selection().iter().all(is);
        let menu = match menu {
            GridMenu::Cells if has_lines(RangeRef::is_whole_rows) => GridMenu::Rows,
            GridMenu::Cells if has_lines(RangeRef::is_whole_columns) => GridMenu::Columns,
            menu => menu,
        };
        self.request(&GridRequest::Menu(menu, at));
    }

    // While a formula is typed

    fn press_while_typing(&self, at: Point, hit: Hit, keys: Keys) -> bool {
        // The frames around the cells of the formula can be moved.
        if let Some(drag) = self.reference_at(at) {
            self.start_drag(drag);
            return true;
        }
        if !self.is_pointing() {
            return false;
        }
        let (line, cell) = match hit {
            Hit::Cell { cell, .. } => (Line::Cells, cell),
            Hit::ColumnHeading(column) | Hit::ColumnEdge(column) => (Line::Columns, CellRef::new(0, column)),
            Hit::RowHeading(row) | Hit::RowEdge(row) => (Line::Rows, CellRef::new(row, 0)),
            _ => return false,
        };
        let pointed = self.pointed_cells().filter(|_| keys.shift || keys.command);
        if let Some((_, end)) = pointed.filter(|_| keys.command) {
            // Another range behind a separator.
            let _ = end;
            if let Some((_, caret)) = self.typed() {
                self.replace_typed(caret..caret, ",");
            }
        }
        let start = pointed.filter(|_| keys.shift).map_or(cell, |(start, _)| start);
        self.point_line(line, start, cell);
        self.start_drag(Drag::Point { line, start });
        true
    }

    fn point_line(&self, line: Line, start: CellRef, end: CellRef) {
        match line {
            Line::Cells => self.point_at(start, end),
            Line::Rows => self.point_at(CellRef::new(start.row, 0), CellRef::new(end.row, MAX_COLUMNS - 1)),
            Line::Columns => self.point_at(CellRef::new(0, start.column), CellRef::new(MAX_ROWS - 1, end.column)),
        };
    }

    /// The frame of a reference at a point, and which part of it is there.
    fn reference_at(&self, at: Point) -> Option<Drag> {
        let view = self.layout()?;
        if !matches!(view.hit(at), Hit::Cell { .. }) {
            return None;
        }
        for (range, _, cells) in self.shown_references().into_iter().rev() {
            let place = view.place(cells);
            if self.pointed_cells().is_some_and(|(start, end)| RangeRef::new(start, end) == cells) {
                continue;
            }
            let near = |one: f64, other: f64| (one - other).abs() <= BORDER + 1.0;
            let is_mirrored = view.sheet.is_mirrored;
            for (is_right, is_bottom) in [(true, true), (false, false), (true, false), (false, true)] {
                let x = if is_right != is_mirrored { place.right() } else { place.x };
                let y = if is_bottom { place.bottom() } else { place.y };
                if near(at.x, x) && near(at.y, y) {
                    let corner = Some((is_right, is_bottom));
                    return Some(Drag::Reference { at: range.start, before: cells, grab: cells.start, corner });
                }
            }
            let is_near = place.inflate(BORDER).contains(at) && !place.deflate(BORDER).contains(at);
            if is_near {
                let grab = self.cell_at(at)?.clamped_to(cells);
                return Some(Drag::Reference { at: range.start, before: cells, grab, corner: None });
            }
        }
        None
    }

    // The handle that fills, and the border that moves

    fn fill_place(&self) -> Option<(RangeRef, Rect)> {
        let session = self.session()?;
        let selection = session.selection();
        let [range] = selection[..] else { return None };
        if self.is_read_only.get() || self.edit_mode().is_some() || !self.selected_drawings().is_empty() {
            return None;
        }
        Some((range, fill_handle(&self.layout()?, range)?))
    }

    fn press_fill_handle(&self, at: Point, clicks: i32) -> bool {
        let Some((range, place)) = self.fill_place().filter(|(_, place)| place.inflate(2.0).contains(at)) else {
            return false;
        };
        let _ = place;
        if clicks == 2 {
            self.fill_down(range);
            return true;
        }
        self.start_drag(Drag::Fill { source: range, target: range, is_moved: false });
        true
    }

    /// Fills down as far as the cells beside the range go.
    fn fill_down(&self, range: RangeRef) {
        let end = self.read(|_, sheet| {
            let is_filled = |row: u32, column: u32| {
                let view = sheet.cells.view(CellRef::new(row, column));
                !view.value.is_empty() || view.formula.is_some()
            };
            let mut beside = Vec::new();
            if range.start.column > 0 {
                beside.push(range.start.column - 1);
            }
            if range.end.column + 1 < MAX_COLUMNS {
                beside.push(range.end.column + 1);
            }
            let next = range.end.row + 1;
            if next >= MAX_ROWS {
                return None;
            }
            let column = beside.into_iter().find(|column| is_filled(next, *column))?;
            let last = sheet.edge_from(CellRef::new(range.end.row, column), Direction::Down).row;
            let last = if is_filled(range.end.row, column) {
                last
            } else {
                sheet.edge_from(CellRef::new(next, column), Direction::Down).row
            };
            Some(last)
        });
        if let Some(last) = end.flatten().filter(|last| *last > range.end.row && *last < MAX_ROWS - 1) {
            self.fill(range, RangeRef { end: CellRef::new(last, range.end.column), ..range }, FillMode::Auto);
        }
    }

    /// Fills cells, and selects them.
    pub fn fill(&self, source: RangeRef, target: RangeRef, mode: FillMode) {
        let Some(session) = self.session() else {
            return;
        };
        let sheet = session.active_sheet();
        let active = session.active_cell();
        let is_done = session.edit("Auto Fill", Some(rows_of(&[target])), |workbook| {
            workbook.for_group(|workbook, sheet| workbook.fill(sheet, source, target, mode).map(drop))
        });
        if is_done.is_some() {
            self.set_selection(vec![target], if target.contains(active) { active } else { target.start }, None);
            self.last_fill.set(Some((sheet, source, target)));
            self.raise_state();
        }
    }

    /// The last filled cells while nothing else was done: what they were filled from, and all of
    /// them. Another way to fill them can be chosen then.
    pub fn last_fill(&self) -> Option<(RangeRef, RangeRef)> {
        let session = self.session()?;
        let is_last = session.read(|document| document.undo_names().next() == Some("Auto Fill"));
        let (sheet, source, target) = self.last_fill.get()?;
        (is_last && sheet == session.active_sheet() && session.selection() == [target]).then_some((source, target))
    }

    /// Fills the last filled cells in another way.
    pub fn refill(&self, mode: FillMode) {
        let (Some(session), Some((source, target))) = (self.session(), self.last_fill()) else {
            return;
        };
        session.undo();
        self.fill(source, target, mode);
    }

    fn press_border(&self, at: Point, cell: CellRef, clicks: i32) -> bool {
        let (Some(session), Some(view)) = (self.session(), self.layout()) else {
            return false;
        };
        let selection = session.selection();
        let [range] = selection[..] else { return false };
        if self.is_read_only.get() || !self.selected_drawings().is_empty() || !self.is_on_border(at) {
            return false;
        }
        if clicks == 2 {
            // To the last cell of the data in the direction of this edge.
            let place = view.place(range);
            let edges = [
                (at.y - place.y, Direction::Up),
                (place.bottom() - at.y, Direction::Down),
                (at.x - place.x, if view.sheet.is_mirrored { Direction::Right } else { Direction::Left }),
                (place.right() - at.x, if view.sheet.is_mirrored { Direction::Left } else { Direction::Right }),
            ];
            let nearest = edges.into_iter().min_by(|one, other| one.0.abs().total_cmp(&other.0.abs()));
            if let Some((_, direction)) = nearest {
                self.move_by_key(direction, false, true);
            }
            return true;
        }
        self.start_drag(Drag::Move { source: range, grab: cell.clamped_to(range), target: range, copies: false, inserts: false });
        true
    }

    fn is_on_border(&self, at: Point) -> bool {
        let (Some(session), Some(view)) = (self.session(), self.layout()) else {
            return false;
        };
        let selection = session.selection();
        let [range] = selection[..] else { return false };
        let place = view.place(range);
        place.inflate(BORDER).contains(at) && !place.deflate(BORDER).contains(at)
    }

    // Buttons in cells

    /// The button of a filter at a point.
    fn filter_at(&self, at: Point) -> Option<(CellRef, Rect)> {
        let view = self.layout()?;
        let Hit::Cell { cell, is_inside: true } = view.hit(at) else {
            return None;
        };
        let has_button = self.read(|_, sheet| {
            sheet.filters().any(|filter| {
                let header = filter.range.start.row == cell.row && filter.range.contains(cell);
                let column = cell.column.wrapping_sub(filter.range.start.column);
                header && !filter.columns.iter().any(|own| own.column == column && !own.show_button)
            })
        })?;
        let has_button = has_button || matches!(self.pivot_button(cell), Some(PivotButton::Filter { .. } | PivotButton::Page(_)));
        has_button
            .then(|| (cell, self.button_place(&view, cell, filter_button(&view.sheet, cell))))
            .filter(|(_, place)| place.inflate(1.0).contains(at))
    }

    /// The button of a pivot table in a cell.
    pub(super) fn pivot_button(&self, cell: CellRef) -> Option<PivotButton> {
        self.read(|_, sheet| sheet.pivots.iter().find(|table| table.contains(cell))?.button_at(cell))?
    }

    /// The button that shows what is inside of an item at a point.
    fn expand_at(&self, at: Point) -> Option<CellRef> {
        let view = self.layout()?;
        let Hit::Cell { cell, is_inside: true } = view.hit(at) else {
            return None;
        };
        let Some(PivotButton::Expand { .. }) = self.pivot_button(cell) else {
            return None;
        };
        let alignment = self.read(|workbook, sheet| workbook.styles.get(sheet.style(cell)).alignment)?;
        let place = self.button_place(&view, cell, expand_button(&view.sheet, cell, &alignment));
        place.inflate(2.0).contains(at).then_some(cell)
    }

    /// Where the pixels of a button are in the grid.
    fn button_place(&self, view: &ViewLayout, cell: CellRef, pixels: [i64; 4]) -> Rect {
        let own = view.place(RangeRef::cell(cell));
        let [left, top, ..] = view.sheet.pixels(RangeRef::cell(cell));
        let unit = view.unit();
        let (width, height) = ((pixels[2] - pixels[0]) as f64 * unit, (pixels[3] - pixels[1]) as f64 * unit);
        let x = (pixels[0] - left) as f64 * unit;
        let x = if view.sheet.is_mirrored { own.right() - x - width } else { own.x + x };
        Rect::new(x, own.y + (pixels[1] - top) as f64 * unit, width, height)
    }

    /// Whether a cell has a number of a pivot table.
    fn is_pivot_value(&self, cell: CellRef) -> bool {
        let has_value = |sheet: &Worksheet| {
            let table = sheet.pivots.iter().find(|table| table.contains(cell))?;
            Some(!table.is_empty() && matches!(table.part_at(cell), Some(PivotPart::Value { .. })))
        };
        self.read(|_, sheet| has_value(sheet)).flatten() == Some(true)
    }

    /// The place of the button that opens the list of the active cell.
    pub(super) fn list_button(&self) -> Option<Rect> {
        let session = self.session()?;
        if self.is_read_only.get() || !self.selected_drawings().is_empty() {
            return None;
        }
        let cell = session.active_cell();
        let range = self.read(|_, sheet| {
            let has_list = sheet.validation_at(cell).is_some_and(|rule| rule.kind == ValidationKind::List && rule.show_drop_down);
            has_list.then(|| sheet.merge_at(cell).unwrap_or(RangeRef::cell(cell)))
        })??;
        let view = self.layout()?;
        let place = view.place(range);
        if !matches!(view.hit(Point::new(place.x + 1.0, place.y + 1.0)), Hit::Cell { .. }) {
            return None;
        }
        let side = (17.0 * self.zoom()).clamp(12.0, 24.0);
        let height = place.height.min(side * 1.2);
        let x = if view.sheet.is_mirrored { place.x - side } else { place.right() };
        Some(Rect::new(x, place.bottom() - height, side, height))
    }

    fn press_button(&self, at: Point) -> bool {
        if self.press_problem(at) {
            return true;
        }
        if let Some((cell, place)) = self.filter_at(at) {
            self.set_selection(vec![RangeRef::cell(cell)], cell, None);
            self.request(&GridRequest::Filter(cell, place));
            return true;
        }
        if let Some(cell) = self.expand_at(at).filter(|_| !self.is_read_only.get()) {
            self.request(&GridRequest::Expand(cell));
            return true;
        }
        if self.list_button().is_some_and(|place| place.contains(at)) {
            self.open_list();
            return true;
        }
        false
    }

    /// The link at a point, where the cell has one.
    fn link_at(&self, at: Point) -> Option<CellRef> {
        let Hit::Cell { cell, is_inside: true } = self.hit(at)? else {
            return None;
        };
        self.read(|_, sheet| sheet.hyperlink_at(cell).is_some())?.then_some(cell)
    }

    /// Goes where the link of a cell leads.
    pub fn follow_link(&self, cell: CellRef) -> bool {
        let Some(link) = self.read(|_, sheet| sheet.hyperlink_at(cell).cloned()).flatten() else {
            return false;
        };
        match (&link.target, &link.location) {
            (Some(target), location) => {
                let address = match location {
                    Some(location) => format!("{target}#{location}"),
                    None => target.to_string(),
                };
                self.request(&GridRequest::OpenAddress(address));
                true
            }
            (None, Some(location)) => self.go_to(location),
            (None, None) => false,
        }
    }

    /// Selects a place that a text names: cells, also of another worksheet, a name or a table.
    pub fn go_to(&self, place: &str) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let found = session.read(|document| document.workbook().place_named(&document.environment, place));
        let Some((sheet, range)) = found else {
            return false;
        };
        session.activate(sheet);
        self.select_range(range);
        true
    }

    // Rows and columns

    /// The line between pages at a point, where the worksheet can be changed.
    fn page_edge_at(&self, at: Point) -> Option<PageEdge> {
        if self.is_read_only.get() {
            return None;
        }
        self.scene.borrow().as_ref()?.page_edge_at(at)
    }

    fn header_at(&self, at: Point) -> Option<bool> {
        if self.is_read_only.get() {
            return None;
        }
        self.scene.borrow().as_ref()?.page_header_at(at)
    }

    /// A press on a line between pages, or beside the cells of a page.
    fn press_page(&self, at: Point) -> bool {
        if let Some(is_footer) = self.header_at(at) {
            self.request(&GridRequest::Headers { is_footer });
            return true;
        }
        let Some(edge) = self.page_edge_at(at) else {
            return false;
        };
        let Some(from) = self.line_near(edge.is_rows(), at) else {
            return false;
        };
        self.start_drag(Drag::Page { edge, from, to: from });
        true
    }

    /// The row or column whose start is the nearest to a point.
    fn line_near(&self, is_rows: bool, at: Point) -> Option<u32> {
        let (layout, scene) = (self.sheet_layout()?, self.scene.borrow());
        let (x, y) = scene.as_ref()?.to_sheet(at)?;
        let (track, place) = if is_rows { (&layout.rows, y) } else { (&layout.columns, x) };
        let index = track.at(place);
        let is_behind = place - track.start(index) > track.end_of(index) - place;
        Some(if is_behind { track.next_visible(index).unwrap_or(index) } else { index })
    }

    fn press_edge(&self, is_rows: bool, index: u32, at: Point, clicks: i32) {
        if self.is_read_only.get() {
            return;
        }
        if clicks == 2 {
            let (first, last) = self.lines_with(is_rows, index);
            self.auto_fit(is_rows, first, last, None);
            return;
        }
        let Some(layout) = self.sheet_layout() else {
            return;
        };
        let size = if is_rows { layout.rows.size(index) } else { layout.columns.size(index) };
        self.start_drag(Drag::Resize { is_rows, index, start: at, size, now: size });
    }

    /// The whole rows or columns that get a size together with one of them: those that are selected.
    fn lines_with(&self, is_rows: bool, index: u32) -> (u32, u32) {
        let selection = self.session().map(|session| session.selection()).unwrap_or_default();
        let lines = selection.iter().find_map(|range| {
            let (is_whole, first, last) = if is_rows {
                (range.is_whole_rows(), range.start.row, range.end.row)
            } else {
                (range.is_whole_columns(), range.start.column, range.end.column)
            };
            (is_whole && (first..=last).contains(&index)).then_some((first, last))
        });
        lines.unwrap_or((index, index))
    }

    /// Gives rows or columns the size of their content, in some rows only.
    pub fn auto_fit(&self, is_rows: bool, first: u32, last: u32, rows: Option<(u32, u32)>) {
        let Some(session) = self.session() else {
            return;
        };
        let environment = session.environment();
        let name = if is_rows { "AutoFit Row Height" } else { "AutoFit Column Width" };
        let fitted = if is_rows { None } else { self.used_rows() };
        session.edit(name, fitted, |workbook| {
            workbook.for_group(|workbook, sheet| {
                if is_rows {
                    // The protection of the worksheet can forbid it.
                    workbook.change_rows(sheet, first, last, |_| {})?;
                    session.fitter().auto_fit_rows(workbook, sheet, first..=last);
                } else {
                    workbook.change_columns(sheet, first, last, |_| {})?;
                    let (from, to) = rows.unwrap_or((0, MAX_ROWS - 1));
                    session.fitter().auto_fit_columns(workbook, &environment, sheet, first..=last, from..=to);
                }
                Ok(())
            })
        });
    }

    fn used_rows(&self) -> Option<std::ops::RangeInclusive<u32>> {
        let used = self.read(|_, sheet| sheet.cells.formatted_range()).flatten()?;
        Some(used.start.row..=used.end.row)
    }

    fn apply_size(&self, is_rows: bool, index: u32, size: i32) {
        let (Some(session), Some(layout)) = (self.session(), self.sheet_layout()) else {
            return;
        };
        let (first, last) = self.lines_with(is_rows, index);
        let pixels = f64::from(size) / layout.scale.pixels();
        let scale = layout.scale;
        if is_rows {
            let height = pixels.round() / ferroui_spreadsheet_rendering::PIXELS_PER_POINT;
            let change = |row: &mut AxisEntry| {
                (row.is_hidden, row.is_custom_size) = (size <= 0, true);
                if size > 0 {
                    row.size = Some(height.min(409.5));
                }
            };
            session.edit("Row Height", None, |workbook| {
                workbook.for_group(|workbook, sheet| workbook.change_rows(sheet, first, last, change))
            });
        } else {
            let width = scale.column_width(pixels.round());
            let change = |column: &mut AxisEntry| {
                (column.is_hidden, column.is_custom_size) = (size <= 0, true);
                if size > 0 {
                    column.size = Some(width.clamp(0.0, 255.0));
                }
            };
            session.edit("Column Width", self.used_rows(), |workbook| {
                workbook.for_group(|workbook, sheet| workbook.change_columns(sheet, first, last, change))
            });
        }
    }

    fn press_outline(&self, is_rows: bool, level: u32, index: u32) {
        let Some(session) = self.session() else {
            return;
        };
        let sheet = session.active_sheet();
        let group = self.read(|_, sheet| {
            let (axis, is_after) =
                if is_rows { (&sheet.rows, sheet.summary_below) } else { (&sheet.columns, sheet.summary_right) };
            let groups = axis.groups(index.saturating_sub(1), index + 1, is_after);
            groups.into_iter().find(|group| {
                u32::from(group.level) == level + 1 && (group.summary == index || (group.first..=group.last).contains(&index))
            })
        });
        if let Some(group) = group.flatten() {
            let name = if group.is_collapsed { "Show Detail" } else { "Hide Detail" };
            session.edit(name, None, |workbook| workbook.set_group_collapsed(sheet, is_rows, group, !group.is_collapsed));
        }
    }

    fn show_level(&self, is_rows: bool, level: u32) {
        let Some(session) = self.session() else {
            return;
        };
        let sheet = session.active_sheet();
        let level = u8::try_from(level).unwrap_or(8);
        session.edit("Outline Level", None, |workbook| workbook.show_outline_level(sheet, is_rows, level));
    }

    // A drag

    fn drag_to(&self, at: Point, keys: Keys) {
        let Some(cell) = self.cell_at(at) else { return };
        // What needs the grid is done after the drag is not borrowed any more.
        enum Then {
            Nothing,
            SelectText,
            Slice,
            Control,
            Split((bool, bool)),
            Draw,
            Extend(Line),
            Point(Line, CellRef),
            MoveReference(usize, RangeRef),
        }
        let then = match &mut *self.drag.borrow_mut() {
            Drag::None | Drag::Touch(_) | Drag::Macro(_) => Then::Nothing,
            Drag::Select { line, link, start } => {
                if Point::distance(at, *start) >= DRAG_DISTANCE {
                    *link = None;
                }
                if link.is_some() {
                    Then::Nothing
                } else {
                    Then::Extend(*line)
                }
            }
            Drag::Resize { is_rows, start, size, now, .. } => {
                let density = self.density();
                let is_mirrored = self.is_mirrored();
                let moved = if *is_rows {
                    at.y - start.y
                } else if is_mirrored {
                    start.x - at.x
                } else {
                    at.x - start.x
                };
                *now = (*size + (moved * density).round() as i32).max(0);
                Then::Draw
            }
            Drag::Split { columns, rows } => Then::Split((*columns, *rows)),
            Drag::Page { edge, to, .. } => {
                if let Some(line) = self.line_near(edge.is_rows(), at) {
                    *to = line;
                }
                Then::Draw
            }
            Drag::Fill { source, target, is_moved } => {
                let to = filled_range(*source, cell);
                *is_moved |= to != *source;
                if to == *target {
                    Then::Nothing
                } else {
                    *target = to;
                    Then::Draw
                }
            }
            Drag::Move { source, grab, target, copies, inserts } => {
                (*copies, *inserts) = (keys.command, keys.shift);
                *target = moved_range(*source, *grab, cell);
                Then::Draw
            }
            Drag::Point { line, start } => Then::Point(*line, *start),
            Drag::Reference { at, before, grab, corner } => {
                let range = match corner {
                    None => moved_range(*before, *grab, cell),
                    Some((is_right, is_bottom)) => {
                        let fixed = CellRef::new(
                            if *is_bottom { before.start.row } else { before.end.row },
                            if *is_right { before.start.column } else { before.end.column },
                        );
                        RangeRef::new(fixed, cell)
                    }
                };
                Then::MoveReference(*at, range)
            }
            Drag::Drawings { start, now, is_moved, copies, .. } => {
                *is_moved |= Point::distance(at, *start) >= DRAG_DISTANCE;
                let moved = at - *start;
                // With Shift it goes only across or only up and down.
                *now = match keys.shift {
                    true if moved.x.abs() > moved.y.abs() => Point::new(at.x, start.y),
                    true => Point::new(start.x, at.y),
                    false => at,
                };
                *copies = keys.command;
                Then::Draw
            }
            Drag::Drawing { now, keeps_shape, is_centered, .. } => {
                (*now, *keeps_shape, *is_centered) = (at, keys.shift, keys.command);
                Then::Draw
            }
            Drag::Chart(drag) => {
                drag.follow(at, keys.shift);
                Then::Draw
            }
            Drag::Node(drag) => {
                drag.follow(at, keys.shift);
                Then::Draw
            }
            Drag::Slicer(_) => Then::Slice,
            Drag::Control(_) => Then::Control,
            Drag::Text { now } => {
                let is_moved = Point::distance(at, *now) >= 1.0;
                *now = at;
                if is_moved {
                    Then::SelectText
                } else {
                    Then::Nothing
                }
            }
            Drag::Marquee { now, .. } => {
                *now = at;
                Then::Draw
            }
            Drag::Place { now, is_even, .. } => {
                (*now, *is_even) = (at, keys.shift);
                Then::Draw
            }
        };
        match then {
            Then::Nothing => {}
            Then::Draw => self.update_overlay(),
            Then::SelectText => self.put_caret(at, true),
            Then::Slice => self.drag_slicer(at),
            Then::Control => self.drag_control(at),
            Then::Split(lines) => self.move_split(at, lines, false),
            Then::Extend(line) => {
                let end = self.anchor.get();
                if line != Line::Cells || end != Some(cell) {
                    self.extend_line(line, cell);
                }
            }
            Then::Point(line, start) => {
                let end = match line {
                    Line::Cells => cell,
                    Line::Rows => CellRef::new(cell.row, 0),
                    Line::Columns => CellRef::new(0, cell.column),
                };
                self.point_line(line, start, end);
            }
            Then::MoveReference(place, range) => self.move_reference(place, range),
        }
    }

    /// Scrolls as long as the pointer is beyond the edge of the cells.
    fn scroll_while_dragging(&self, at: Point) {
        let scrolls = matches!(
            &*self.drag.borrow(),
            Drag::Select { .. }
                | Drag::Fill { .. }
                | Drag::Page { .. }
                | Drag::Move { .. }
                | Drag::Point { .. }
                | Drag::Reference { .. }
                | Drag::Drawings { .. }
        );
        // The timer is that of a button of a form control.
        if matches!(&*self.drag.borrow(), Drag::Control(_)) {
            return;
        }
        if !scrolls || self.beyond(at) == Vector::default() {
            *self.auto_scroll.borrow_mut() = None;
            return;
        }
        if self.auto_scroll.borrow().is_some() {
            return;
        }
        let weak = self.to_ref().downgrade();
        let step = move || {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            let Some(at) = this.pointer.get() else {
                return false;
            };
            let beyond = this.beyond(at);
            if beyond == Vector::default() {
                return false;
            }
            this.scroll_by(beyond);
            this.drag_to(at, Keys::default());
            true
        };
        *self.auto_scroll.borrow_mut() = Some(DispatcherTimer::run(step, SCROLL_TIME, DispatcherPriority::INPUT));
    }

    /// How far to scroll for a pointer that is beyond the edge.
    fn beyond(&self, at: Point) -> Vector {
        let Some(view) = self.layout() else {
            return Vector::default();
        };
        let unit = view.unit();
        let (left, top) = (view.headings.0 as f64 * unit, view.headings.1 as f64 * unit);
        let (right, bottom) = (view.size.0 as f64 * unit, view.size.1 as f64 * unit);
        let along = |at: f64, from: f64, to: f64| {
            let over = if at < from {
                at - from
            } else if at > to {
                at - to
            } else {
                0.0
            };
            over.signum() * (over.abs() * 0.6).clamp(0.0, 200.0).ceil() * f64::from(u8::from(over != 0.0))
        };
        let (from, to) = if view.sheet.is_mirrored { (0.0, right - left) } else { (left, right) };
        Vector::new(along(at.x, from, to), along(at.y, top, bottom))
    }

    fn release(&self, at: Point, keys: Keys) {
        *self.auto_scroll.borrow_mut() = None;
        let drag = std::mem::replace(&mut *self.drag.borrow_mut(), Drag::None);
        let Some(session) = self.session() else {
            return;
        };
        let sheet = session.active_sheet();
        match drag {
            Drag::Select { link, .. } => {
                let copied = session.copied_format();
                if let Some(format) = copied {
                    self.apply_format(&format, &session.selection());
                } else if let Some(cell) = link {
                    self.follow_link(cell);
                }
            }
            Drag::Resize { is_rows, index, size, now, .. } if size != now => self.apply_size(is_rows, index, now),
            Drag::Split { .. } => self.drop_split(),
            Drag::Page { edge, from, to } if from != to => {
                let environment = session.environment();
                let name = if matches!(edge, PageEdge::Side { .. }) { "Set Print Area" } else { "Move Page Break" };
                session.edit(name, None, |workbook| match self.scene.borrow().as_ref() {
                    Some(scene) => scene.move_page_edge(workbook, &environment, sheet, edge, to),
                    None => Ok(()),
                });
            }
            Drag::Fill { source, target, is_moved } if is_moved => {
                if source.contains_range(&target) && source != target {
                    // Back into the range: what is left out is emptied.
                    let cleared = without(source, target);
                    session.edit("Clear", Some(rows_of(&[source])), |workbook| {
                        workbook.clear(sheet, &[cleared], ferroui_spreadsheet_core::edit::Clear::CONTENTS)
                    });
                    self.set_selection(vec![target], target.start, None);
                } else if source != target {
                    self.fill(source, target, if keys.command { FillMode::Series } else { FillMode::Auto });
                }
            }
            Drag::Move { source, target, copies, inserts, .. } if source != target || copies => {
                self.move_to(source, target, copies, inserts);
            }
            Drag::Drawings { start, now, is_moved, copies, then } => {
                if is_moved {
                    self.move_drawings((now - start).into(), copies);
                } else if let Some(id) = then {
                    self.select_drawings(&[id]);
                }
            }
            Drag::Macro(id) => {
                let is_over = self.drawing_under(at) == Some(id);
                if let Some(name) = self.macro_of(id).filter(|_| is_over) {
                    self.request(&GridRequest::RunMacro(name, id));
                }
            }
            Drag::Drawing { handle, start, now, keeps_shape, is_centered } => {
                self.size_drawing(handle, start, now, keeps_shape, is_centered);
            }
            Drag::Chart(drag) => self.release_chart(&drag),
            Drag::Node(drag) => self.release_node(&drag),
            Drag::Slicer(drag) => self.release_slicer(&drag, at),
            Drag::Control(drag) => self.release_control(&drag, at),
            Drag::Marquee { start, now } => self.select_drawings_in(Rect::from_points(start, now)),
            Drag::Place { start, .. } => self.place_new(start, at, keys),
            _ => {}
        }
        self.update_overlay();
        self.update_cursor_at(at, keys);
    }

    /// Moves or copies cells to where they were dragged.
    fn move_to(&self, source: RangeRef, target: RangeRef, copies: bool, inserts: bool) {
        let Some(session) = self.session() else {
            return;
        };
        let sheet = session.active_sheet();
        let rows = rows_of(&[source, target]);
        let name = if copies { "Drag and Drop Copy" } else { "Drag and Drop" };
        let done = session.edit(name, Some(rows), |workbook| {
            let clip = copies.then(|| Clip::new(workbook, sheet, &[source], false)).transpose()?;
            if inserts {
                let shift = if source.is_whole_rows() {
                    Shift::Rows
                } else if source.is_whole_columns() {
                    Shift::Columns
                } else {
                    Shift::Vertical
                };
                workbook.insert_cells(sheet, target, shift)?;
            }
            match &clip {
                Some(clip) => workbook.paste(sheet, target, clip, PasteOptions::default()),
                None => {
                    // The cells that were inserted moved those behind them.
                    let moved = inserts && source.start.row >= target.start.row && !source.is_whole_columns();
                    let from = if moved { shifted(source, target.row_count()) } else { source };
                    let goal = workbook.move_cells(sheet, from, sheet, target.start)?;
                    if inserts {
                        let shift = if source.is_whole_rows() {
                            Shift::Rows
                        } else if source.is_whole_columns() {
                            Shift::Columns
                        } else {
                            Shift::Vertical
                        };
                        workbook.delete_cells(sheet, from, shift)?;
                        let back = goal.start.row > from.start.row;
                        return Ok(if back && !source.is_whole_columns() { shifted_up(goal, from.row_count()) } else { goal });
                    }
                    Ok(goal)
                }
            }
        });
        if let Some(goal) = done {
            self.set_selection(vec![goal], goal.start, None);
        }
    }

    /// Gives cells the format that the format painter has.
    fn apply_format(&self, format: &crate::session::CopiedFormat, selection: &[RangeRef]) {
        let Some(session) = self.session() else {
            return;
        };
        session.edit("Format Painter", Some(rows_of(selection)), |workbook| {
            let clip = Clip::new(workbook, format.sheet, &[format.range], false)?;
            let options = PasteOptions {
                what: PasteWhat::Formats,
                column_widths: format.range.is_whole_columns(),
                ..PasteOptions::default()
            };
            workbook.for_group(|workbook, sheet| {
                selection.iter().try_for_each(|range| workbook.paste(sheet, *range, &clip, options).map(drop))
            })
        });
        if !format.stays {
            session.set_copied_format(None);
        }
    }

    /// The frames of what is dragged.
    pub(super) fn drag_frames(&self) -> Vec<Frame> {
        let accent = self.accent();
        let frame = |range, dashes| Frame { range, color: accent, fill: None, thickness: 2.0, dashes, has_handles: false };
        match &*self.drag.borrow() {
            Drag::Fill { target, is_moved: true, .. } => vec![frame(*target, Some(0))],
            Drag::Move { source, target, .. } if source != target => vec![frame(*target, None)],
            _ => Vec::new(),
        }
    }

    // The look of the pointer

    fn update_cursor_at(&self, at: Point, keys: Keys) {
        let cursor = self.cursor_at(at, keys);
        self.set_cursor_type(cursor);
    }

    fn cursor_at(&self, at: Point, keys: Keys) -> StandardCursorType {
        if let Some(cursor) = self.split_cursor(at) {
            return cursor;
        }
        if let Some(cursor) = self.drawing_cursor(at) {
            return cursor;
        }
        let Some(hit) = self.hit(at) else {
            return StandardCursorType::Arrow;
        };
        if self.edit_mode().is_some() {
            if self.edited_area().is_some_and(|area| area.contains(at)) {
                return StandardCursorType::Ibeam;
            }
            match self.reference_at(at) {
                Some(Drag::Reference { corner: Some((is_right, is_bottom)), .. }) => {
                    return if is_right == is_bottom {
                        StandardCursorType::BottomRightCorner
                    } else {
                        StandardCursorType::BottomLeftCorner
                    };
                }
                Some(_) => return StandardCursorType::SizeAll,
                None => {}
            }
        } else {
            if let Some(edge) = self.page_edge_at(at) {
                return if edge.is_rows() { StandardCursorType::SizeNorthSouth } else { StandardCursorType::SizeWestEast };
            }
            if self.header_at(at).is_some() {
                return StandardCursorType::Ibeam;
            }
            if self.fill_place().is_some_and(|(_, place)| place.inflate(2.0).contains(at)) {
                return StandardCursorType::Cross;
            }
            if self.filter_at(at).is_some()
                || self.expand_at(at).is_some()
                || self.list_button().is_some_and(|place| place.contains(at))
                || self.problem_button().is_some_and(|place| place.contains(at))
            {
                return StandardCursorType::Arrow;
            }
            let is_plain = !keys.shift && !keys.command;
            if is_plain && !self.is_read_only.get() && matches!(hit, Hit::Cell { .. }) && self.is_on_border(at) {
                return StandardCursorType::SizeAll;
            }
            if is_plain && self.link_at(at).is_some() {
                return StandardCursorType::Hand;
            }
        }
        match hit {
            Hit::Cell { .. } => StandardCursorType::Cross,
            Hit::ColumnEdge(_) => StandardCursorType::SizeWestEast,
            Hit::RowEdge(_) => StandardCursorType::SizeNorthSouth,
            _ => StandardCursorType::Arrow,
        }
    }
}

/// The range that is filled when the handle of `source` is at a cell: it grows, or gets smaller, in
/// the direction that is farther away.
fn filled_range(source: RangeRef, cell: CellRef) -> RangeRef {
    let beyond = |at: u32, first: u32, last: u32| {
        if at > last {
            i64::from(at - last)
        } else if at < first {
            -i64::from(first - at)
        } else {
            0
        }
    };
    let down = beyond(cell.row, source.start.row, source.end.row);
    let across = beyond(cell.column, source.start.column, source.end.column);
    let mut range = source;
    if down == 0 && across == 0 {
        // Inside: what is behind the pointer is left out.
        let (rows, columns) = (source.end.row - cell.row, source.end.column - cell.column);
        if rows >= columns {
            range.end.row = cell.row
        } else {
            range.end.column = cell.column
        }
    } else if down.abs() >= across.abs() {
        if down > 0 {
            range.end.row = cell.row
        } else {
            range.start.row = cell.row
        }
    } else if across > 0 {
        range.end.column = cell.column;
    } else {
        range.start.column = cell.column;
    }
    range
}

/// The part of a range below or beside a smaller one at its start.
fn without(range: RangeRef, kept: RangeRef) -> RangeRef {
    if kept.end.row < range.end.row {
        RangeRef { start: CellRef::new(kept.end.row + 1, range.start.column), ..range }
    } else {
        RangeRef { start: CellRef::new(range.start.row, kept.end.column + 1), ..range }
    }
}

/// A range that was taken at one cell and is at another one now, without leaving the worksheet.
fn moved_range(range: RangeRef, grab: CellRef, to: CellRef) -> RangeRef {
    let along = |first: u32, last: u32, from: u32, to: u32, count: u32| {
        let moved = i64::from(to) - i64::from(from);
        let moved = moved.clamp(-i64::from(first), i64::from(count - 1 - last));
        ((i64::from(first) + moved) as u32, (i64::from(last) + moved) as u32)
    };
    let rows = along(range.start.row, range.end.row, grab.row, to.row, MAX_ROWS);
    let columns = along(range.start.column, range.end.column, grab.column, to.column, MAX_COLUMNS);
    RangeRef { start: CellRef::new(rows.0, columns.0), end: CellRef::new(rows.1, columns.1) }
}

fn shifted(range: RangeRef, rows: u32) -> RangeRef {
    RangeRef {
        start: CellRef::new(range.start.row + rows, range.start.column),
        end: CellRef::new((range.end.row + rows).min(MAX_ROWS - 1), range.end.column),
    }
}

fn shifted_up(range: RangeRef, rows: u32) -> RangeRef {
    RangeRef {
        start: CellRef::new(range.start.row.saturating_sub(rows), range.start.column),
        end: CellRef::new(range.end.row.saturating_sub(rows), range.end.column),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(text: &str) -> RangeRef {
        text.parse().unwrap()
    }

    fn cell(text: &str) -> CellRef {
        text.parse().unwrap()
    }

    #[test]
    fn the_fill_handle_goes_one_way() {
        let to = |at: &str| filled_range(range("B2:C4"), cell(at)).to_string();
        assert_eq!(
            ["C9", "H5", "A3", "B1", "C4", "C2", "B4"].map(to),
            ["B2:C9", "B2:H4", "A2:C4", "B1:C4", "B2:C4", "B2:C2", "B2:B4"]
        );
    }

    #[test]
    fn what_is_dragged_stays_on_the_worksheet() {
        let to = |at: &str| moved_range(range("B2:C4"), cell("C3"), cell(at)).to_string();
        assert_eq!(["D3", "A1", "XFD1048576"].map(to), ["C2:D4", "A1:B3", "XFC1048574:XFD1048576"]);
    }

    #[test]
    fn what_is_left_out_is_cleared() {
        assert_eq!(without(range("B2:C4"), range("B2:C2")), range("B3:C4"));
        assert_eq!(without(range("B2:C4"), range("B2:B4")), range("C2:C4"));
    }
}
