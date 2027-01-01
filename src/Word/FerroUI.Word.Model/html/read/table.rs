//! Tables.

use super::look::{Align, Look, Own, Size, White};
use super::side::twips;
use super::{End, Frame, Level, Reader};
use crate::content::{Block as Content, *};
use crate::exchange::MAX_TABLE_DEPTH;
use crate::html::css::color::parse_old;
use crate::html::css::value::{length, plain_number, Units};
use crate::html::tree::{Element, NodeId};
use crate::props::*;
use std::rc::Rc;
use std::sync::Arc;

/// Tables have no more columns than this.
const MAX_COLUMNS: usize = 1000;
/// The cells that spans add to those of the text.
const MAX_EXTRA: usize = 200_000;
/// The width of the text of a page in points.
const PAGE_WIDTH: f64 = 468.0;

/// A table while its rows are read.
#[derive(Debug)]
pub(super) struct OpenTable {
    own: Own,
    look: Rc<Look>,
    /// The widths of the columns as `col` states them.
    columns: Vec<Option<Size>>,
    /// The colours of groups of rows.
    back: Option<[u8; 3]>,
    /// 0 for the head, 1 for the body, 2 for the foot.
    part: u8,
    rows: Vec<OpenRow>,
    pub caption: Vec<Arc<Content>>,
    /// The width of the borders and the room in the cells that old pages state, in points.
    border: Option<f64>,
    border_color: Option<[u8; 3]>,
    frame: Option<String>,
    rules: Option<String>,
    padding: Option<f64>,
    style: Option<crate::Str>,
    title: Option<crate::Str>,
}

#[derive(Debug)]
struct OpenRow {
    part: u8,
    own: Own,
    back: Option<[u8; 3]>,
    vertical: Option<VerticalAlign>,
    cells: Vec<OpenCell>,
}

#[derive(Debug)]
struct OpenCell {
    is_gap: bool,
    node: NodeId,
    own: Own,
    columns: usize,
    rows: usize,
    back: Option<[u8; 3]>,
    blocks: Vec<Arc<Content>>,
}

const UNITS: Units = Units {
    em: 12.0,
    root: 12.0,
    whole: 0.0,
};

