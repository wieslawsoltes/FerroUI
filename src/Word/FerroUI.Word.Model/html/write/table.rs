//! Tables.

use super::css::{self, Css};
use super::Writer;
use crate::content::*;
use crate::exchange::{cell_look, column_edges, MAX_TABLE_DEPTH};
use crate::props::*;
use crate::resolve::CellPlace;
use std::fmt::Write;

/// Where a cell is, and how many columns and rows it has in the page.
#[derive(Clone, Copy, Debug)]
struct Placed {
    column: usize,
    columns: usize,
    rows: usize,
    /// The cell is a part of the one above it or beside it.
    is_covered: bool,
}

impl Writer<'_, '_> {
    pub(super) fn table(&mut self, table: &Table) {
        if self.table_depth >= MAX_TABLE_DEPTH {
            return;
        }
        self.table_depth += 1;
        let props = self.resolver.table(&table.props);
        let edges = column_edges(table, self.text_width);
        let columns = edges.len().saturating_sub(1).max(1);
        let places = places(table, columns);
        let is_right = self.start_table(&props, &edges);
        let heads = table
            .rows
            .iter()
            .take_while(|row| row.props.header == Some(true))
            .count();
        let heads = if heads == table.rows.len() { 0 } else { heads };
        for (index, row) in table.rows.iter().enumerate() {
            if heads > 0 && index == 0 {
                self.out.push_str("<thead>\n");
            } else if heads > 0 && index == heads {
                self.out.push_str("</thead>\n<tbody>\n");
            }
            let mut props = props.clone();
            if let Some(exceptions) = &row.props.exceptions {
                props.apply_over(exceptions);
            }
            self.row(table, index, row, &props, &edges, &places[index]);
        }
        if heads > 0 {
            self.out.push_str("</tbody>\n");
        }
        self.out.push_str("</table>\n");
        if is_right {
            self.out.push_str("</div>\n");
        }
        self.table_depth -= 1;
    }

    /// Writes the start of a table. Says whether an element around it moves it to the right.
    fn start_table(&mut self, props: &TableProps, edges: &[i32]) -> bool {
        let plain = self.options.plain;
        let whole = edges.last().copied().unwrap_or(0) - edges.first().copied().unwrap_or(0);
        let mut css = Css::default();
        // LibreOffice only knows the width of the attribute.
        let mut width = pixels(whole).to_string();
        let spacing = match props.cell_spacing {
            Some(Measure::Twips(space)) if space > 0 => space * 2,
            _ => 0,
        };
        if spacing > 0 {
            css.add("border-collapse", "separate");
            css.points("border-spacing", spacing);
            if !plain {
                css.points("mso-cellspacing", spacing);
            }
        } else {
            css.add("border-collapse", "collapse");
        }
        match props.width {
            Some(Measure::Percent(share)) if share > 0 => {
                width = format!("{}%", f64::from(share) / 50.0);
                css.add("width", &width);
            }
            _ => css.points("width", whole),
        }
        if props.layout == Some(TableLayout::Fixed) {
            css.add("table-layout", "fixed");
        }
        let margins = props.cell_margins.unwrap_or_default();
        let mut indent = match props.indent {
            Some(Measure::Twips(indent)) => indent,
            _ => 0,
        };
        // Documents of older versions measure to the text of the first cell.
        if self.document.settings.compatibility_mode() < 15 && self.table_depth == 1 {
            indent -= margins.left.unwrap_or(0);
        }
        let mut align = "";
        let mut is_right = false;
        if let Some(place) = &props.position {
            let is_far = place.x_align == Some(AnchorAlign::Right)
                || place.x.is_some_and(|x| x > self.text_width / 2);
            align = if is_far { "right" } else { "left" };
            if !plain {
                position_css(&mut css, place);
            }
            css.points("margin-right", place.right_space.max(0));
        } else {
            match props.justification {
                Some(Justification::Center) => {
                    align = "center";
                    css.add("margin-left", "auto");
                    css.add("margin-right", "auto");
                }
                Some(Justification::End) => {
                    is_right = true;
                    css.add("margin-left", "auto");
                    css.add("margin-right", "0pt");
                }
                _ if indent != 0 => css.points("margin-left", indent),
                _ => {}
            }
        }
        if spacing > 0 {
            if let Some(borders) = props.borders.as_deref() {
                let sides = [&borders.top, &borders.right, &borders.bottom, &borders.left];
                let sides = sides.map(|side| side.as_ref().filter(|side| side.is_visible()));
                css::borders(&self.resolver, &mut css, sides, plain);
            }
        }
        if is_right {
            self.out.push_str("<div align=\"right\">\n");
        }
        self.out.push_str("<table");
        if !plain && self.is_table_grid(props) {
            self.out.push_str(" class=\"MsoTableGrid\"");
        }
        if !align.is_empty() {
            let _ = write!(self.out, " align=\"{align}\"");
        }
        if props.right_to_left == Some(true) {
            self.out.push_str(" dir=\"rtl\"");
        }
        if let Some(text) = props.description.as_deref().filter(|text| !text.is_empty()) {
            self.out.push_str(" summary=\"");
            super::escape(text, &mut self.out);
            self.out.push('"');
        }
        let _ = writeln!(
            self.out,
            " width=\"{width}\" cellspacing=\"{}\" cellpadding=\"0\" border=\"0\" style=\"{}\">",
            pixels(spacing),
            css.0
        );
        self.out.push_str("<colgroup>");
        for pair in edges.windows(2) {
            let _ = write!(
                self.out,
                "<col width=\"{}\" style=\"width:",
                pixels(pair[1] - pair[0])
            );
            css::points(&mut self.out, f64::from(pair[1] - pair[0]) / 20.0);
            self.out.push_str("\">");
        }
        self.out.push_str("</colgroup>\n");
        is_right
    }

