//! How pivot tables look: the built-in styles, and what a style makes of a cell.

use super::{PivotLineKind, PivotPart, PivotTable};
use crate::address::{CellRef, RangeRef};
use crate::edit::style_of_cell;
use crate::filter::{Table, TableStyle, TableStyleElement as Part};
use crate::style::{Border, BorderStyle, Color, Fill, StyleChange};
use crate::workbook::Workbook;
use crate::worksheet::Worksheet;

/// The parts that only pivot tables have, as places in
/// [`PIVOT_STYLE_ELEMENTS`](crate::filter::PIVOT_STYLE_ELEMENTS). Each of the first has three levels.
const SUBTOTAL_COLUMN: u8 = 0;
const SUBTOTAL_ROW: u8 = 3;
const BLANK_ROW: u8 = 6;
const COLUMN_HEADING: u8 = 7;
const ROW_HEADING: u8 = 10;
const PAGE_NAMES: u8 = 13;
const PAGE_ITEMS: u8 = 14;

enum Owner<'a> {
    Table(&'a Table),
    Pivot(&'a PivotTable),
}

/// How the tables and pivot tables of a part of a worksheet format its cells.
pub struct TableLooks<'a>(Vec<(RangeRef, Owner<'a>, Option<TableStyle>)>);

impl Workbook {
    /// The style of a pivot table: one of the workbook, or a built-in one.
    pub fn pivot_style(&self, name: &str) -> Option<TableStyle> {
        self.table_styles.iter().find(|style| &*style.name == name).cloned().or_else(|| built_in_pivot_style(name))
    }

    /// The looks of the tables that reach into a range.
    pub fn table_looks<'a>(&self, sheet: &'a Worksheet, range: RangeRef) -> TableLooks<'a> {
        let mut looks = Vec::new();
        for table in sheet.tables.iter().filter(|table| table.range.intersects(&range)) {
            let style = table.style.name.as_ref().and_then(|name| self.table_style(name));
            looks.push((table.range, Owner::Table(table), style));
        }
        for table in sheet.pivots.iter().filter(|table| table.whole_range().intersects(&range)) {
            let style = table.style.name.as_ref().and_then(|name| self.pivot_style(name));
            looks.push((table.whole_range(), Owner::Pivot(table), style));
        }
        TableLooks(looks)
    }
}

impl TableLooks<'_> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How the style formats a cell, beneath the format of the cell itself.
    pub fn at(&self, cell: CellRef) -> StyleChange {
        match self.0.iter().find(|(range, ..)| range.contains(cell)) {
            Some((_, Owner::Table(table), Some(style))) => style_of_cell(style, table, cell),
            Some((_, Owner::Pivot(table), Some(style))) => table.style_of_cell(style, cell),
            _ => StyleChange::default(),
        }
    }

    /// The pivot table of a cell.
    pub fn pivot_at(&self, cell: CellRef) -> Option<&PivotTable> {
        self.0.iter().find_map(|(range, owner, _)| match owner {
            Owner::Pivot(table) if range.contains(cell) => Some(*table),
            _ => None,
        })
    }
}

/// The sides of a part of a table that a cell is at: left, right, top and bottom.
fn at_edges(change: &StyleChange, [left, right, top, bottom]: [bool; 4]) -> StyleChange {
    StyleChange {
        left: if left { change.left } else { change.inner_vertical },
        right: if right { change.right } else { change.inner_vertical },
        top: if top { change.top } else { change.inner_horizontal },
        bottom: if bottom { change.bottom } else { change.inner_horizontal },
        inner_horizontal: None,
        inner_vertical: None,
        ..change.clone()
    }
}