impl Reader<'_> {
    pub(super) fn start_table(
        &mut self,
        element: &Element<'_>,
        own: &Own,
        mut level: Level,
    ) -> Option<Level> {
        self.end_paragraph();
        // Word puts frames into a cell for other programs.
        if self.tables.len() >= MAX_TABLE_DEPTH || level.look.frame.is_some() {
            level.in_cells = false;
            // The text of the cells stays.
            level.end = End::Inline;
            return Some(level);
        }
        let class = element.attr("class").unwrap_or("");
        let is_grid = class.split_ascii_whitespace().any(|class| {
            class == "MsoTableGrid"
                || self.sheet.styles.get(class).is_some_and(|style| {
                    style.is_table && style.name.eq_ignore_ascii_case("Table Grid")
                })
        });
        let border = element.attr("border").map(|border| {
            // The attribute alone is a border, too.
            plain_number(border).map_or(0.75, |width| width * 0.75)
        });
        let words = |name: &str| {
            element
                .attr(name)
                .map(|text| text.trim().to_ascii_lowercase())
        };
        let style = is_grid.then(|| self.need_style("Table Grid"));
        self.tables.push(OpenTable {
            own: own.clone(),
            look: level.look.clone(),
            columns: Vec::new(),
            back: own.back,
            part: 1,
            rows: Vec::new(),
            caption: Vec::new(),
            border,
            border_color: element.attr("bordercolor").and_then(parse_old),
            frame: words("frame"),
            rules: words("rules"),
            padding: element
                .attr("cellpadding")
                .and_then(|padding| length(padding, UNITS)),
            style,
            title: element
                .attr("summary")
                .or_else(|| element.attr("title"))
                .filter(|title| !title.is_empty())
                .map(Into::into),
        });
        let look = &level.look;
        level.look = Rc::new(Look {
            left: 0.0,
            right: 0.0,
            back: None,
            borders: None,
            style: None,
            tables: None,
            white: White::Normal,
            frame: None,
            first_line: None,
            ..(**look).clone()
        });
        level.list = None;
        level.end = End::Table;
        level.in_cells = true;
        Some(level)
    }

    pub(super) fn start_rows(
        &mut self,
        name: &str,
        element: &Element<'_>,
        own: &Own,
        level: Level,
    ) -> Option<Level> {
        if name == "colgroup" {
            // A group with columns in it has no span of its own.
            if element.attr("span").is_some() || own.width.is_some() {
                self.add_column(element, own);
            }
            return Some(level);
        }
        if let Some(table) = self.tables.last_mut() {
            table.part = match name {
                "thead" => 0,
                "tfoot" => 2,
                _ => 1,
            };
            table.back = own.back.or(table.own.back);
        }
        Some(level)
    }

    pub(super) fn add_column(&mut self, element: &Element<'_>, own: &Own) {
        let count = span(element.attr("span"), 1);
        if let Some(table) = self.tables.last_mut() {
            let count = count.min(MAX_COLUMNS.saturating_sub(table.columns.len()));
            table.columns.extend(std::iter::repeat_n(own.width, count));
        }
    }

    pub(super) fn start_row(&mut self, own: &Own, mut level: Level) -> Option<Level> {
        let table = self.tables.last_mut()?;
        table.rows.push(OpenRow {
            part: table.part,
            back: own.back.or(table.back),
            vertical: own.vertical,
            own: own.clone(),
            cells: Vec::new(),
        });
        level.end = End::Row;
        Some(level)
    }

    pub(super) fn start_cell(
        &mut self,
        node: NodeId,
        element: &Element<'_>,
        own: &Own,
        mut level: Level,
    ) -> Option<Level> {
        let table = self.tables.last_mut()?;
        let row = table.rows.last_mut()?;
        let back = own.back.or(row.back);
        let mut own = own.clone();
        if own.vertical == Some(VerticalAlign::Center) && element.attr("valign").is_none() {
            // What the row says comes before what all cells are.
            own.vertical = row.vertical.or(own.vertical);
        }
        row.cells.push(OpenCell {
            is_gap: own.is_gap,
            node,
            columns: span(element.attr("colspan"), 1),
            rows: span(element.attr("rowspan"), 0),
            back,
            blocks: Vec::new(),
            own,
        });
        self.frames.push(Frame::default());
        let behind = back.filter(|back| *back != [255; 3]).or(level.look.behind);
        level.look = Rc::new(Look {
            behind,
            ..(*level.look).clone()
        });
        level.block = Rc::new(self.plain_block(node));
        self.start_bookmark(element, &mut level);
        let mut block = self.plain_block(node);
        let plain = self.block(node, element, &level.look, &Own::default(), None);
        block.props = plain.props;
        block.mark = plain.mark;
        level.block = Rc::new(block);
        level.end = End::Cell;
        Some(level)
    }

    pub(super) fn end_cell(&mut self) {
        let mut frame = self.frames.pop().unwrap_or_default();
        let is_empty = frame.blocks.is_empty();
        frame.close();
        let Some(row) = self
            .tables
            .last_mut()
            .and_then(|table| table.rows.last_mut())
        else {
            return;
        };
        let Some(cell) = row.cells.last_mut() else {
            return;
        };
        if is_empty && !self.range.contains(&cell.node) {
            // The cell is not a part of the fragment.
            row.cells.pop();
            return;
        }
        cell.blocks = frame.blocks;
    }

    pub(super) fn end_row(&mut self) {
        if let Some(table) = self.tables.last_mut() {
            if table.rows.last().is_some_and(|row| row.cells.is_empty()) {
                table.rows.pop();
            }
        }
    }

    pub(super) fn end_table(&mut self, level: &Level) {
        let Some(mut table) = self.tables.pop() else {
            return;
        };
        let caption = std::mem::take(&mut table.caption);
        let is_below = table.look.caption_is_below;
        self.split_section();
        let adds_spaces = self.kind.adds_spaces;
        let begins_page = std::mem::take(&mut self.frame().begins_page);
        let space = |side: usize| {
            table.own.margin[side]
                .filter(|_| !adds_spaces)
                .unwrap_or(0.0)
        };
        let (above, below) = (space(0), space(2));
        let made = if table.rows.is_empty() {
            None
        } else {
            Some(table.finish(level.wrap.clone()))
        };
        let frame = self.frame();
        let above = above.max(frame.space).max(frame.own_space);
        if let Some(Content::Paragraph(last)) = frame.blocks.last_mut().map(Arc::make_mut) {
            if !adds_spaces && above > frame.after {
                Arc::make_mut(&mut last.props).after = Some(twips(above));
            }
        }
        (frame.space, frame.own_space, frame.after) = (below.max(0.0), 0.0, 0.0);
        frame.is_below_table = !adds_spaces;
        if !is_below {
            frame.blocks.extend(caption.iter().cloned());
        }
        if let Some(mut made) = made {
            if begins_page {
                begin_page(&mut made);
            }
            let follows = frame
                .blocks
                .last()
                .is_some_and(|block| block.table().is_some());
            if follows && !adds_spaces {
                // Word would make one table of both.
                let paragraph = Paragraph {
                    props: Arc::new(ParagraphProps {
                        before: Some(0),
                        after: Some(0),
                        line: Some(20),
                        line_rule: Some(LineRule::Exact),
                        ..ParagraphProps::default()
                    }),
                    ..Paragraph::default()
                };
                frame.blocks.push(Arc::new(Content::Paragraph(paragraph)));
            }
            frame.blocks.push(Arc::new(Content::Table(made)));
        }
        if is_below {
            frame.blocks.extend(caption);
        }
        self.last_block = crate::html::tree::NONE;
    }
}

