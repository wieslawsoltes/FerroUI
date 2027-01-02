//! Tables. A row states where its cells are before their text, and for newer programs again
//! behind it.

use super::chars::{flag, word, SHADED_CELL, SHADED_ROW};
use super::paragraph::{add_place, End};
use super::Writer;
use crate::content::*;
use crate::exchange::{cell_look, column_edges};
use crate::props::*;
use crate::resolve::{CellFormat, CellPlace};
use crate::rtf::words::{self, word_of};
use crate::Str;
use std::sync::Arc;

impl Writer<'_> {
    /// Writes a table that is in `depth` tables, itself counted.
    pub(super) fn table(&mut self, table: &Table, depth: usize) {
        let props = self.resolver.table(&table.props);
        let edges = column_edges(table, self.text_width);
        let rows = table.rows.len();
        let columns = edges.len().saturating_sub(1).max(1);
        for (index, row) in table.rows.iter().enumerate() {
            let mut props = props.clone();
            if let Some(exceptions) = &row.props.exceptions {
                props.apply_over(exceptions);
            }
            let mut column = usize::from(row.props.grid_before.unwrap_or(0)).min(columns - 1);
            let first = column;
            let mut cells = Vec::with_capacity(row.cells.len());
            for cell in &row.cells {
                let last = (column + cell.props.span() - 1).min(columns - 1);
                let place = CellPlace {
                    row: index,
                    rows,
                    column: column.min(last),
                    last_column: last,
                    columns,
                };
                cells.push((place, self.resolver.cell(&props, place)));
                column = last + 1;
            }
            let own = self.row_words(table, row, &props, &edges, first, &cells);
            if depth == 1 {
                self.out.push_str(&own);
                self.out.push_str("\r\n");
            }
            for (cell, (_, format)) in row.cells.iter().zip(&cells) {
                let open = self.open.len();
                self.blocks(&cell.blocks, Some(format), depth, End::Cell, open);
            }
            if row.cells.is_empty() {
                continue;
            }
            let mut marks = String::new();
            for (author, kind) in [
                (&row.props.inserted, RevisionKind::Inserted),
                (&row.props.deleted, RevisionKind::Deleted),
            ] {
                if let Some(author) = author {
                    let author = author.clone();
                    self.revisions(&mut marks, std::iter::once(&Revision { kind, author }));
                }
            }
            self.out.push_str("\\pard\\plain \\ltrpar\\intbl");
            word(&mut self.out, "itap", depth as i32);
            if depth == 1 {
                self.out.push_str(" {");
                self.out.push_str(&marks);
                self.out.push_str(&own);
                self.out.push_str("\\row }\r\n");
            } else {
                self.out.push_str(" {");
                self.out.push_str(&marks);
                self.out.push_str("{\\*\\nesttableprops");
                self.out.push_str(&own);
                self.out.push_str("\\nestrow}{\\nonesttables\\par }}\r\n");
            }
        }
    }

    fn row_words(
        &mut self,
        table: &Table,
        row: &Row,
        props: &TableProps,
        edges: &[i32],
        first: usize,
        cells: &[(CellPlace, Arc<CellFormat>)],
    ) -> Str {
        let mut out = String::from("\\trowd");
        let index = cells.first().map_or(0, |(place, _)| place.row);
        let of_style = cells.first().map(|(_, format)| &format.row);
        word(&mut out, "irow", index as i32);
        let has_head = props.look.is_some_and(|look| look.first_row);
        let band = index as i32 - i32::from(has_head);
        word(&mut out, "irowband", band);
        let is_mirrored = props.right_to_left == Some(true);
        flag(
            &mut out,
            if is_mirrored {
                "rtlrow\\taprtl"
            } else {
                "ltrrow"
            },
        );
        if index + 1 == table.rows.len() {
            flag(&mut out, "lastrow");
        }
        if let Some(number) = props
            .style
            .as_ref()
            .and_then(|style| self.table_style(style))
        {
            word(&mut out, "ts", number);
        }
        let margins = props.cell_margins.unwrap_or_default();
        let (left, right) = (margins.left.unwrap_or(0), margins.right.unwrap_or(0));
        word(&mut out, "trgaph", (left + right) / 2);
        let indent = match props.indent {
            Some(Measure::Twips(indent)) => indent,
            _ => 0,
        };
        // Documents of older versions measure to the text of the first cell.
        let is_old = self.document.settings.compatibility_mode() < 15;
        let edge = if is_old { indent - left } else { indent };
        word(
            &mut out,
            "trleft",
            edge + edges.get(first).copied().unwrap_or(0),
        );
        let height = row.props.height.or(of_style.and_then(|row| row.height));
        if let Some(height) = height.filter(|height| *height > 0) {
            let is_exact = row.props.height_rule == Some(LineRule::Exact);
            word(&mut out, "trrh", if is_exact { -height } else { height });
        }
        if row.props.cant_split == Some(true) {
            flag(&mut out, "trkeep");
        }
        if row.props.header == Some(true) {
            flag(&mut out, "trhdr");
        }
        match row.props.justification.or(props.justification) {
            Some(Justification::Center) => flag(&mut out, "trqc"),
            Some(Justification::End) => flag(&mut out, "trqr"),
            _ => {}
        }
        if let Some(borders) = &props.borders {
            for (border, name) in [
                (&borders.top, "trbrdrt"),
                (&borders.left, "trbrdrl"),
                (&borders.bottom, "trbrdrb"),
                (&borders.right, "trbrdrr"),
                (&borders.inside_h, "trbrdrh"),
                (&borders.inside_v, "trbrdrv"),
            ] {
                if let Some(border) = border.as_ref().filter(|border| border.is_visible()) {
                    flag(&mut out, name);
                    self.border(&mut out, border);
                }
            }
        }
        let width = |out: &mut String, suffix: &str, width: Measure| {
            let (unit, size) = units(width);
            word(out, &format!("trftsWidth{suffix}"), unit);
            word(out, &format!("trwWidth{suffix}"), size);
        };
        width(&mut out, "", props.width.unwrap_or_default());
        if let Some(before) = row.props.width_before {
            width(&mut out, "B", before);
        }
        if let Some(after) = row.props.width_after {
            width(&mut out, "A", after);
        }
        if props.layout != Some(TableLayout::Fixed) {
            word(&mut out, "trautofit", 1);
        }
        for (value, name) in [
            (margins.left, "l"),
            (margins.top, "t"),
            (margins.bottom, "b"),
            (margins.right, "r"),
        ] {
            if let Some(value) = value {
                word(&mut out, &format!("trpadd{name}"), value);
                word(&mut out, &format!("trpaddf{name}"), 3);
            }
        }
        let spacing = row.props.cell_spacing.or(props.cell_spacing);
        if let Some(Measure::Twips(space)) = spacing.filter(|own| *own != Measure::Twips(0)) {
            for side in ["l", "t", "b", "r"] {
                word(&mut out, &format!("trspd{side}"), space);
                word(&mut out, &format!("trspdf{side}"), 3);
            }
        }
        if let Some(shading) = &props.shading {
            self.shading(&mut out, shading, &SHADED_ROW);
        }
        if let Some(place) = &props.position {
            flag(
                &mut out,
                match place.horizontal_anchor {
                    Some(HorizontalAnchor::Margin) => "tphmrg",
                    Some(HorizontalAnchor::Page) => "tphpg",
                    _ => "tphcol",
                },
            );
            flag(
                &mut out,
                match place.vertical_anchor {
                    Some(VerticalAnchor::Text) => "tpvpara",
                    Some(VerticalAnchor::Page) => "tpvpg",
                    _ => "tpvmrg",
                },
            );
            add_place(
                &mut out,
                "t",
                (place.x, place.x_align),
                (place.y, place.y_align),
            );
            for (space, name) in [
                (place.left_space, "tdfrmtxtLeft"),
                (place.right_space, "tdfrmtxtRight"),
                (place.top_space, "tdfrmtxtTop"),
                (place.bottom_space, "tdfrmtxtBottom"),
            ] {
                word(&mut out, name, space);
            }
            if props.overlap == Some(false) {
                flag(&mut out, "tabsnoovrlp");
            }
        }
        if let Some(look) = props.look {
            for (is_on, name) in [
                (look.first_row, "tbllkhdrrows"),
                (look.last_row, "tbllklastrow"),
                (look.first_column, "tbllkhdrcols"),
                (look.last_column, "tbllklastcol"),
                (look.no_row_bands, "tbllknorowband"),
                (look.no_column_bands, "tbllknocolband"),
            ] {
                if is_on {
                    flag(&mut out, name);
                }
            }
        }
        word(&mut out, "tblind", indent);
        word(&mut out, "tblindtype", 3);
        let start = edges.get(first).copied().unwrap_or(0);
        let mut right = start;
        for (cell, (place, format)) in row.cells.iter().zip(cells) {
            // Each edge has to be behind the one before.
            let end = edges.get(place.last_column + 1).copied().unwrap_or(right);
            right = end.max(right + 1);
            self.cell_words(&mut out, cell, *place, format, props, edge + right);
        }
        out.into()
    }

    fn cell_words(
        &mut self,
        out: &mut String,
        cell: &Cell,
        place: CellPlace,
        format: &CellFormat,
        table: &TableProps,
        right: i32,
    ) {
        let props = cell_look(table, format, &cell.props, place);
        match props.vertical_merge {
            Some(CellMerge::Restart) => flag(out, "clvmgf"),
            Some(CellMerge::Continue) => flag(out, "clvmrg"),
            None => {}
        }
        match props.horizontal_merge {
            Some(CellMerge::Restart) => flag(out, "clmgf"),
            Some(CellMerge::Continue) => flag(out, "clmrg"),
            None => {}
        }
        flag(
            out,
            match props.vertical_align {
                Some(VerticalAlign::Center) => "clvertalc",
                Some(VerticalAlign::Bottom) => "clvertalb",
                _ => "clvertalt",
            },
        );
        if let Some(borders) = &props.borders {
            for (border, name) in [
                (&borders.top, "clbrdrt"),
                (&borders.left, "clbrdrl"),
                (&borders.bottom, "clbrdrb"),
                (&borders.right, "clbrdrr"),
                (&borders.down, "cldglu"),
                (&borders.up, "cldgll"),
            ] {
                if let Some(border) = border {
                    flag(out, name);
                    if border.is_visible() {
                        self.border(out, border);
                    } else {
                        flag(out, "brdrnone");
                    }
                }
            }
        }
        flag(
            out,
            match props.text_direction {
                Some(TextDirection::TbRl) => "cltxtbrl",
                Some(TextDirection::BtLr) => "cltxbtlr",
                Some(TextDirection::LrTbV) => "cltxlrtbv",
                Some(TextDirection::TbRlV | TextDirection::TbLrV) => "cltxtbrlv",
                _ => "cltxlrtb",
            },
        );
        if let Some(width) = props.width {
            let (unit, size) = units(width);
            word(out, "clftsWidth", unit);
            word(out, "clwWidth", size);
        }
        if let Some(margins) = &props.margins {
            // The word processor has always taken the left and the top for each other.
            for (value, name) in [
                (margins.left, "t"),
                (margins.top, "l"),
                (margins.bottom, "b"),
                (margins.right, "r"),
            ] {
                if let Some(value) = value {
                    word(out, &format!("clpad{name}"), value);
                    word(out, &format!("clpadf{name}"), 3);
                }
            }
        }
        if let Some(shading) = &props.shading {
            self.shading(out, shading, &SHADED_CELL);
        }
        for (is_on, name) in [
            (props.no_wrap, "clNoWrap"),
            (props.fit_text, "clFitText"),
            (props.hide_mark, "clhidemark"),
        ] {
            if is_on == Some(true) {
                flag(out, name);
            }
        }
        for (author, name) in [(&props.inserted, "clins"), (&props.deleted, "cldel")] {
            if let Some(author) = author {
                let (author, date) = self.author(author);
                flag(out, name);
                word(out, &format!("{name}auth"), author);
                word(out, &format!("{name}dttm"), date);
            }
        }
        word(out, "cellx", right);
    }

    /// The words of a table style for the table and for its cells.
    pub(super) fn table_look(&mut self, out: &mut String, table: &TableProps, cell: &CellProps) {
        if let Some(borders) = &table.borders {
            for (border, name) in [
                (&borders.top, "trbrdrt"),
                (&borders.left, "trbrdrl"),
                (&borders.bottom, "trbrdrb"),
                (&borders.right, "trbrdrr"),
                (&borders.inside_h, "trbrdrh"),
                (&borders.inside_v, "trbrdrv"),
            ] {
                if let Some(border) = border {
                    flag(out, name);
                    self.border(out, border);
                }
            }
        }
        if let Some(margins) = table.cell_margins {
            for (value, name) in [
                (margins.left, "l"),
                (margins.top, "t"),
                (margins.bottom, "b"),
                (margins.right, "r"),
            ] {
                if let Some(value) = value {
                    word(out, &format!("trpadd{name}"), value);
                    word(out, &format!("trpaddf{name}"), 3);
                }
            }
        }
        for (size, name) in [
            (table.row_band_size, "tscbandsh"),
            (table.column_band_size, "tscbandsv"),
        ] {
            if let Some(size) = size {
                word(out, name, i32::from(size));
            }
        }
        flag(
            out,
            match cell.vertical_align {
                Some(VerticalAlign::Center) => "tsvertalc",
                Some(VerticalAlign::Bottom) => "tsvertalb",
                _ => "tsvertalt",
            },
        );
        if let Some(borders) = &cell.borders {
            for (border, name) in [
                (&borders.top, "tsbrdrt"),
                (&borders.left, "tsbrdrl"),
                (&borders.bottom, "tsbrdrb"),
                (&borders.right, "tsbrdrr"),
                (&borders.inside_h, "tsbrdrh"),
                (&borders.inside_v, "tsbrdrv"),
                (&borders.down, "tsbrdrdgl"),
                (&borders.up, "tsbrdrdgr"),
            ] {
                if let Some(border) = border {
                    flag(out, name);
                    self.border(out, border);
                }
            }
        }
        if let Some(shading) = &cell.shading {
            let density = shading.pattern.density() as i32 * 10;
            if density > 0 && word_of(words::PATTERNS, shading.pattern).is_none() {
                word(out, "tscellpct", density);
            }
            if density > 0 {
                let color = self.color(&shading.color);
                word(out, "tscellcfpat", color);
            }
            if shading.fill != Color::Auto {
                let color = self.color(&shading.fill);
                word(out, "tscellcbpat", color);
            }
        }
    }
}

/// The unit and the number of a width.
fn units(width: Measure) -> (i32, i32) {
    match width {
        Measure::Auto => (1, 0),
        Measure::Nil => (3, 0),
        Measure::Percent(share) => (2, share),
        Measure::Twips(twips) => (3, twips),
    }
}
