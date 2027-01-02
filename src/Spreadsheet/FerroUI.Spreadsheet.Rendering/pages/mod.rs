//! Worksheets on paper: what is on which page, and the pages themselves.
//!
//! A page is drawn with its own fonts and colors: black on white, whatever the theme of the
//! application is. It has no pixels that it must fit, so everything is laid out as it is at 100 %
//! and then made smaller or larger as a whole.

mod breaks;
mod extent;
mod grid;
mod header;
mod notes;
mod plan;
mod split;

use crate::cache::Cache;
use crate::canvas::Canvas;
use crate::drawings::{DrawingInput, DrawingLayer};
use crate::headings::{draw_headings, HeadingState};
use crate::layout::{Scale, SheetLayout};
use crate::paint::{PaintOptions, SheetPainter};
use crate::theme::Colors;
use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::VectorReader;
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::conditional::{Looks, Prepared};
use ferroui_spreadsheet_core::page::{PageSetup, PrintComments};
use ferroui_spreadsheet_core::{CalculationEnvironment, SheetId, SheetKind, Workbook, Worksheet};
pub(crate) use grid::PageInput;
pub(crate) use notes::draw_notes;
pub(crate) use plan::inner;
use plan::{paper, Part};
pub use plan::{PageArea, PageBand, PageBreaks, PageEdge, PageGrid, PagePlanner};
use rustc_hash::FxHashMap;
use std::cell::{OnceCell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// Pixels for an inch of paper, as on the screen.
const INCH: f64 = 96.0;
/// How exact places are, in parts of such a pixel.
const DENSITY: f64 = 4.0;
/// The margin of headers that do not follow those of the page, in inches.
const HEADER_MARGIN: f64 = 0.7;

/// What is printed of a worksheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintedSheet {
    pub sheet: SheetId,
    /// Each of them begins a new page. Without any, the print area is printed, or all that is on the
    /// worksheet.
    pub ranges: Vec<RangeRef>,
}

impl PrintedSheet {
    pub const fn new(sheet: SheetId) -> Self {
        Self { sheet, ranges: Vec::new() }
    }
}

/// How worksheets are printed, besides what each says itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageOptions {
    pub ignores_print_area: bool,
    /// The name of a workbook that has no file yet, for headers.
    pub title: String,
}

