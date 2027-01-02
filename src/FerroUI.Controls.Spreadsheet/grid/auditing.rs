//! The arrows between formulas and the cells that they read, and the button beside a cell that looks
//! like a mistake.

use super::{GridRequest, SpreadsheetGrid};
use crate::util::{brush, dashed_pen};
use ferroui_base::media::{DrawingContext, IBrush, StreamGeometry};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{Point, Rect, Vector};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::Trace;
use ferroui_spreadsheet_core::problems::{Problem, ProblemFinder};
use ferroui_spreadsheet_core::SheetId;
use ferroui_spreadsheet_rendering::Hit;
use std::rc::Rc;

/// The colors of the arrows, which are the same over every worksheet.
const ARROW: u32 = 0xFF2B_6CD4;
const ERROR: u32 = 0xFFE0_3131;
const ELSEWHERE: u32 = 0xFF40_4040;
/// How near a click has to be to an arrow.
const REACH: f64 = 3.5;
/// The most circles around invalid values, as in Excel.
const MOST_CIRCLES: usize = 255;

/// An arrow on the screen.
struct Arrow {
    start: Point,
    end: Point,
    trace: Trace,
    /// One of the ends is on another worksheet: whether it is the first one.
    elsewhere: Option<bool>,
}

impl SpreadsheetGrid {
    /// Shows arrows from the cells that the active cell reads, or to the formulas that read it. Each
    /// call goes one level farther. Says whether there was something to show.
    pub fn trace(&self, is_back: bool) -> bool {
        self.change_traces(|document, traces, sheet, cell| document.trace(traces, sheet, cell, is_back))
    }

    /// The same for a cell that need not be the active one.
    pub fn trace_from(&self, cell: CellRef, is_back: bool) -> bool {
        self.change_traces(|document, traces, sheet, _| document.trace(traces, sheet, cell, is_back))
    }

    /// Shows arrows from where the error of the active cell comes from.
    pub fn trace_error(&self) -> bool {
        self.change_traces(|document, traces, sheet, cell| document.trace_error(traces, sheet, cell))
    }

    /// The same for a cell that need not be the active one.
    pub fn trace_error_of(&self, cell: CellRef) -> bool {
        self.change_traces(|document, traces, sheet, _| document.trace_error(traces, sheet, cell))
    }

    /// Takes the level of the arrows away that is the farthest from the active cell.
    pub fn remove_traces(&self, is_back: bool) -> bool {
        self.change_traces(|document, traces, sheet, cell| document.untrace(traces, sheet, cell, is_back))
    }

    /// The same for a cell that need not be the active one.
    pub fn untrace_from(&self, cell: CellRef, is_back: bool) -> bool {
        self.change_traces(|document, traces, sheet, _| document.untrace(traces, sheet, cell, is_back))
    }

    /// Draws circles around the cells of the worksheet whose values its rules for data do not allow.
    /// A circle goes away when its cell has a valid value. Says whether there are such cells.
    pub fn circle_invalid_cells(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let (sheet, environment) = (session.active_sheet(), session.environment());
        let cells = session.read_workbook(|workbook| workbook.invalid_cells(sheet, &environment, MOST_CIRCLES));
        let has_any = !cells.is_empty();
        *self.circles.borrow_mut() = cells.into_iter().map(|cell| (sheet, cell)).collect();
        self.overlay.invalidate_visual();
        self.raise_state();
        has_any
    }

    /// Takes the circles around invalid values away.
    pub fn clear_circles(&self) -> bool {
        let had_any = !self.circles.take().is_empty();
        if had_any {
            self.overlay.invalidate_visual();
            self.raise_state();
        }
        had_any
    }

    /// The cells of the worksheet that is shown with circles around them.
    pub fn circled_cells(&self) -> Vec<CellRef> {
        let sheet = self.session().map(|session| session.active_sheet());
        self.circles.borrow().iter().filter(|(own, _)| Some(*own) == sheet).map(|(_, cell)| *cell).collect()
    }

