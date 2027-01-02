//! Page Layout: the pages beside each other, with their margins and headers around the cells.

use super::breaks::draw_words;
use super::plan::{inner, paper, Headers, PageGrid, PagePlanner};
use super::INCH;
use crate::cache::Cache;
use crate::canvas::Canvas;
use crate::layout::{SheetLayout, Track};
use crate::paint::SheetPainter;
use crate::view::ViewLayout;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::page::PageSetup;
use ferroui_spreadsheet_core::{CalculationEnvironment, Workbook, Worksheet};
use std::ops::Range;

/// The room between two pages, in device-independent pixels.
const BETWEEN: f64 = 24.0;

/// The pages in one direction while they are laid out: sizes are device pixels.
struct Side<'a> {
    firsts: &'a [u32],
    titles: Option<&'a Range<u32>>,
    paper: i64,
    margin: i64,
}

impl Side<'_> {
    /// The length of the titles that are repeated before the cells of a page.
    fn titles(&self, track: &Track, page: usize) -> i64 {
        let titles = self.titles.filter(|titles| self.firsts[page] >= titles.end);
        titles.map_or(0, |titles| track.length(track.start(titles.start), track.end_of(titles.end - 1)))
    }

    /// Where a page begins and ends. What is larger than a page makes it longer.
    fn page(&self, track: &Track, page: usize) -> Range<i64> {
        let first = self.firsts[page];
        let start = track.start(first) - self.titles(track, page) - self.margin;
        let end = self.firsts.get(page + 1).map_or(track.count(), |next| *next);
        start..(start + self.paper).max(track.end_of(end - 1))
    }

    /// The pages that are seen between two positions.
    fn seen(&self, track: &Track, pixels: &Range<i64>) -> Range<usize> {
        let at = |position: i64| self.firsts.partition_point(|first| track.start(*first) <= position);
        // The margin of the next page comes before its first cell.
        let first = at(pixels.start).saturating_sub(1);
        first..(at(pixels.end) + 1).min(self.firsts.len())
    }
}

/// What the pages are drawn with.
pub(crate) struct PageInput<'a> {
    pub planner: &'a PagePlanner,
    pub workbook: &'a Workbook,
    pub environment: &'a CalculationEnvironment,
    pub sheet: &'a Worksheet,
    pub painter: &'a SheetPainter<'a>,
}

impl PageGrid {
    /// The zoom of the paper: the cells are as much smaller as they are printed.
    fn zoom(&self, layout: &SheetLayout) -> f64 {
        layout.scale.pixels() / self.scale
    }

    fn sides(&self, setup: &PageSetup, pixels: f64) -> (Side<'_>, Side<'_>) {
        let (paper, inner) = (paper(setup), inner(setup));
        let whole = |length: f64| (length * pixels).round() as i64;
        let rows =
            Side { firsts: &self.rows, titles: self.titles.rows.as_ref(), paper: whole(paper.height), margin: whole(inner.y) };
        let columns = Side {
            firsts: &self.columns,
            titles: self.titles.columns.as_ref(),
            paper: whole(paper.width),
            margin: whole(inner.x),
        };
        (rows, columns)
    }