    fn is_table_grid(&self, props: &TableProps) -> bool {
        props
            .style
            .as_ref()
            .and_then(|style| self.resolver.styles().get(style))
            .is_some_and(|style| style.name.eq_ignore_ascii_case("Table Grid"))
    }

    fn row(
        &mut self,
        table: &Table,
        index: usize,
        row: &Row,
        props: &TableProps,
        edges: &[i32],
        places: &[Placed],
    ) {
        let plain = self.options.plain;
        let columns = edges.len().saturating_sub(1).max(1);
        let mut css = Css::default();
        if let Some(height) = row.props.height.filter(|height| *height > 0) {
            css.points("height", height);
            if row.props.height_rule == Some(LineRule::Exact) && !plain {
                css.add("mso-height-rule", "exactly");
            }
        }
        if row.props.cant_split == Some(true) {
            css.add("page-break-inside", "avoid");
        }
        self.out.push_str("<tr");
        if !css.is_empty() {
            let _ = write!(self.out, " style=\"{}\"", css.0);
        }
        self.out.push_str(">\n");
        let first = places.first().map_or(0, |place| place.column);
        self.gap(first);
        for (cell, place) in row.cells.iter().zip(places) {
            let at = CellPlace {
                row: index,
                rows: table.rows.len(),
                column: place.column,
                last_column: (place.column + place.columns).clamp(1, columns) - 1,
                columns,
            };
            let format = self.resolver.cell(props, at);
            if place.is_covered {
                continue;
            }
            let look = cell_look(props, &format, &cell.props, at);
            let width = |column: usize| edges[column.min(columns)];
            let width = width(place.column + place.columns) - width(place.column);
            let css = self.cell_css(&look, props.cell_margins.unwrap_or_default(), width);
            self.out.push_str("<td");
            if props.right_to_left == Some(true) {
                // Only the order of the cells is turned around.
                self.out.push_str(" dir=\"ltr\"");
            }
            if place.columns > 1 {
                let _ = write!(self.out, " colspan=\"{}\"", place.columns);
            }
            if place.rows > 1 {
                let _ = write!(self.out, " rowspan=\"{}\"", place.rows);
            }
            let _ = write!(
                self.out,
                " width=\"{}\" style=\"{}\">",
                pixels(width),
                css.0
            );
            let lists = std::mem::take(&mut self.lists);
            self.blocks(&cell.blocks, Some(&format), false);
            self.lists = lists;
            if self.out.ends_with('\n') {
                self.out.pop();
            }
            self.out.push_str("</td>\n");
        }
        let end = places
            .last()
            .map_or(0, |place| place.column + place.columns);
        if end < columns && row.props.grid_after.is_some_and(|after| after > 0) {
            self.gap(columns - end);
        }
        self.out.push_str("</tr>\n");
    }

    /// A place without a cell.
    fn gap(&mut self, columns: usize) {
        if columns == 0 {
            return;
        }
        self.out.push_str("<td");
        if columns > 1 {
            let _ = write!(self.out, " colspan=\"{columns}\"");
        }
        self.out.push_str(if self.options.plain {
            " style=\"border:none;padding:0\"></td>\n"
        } else {
            " style=\"mso-cell-special:placeholder;border:none;padding:0\"></td>\n"
        });
    }