    /// The circles stay around the cells that are still not valid.
    pub(super) fn update_circles(&self) {
        if self.circles.borrow().is_empty() {
            return;
        }
        let Some(session) = self.session() else { return };
        let environment = session.environment();
        let mut sheets: Vec<SheetId> = self.circles.borrow().iter().map(|(sheet, _)| *sheet).collect();
        sheets.dedup();
        let invalid = session.read_workbook(|workbook| {
            let of_sheet = |sheet: &SheetId| workbook.invalid_cells(*sheet, &environment, usize::MAX).into_iter().collect();
            sheets.iter().map(of_sheet).collect::<Vec<std::collections::BTreeSet<CellRef>>>()
        });
        let is_kept = |(sheet, cell): &(SheetId, CellRef)| {
            sheets.iter().zip(&invalid).any(|(own, cells)| own == sheet && cells.contains(cell))
        };
        let count = self.circles.borrow().len();
        self.circles.borrow_mut().retain(is_kept);
        if self.circles.borrow().len() != count {
            self.overlay.invalidate_visual();
            self.raise_state();
        }
    }

    pub(super) fn draw_circles(&self, context: &mut DrawingContext) {
        let cells = self.circled_cells();
        let Some(view) = self.layout().filter(|_| !cells.is_empty()) else { return };
        let pen = dashed_pen(ERROR, 1.5, &[]);
        for cell in cells {
            let range = self.read(|_, sheet| sheet.merge_at(cell)).flatten().unwrap_or(RangeRef::cell(cell));
            let place = view.place(range);
            context.draw_ellipse_at(None, Some(&pen), place.center(), place.width / 2.0 + 3.0, place.height / 2.0 + 1.0);
        }
    }

    /// Takes all arrows of the worksheet away.
    pub fn clear_traces(&self) -> bool {
        self.change_traces(|_, traces, sheet, _| {
            let count = traces.len();
            traces.retain(|trace| trace.from.sheet != sheet && trace.to.0 != sheet);
            traces.len() < count
        })
    }

    /// The arrows of all worksheets.
    pub fn traces(&self) -> Vec<Trace> {
        self.traces.borrow().clone()
    }

    fn change_traces(
        &self,
        change: impl FnOnce(&ferroui_spreadsheet_core::edit::Document, &mut Vec<Trace>, SheetId, CellRef) -> bool,
    ) -> bool {
        let Some(session) = self.session() else { return false };
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        let is_done = session.read(|document| change(document, &mut self.traces.borrow_mut(), sheet, cell));
        if is_done {
            self.overlay.invalidate_visual();
            self.raise_state();
        }
        is_done
    }

    /// Forgets the arrows that an edit made wrong.
    pub(super) fn update_traces(&self) {
        if self.traces.borrow().is_empty() {
            return;
        }
        let Some(session) = self.session() else { return };
        if session.read(|document| document.update_traces(&mut self.traces.borrow_mut())) {
            self.overlay.invalidate_visual();
        }
    }

    fn arrows(&self) -> Vec<Arrow> {
        let traces = self.traces.borrow();
        let (Some(view), false) = (self.layout(), traces.is_empty()) else { return Vec::new() };
        let Some(sheet) = self.session().map(|session| session.active_sheet()) else { return Vec::new() };
        let center = |cell: CellRef| {
            let range = self.read(|_, sheet| sheet.merge_at(cell)).flatten().unwrap_or(RangeRef::cell(cell));
            view.place(range).center()
        };
        let arrow = |trace: &Trace| {
            let (is_from, is_to) = (trace.from.sheet == sheet, trace.to.0 == sheet);
            let (start, end, elsewhere) = match (is_from, is_to) {
                (true, true) => (center(trace.from.range.start), center(trace.to.1), None),
                (false, true) => {
                    let end = center(trace.to.1);
                    (end + Vector::new(-46.0, -34.0), end, Some(true))
                }
                (true, false) => {
                    let start = center(trace.from.range.start);
                    (start, start + Vector::new(46.0, -34.0), Some(false))
                }
                (false, false) => return None,
            };
            Some(Arrow { start, end, trace: *trace, elsewhere })
        };
        traces.iter().filter_map(arrow).collect()
    }

