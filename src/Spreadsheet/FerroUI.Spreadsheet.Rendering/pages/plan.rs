//! What is on which page: for paper, and for the views that show the pages of a worksheet.

use super::split::{self, Strip};
use super::{extent, header, paper_colors, DENSITY, HEADER_MARGIN, INCH};
use crate::cache::Cache;
use crate::canvas::Canvas;
use crate::layout::{Scale, SheetLayout};
use ferroui_document_text::TextContext;
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::Result;
use ferroui_spreadsheet_core::page::{paper_dimensions, PageSetup, PrintTitles};
use ferroui_spreadsheet_core::value::CellValue;
use ferroui_spreadsheet_core::workbook::{WorkbookError, PRINT_AREA};
use ferroui_spreadsheet_core::worksheet::Comment;
use ferroui_spreadsheet_core::{CalculationEnvironment, NumberFormat, SheetId, Workbook, Worksheet};
use std::ops::Range;
use std::rc::Rc;

/// A worksheet that is printed.
pub(super) struct Part {
    pub sheet: SheetId,
    pub layout: SheetLayout,
    /// 1 for 100 %.
    pub scale: f64,
    pub titles: PrintTitles,
    pub comments: Vec<(CellRef, Comment)>,
}

/// The paper as it is turned, in pixels.
pub(super) fn paper(page: &PageSetup) -> Size {
    let (width, height) = paper_dimensions(page.paper_size);
    let (width, height) = if page.is_landscape { (height, width) } else { (width, height) };
    Size::new(width * INCH, height * INCH)
}

/// What is between the margins, in pixels.
pub(crate) fn inner(page: &PageSetup) -> Rect {
    let size = paper(page);
    let [left, right, top, bottom, ..] = page.margins.map(|margin| margin.max(0.0) * INCH);
    Rect::new(left, top, (size.width - left - right).max(1.0), (size.height - top - bottom).max(1.0))
}

impl Part {
    pub fn new(workbook: &Workbook, environment: &CalculationEnvironment, sheet: &Worksheet, scale: Scale) -> Self {
        Self {
            sheet: sheet.id,
            layout: SheetLayout::new(sheet, scale),
            scale: 1.0,
            titles: workbook.print_titles(environment, sheet.id),
            comments: Vec::new(),
        }
    }

    /// The width of the row headings and the height of the column headings that are printed.
    pub fn headings(&self, page: &PageSetup, last_row: u32) -> (i64, i64) {
        if !page.print_headings {
            return (0, 0);
        }
        let digits = (last_row + 1).ilog10().max(2) + 1;
        let width = (f64::from(digits) * self.layout.scale.digit_width + 10.0) * DENSITY;
        (width.round() as i64, (20.0 * DENSITY) as i64)
    }

    pub fn strips<'a>(&'a self, page: &'a PageSetup, range: RangeRef) -> (Strip<'a>, Strip<'a>) {
        // Breaks by hand do not count where the pages are fitted.
        let breaks = |breaks: &'a Vec<u32>| if page.fit_to.is_some() { &[][..] } else { &breaks[..] };
        let rows = Strip {
            track: &self.layout.rows,
            range: range.start.row..range.end.row + 1,
            titles: self.titles.rows.clone(),
            breaks: breaks(&page.row_breaks),
        };
        let columns = Strip {
            track: &self.layout.columns,
            range: range.start.column..range.end.column + 1,
            titles: self.titles.columns.clone(),
            breaks: breaks(&page.column_breaks),
        };
        (rows, columns)
    }

    /// The rows and the columns of the pages of a range at a scale.
    pub fn split(&self, page: &PageSetup, range: RangeRef, percent: u32) -> (Vec<Range<u32>>, Vec<Range<u32>>) {
        let (rows, columns) = self.strips(page, range);
        let (room, headings) = (inner(page), self.headings(page, range.end.row));
        let pixels = |length: f64, used: i64| (length * 100.0 / f64::from(percent) * DENSITY).floor() as i64 - used;
        (rows.split(pixels(room.height, headings.1)), columns.split(pixels(room.width, headings.0)))
    }

    /// The scale at which the ranges are printed, in percent.
    pub fn percent(&self, page: &PageSetup, ranges: &[RangeRef]) -> u32 {
        let Some((wide, tall)) = page.fit_to else {
            return split::own_percent(page);
        };
        split::fitted_percent(100, |percent| {
            ranges.iter().all(|range| {
                let (rows, columns) = self.split(page, *range, percent);
                (wide == 0 || columns.len() <= wide as usize) && (tall == 0 || rows.len() <= tall as usize)
            })
        })
    }
}