impl PivotTable {
    /// What a style makes of a cell of the table.
    pub fn style_of_cell(&self, style: &TableStyle, cell: CellRef) -> StyleChange {
        let Some(part) = self.part_at(cell) else { return StyleChange::default() };
        let (start, end) = (self.range.start, self.range.end);
        // The filters above the table are not a part of it.
        let edges = [cell.column == start.column, cell.column == end.column, cell.row == start.row, cell.row == end.row];
        let [is_left, is_right, is_top, is_bottom] = edges;
        let is_page = matches!(part, PivotPart::PageName(_) | PivotPart::PageItem(_));
        let (row, column) = (cell.row.wrapping_sub(start.row), cell.column.wrapping_sub(start.column));
        let (body_row, body_column) = (row.checked_sub(self.header_rows), column.checked_sub(self.label_columns));
        let is_header = body_row.is_none();
        let row_line = body_row.and_then(|row| self.row_lines.get(row as usize));
        let column_line = body_column.and_then(|column| self.column_lines.get(column as usize));
        let size =
            |element: Part| style.elements.iter().find(|(known, ..)| *known == element).map_or(1, |(_, size, _)| (*size).max(1));
        let stripe = |at: u32, first: Part, second: Part| {
            let (a, b) = (size(first), size(second));
            let place = at % (a + b);
            if place < a {
                (true, place, a)
            } else {
                (false, place - a, b)
            }
        };
        let level = |part: u8, first: u8| part.checked_sub(first).filter(|level| *level < 3).map(usize::from);
        let depth = |line: &super::PivotLine| line.path.len().saturating_sub(1);
        let mut result = StyleChange::default();
        for (element, _, change) in &style.elements {
            let new = match element {
                Part::Pivot(own @ (PAGE_NAMES | PAGE_ITEMS)) => {
                    if !is_page || matches!(part, PivotPart::PageName(_)) != (*own == PAGE_NAMES) {
                        continue;
                    }
                    at_edges(change, [true; 4])
                }
                _ if is_page => continue,
                Part::WholeTable => at_edges(change, edges),
                Part::FirstColumnStripe | Part::SecondColumnStripe if self.style.column_stripes && !is_header => {
                    let Some(column) = body_column else { continue };
                    let (is_first, place, size) = stripe(column, Part::FirstColumnStripe, Part::SecondColumnStripe);
                    if is_first != (*element == Part::FirstColumnStripe) {
                        continue;
                    }
                    at_edges(change, [place == 0, place == size - 1 || is_right, body_row == Some(0), is_bottom])
                }
                Part::FirstRowStripe | Part::SecondRowStripe if self.style.row_stripes => {
                    let Some(row) = body_row else { continue };
                    let (is_first, place, size) = stripe(row, Part::FirstRowStripe, Part::SecondRowStripe);
                    if is_first != (*element == Part::FirstRowStripe) {
                        continue;
                    }
                    at_edges(change, [is_left, is_right, place == 0, place == size - 1 || is_bottom])
                }
                Part::FirstColumn if self.style.row_headers && body_column.is_none() => {
                    at_edges(change, [is_left, column + 1 == self.label_columns, is_top, is_bottom])
                }
                Part::LastColumn if column_line.is_some_and(|line| line.kind == PivotLineKind::GrandTotal) => {
                    let is_first = column_line.is_some_and(|line| line.value == 0);
                    at_edges(change, [is_first, is_right, is_top, is_bottom])
                }
                Part::HeaderRow if is_header && self.style.column_headers => {
                    at_edges(change, [is_left, is_right, is_top, row + 1 == self.header_rows])
                }
                Part::TotalRow if row_line.is_some_and(|line| line.kind == PivotLineKind::GrandTotal) => {
                    let is_first = row_line.is_some_and(|line| line.value == 0);
                    at_edges(change, [is_left, is_right, is_first, is_bottom])
                }
                Part::FirstHeaderCell if row == 0 && column == 0 && self.style.column_headers => at_edges(change, [true; 4]),
                Part::Pivot(BLANK_ROW) if row_line.is_some_and(|line| line.kind == PivotLineKind::Blank) => {
                    at_edges(change, [is_left, is_right, true, true])
                }
                Part::Pivot(own) => {
                    let is_total = |line: &super::PivotLine| matches!(line.kind, PivotLineKind::Subtotal(_));
                    if let Some(wanted) = level(*own, SUBTOTAL_COLUMN) {
                        if !column_line.is_some_and(|line| is_total(line) && depth(line) == wanted) {
                            continue;
                        }
                        at_edges(change, [true, true, is_top, is_bottom])
                    } else if let Some(wanted) = level(*own, SUBTOTAL_ROW) {
                        if !row_line.is_some_and(|line| is_total(line) && depth(line) == wanted) {
                            continue;
                        }
                        // The labels further out belong to their own items.
                        if body_column.is_none() && column < self.label_place(wanted as u32).0 {
                            continue;
                        }
                        at_edges(change, [is_left, is_right, true, true])
                    } else if let Some(wanted) = level(*own, COLUMN_HEADING).filter(|_| self.style.column_headers) {
                        let PivotPart::ColumnLabel { depth, .. } = part else { continue };
                        if depth as usize != wanted || !self.has_inner_field(false, depth) {
                            continue;
                        }
                        at_edges(change, [is_left, is_right, true, true])
                    } else if let Some(wanted) = level(*own, ROW_HEADING).filter(|_| self.style.row_headers) {
                        let Some(line) = row_line.filter(|line| line.kind == PivotLineKind::Item) else { continue };
                        if !self.has_inner_field(true, wanted as u32) {
                            continue;
                        }
                        // The whole line of an item that has others below it, or only its label.
                        let is_own_line = depth(line) == wanted;
                        let is_label = body_column.is_none() && self.label_place(wanted as u32).0 == column;
                        let shares_column = self.label_place(wanted as u32).0 == self.label_place(depth(line) as u32).0;
                        if !is_own_line && (!is_label || shares_column) {
                            continue;
                        }
                        at_edges(change, [is_left, is_right, true, true])
                    } else {
                        continue;
                    }
                }
                _ => continue,
            };
            // A later part covers an earlier one.
            result = new.or(&result);
        }
        result
    }
}