    pub(super) fn draw_arrows(&self, context: &mut DrawingContext) {
        let arrows = self.arrows();
        let Some(view) = self.layout().filter(|_| !arrows.is_empty()) else { return };
        for arrow in &arrows {
            let color = match (arrow.trace.is_error, arrow.elsewhere) {
                (true, _) => ERROR,
                (false, Some(_)) => ELSEWHERE,
                (false, None) => ARROW,
            };
            let fill = brush(color);
            if arrow.elsewhere != Some(true) && !arrow.trace.from.range.is_single_cell() {
                let pen = dashed_pen(color, 1.0, &[]);
                let place = view.place(arrow.trace.from.range);
                let inner = Rect::new(place.x - 0.5, place.y - 0.5, place.width, place.height);
                context.draw_rectangle(None, Some(&pen), inner, 0.0, 0.0, &Default::default());
            }
            let pen = dashed_pen(color, 1.25, if arrow.elsewhere.is_some() { &[4.0, 3.0] } else { &[] });
            context.draw_line(&pen, arrow.start, arrow.end);
            match arrow.elsewhere {
                Some(true) => draw_sheet(context, arrow.start, color),
                _ => context.draw_ellipse_at(Some(&fill), None, arrow.start, 3.0, 3.0),
            }
            if arrow.elsewhere == Some(false) {
                draw_sheet(context, arrow.end, color);
            }
            draw_head(context, arrow, &fill);
        }
    }

    /// Goes to the other end of an arrow at a point.
    pub(super) fn follow_arrow(&self, at: Point) -> bool {
        let Some(arrow) = self.arrows().into_iter().find(|arrow| distance(at, arrow.start, arrow.end) <= REACH) else {
            return false;
        };
        let Some(session) = self.session() else { return false };
        let is_near_end = distance(at, arrow.end, arrow.end) < distance(at, arrow.start, arrow.start);
        let goes_back = arrow.elsewhere.unwrap_or(is_near_end);
        let (sheet, range) = if goes_back {
            (arrow.trace.from.sheet, arrow.trace.from.range)
        } else {
            (arrow.trace.to.0, RangeRef::cell(arrow.trace.to.1))
        };
        session.activate(sheet);
        self.select_range(range);
        true
    }

    // The button beside a cell

    /// What looks like a mistake in the active cell.
    pub fn problem(&self) -> Option<Problem> {
        let session = self.session()?;
        let (rules, cell) = (session.problem_rules(), session.active_cell());
        session.read(|document| {
            let (workbook, environment) = (document.workbook(), &document.environment);
            ProblemFinder::new(workbook, workbook.active()?, environment, rules).problem(cell)
        })
    }

    /// The place of the button that tells of it.
    pub(crate) fn problem_button(&self) -> Option<Rect> {
        if self.is_read_only.get() || self.edit_mode().is_some() || !self.selected_drawings().is_empty() {
            return None;
        }
        self.problem()?;
        let (view, cell) = (self.layout()?, self.session()?.active_cell());
        let range = self.read(|_, sheet| sheet.merge_at(cell)).flatten().unwrap_or(RangeRef::cell(cell));
        let place = view.place(range);
        if !matches!(view.hit(Point::new(place.x + 1.0, place.y + 1.0)), Hit::Cell { .. }) {
            return None;
        }
        let side = (19.0 * self.zoom()).clamp(15.0, 24.0);
        let y = (place.y + ((place.height - side) / 2.0).min(0.0)).round();
        let before = Rect::new(place.x - side - 3.0, y, side, side);
        let is_free = |place: &Rect| {
            let is_cell = |x: f64| matches!(view.hit(Point::new(x, place.center().y)), Hit::Cell { .. });
            is_cell(place.x) && is_cell(place.right())
        };
        if !view.sheet.is_mirrored && is_free(&before) {
            return Some(before);
        }
        let list = self.list_button().map_or(0.0, |button| button.width);
        Some(Rect::new(place.right() + list + 3.0, y, side, side))
    }