/// What is between the margins of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageContent {
    /// Cells, without the titles that are repeated.
    Cells(RangeRef),
    /// The chart of a chart sheet.
    Chart,
    /// Comments, by their places among those that are printed.
    Comments(Range<usize>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetPage {
    pub sheet: SheetId,
    /// The number that headers show.
    pub number: i64,
    /// The paper as it is turned, in pixels at 100 %: 96 for an inch.
    pub size: Size,
    pub content: PageContent,
    /// The place of its worksheet among the printed ones, and its own among the pages of that.
    part: usize,
    index: usize,
}

/// The pages of a workbook for a printer, a preview or a file.
pub struct Pages {
    workbook: Workbook,
    environment: CalculationEnvironment,
    options: PageOptions,
    cache: Cache,
    /// For worksheets that are printed in black and white.
    plain: OnceCell<Cache>,
    readers: Vec<fn() -> Box<VectorReader>>,
    drawings: RefCell<DrawingLayer>,
    prepared: RefCell<FxHashMap<SheetId, Arc<Prepared>>>,
    parts: Vec<Part>,
    pages: Vec<SheetPage>,
}

/// The colors of a page: no theme, and headings like a table.
fn paper_colors() -> Colors {
    Colors { grid: 0xFF8C_8C8C, heading: 0xFFFF_FFFF, heading_ink: 0xFF00_0000, heading_line: 0xFF8C_8C8C, ..Colors::default() }
}

impl Pages {
    /// `drawings` paint the charts and pictures of the file of the workbook.
    pub fn new(
        render: Rc<dyn IPlatformRenderInterface>,
        context: Rc<TextContext>,
        mut drawings: DrawingLayer,
        workbook: Workbook,
        environment: CalculationEnvironment,
        printed: &[PrintedSheet],
        options: PageOptions,
    ) -> Self {
        drawings.follow(None, &workbook);
        let mut pages = Self {
            workbook,
            environment,
            options,
            cache: Cache::new(render, context, paper_colors()),
            plain: OnceCell::new(),
            readers: Vec::new(),
            drawings: RefCell::new(drawings),
            prepared: RefCell::default(),
            parts: Vec::new(),
            pages: Vec::new(),
        };
        for printed in printed {
            pages.add(printed);
        }
        pages
    }

    pub fn count(&self) -> usize {
        self.pages.len()
    }

    pub fn page(&self, index: usize) -> Option<&SheetPage> {
        self.pages.get(index)
    }

    /// The scale at which a page is printed, 1 for 100 %.
    pub fn scale_of(&self, index: usize) -> Option<f64> {
        Some(self.parts[self.pages.get(index)?.part].scale)
    }

    fn scale(&self) -> Scale {
        self.cache.scale(&self.workbook, 1.0, DENSITY)
    }

    /// Finds the pages of a worksheet.
    fn add(&mut self, printed: &PrintedSheet) {
        let scale = self.scale();
        let Some(sheet) = self.workbook.sheet(printed.sheet) else { return };
        let page = sheet.page.clone();
        let mut part = Part::new(&self.workbook, &self.environment, sheet, scale);
        let mut contents = Vec::new();
        match sheet.kind {
            SheetKind::Chart => contents.push(PageContent::Chart),
            SheetKind::Other => {}
            SheetKind::Worksheet => {
                self.cache.prepare(&self.workbook, scale);
                let known = plan::Known { cache: &self.cache, workbook: &self.workbook, environment: &self.environment };
                let ranges = known.ranges(sheet, &printed.ranges, self.options.ignores_print_area, &part.layout);
                let percent = part.percent(&page, &ranges);
                part.scale = f64::from(percent) / 100.0;
                for range in &ranges {
                    let (rows, columns) = part.split(&page, *range, percent);
                    let cells = |rows: &Range<u32>, columns: &Range<u32>| {
                        let (start, end) = (CellRef::new(rows.start, columns.start), CellRef::new(rows.end - 1, columns.end - 1));
                        PageContent::Cells(RangeRef::new(start, end))
                    };
                    if page.over_then_down {
                        contents.extend(rows.iter().flat_map(|rows| columns.iter().map(move |columns| cells(rows, columns))));
                    } else {
                        contents.extend(columns.iter().flat_map(|columns| rows.iter().map(move |rows| cells(rows, columns))));
                    }
                }
                if page.comments == PrintComments::AtEnd {
                    let is_printed = |cell: &CellRef| ranges.iter().any(|range| range.contains(*cell));
                    let known = sheet.comments.iter().filter(|(cell, _)| is_printed(cell));
                    part.comments = known.map(|(cell, comment)| (*cell, comment.clone())).collect();
                    let room = inner(&page);
                    let lists = notes::split(&self.cache, &part.comments, (room.width, room.height));
                    contents.extend(lists.into_iter().map(PageContent::Comments));
                }
            }
        }
        // The numbers go on from worksheet to worksheet.
        let next = self.pages.last().map_or(1, |page| page.number + 1);
        let first = page.first_page_number.map_or(next, i64::from);
        let (at, id, size) = (self.parts.len(), sheet.id, paper(&page));
        let pages = contents.into_iter().enumerate();
        self.pages.extend(pages.map(|(index, content)| SheetPage {
            sheet: id,
            number: first + index as i64,
            size,
            content,
            part: at,
            index,
        }));
        self.parts.push(part);
    }

    /// Adds a reader of a kind of image, such as SVG, for the pictures of the workbook.
    pub fn with_vector_reader(mut self, reader: fn() -> Box<VectorReader>) -> Self {
        self.cache.images().add_vector_reader(reader());
        self.readers.push(reader);
        self
    }

    fn cache_of(&self, page: &PageSetup) -> &Cache {
        if !page.is_black_and_white {
            return &self.cache;
        }
        self.plain.get_or_init(|| {
            let plain = Cache::new(self.cache.render.clone(), self.cache.context.clone(), paper_colors()).in_black_and_white();
            self.readers.iter().for_each(|reader| plain.images().add_vector_reader(reader()));
            plain
        })
    }

    /// Draws a page. The corner of the paper is the origin of the canvas, whose unit is a pixel at
    /// 100 %. The paper itself stays as it is.
    pub fn draw(&self, index: usize, canvas: &mut dyn Canvas) {
        let Some(page) = self.pages.get(index) else { return };
        let part = &self.parts[page.part];
        let Some(sheet) = self.workbook.sheet(part.sheet) else { return };
        let cache = self.cache_of(&sheet.page);
        cache.prepare(&self.workbook, part.layout.scale);
        let known = plan::Known { cache, workbook: &self.workbook, environment: &self.environment };
        let headers = plan::Headers {
            title: &self.options.title,
            number: page.number,
            count: self.pages.len() as i64,
            is_first: page.index == 0,
            scale: part.scale,
        };
        known.draw_headers(sheet, &headers, canvas);
        let room = inner(&sheet.page);
        match &page.content {
            PageContent::Cells(range) => self.draw_cells(cache, sheet, part, *range, canvas),
            PageContent::Chart => {
                let Some(drawing) = sheet.drawings.first() else { return };
                let input = DrawingInput { workbook: &self.workbook, environment: &self.environment, sheet: sheet.id };
                let painted = self.drawings.borrow_mut().paint(cache, input, drawing, room.size());
                canvas.push_transform(Matrix::create_translation(room.x, room.y));
                canvas.scene(&painted.scene);
                canvas.pop();
            }
            PageContent::Comments(places) => {
                canvas.push_clip(room);
                canvas.push_transform(Matrix::create_translation(room.x, room.y));
                notes::draw_list(cache, &part.comments[places.clone()], room.width, canvas);
                canvas.pop();
                canvas.pop();
            }
        }
    }

    fn draw_cells(&self, cache: &Cache, sheet: &Worksheet, part: &Part, range: RangeRef, canvas: &mut dyn Canvas) {
        let (setup, layout) = (&*sheet.page, &part.layout);
        let prepared = self.prepared.borrow().get(&sheet.id).cloned();
        let looks = match prepared {
            Some(prepared) => Looks::with(&self.workbook, &self.environment, sheet.id, prepared),
            None => {
                let looks = Looks::new(&self.workbook, &self.environment, sheet.id);
                self.prepared.borrow_mut().insert(sheet.id, looks.prepared());
                looks
            }
        };
        let options = PaintOptions {
            grid_lines: setup.print_grid_lines && !setup.is_draft,
            buttons: false,
            comments: false,
            formulas: sheet.view.show_formulas,
            errors: setup.errors,
            edges: (true, true),
        };
        let painter = SheetPainter::new(cache, &self.workbook, sheet, layout, &looks).with_options(options);
        let (rows, columns) = part.strips(setup, range);
        let rows = (rows.titles_of(range.start.row), range.start.row..range.end.row + 1);
        let columns = (columns.titles_of(range.start.column), range.start.column..range.end.column + 1);
        let headings = part.headings(setup, range.end.row);

        // The blocks of columns from the left and those of rows from the top, each with its place.
        let (unit, mut width, mut height) = (layout.scale.unit(), headings.0, headings.1);
        let mut across: Vec<(Range<u32>, i64, i64)> = Vec::new();
        for block in columns.0.into_iter().chain([columns.1]) {
            let pixels = layout.columns.span(block.clone());
            across.push((block, width, pixels.end - pixels.start));
            width += pixels.end - pixels.start;
        }
        let mut down: Vec<(Range<u32>, i64)> = Vec::new();
        for block in rows.0.into_iter().chain([rows.1]) {
            let pixels = layout.rows.span(block.clone());
            down.push((block, height));
            height += pixels.end - pixels.start;
        }
        let corner = if layout.is_mirrored { width - headings.0 } else { 0 };
        if layout.is_mirrored {
            for (_, at, length) in &mut across {
                *at = width - *at - *length;
            }
        }

        let room = inner(setup);
        let size = Size::new(width as f64 * unit * part.scale, height as f64 * unit * part.scale);
        let (mut x, mut y) = (room.x, room.y);
        if setup.center_horizontally {
            x += ((room.width - size.width) / 2.0).max(0.0);
        } else if layout.is_mirrored {
            x = room.right() - size.width;
        }
        if setup.center_vertically {
            y += ((room.height - size.height) / 2.0).max(0.0);
        }
        canvas.push_transform(Matrix::create_scale(part.scale, part.scale) * Matrix::create_translation(x, y));
        let moved = |x: i64, y: i64| Matrix::create_translation(x as f64 * unit, y as f64 * unit);
        for (columns, x, length) in &across {
            for (rows, y) in &down {
                let block = RangeRef::new(CellRef::new(rows.start, columns.start), CellRef::new(rows.end - 1, columns.end - 1));
                canvas.push_transform(moved(*x, *y));
                painter.paint(block, canvas);
                canvas.pop();
            }
            if headings.1 > 0 {
                let states = vec![HeadingState::Plain; columns.len()];
                canvas.push_transform(moved(*x, 0));
                draw_headings(cache, layout, columns.clone(), false, headings.1, &states, canvas);
                canvas.pop();
            }
            // Titles have no drawings, as in Excel.
            if columns.start == range.start.column && !setup.is_draft {
                self.draw_drawings(cache, sheet, layout, range, (*x, down[down.len() - 1].1, *length), canvas);
            }
        }
        if headings.0 > 0 {
            for (rows, y) in &down {
                let states = vec![HeadingState::Plain; rows.len()];
                canvas.push_transform(moved(corner, *y));
                draw_headings(cache, layout, rows.clone(), true, headings.0, &states, canvas);
                canvas.pop();
            }
            // The headings end the table at their own sides.
            let (line, brush) = (DENSITY as i64, cache.brush(cache.colors().heading_line));
            let area = |x: i64, y: i64, width: i64, height: i64| {
                Rect::new(x as f64 * unit, y as f64 * unit, width as f64 * unit, height as f64 * unit)
            };
            let side = if layout.is_mirrored { width } else { -line };
            canvas.fill(&brush, area(0, -line, width, line));
            canvas.fill(&brush, area(side, -line, line, height + line));
            canvas.fill(&brush, area(corner, headings.1 - line, headings.0, line));
            let inner = if layout.is_mirrored { corner } else { headings.0 - line };
            canvas.fill(&brush, area(inner, 0, line, headings.1));
        }
        canvas.pop();
    }

    /// The charts, pictures and notes over the cells of a page.
    fn draw_drawings(
        &self,
        cache: &Cache,
        sheet: &Worksheet,
        layout: &SheetLayout,
        range: RangeRef,
        (x, y, width): (i64, i64, i64),
        canvas: &mut dyn Canvas,
    ) {
        let has_notes =
            sheet.page.comments == PrintComments::AsDisplayed && sheet.comments.values().any(|comment| comment.is_visible);
        if sheet.drawings.is_empty() && !has_notes {
            return;
        }
        let unit = layout.scale.unit();
        let [left, top, right, bottom] = layout.pixels(range);
        let clip = Rect::new(0.0, 0.0, width as f64 * unit, (bottom - top) as f64 * unit);
        canvas.push_transform(Matrix::create_translation(x as f64 * unit, y as f64 * unit));
        canvas.push_clip(clip);
        let start = if layout.is_mirrored { -right } else { left };
        let area = Rect::new(start as f64, top as f64, width as f64, (bottom - top) as f64);
        let input = DrawingInput { workbook: &self.workbook, environment: &self.environment, sheet: sheet.id };
        self.drawings.borrow_mut().draw(cache, input, layout, area, |drawing| drawing.is_printed, canvas);
        if has_notes {
            notes::draw_notes(cache, sheet, layout, range, canvas);
        }
        canvas.pop();
        canvas.pop();
    }
}

#[cfg(test)]
mod tests;