fn begin_page(table: &mut Table) {
    let first = table.rows.first_mut().map(Arc::make_mut);
    let cell = first
        .and_then(|row| row.cells.first_mut())
        .map(Arc::make_mut);
    let block = cell
        .and_then(|cell| cell.blocks.first_mut())
        .map(Arc::make_mut);
    if let Some(Content::Paragraph(paragraph)) = block {
        Arc::make_mut(&mut paragraph.props).page_break_before = Some(true);
    }
}

/// The number of a span; 0 reaches to the end.
fn span(text: Option<&str>, least: usize) -> usize {
    text.and_then(|text| text.trim().parse::<usize>().ok())
        .map_or(1, |span| span.clamp(least, 65_534))
}

/// A cell that reaches into the rows below.
#[derive(Clone)]
struct Hanging {
    rows: usize,
    columns: usize,
    props: Arc<CellProps>,
}

impl OpenTable {
    fn finish(mut self, wrap: Option<Arc<Wrap>>) -> Table {
        self.rows.sort_by_key(|row| row.part);
        let places = self.places();
        let count = places
            .iter()
            .flatten()
            .map(|(column, span)| column + span)
            .max();
        let count = count.unwrap_or(1).max(1);
        let (whole, width) = match self.own.width {
            Some(Size::Points(points)) if points > 0.0 => {
                (points, Some(Measure::Twips(twips(points))))
            }
            Some(Size::Percent(share)) if share > 0.0 => (
                PAGE_WIDTH * share.min(100.0) / 100.0,
                Some(Measure::Percent((share * 50.0).round().min(5000.0) as i32)),
            ),
            _ => (PAGE_WIDTH, None),
        };
        let (widths, is_stated) = self.widths(&places, count, whole, width.is_some());
        let grid: Vec<i32> = widths.iter().map(|width| twips(*width)).collect();
        let same = self.same_border();
        let borders = self.borders(same.as_ref());
        let margins = self.margins();
        let heads = self.rows.iter().take_while(|row| row.part == 0).count();
        let heads = if heads == self.rows.len() { 0 } else { heads };
        let mut hanging: Vec<Option<Hanging>> = vec![None; count];
        let mut extra = 0;
        let row_count = self.rows.len();
        let part_ends: Vec<usize> = {
            let mut ends = vec![row_count; row_count];
            for index in (0..row_count.saturating_sub(1)).rev() {
                ends[index] = if self.rows[index].part == self.rows[index + 1].part {
                    ends[index + 1]
                } else {
                    index + 1
                };
            }
            ends
        };
        let empty: Arc<Content> = Arc::new(Content::Paragraph(Paragraph {
            props: Arc::new(ParagraphProps {
                before: Some(0),
                after: Some(0),
                ..ParagraphProps::default()
            }),
            ..Paragraph::default()
        }));
        let rows = std::mem::take(&mut self.rows);
        let mut made = Vec::with_capacity(rows.len());
        for (index, row) in rows.into_iter().enumerate() {
            let mut cells: Vec<Arc<Cell>> = Vec::with_capacity(row.cells.len());
            let mut column = 0;
            let mut before = 0;
            let mut go_on = |to: usize,
                             column: &mut usize,
                             cells: &mut Vec<Arc<Cell>>,
                             hanging: &mut [Option<Hanging>]| {
                while *column < to {
                    let Some(above) = hanging[*column].as_mut() else {
                        // No cell covers this place.
                        let start = *column;
                        while *column < to && hanging[*column].is_none() {
                            *column += 1;
                        }
                        if cells.is_empty() {
                            before = *column - start;
                        } else if to < count || hanging[*column..].iter().any(Option::is_some) {
                            cells.push(Arc::new(Cell {
                                props: Arc::new(CellProps {
                                    grid_span: grid_span(*column - start),
                                    ..CellProps::default()
                                }),
                                blocks: vec![empty.clone()],
                                wrap: None,
                            }));
                        }
                        continue;
                    };
                    cells.push(Arc::new(Cell {
                        props: above.props.clone(),
                        blocks: vec![empty.clone()],
                        wrap: None,
                    }));
                    let columns = above.columns;
                    above.rows -= 1;
                    if above.rows == 0 {
                        hanging[*column] = None;
                    }
                    *column += columns;
                }
            };
            let mut vertical = None;
            for (cell, (at, columns)) in row.cells.into_iter().zip(&places[index]) {
                if *columns == 0 || cell.is_gap {
                    continue;
                }
                go_on(*at, &mut column, &mut cells, &mut hanging);
                let wide: f64 = widths[*at..*at + *columns].iter().sum();
                let mut props = self.cell_props(&cell, borders.is_some(), same.as_ref(), margins);
                props.grid_span = grid_span(*columns);
                if is_stated || cell.own.width.is_some() {
                    props.width = Some(Measure::Twips(twips(wide)));
                }
                let most = part_ends[index] - index;
                let rows = match cell.rows {
                    0 => most,
                    rows => rows.min(most),
                };
                if let Some(Size::Points(height)) = cell.own.height.filter(|_| rows == 1) {
                    vertical = Some(vertical.map_or(height, |other: f64| other.max(height)));
                }
                if rows > 1 && extra < MAX_EXTRA {
                    extra += rows;
                    props.vertical_merge = Some(CellMerge::Continue);
                    hanging[*at] = Some(Hanging {
                        rows: rows - 1,
                        columns: *columns,
                        props: Arc::new(props.clone()),
                    });
                    props.vertical_merge = Some(CellMerge::Restart);
                }
                column = *at + *columns;
                cells.push(Arc::new(Cell {
                    props: Arc::new(props),
                    blocks: cell.blocks,
                    wrap: None,
                }));
            }
            go_on(count, &mut column, &mut cells, &mut hanging);
            let covered: usize = cells.iter().map(|cell| cell.props.span()).sum::<usize>() + before;
            let height = match row.own.height {
                Some(Size::Points(height)) => Some(height),
                _ => vertical,
            };
            let height = height.map(twips).filter(|height| *height > 15);
            let is_exact = row.own.is_exact_height;
            made.push(Arc::new(Row {
                props: Arc::new(RowProps {
                    grid_before: (before > 0).then_some(before as u16),
                    grid_after: (covered < count).then_some((count - covered) as u16),
                    height,
                    height_rule: height.map(|_| {
                        if is_exact {
                            LineRule::Exact
                        } else {
                            LineRule::AtLeast
                        }
                    }),
                    header: (index < heads || row.own.is_head).then_some(true),
                    cant_split: row.own.keep_lines.filter(|on| *on),
                    ..RowProps::default()
                }),
                cells,
                ..Row::default()
            }));
        }
        let mut props = self.table_props(width);
        props.borders = borders;
        props.cell_margins = margins;
        Table {
            props: Arc::new(props),
            grid,
            rows: made,
            wrap,
        }
    }