/// What the headers of a page depend on besides the worksheet.
pub(super) struct Headers<'a> {
    /// The name of a workbook that has no file.
    pub title: &'a str,
    pub number: i64,
    pub count: i64,
    pub is_first: bool,
    pub scale: f64,
}

/// A workbook with the fonts of its pages.
#[derive(Clone, Copy)]
pub(super) struct Known<'a> {
    pub cache: &'a Cache,
    pub workbook: &'a Workbook,
    pub environment: &'a CalculationEnvironment,
}

impl Known<'_> {
    /// What is printed of a worksheet, where `printed` ranges are not chosen.
    pub fn ranges(
        &self,
        sheet: &Worksheet,
        printed: &[RangeRef],
        ignores_print_area: bool,
        layout: &SheetLayout,
    ) -> Vec<RangeRef> {
        let used = || extent::printed_range(self.cache, self.workbook, sheet, layout);
        if !printed.is_empty() {
            // Of whole rows and columns only what is used is printed.
            let is_whole = |range: &RangeRef| range.is_whole_rows() || range.is_whole_columns();
            let used = if printed.iter().any(is_whole) { used() } else { None };
            let cut = |range: &RangeRef| if is_whole(range) { range.intersection(&used?) } else { Some(*range) };
            return printed.iter().filter_map(cut).collect();
        }
        let areas = if ignores_print_area { Vec::new() } else { self.workbook.print_areas(self.environment, sheet.id) };
        if areas.is_empty() {
            used().into_iter().collect()
        } else {
            areas
        }
    }

    /// Draws what is above and below the cells of a page. The unit of the canvas is a pixel at
    /// 100 %, and its origin the corner of the paper.
    pub fn draw_headers(&self, sheet: &Worksheet, page: &Headers<'_>, canvas: &mut dyn Canvas) {
        let (setup, known, size) = (&sheet.page, &sheet.page.header_footer, paper(&sheet.page));
        let (header, footer) = match page.number {
            _ if page.is_first && known.different_first => (&known.first_header, &known.first_footer),
            number if known.different_odd_even && number % 2 == 0 => (&known.even_header, &known.even_footer),
            _ => (&known.odd_header, &known.odd_footer),
        };
        if header.is_empty() && footer.is_empty() {
            return;
        }
        let now = CellValue::Number(self.environment.now);
        let time = |code: &str| NumberFormat::parse(code).format(&now, self.workbook.dates).text;
        let (folder, file) = self.environment.path.clone().unwrap_or_else(|| (String::new(), page.title.to_string()));
        let facts = header::Facts {
            page: page.number,
            pages: page.count,
            date: time("m/d/yyyy"),
            time: time("h:mm AM/PM"),
            folder,
            file,
            sheet: sheet.name.to_string(),
        };
        let scale = if known.scale_with_document { page.scale } else { 1.0 };
        let (left, right) =
            if known.align_with_margins { (setup.margins[0], setup.margins[1]) } else { (HEADER_MARGIN, HEADER_MARGIN) };
        let (left, width) = (left * INCH / scale, (size.width - (left + right) * INCH) / scale);
        canvas.push_transform(Matrix::create_scale(scale, scale));
        for (text, edge, is_footer) in
            [(header, setup.margins[4] * INCH, false), (footer, size.height - setup.margins[5] * INCH, true)]
        {
            let texts = header::parse(text, &self.cache.normal_font(), &facts);
            header::draw(self.cache, &texts, header::Band { left, width, edge: edge / scale, is_footer }, canvas);
        }
        canvas.pop();
    }
}

/// The rows or the columns of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageBand {
    pub lines: Range<u32>,
    /// Whether the page begins here because it was broken by hand.
    pub is_manual: bool,
}