/// One of the styles that Excel has for pivot tables: `PivotStyleLight1` to 28, `Medium1` to 28 and
/// `Dark1` to 28.
pub fn built_in_pivot_style(name: &str) -> Option<TableStyle> {
    let rest = name.strip_prefix("PivotStyle")?;
    let digits = rest.find(|c: char| c.is_ascii_digit())?;
    let (family, number) = (&rest[..digits], rest[digits..].parse::<u32>().ok()?);
    if !matches!(family, "Light" | "Medium" | "Dark") || !(1..=28).contains(&number) {
        return None;
    }
    // In each family the first of seven styles is black and white, and the others have the accents.
    let (group, accent) = ((number - 1) / 7, (number - 1) % 7);
    let is_plain = accent == 0;
    let color = |tint: f64| Color::theme(if is_plain { 1 } else { accent as u8 + 3 }, tint);
    // The plain styles are gray where the others have a lighter accent.
    let light = |tint: f64, gray: f64| if is_plain { Color::theme(0, gray) } else { color(tint) };
    let paler = light(0.799_981_688_894_314_4, -0.149_998_474_074_526_2);
    let pale = light(0.599_993_896_298_104_8, -0.249_977_111_117_893);
    let middle = light(0.399_975_585_192_419, -0.349_986_266_670_735_8);
    let dark = if is_plain { Color::theme(1, 0.349_986_266_670_735_8) } else { color(-0.249_977_111_117_893) };
    let darkest = if is_plain { Color::theme(1, 0.149_998_474_074_526_2) } else { color(-0.499_984_740_745_262) };
    let (white, black, own) = (Color::theme(0, 0.0), Color::theme(1, 0.0), color(0.0));

    let line = |style: BorderStyle, color: Color| Some(Border::new(style, color));
    let thin = |color: Color| line(BorderStyle::Thin, color);
    let none = StyleChange::default;
    let bold = || StyleChange { bold: Some(true), ..Default::default() };
    let text = |color: Color| StyleChange { font_color: Some(color), ..Default::default() };
    let filled = |color: Color| StyleChange { fill: Some(Fill::solid(color)), ..Default::default() };
    let above = |top: Option<Border>, change: StyleChange| StyleChange { top, ..change };
    let below = |bottom: Option<Border>, change: StyleChange| StyleChange { bottom, ..change };
    let framed = |border: Option<Border>, change: StyleChange| StyleChange {
        left: border,
        right: border,
        top: border,
        bottom: border,
        ..change
    };
    let ruled = |border: Option<Border>, change: StyleChange| StyleChange { inner_horizontal: border, ..change };
    let headed = |fill: Color| bold().or(&filled(fill)).or(&text(white));
    let heading = |level: u8| Part::Pivot(ROW_HEADING + level);
    let total = |level: u8| Part::Pivot(SUBTOTAL_ROW + level);

    let mut parts: Vec<(Part, StyleChange)> = match (family, group) {
        ("Light", 0) => vec![
            (Part::WholeTable, framed(None, below(thin(own), above(thin(own), none())))),
            (Part::HeaderRow, below(thin(own), bold())),
            (Part::TotalRow, above(thin(own), bold())),
            (Part::FirstRowStripe, filled(paler)),
            (Part::FirstColumnStripe, filled(paler)),
            (heading(0), bold().or(&text(if is_plain { black } else { dark }))),
            (heading(1), text(if is_plain { black } else { dark })),
        ],
        ("Light", 1) => vec![
            (Part::WholeTable, framed(thin(own), none())),
            (Part::HeaderRow, headed(own)),
            (Part::TotalRow, above(line(BorderStyle::Double, own), bold())),
            (Part::FirstRowStripe, above(thin(pale), below(thin(pale), none()))),
            (Part::FirstColumnStripe, StyleChange { left: thin(pale), right: thin(pale), ..none() }),
            (heading(0), above(thin(own), below(thin(own), bold()))),
            (heading(1), bold()),
        ],
        ("Light", 2) => vec![
            (Part::HeaderRow, below(thin(middle), bold().or(&filled(paler)))),
            (Part::TotalRow, above(thin(middle), bold().or(&filled(paler)))),
            (Part::FirstRowStripe, filled(paler)),
            (Part::FirstColumnStripe, filled(paler)),
            (heading(0), bold()),
        ],
        ("Light", _) => vec![
            (Part::WholeTable, StyleChange { inner_vertical: thin(pale), ..framed(thin(middle), ruled(thin(pale), none())) }),
            (Part::HeaderRow, below(line(BorderStyle::Medium, own), bold())),
            (Part::TotalRow, above(line(BorderStyle::Double, own), bold())),
            (Part::FirstRowStripe, filled(paler)),
            (Part::FirstColumnStripe, filled(paler)),
            (heading(0), bold().or(&filled(paler))),
        ],
        ("Medium", 0) => vec![
            (Part::WholeTable, framed(thin(middle), ruled(thin(paler), none()))),
            (Part::HeaderRow, headed(own)),
            (Part::TotalRow, above(line(BorderStyle::Double, own), bold())),
            (Part::FirstRowStripe, filled(paler)),
            (Part::FirstColumnStripe, filled(paler)),
            (heading(0), above(thin(middle), below(thin(middle), bold().or(&filled(paler))))),
            (heading(1), bold()),
        ],
        ("Medium", 1) => vec![
            (Part::WholeTable, filled(paler)),
            (Part::HeaderRow, headed(own)),
            (Part::TotalRow, headed(own)),
            (Part::LastColumn, bold()),
            (Part::FirstRowStripe, filled(pale)),
            (Part::FirstColumnStripe, filled(pale)),
            (heading(0), bold().or(&filled(pale))),
            (heading(1), bold()),
        ],
        ("Medium", 2) => {
            let (medium, gray) = (line(BorderStyle::Medium, black), Color::theme(0, -0.149_998_474_074_526_2));
            vec![
                (Part::WholeTable, above(medium, below(medium, none()))),
                (Part::HeaderRow, above(medium, below(medium, headed(own)))),
                (Part::TotalRow, above(line(BorderStyle::Double, black), bold())),
                (Part::FirstRowStripe, filled(gray)),
                (Part::FirstColumnStripe, filled(gray)),
                (heading(0), below(thin(black), bold().or(&filled(gray)))),
                (heading(1), bold()),
            ]
        }
        ("Medium", _) => vec![
            (
                Part::WholeTable,
                StyleChange { inner_vertical: thin(middle), ..framed(thin(middle), ruled(thin(middle), filled(paler))) },
            ),
            (Part::HeaderRow, bold().or(&filled(pale))),
            (Part::TotalRow, above(line(BorderStyle::Medium, own), bold())),
            (Part::FirstRowStripe, filled(pale)),
            (Part::FirstColumnStripe, filled(pale)),
            (heading(0), bold().or(&filled(pale))),
            (heading(1), bold()),
        ],
        (_, 0) => vec![
            (Part::WholeTable, filled(dark).or(&text(white))),
            (Part::HeaderRow, below(line(BorderStyle::Medium, white), headed(black))),
            (Part::TotalRow, above(line(BorderStyle::Medium, white), headed(darkest))),
            (Part::FirstRowStripe, filled(darkest)),
            (Part::FirstColumnStripe, filled(darkest)),
            (heading(0), headed(darkest)),
            (heading(1), headed(dark)),
        ],
        (_, 1) => vec![
            (Part::WholeTable, filled(Color::theme(1, 0.249_977_111_117_893)).or(&text(white))),
            (Part::HeaderRow, headed(own)),
            (Part::TotalRow, above(line(BorderStyle::Double, white), headed(own))),
            (Part::FirstRowStripe, filled(Color::theme(1, 0.449_995_422_223_578_6))),
            (Part::FirstColumnStripe, filled(Color::theme(1, 0.449_995_422_223_578_6))),
            (heading(0), below(thin(middle), bold().or(&text(if is_plain { white } else { pale })))),
            (heading(1), bold()),
        ],
        (_, 2) => vec![
            (Part::WholeTable, filled(own).or(&text(white))),
            (Part::HeaderRow, headed(darkest)),
            (Part::TotalRow, above(thin(white), headed(darkest))),
            (Part::FirstRowStripe, filled(dark)),
            (Part::FirstColumnStripe, filled(dark)),
            (heading(0), below(thin(white), headed(dark))),
            (heading(1), headed(own)),
        ],
        _ => vec![
            (Part::WholeTable, ruled(thin(dark), filled(pale).or(&text(black)))),
            (Part::HeaderRow, headed(darkest)),
            (Part::TotalRow, headed(darkest)),
            (Part::FirstRowStripe, filled(middle)),
            (Part::FirstColumnStripe, filled(middle)),
            (heading(0), headed(dark)),
            (heading(1), bold()),
        ],
    };
    parts.extend([
        (total(0), bold()),
        (total(1), bold()),
        (Part::Pivot(SUBTOTAL_COLUMN), bold()),
        (Part::Pivot(COLUMN_HEADING), bold()),
    ]);
    parts.sort_by_key(|(part, _)| match part {
        // The grand totals lie over all that only pivot tables have.
        Part::LastColumn | Part::TotalRow => (1, *part),
        _ => (0, *part),
    });
    let elements = parts.into_iter().map(|(part, change)| (part, 1, change)).collect();
    Some(TableStyle { name: name.into(), for_tables: false, for_pivot_tables: true, elements })
}