    fn table_props(&self, width: Option<Measure>) -> TableProps {
        let align = match self.own.is_auto {
            [_, true, _, true] => Some(Justification::Center),
            [_, false, _, true] => Some(Justification::End),
            _ => match self.look.tables {
                Some(Align::Center) => Some(Justification::Center),
                Some(Align::Right) => Some(Justification::End),
                _ => None,
            },
        };
        let indent = self.look.left + self.own.margin[3].unwrap_or(0.0);
        let indent = twips(indent);
        TableProps {
            style: self.style.clone(),
            look: self.style.as_ref().map(|_| TableLook::default()),
            width,
            justification: align,
            indent: (indent != 0 && align.is_none()).then_some(Measure::Twips(indent)),
            cell_spacing: self
                .own
                .spacing
                .filter(|spacing| *spacing > 0.0 && !self.look.collapses)
                .map(|spacing| Measure::Twips(twips(spacing / 2.0))),
            right_to_left: self.look.rtl.filter(|rtl| *rtl),
            layout: self.own.is_fixed.then_some(TableLayout::Fixed),
            position: self
                .own
                .position
                .filter(|position| {
                    position.x.is_some()
                        || position.y.is_some()
                        || position.x_align.is_some()
                        || position.y_align.is_some()
                })
                .map(Arc::new),
            shading: self
                .own
                .shading
                .or(self.own.back.map(|back| Shading::fill(Color::Rgb(back)))),
            description: self.title.clone(),
            ..TableProps::default()
        }
    }