/// Cells that are printed together, and their pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageArea {
    pub range: RangeRef,
    pub rows: Vec<PageBand>,
    pub columns: Vec<PageBand>,
    /// The number of pages in front of it.
    pub pages_before: usize,
}

/// Where the pages of a worksheet begin and end, for Page Break Preview.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageBreaks {
    pub areas: Vec<PageArea>,
    /// The scale at which the worksheet is printed, 1 for 100 %.
    pub scale: f64,
    pub over_then_down: bool,
}

/// A line of Page Break Preview that can be moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageEdge {
    /// Between two pages, in front of a row or a column.
    Break { is_rows: bool, line: u32 },
    /// The side of an area: its first row or column, or its last one.
    Side { is_rows: bool, is_end: bool, area: usize },
}

impl PageEdge {
    pub fn is_rows(&self) -> bool {
        match self {
            Self::Break { is_rows, .. } | Self::Side { is_rows, .. } => *is_rows,
        }
    }
}

/// All pages of a worksheet beside each other, for Page Layout.
#[derive(Clone, Debug, PartialEq)]
pub struct PageGrid {
    /// The first rows and columns of the pages, those without anything on them too.
    pub rows: Vec<u32>,
    pub columns: Vec<u32>,
    /// How many pages down and across have cells that are printed.
    pub used: (usize, usize),
    /// The scale at which the worksheet is printed, 1 for 100 %.
    pub scale: f64,
    pub titles: PrintTitles,
}

/// Finds the pages of worksheets for the views that show them.
pub struct PagePlanner {
    pub(super) cache: Cache,
}

impl PagePlanner {
    pub fn new(render: Rc<dyn IPlatformRenderInterface>, context: Rc<TextContext>) -> Self {
        Self { cache: Cache::new(render, context, paper_colors()) }
    }

    fn part(&self, workbook: &Workbook, environment: &CalculationEnvironment, sheet: &Worksheet) -> (Part, Vec<RangeRef>, u32) {
        let scale = self.cache.scale(workbook, 1.0, DENSITY);
        self.cache.prepare(workbook, scale);
        let part = Part::new(workbook, environment, sheet, scale);
        let known = Known { cache: &self.cache, workbook, environment };
        let ranges = known.ranges(sheet, &[], false, &part.layout);
        let percent = part.percent(&sheet.page, &ranges);
        (part, ranges, percent)
    }

    /// The pages of what is printed of a worksheet.
    pub fn breaks(&self, workbook: &Workbook, environment: &CalculationEnvironment, sheet: SheetId) -> PageBreaks {
        let Some(sheet) = workbook.sheet(sheet) else {
            return PageBreaks::default();
        };
        let (part, ranges, percent) = self.part(workbook, environment, sheet);
        let (page, mut pages_before) = (&sheet.page, 0);
        let areas = ranges.into_iter().map(|range| {
            let (rows, columns) = part.split(page, range, percent);
            let bands = |lines: Vec<Range<u32>>, breaks: &[u32]| {
                let is_manual = |lines: &Range<u32>| page.fit_to.is_none() && breaks.contains(&lines.start);
                lines.into_iter().map(|lines| PageBand { is_manual: is_manual(&lines), lines }).collect::<Vec<_>>()
            };
            let area = PageArea {
                range,
                rows: bands(rows, &page.row_breaks),
                columns: bands(columns, &page.column_breaks),
                pages_before,
            };
            pages_before += area.rows.len() * area.columns.len();
            area
        });
        PageBreaks { areas: areas.collect(), scale: f64::from(percent) / 100.0, over_then_down: page.over_then_down }
    }