    fn cell_css(&self, look: &CellProps, usual: CellMargins, width: i32) -> Css {
        let plain = self.options.plain;
        let mut css = Css::default();
        css.points("width", width);
        if let Some(borders) = look.borders.as_deref() {
            let sides = [&borders.top, &borders.right, &borders.bottom, &borders.left];
            css::borders(&self.resolver, &mut css, sides.map(Option::as_ref), plain);
        }
        let mut margins = usual;
        if let Some(own) = &look.margins {
            margins.apply(own);
        }
        css.name("padding");
        let sides = [margins.top, margins.right, margins.bottom, margins.left];
        for (index, side) in sides.into_iter().enumerate() {
            if index > 0 {
                css.0.push(' ');
            }
            css::points(&mut css.0, f64::from(side.unwrap_or(0).max(0)) / 20.0);
        }
        css.add(
            "vertical-align",
            match look.vertical_align {
                Some(VerticalAlign::Center | VerticalAlign::Both) => "middle",
                Some(VerticalAlign::Bottom) => "bottom",
                _ => "top",
            },
        );
        if let Some(shading) = &look.shading {
            css::shade(&self.resolver, &mut css, shading, plain);
        }
        if look.no_wrap == Some(true) {
            css.add("white-space", "nowrap");
        }
        css.direction(look.text_direction, plain);
        css
    }
}

fn pixels(twips: i32) -> i32 {
    (f64::from(twips) / 15.0).round() as i32
}

/// The place of a table with text around it, as Word states it.
fn position_css(css: &mut Css, place: &TablePosition) {
    for (name, space) in [
        ("mso-table-lspace", place.left_space),
        ("mso-table-rspace", place.right_space),
        ("mso-table-tspace", place.top_space),
        ("mso-table-bspace", place.bottom_space),
    ] {
        if space != 0 {
            css.points(name, space);
        }
    }
    if let Some(anchor) = place.vertical_anchor {
        let name = match anchor {
            VerticalAnchor::Text => "paragraph",
            other => other.name(),
        };
        css.add("mso-table-anchor-vertical", name);
    }
    if let Some(anchor) = place.horizontal_anchor {
        let name = match anchor {
            HorizontalAnchor::Text => "column",
            other => other.name(),
        };
        css.add("mso-table-anchor-horizontal", name);
    }
    for (name, place, align) in [
        ("mso-table-left", place.x, place.x_align),
        ("mso-table-top", place.y, place.y_align),
    ] {
        match (place, align) {
            (_, Some(align)) => css.add(name, align.name()),
            (place, None) => css.points(name, place.unwrap_or(0)),
        }
    }
}

/// The places of all cells. Cells that go on below are one with more rows.
fn places(table: &Table, columns: usize) -> Vec<Vec<Placed>> {
    let mut places: Vec<Vec<Placed>> = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let mut column = usize::from(row.props.grid_before.unwrap_or(0)).min(columns - 1);
        let mut line: Vec<Placed> = Vec::with_capacity(row.cells.len());
        for cell in &row.cells {
            let span = cell.props.span().max(1);
            let is_part =
                cell.props.horizontal_merge == Some(CellMerge::Continue) && !line.is_empty();
            if is_part {
                if let Some(last) = line.iter_mut().rev().find(|place| !place.is_covered) {
                    last.columns += span;
                }
            }
            line.push(Placed {
                column,
                columns: span,
                rows: 1,
                is_covered: is_part,
            });
            column += span;
        }
        places.push(line);
    }
    // From the last row up: each part knows how many are below it.
    for index in (1..places.len()).rev() {
        let (above, below) = places.split_at_mut(index);
        let (above, below) = (&mut above[index - 1], &mut below[0]);
        for (cell, place) in below.iter_mut().enumerate() {
            let merge = table.rows[index].cells[cell].props.vertical_merge;
            if merge != Some(CellMerge::Continue) || place.is_covered {
                continue;
            }
            let Ok(other) = above.binary_search_by_key(&place.column, |place| place.column) else {
                continue;
            };
            let top = table.rows[index - 1].cells[other].props.vertical_merge;
            if top.is_some() && above[other].columns == place.columns && !above[other].is_covered {
                above[other].rows += place.rows;
                place.is_covered = true;
            }
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn cell(span: u16, merge: Option<CellMerge>) -> Arc<Cell> {
        Arc::new(Cell {
            props: Arc::new(CellProps {
                grid_span: Some(span),
                vertical_merge: merge,
                ..CellProps::default()
            }),
            ..Cell::empty(100)
        })
    }

    #[test]
    fn merged_cells_are_one() {
        use CellMerge::{Continue, Restart};
        let row = |cells: Vec<Arc<Cell>>| {
            Arc::new(Row {
                cells,
                ..Row::default()
            })
        };
        let table = Table {
            grid: vec![100; 3],
            rows: vec![
                row(vec![cell(1, Some(Restart)), cell(2, None)]),
                row(vec![cell(1, Some(Continue)), cell(2, Some(Continue))]),
                row(vec![cell(1, Some(Continue)), cell(1, None), cell(1, None)]),
            ],
            ..Table::default()
        };
        let places = places(&table, 3);
        assert_eq!((places[0][0].rows, places[0][1].columns), (3, 2));
        assert!(places[1][0].is_covered && places[2][0].is_covered);
        // A part of nothing is a cell.
        assert!(!places[1][1].is_covered);
    }
}