    /// The first column of each cell and the number of its columns.
    fn places(&self) -> Vec<Vec<(usize, usize)>> {
        // For each column how many of the next rows are covered from above.
        let mut covered: Vec<usize> = Vec::new();
        let mut all = Vec::with_capacity(self.rows.len());
        let mut part = None;
        for row in &self.rows {
            if part != Some(row.part) {
                covered.clear();
                part = Some(row.part);
            }
            let mut places = Vec::with_capacity(row.cells.len());
            let mut column = 0;
            let mut new: Vec<(usize, usize, usize)> = Vec::new();
            for cell in &row.cells {
                while covered.get(column).is_some_and(|rows| *rows > 0) {
                    column += 1;
                }
                if column >= MAX_COLUMNS {
                    places.push((0, 0));
                    continue;
                }
                let mut columns = 1;
                while columns < cell.columns
                    && column + columns < MAX_COLUMNS
                    && covered.get(column + columns).is_none_or(|rows| *rows == 0)
                {
                    columns += 1;
                }
                places.push((column, columns));
                if cell.rows != 1 {
                    let rows = if cell.rows == 0 {
                        usize::MAX
                    } else {
                        cell.rows
                    };
                    new.push((column, columns, rows));
                }
                column += columns;
            }
            for rows in &mut covered {
                *rows = rows.saturating_sub(1);
            }
            for (column, columns, rows) in new {
                if covered.len() < column + columns {
                    covered.resize(column + columns, 0);
                }
                covered[column..column + columns].fill(rows - 1);
            }
            all.push(places);
        }
        all
    }