    /// All pages that a worksheet can have.
    pub fn grid(&self, workbook: &Workbook, environment: &CalculationEnvironment, sheet: SheetId) -> Option<PageGrid> {
        let sheet = workbook.sheet(sheet)?;
        let (part, ranges, percent) = self.part(workbook, environment, sheet);
        let (rows, columns) = part.split(&sheet.page, RangeRef::ALL, percent);
        let last = |lines: &[Range<u32>], end: Option<u32>| {
            end.map_or(1, |end| lines.partition_point(|lines| lines.start <= end)).max(1)
        };
        let used = (
            last(&rows, ranges.iter().map(|range| range.end.row).max()),
            last(&columns, ranges.iter().map(|range| range.end.column).max()),
        );
        let starts = |lines: Vec<Range<u32>>| lines.into_iter().map(|lines| lines.start).collect();
        let scale = f64::from(percent) / 100.0;
        Some(PageGrid { rows: starts(rows), columns: starts(columns), used, scale, titles: part.titles })
    }

    /// Moves a line of Page Break Preview in front of a row or column. A break that is moved by hand
    /// stays there; where the page before it becomes too large, the worksheet is printed smaller. A
    /// break that is moved out of what is printed is gone.
    pub fn move_edge(
        &self,
        workbook: &mut Workbook,
        environment: &CalculationEnvironment,
        sheet: SheetId,
        edge: PageEdge,
        to: u32,
    ) -> Result<()> {
        let breaks = self.breaks(workbook, environment, sheet);
        match edge {
            PageEdge::Side { is_rows, is_end, area } => {
                let mut ranges: Vec<RangeRef> = breaks.areas.iter().map(|area| area.range).collect();
                let Some(range) = ranges.get_mut(area) else { return Ok(()) };
                let (first, last) = if is_rows {
                    (&mut range.start.row, &mut range.end.row)
                } else {
                    (&mut range.start.column, &mut range.end.column)
                };
                if is_end {
                    *last = to.saturating_sub(1).max(*first);
                } else {
                    *first = to.min(*last);
                }
                workbook.set_sheet_name(sheet, PRINT_AREA, &ranges)
            }
            PageEdge::Break { is_rows, line } => {
                let side = |area: &PageArea| if is_rows { area.rows.clone() } else { area.columns.clone() };
                let found = breaks.areas.iter().find_map(|area| {
                    let bands = side(area);
                    let at = bands.iter().position(|band| band.lines.start == line).filter(|at| *at > 0)?;
                    Some((area.range, bands, at))
                });
                let Some((range, bands, at)) = found else { return Ok(()) };
                let (first, end) = (bands[0].lines.start, bands[bands.len() - 1].lines.end);
                let target = Some(to).filter(|to| (first + 1..end).contains(to));
                let percent = (breaks.scale * 100.0).round() as u32;
                workbook.change_page(sheet, |page| {
                    let known = if is_rows { &mut page.row_breaks } else { &mut page.column_breaks };
                    let passed = line.min(to)..=line.max(to);
                    known.retain(|known| !passed.contains(known));
                    known.extend(target);
                    known.sort_unstable();
                    // Breaks do not count where a worksheet is fitted to pages, so it is not any more.
                    if page.fit_to.take().is_some() {
                        page.scale = percent;
                    }
                })?;
                let wanted = target.unwrap_or(end);
                if wanted <= line || (target.is_none() && bands[at].is_manual) {
                    return Ok(());
                }
                let previous = bands[at - 1].lines.start;
                let known = workbook.sheet(sheet).ok_or(WorkbookError::UnknownSheet)?;
                let (part, ..) = self.part(workbook, environment, known);
                let reaches = |percent: u32| {
                    let (rows, columns) = part.split(&known.page, range, percent);
                    let pages = if is_rows { rows } else { columns };
                    pages.iter().any(|lines| lines.start <= previous && lines.end >= wanted)
                };
                let smaller = split::fitted_percent(percent, reaches);
                if smaller != percent && reaches(smaller) {
                    workbook.change_page(sheet, |page| page.scale = smaller)?;
                }
                Ok(())
            }
        }
    }

    /// Draws the headers of a page of a view.
    pub(super) fn draw_headers(
        &self,
        (workbook, environment): (&Workbook, &CalculationEnvironment),
        sheet: &Worksheet,
        page: &Headers<'_>,
        canvas: &mut dyn Canvas,
    ) {
        self.cache.prepare(workbook, self.cache.scale(workbook, 1.0, DENSITY));
        Known { cache: &self.cache, workbook, environment }.draw_headers(sheet, page, canvas);
    }
}
