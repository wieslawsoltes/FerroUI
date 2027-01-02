//! A window that is split in parts, each of which scrolls by itself.

use super::pointer::Drag;
use super::{Corner, SpreadsheetGrid};
use ferroui_base::input::StandardCursorType;
use ferroui_base::Point;
use ferroui_spreadsheet_core::worksheet::{SheetView, Split};
use ferroui_spreadsheet_core::RangeRef;
use ferroui_spreadsheet_rendering::{Band, ViewLayout};

/// A part of a split window that is smaller than this goes away when its line is dropped.
const SMALLEST: f64 = 16.0;
const POINTS_PER_PIXEL: f64 = 0.75;

impl SpreadsheetGrid {
    /// Splits the window above and in front of the active cell, or in the middle where that is at the
    /// edge, or makes one part of it again. Frozen rows and columns scroll again.
    pub fn toggle_split(&self) {
        let (Some(session), Some(view)) = (self.session(), self.layout()) else {
            return;
        };
        let Some((sheet, mut place)) = self.place() else {
            return;
        };
        let has_split = self.read(|_, sheet| sheet.view.split.is_some()) == Some(true);
        if has_split {
            // What is seen at the top left stays where it is.
            (place.main, place.in_first) = (place.first, (false, false));
            self.places.borrow_mut().insert(sheet, place);
            session.change_view(|view| (view.split, view.top_left) = (None, place.first.cell_ref()));
            return;
        }
        let is_frozen = view.is_frozen.0 || view.is_frozen.1;
        let ((across, column), (down, row)) = if is_frozen {
            // The lines stay where they are.
            let line = |bands: &[Band]| bands.get(1).map_or((0, 0), |band| (band.at, band.origin));
            (line(&view.columns), line(&view.rows))
        } else {
            self.split_place(&view, session.active_cell())
        };
        let first = if is_frozen { Corner::default() } else { place.main };
        place.first = first;
        let (columns, rows) = (&view.sheet.columns, &view.sheet.rows);
        if across > 0 {
            (place.main.cell.0, place.main.part.0) = (columns.at(column), 0.0);
        }
        if down > 0 {
            (place.main.cell.1, place.main.part.1) = (rows.at(row), 0.0);
        }
        self.places.borrow_mut().insert(sheet, place);
        let points = |at: i64| at as f64 * view.unit() * POINTS_PER_PIXEL;
        let split = Split { at: (points(across), points(down)), top_left: first.cell_ref() };
        session.change_view(|view| {
            view.frozen = (0, 0);
            (view.split, view.top_left) = (Some(split), place.main.cell_ref());
        });
    }

    /// The places in the window and in the worksheet of the lines that split it at a cell.
    fn split_place(&self, view: &ViewLayout, cell: ferroui_spreadsheet_core::CellRef) -> ((i64, i64), (i64, i64)) {
        let [left, top, ..] = view.sheet.pixels(RangeRef::cell(cell));
        let along = |band: Band, track: &ferroui_spreadsheet_rendering::Track, start: i64| {
            let is_first = track.at(band.origin) == track.at(start);
            let is_seen = start > band.origin && start < band.origin + band.length;
            (is_first, if is_seen { start } else { track.start(track.at(band.origin + band.length / 2)) })
        };
        let (across, down) = view.scrolled();
        let (is_left, column) = along(across, &view.sheet.columns, left);
        let (is_top, row) = along(down, &view.sheet.rows, top);
        let place = |band: Band, at: i64| (band.at + at - band.origin, at);
        // At one edge there is only the line along the other one.
        let columns = if is_left && !is_top { (0, 0) } else { place(across, column) };
        let rows = if is_top && !is_left { (0, 0) } else { place(down, row) };
        (columns, rows)
    }

    /// Takes the part of a split window that is clicked in as the one for the keys.
    pub(super) fn enter_part(&self, at: Point) {
        if let Some(view) = self.layout() {
            self.set_part(view.pane_at(at));
        }
    }

    fn set_part(&self, in_first: (bool, bool)) {
        let Some((sheet, place)) = self.place().filter(|(_, place)| place.in_first != in_first) else {
            return;
        };
        self.places.borrow_mut().insert(sheet, super::Place { in_first, ..place });
        if let Some(scene) = self.scene.borrow_mut().as_mut() {
            scene.set_view(ferroui_spreadsheet_rendering::SceneView { in_first, ..scene.settings() });
        }
        self.update_overlay();
        self.update_scroll_bars();
        self.place_cell_box();
    }

    /// Goes to the next part of a split window, from left to right and down. Says whether there is one.
    pub(super) fn step_part(&self, forward: bool) -> bool {
        let (Some(view), Some((_, place))) = (self.layout(), self.place()) else {
            return false;
        };
        if view.is_frozen.0 || view.is_frozen.1 {
            return false;
        }
        let (columns, rows) = (view.columns.len(), view.rows.len());
        if columns * rows < 2 {
            return false;
        }
        let index = |is_first: bool, count: usize| usize::from(count > 1 && !is_first);
        let now = index(place.in_first.1, rows) * columns + index(place.in_first.0, columns);
        let next = (now + if forward { 1 } else { columns * rows - 1 }) % (columns * rows);
        self.set_part((columns > 1 && next % columns == 0, rows > 1 && next / columns == 0));
        true
    }

    /// Takes hold of a line that splits the window. Twice makes one part of the two.
    pub(super) fn press_split(&self, at: Point, clicks: i32) -> bool {
        let Some((across, down)) = self.layout().map(|view| view.split_line_at(at)) else {
            return false;
        };
        if !across && !down {
            return false;
        }
        if clicks == 2 {
            self.move_split(at, (across, down), true);
        } else {
            self.start_drag(Drag::Split { columns: across, rows: down });
        }
        true
    }

    /// The pointer over a line that splits the window.
    pub(super) fn split_cursor(&self, at: Point) -> Option<StandardCursorType> {
        match self.layout()?.split_line_at(at) {
            (true, true) => Some(StandardCursorType::SizeAll),
            (true, false) => Some(StandardCursorType::SizeWestEast),
            (false, true) => Some(StandardCursorType::SizeNorthSouth),
            _ => None,
        }
    }

    /// Moves lines that split the window to a point. Near to an edge they are not seen.
    pub(super) fn move_split(&self, at: Point, (columns, rows): (bool, bool), is_removed: bool) {
        let (Some(session), Some(view)) = (self.session(), self.layout()) else {
            return;
        };
        let ((x, y), unit) = (view.to_pixels(at), view.unit());
        let along = |at: i64, start: i64, end: i64| {
            let (at, start, end) = (at as f64 * unit, start as f64 * unit, end as f64 * unit);
            let is_seen = !is_removed && at > start + SMALLEST && at < end - SMALLEST;
            if is_seen {
                at * POINTS_PER_PIXEL
            } else {
                0.0
            }
        };
        let (x, y) = (along(x, view.headings.0, view.size.0), along(y, view.headings.1, view.size.1));
        session.change_view(|view: &mut SheetView| {
            let Some(split) = &mut view.split else { return };
            if columns {
                split.at.0 = x;
            }
            if rows {
                split.at.1 = y;
            }
        });
    }

    /// Ends moving lines: a window without any is one again.
    pub(super) fn drop_split(&self) {
        let Some(session) = self.session() else {
            return;
        };
        if self.read(|_, sheet| sheet.view.split.is_some_and(|split| split.at == (0.0, 0.0))) == Some(true) {
            session.change_view(|view| view.split = None);
        }
    }
}