    /// The widths of the columns in points, and whether the page says any.
    fn widths(
        &self,
        places: &[Vec<(usize, usize)>],
        count: usize,
        whole: f64,
        whole_is_stated: bool,
    ) -> (Vec<f64>, bool) {
        let points = |size: Size| match size {
            Size::Points(points) => points,
            Size::Percent(share) => whole * share.min(100.0) / 100.0,
        };
        let mut widths: Vec<Option<f64>> = (0..count)
            .map(|column| self.columns.get(column).copied().flatten().map(points))
            .map(|width| width.filter(|width| *width > 0.0))
            .collect();
        let mut wide: Vec<(usize, usize, f64)> = Vec::new();
        for (row, places) in self.rows.iter().zip(places) {
            for (cell, (column, columns)) in row.cells.iter().zip(places) {
                let Some(width) = cell.own.width.map(points).filter(|width| *width > 0.0) else {
                    continue;
                };
                match columns {
                    0 => {}
                    1 => {
                        let known = &mut widths[*column];
                        *known = Some(known.map_or(width, |known| known.max(width)));
                    }
                    _ => wide.push((*column, *columns, width)),
                }
            }
        }
        let is_stated = widths.iter().any(Option::is_some) || !wide.is_empty();
        // Wide cells say how much their columns without a width have.
        wide.sort_by_key(|(_, columns, _)| *columns);
        for (column, columns, width) in wide.into_iter().take(10_000) {
            let part = &mut widths[column..column + columns];
            let known: f64 = part.iter().flatten().sum();
            let open = part.iter().filter(|width| width.is_none()).count();
            if open > 0 && width > known {
                for slot in part.iter_mut().filter(|slot| slot.is_none()) {
                    *slot = Some((width - known) / open as f64);
                }
            }
        }
        let known: f64 = widths.iter().flatten().sum();
        let open = widths.iter().filter(|width| width.is_none()).count();
        let rest = if open > 0 {
            let even = whole / count as f64;
            let rest = (whole - known) / open as f64;
            if rest >= 5.0 {
                rest
            } else {
                even.max(5.0)
            }
        } else {
            0.0
        };
        let mut widths: Vec<f64> = widths
            .into_iter()
            .map(|width| width.unwrap_or(rest))
            .collect();
        // A table without a width of its own is as wide as its columns.
        let sum: f64 = widths.iter().sum();
        if whole_is_stated && sum > 0.0 && (open == 0 || sum > whole) && (sum - whole).abs() > 1.0 {
            for width in &mut widths {
                *width *= whole / sum;
            }
        }
        (widths, is_stated)
    }

    /// The room in the cells where all have the same.
    fn margins(&self) -> Option<CellMargins> {
        let mut all = self.rows.iter().flat_map(|row| &row.cells);
        let of = |cell: &OpenCell| cell.own.padding;
        let first = of(all.next()?);
        let same = all.all(|cell| of(cell) == first);
        let exact = self.own.exact_padding;
        let side = |side: usize| {
            let own = first[side].filter(|_| same);
            own.or(exact[side]).or(self.padding).map(twips)
        };
        let margins = CellMargins {
            top: side(0),
            right: side(1),
            bottom: side(2),
            left: side(3),
        };
        (margins != CellMargins::default()).then_some(margins)
    }