    pub(super) fn draw_problem_button(&self, context: &mut DrawingContext) {
        let Some(place) = self.problem_button() else { return };
        let colors = self.colors.get();
        let inner = place.deflate(0.5);
        let line = dashed_pen(colors.heading_ink & 0x00FF_FFFF | 0x8000_0000, 1.0, &[]);
        context.draw_rectangle(Some(&brush(colors.heading)), Some(&line), inner, 3.0, 3.0, &Default::default());
        let (center, reach) = (inner.center(), inner.width * 0.36);
        let sign = polygon(&[(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)].map(|(x, y)| center + Vector::new(x, y) * reach));
        context.draw_geometry(Some(&brush(0xFFFF_C83D)), Some(&dashed_pen(0xFFC2_8A00, 1.0, &[])), &sign);
        let ink = dashed_pen(0xFF3B_2E00, reach * 0.3, &[]);
        let at = |y: f64| center + Vector::new(0.0, y * reach);
        context.draw_line(&ink, at(-0.55), at(0.15));
        context.draw_line(&ink, at(0.32), at(0.6));
    }

    /// Asks for the menu of the button at a point.
    pub(super) fn press_problem(&self, at: Point) -> bool {
        if !self.problem_button().is_some_and(|place| place.contains(at)) {
            return false;
        }
        if let Some(problem) = self.problem() {
            self.request(&GridRequest::Problem(problem));
        }
        true
    }
}

fn polygon(points: &[Point]) -> ferroui_base::Ref<ferroui_base::media::Geometry> {
    let geometry = StreamGeometry::new();
    {
        let mut context = geometry.open();
        context.begin_figure(points[0], true);
        points[1..].iter().for_each(|point| context.line_to(*point, true));
        context.end_figure(true);
    }
    geometry.upcast()
}

/// The point of an arrow.
fn draw_head(context: &mut DrawingContext, arrow: &Arrow, fill: &Rc<dyn IBrush>) {
    let way = Vector::from(arrow.end - arrow.start);
    let length = way.length();
    if length < 1.0 {
        return;
    }
    let (along, across) = (way / length, Vector::new(-way.y, way.x) / length);
    let back = arrow.end - along * 9.0;
    context.draw_geometry(Some(fill), None, &polygon(&[arrow.end, back + across * 3.6, back - across * 3.6]));
}

/// A small worksheet, where an arrow leads to another one.
fn draw_sheet(context: &mut DrawingContext, center: Point, ink: u32) {
    let place = Rect::new(center.x.round() - 8.5, center.y.round() - 6.5, 17.0, 13.0);
    let pen = dashed_pen(ink, 1.0, &[]);
    context.draw_rectangle(Some(&brush(0xFFFF_FFFF)), Some(&pen), place, 0.0, 0.0, &Default::default());
    for y in [4.0, 8.0] {
        context.draw_line(&pen, Point::new(place.x, place.y + y), Point::new(place.right(), place.y + y));
    }
    context.draw_line(&pen, Point::new(place.x + 6.0, place.y), Point::new(place.x + 6.0, place.bottom()));
}

/// How far a point is from a line between two others.
fn distance(at: Point, start: Point, end: Point) -> f64 {
    let way = Vector::from(end - start);
    let length = way.squared_length();
    let part = if length > 0.0 { (Vector::dot((at - start).into(), way) / length).clamp(0.0, 1.0) } else { 0.0 };
    Vector::from(at - (start + way * part)).length()
}