    /// Puts the cells where they are on the pages.
    pub(crate) fn place(&self, setup: &PageSetup, layout: &SheetLayout) -> SheetLayout {
        let between = (BETWEEN * layout.scale.density).round() as i64;
        let (rows, columns) = self.sides(setup, self.zoom(layout));
        let starts = |side: &Side<'_>, track: &Track| {
            let start = |(page, first): (usize, &u32)| {
                let before = between + page as i64 * (side.paper + between);
                (*first, before + side.margin + side.titles(track, page))
            };
            side.firsts.iter().enumerate().map(start).collect::<Vec<_>>()
        };
        layout.with_gaps(starts(&rows, &layout.rows), starts(&columns, &layout.columns))
    }

    /// Visits the pages that a pane shows, with the places of their paper and of their cells.
    fn seen(
        &self,
        setup: &PageSetup,
        view: &ViewLayout,
        (column, row): (usize, usize),
        mut visit: impl FnMut(usize, usize, [i64; 4], RangeRef),
    ) {
        let layout = &view.sheet;
        let (rows, columns) = self.sides(setup, self.zoom(layout));
        for down in rows.seen(&layout.rows, &view.rows[row].visible()) {
            for across in columns.seen(&layout.columns, &view.columns[column].visible()) {
                let (x, y) = (columns.page(&layout.columns, across), rows.page(&layout.rows, down));
                let end = |firsts: &[u32], page: usize, count: u32| firsts.get(page + 1).copied().unwrap_or(count) - 1;
                let cells = RangeRef::new(
                    CellRef::new(self.rows[down], self.columns[across]),
                    CellRef::new(end(&self.rows, down, layout.rows.count()), end(&self.columns, across, layout.columns.count())),
                );
                visit(across, down, [x.start, y.start, x.end, y.end], cells);
            }
        }
    }

    fn is_used(&self, across: usize, down: usize) -> bool {
        down < self.used.0 && across < self.used.1
    }

    /// Draws the paper below the cells of a pane, with the headers and the titles that are repeated.
    pub(crate) fn draw_paper(
        &self,
        input: &PageInput<'_>,
        cache: &Cache,
        view: &ViewLayout,
        pane: (usize, usize),
        canvas: &mut dyn Canvas,
    ) {
        let (colors, layout) = (*cache.colors(), &view.sheet);
        let (across, down) = (view.columns[pane.0], view.rows[pane.1]);
        let whole = view.to_view([across.at, down.at, across.at + across.length, down.at + down.length]);
        canvas.fill(&cache.brush(colors.outside), whole);
        canvas.push_clip(whole);
        let (setup, line) = (&input.sheet.page, (layout.scale.density.round() as i64).max(1));
        let zoom = self.zoom(layout) / layout.scale.density;
        let place = |area: [i64; 4]| {
            view.to_view([across.place(area[0]), down.place(area[1]), across.place(area[2]), down.place(area[3])])
        };
        self.seen(setup, view, pane, |page_column, page_row, page, cells| {
            let [left, top, right, bottom] = page;
            canvas.fill(&cache.brush(colors.heading_line), place([left - line, top - line, right + line, bottom + line]));
            canvas.fill(&cache.brush(colors.paper), place(page));
            if !self.is_used(page_column, page_row) {
                return;
            }
            let paper = place(page);
            canvas.push_transform(Matrix::create_scale(zoom, zoom) * Matrix::create_translation(paper.x, paper.y));
            let index =
                if setup.over_then_down { page_row * self.used.1 + page_column } else { page_column * self.used.0 + page_row };
            let headers = Headers {
                title: "",
                number: setup.first_page_number.map_or(1, i64::from) + index as i64,
                count: (self.used.0 * self.used.1) as i64,
                is_first: index == 0,
                scale: self.scale,
            };
            input.planner.draw_headers((input.workbook, input.environment), input.sheet, &headers, canvas);
            canvas.pop();
            let known = &setup.header_footer;
            let size = (paper.width, paper.height);
            for (is_empty, words, is_footer) in
                [(known.odd_header.is_empty(), "Add header", false), (known.odd_footer.is_empty(), "Add footer", true)]
            {
                let margins = setup.margins.map(|margin| margin.max(0.0) * INCH * zoom);
                let height = if is_footer { margins[3] } else { margins[2] };
                let y = if is_footer { paper.y + size.1 - height } else { paper.y };
                let area = Rect::new(paper.x, y, size.0, height);
                if is_empty && height > 0.0 {
                    let words_height = (19.0 * zoom / height).min(0.6);
                    draw_words(cache, words, area, whole, (0.5, words_height), colors.page_ink | 0xFF00_0000, canvas);
                }
            }
            self.draw_titles(input, view, cells, &place, canvas);
        });
        canvas.pop();
    }

    /// Draws the rows and columns that are repeated before the cells of a page.
    fn draw_titles(
        &self,
        input: &PageInput<'_>,
        view: &ViewLayout,
        cells: RangeRef,
        place: &dyn Fn([i64; 4]) -> Rect,
        canvas: &mut dyn Canvas,
    ) {
        let layout = &view.sheet;
        let rows = self.titles.rows.clone().filter(|titles| cells.start.row >= titles.end);
        let columns = self.titles.columns.clone().filter(|titles| cells.start.column >= titles.end);
        let [left, top, ..] = layout.pixels(cells);
        let own = (cells.start.column..cells.end.column + 1, cells.start.row..cells.end.row + 1);
        let blocks = [(Some(own.0), rows.clone()), (columns.clone(), Some(own.1)), (columns, rows)];
        for (across, down) in blocks {
            let (Some(across), Some(down)) = (across, down) else { continue };
            let width = layout.columns.length(layout.columns.start(across.start), layout.columns.end_of(across.end - 1));
            let height = layout.rows.length(layout.rows.start(down.start), layout.rows.end_of(down.end - 1));
            let x = if across.start == cells.start.column { left } else { left - width };
            let y = if down.start == cells.start.row { top } else { top - height };
            let corner = place([x, y, x + width, y + height]);
            let block = RangeRef::new(CellRef::new(down.start, across.start), CellRef::new(down.end - 1, across.end - 1));
            // Only what fits the window: a page of rows is small.
            canvas.push_transform(Matrix::create_translation(corner.x, corner.y));
            input.painter.paint(block, canvas);
            canvas.pop();
        }
    }

    /// Draws something over the cells of each page alone, so that it is not seen in the margins.
    pub(crate) fn draw_over(
        &self,
        setup: &PageSetup,
        cache: &Cache,
        view: &ViewLayout,
        pane: (usize, usize),
        canvas: &mut dyn Canvas,
        draw: &dyn Fn(&mut dyn Canvas),
    ) {
        let (colors, line) = (*cache.colors(), (view.sheet.scale.density.round() as i64).max(1));
        self.seen(setup, view, pane, |across, down, _, cells| {
            let area = view.sheet.pixels(cells);
            let Some(piece) = view.piece(pane.0, pane.1, area) else { return };
            if !self.is_used(across, down) {
                canvas.fill(&cache.brush(colors.outside & 0x00FF_FFFF | 0xA000_0000), view.to_view(piece));
                let (x, y) = (view.columns[pane.0], view.rows[pane.1]);
                let whole = view.to_view([x.place(area[0]), y.place(area[1]), x.place(area[2]), y.place(area[3])]);
                let color = colors.page_ink | 0xFF00_0000;
                draw_words(cache, "Click to add data", whole, view.to_view(piece), (0.3, 0.03), color, canvas);
            }
            let edge = 3 * line;
            canvas.push_clip(view.to_view([piece[0] - edge, piece[1] - edge, piece[2] + edge, piece[3] + edge]));
            draw(canvas);
            canvas.pop();
        });
    }

    /// Whether a point of the window is in the margin for the headers of a page, `Some(true)` for
    /// that of the footers.
    pub(crate) fn header_at(&self, setup: &PageSetup, view: &ViewLayout, point: Point) -> Option<bool> {
        let (x, y) = view.cells_at(point)?;
        let (margin, zoom) = (setup.margins.map(|margin| margin.max(0.0) * INCH), self.zoom(&view.sheet));
        let mut found = None;
        let pane = (view.columns.len() - 1, view.rows.len() - 1);
        self.seen(setup, view, pane, |across, down, [left, top, right, bottom], _| {
            if self.is_used(across, down) && (left..right).contains(&x) && (top..bottom).contains(&y) {
                let (above, below) = ((margin[2] * zoom) as i64, (margin[3] * zoom) as i64);
                found = if y < top + above {
                    Some(false)
                } else if y >= bottom - below {
                    Some(true)
                } else {
                    None
                };
            }
        });
        found
    }
}