    /// The borders of the table and the ones between its cells.
    fn borders(&self, same: Option<&Border>) -> Option<Arc<TableBorders>> {
        let mut borders = TableBorders::default();
        let own: [Option<Border>; 4] = std::array::from_fn(|side| self.own.border(side));
        let [top, right, bottom, left] = own.map(|border| border.filter(Border::is_visible));
        if let Some(width) = self.border.filter(|width| *width > 0.0) {
            let color = self.border_color.map_or(Color::Auto, Color::Rgb);
            let line = |points: f64| {
                Some(Border::single(
                    (points * 8.0).round().clamp(2.0, 96.0) as u16,
                    color,
                ))
            };
            let frame = self.frame.as_deref().unwrap_or("box");
            let rules = self.rules.as_deref().unwrap_or("all");
            let has = |names: &[&str]| names.contains(&frame);
            let outer = |on: bool| line(width).filter(|_| on);
            borders.top = outer(has(&["box", "border", "above", "hsides"]));
            borders.bottom = outer(has(&["box", "border", "below", "hsides"]));
            borders.left = outer(has(&["box", "border", "lhs", "vsides"]));
            borders.right = outer(has(&["box", "border", "rhs", "vsides"]));
            borders.inside_h = line(0.75).filter(|_| matches!(rules, "all" | "rows"));
            borders.inside_v = line(0.75).filter(|_| matches!(rules, "all" | "cols"));
        }
        if let Some(same) = same {
            borders = TableBorders::all(same.clone());
        }
        for (side, border) in [
            (&mut borders.top, top),
            (&mut borders.right, right),
            (&mut borders.bottom, bottom),
            (&mut borders.left, left),
        ] {
            if border.is_some() {
                *side = border.map(|border| Border { space: 0, ..border });
            }
        }
        (borders != TableBorders::default()).then(|| Arc::new(borders))
    }

    /// The border that all cells have on all sides.
    fn same_border(&self) -> Option<Border> {
        let mut cells = self.rows.iter().flat_map(|row| &row.cells);
        let first = cells.next()?;
        let same = first.own.border(0).filter(Border::is_visible)?;
        let has_it = |cell: &OpenCell| {
            (0..4).all(|side| {
                cell.own.border(side).is_some_and(|border| {
                    (border.kind, border.size, border.color) == (same.kind, same.size, same.color)
                })
            })
        };
        (self.look.collapses && has_it(first) && cells.all(has_it))
            .then_some(Border { space: 0, ..same })
    }

    fn cell_props(
        &self,
        cell: &OpenCell,
        table_has_borders: bool,
        same: Option<&Border>,
        margins: Option<CellMargins>,
    ) -> CellProps {
        let own = &cell.own;
        let sides: [Option<Border>; 4] = std::array::from_fn(|side| {
            own.border(side)
                .filter(|border| border.is_visible() || table_has_borders || self.style.is_some())
                .map(|border| Border { space: 0, ..border })
        });
        let [top, right, bottom, left] = sides;
        let mut borders = TableBorders {
            top,
            left,
            bottom,
            right,
            ..TableBorders::default()
        };
        if same.is_some() {
            // The table says it.
            borders = TableBorders::default();
        }
        let side = |side: usize| own.padding[side].map(twips);
        let own_margins = CellMargins {
            top: side(0),
            right: side(1),
            bottom: side(2),
            left: side(3),
        };
        let states_more = own_margins != CellMargins::default() && Some(own_margins) != margins;
        let is_table_back = cell.back == self.own.back;
        CellProps {
            borders: (borders != TableBorders::default()).then(|| Arc::new(borders)),
            shading: own.shading.or(cell
                .back
                .filter(|_| !is_table_back)
                .map(|back| Shading::fill(Color::Rgb(back)))),
            margins: states_more.then_some(own_margins),
            vertical_align: own.vertical.filter(|align| *align != VerticalAlign::Top),
            no_wrap: own.no_wrap.then_some(true),
            text_direction: own.direction,
            ..CellProps::default()
        }
    }
}

fn grid_span(columns: usize) -> Option<u16> {
    (columns > 1).then_some(columns as u16)
}
