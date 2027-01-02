//! The data that a new chart begins with where there is no table to draw.

use crate::kind::{ChartFamily, ChartKind};
use ferroui_spreadsheet_core::{CellRef, CellStyle, CellValue, RangeRef, StyleId, Workbook};

/// Dates of the first five days of 2024.
const FIRST_DAY: u32 = 45_292;

const NAMES: [&str; 3] = ["Series 1", "Series 2", "Series 3"];
const VALUES: [[f64; 3]; 4] = [[4.2, 2.5, 2.0], [2.6, 4.3, 2.1], [3.4, 1.9, 3.0], [4.6, 2.7, 4.8]];

/// A workbook with one worksheet whose data suits a kind of chart, and where the data is. A chart in
/// a presentation or a text document keeps such a workbook in the file.
pub fn sample_workbook(kind: ChartKind) -> (Workbook, RangeRef) {
    let mut workbook = Workbook::default();
    let number = |number: f64| CellValue::Number(number);
    let text = |text: &str| CellValue::text(text);
    let date_style = {
        let style = CellStyle { number_format: "m/d/yyyy".into(), ..CellStyle::default() };
        std::sync::Arc::make_mut(&mut workbook.styles).add(style)
    };
    let dated = |names: &[&str], rows: &[&[f64]]| -> Vec<Vec<CellValue>> {
        let head = std::iter::once(CellValue::Empty).chain(names.iter().map(|name| text(name))).collect();
        let rows = rows.iter().enumerate().map(|(index, row)| {
            let day = number(f64::from(FIRST_DAY + index as u32));
            std::iter::once(day).chain(row.iter().map(|value| number(*value))).collect()
        });
        std::iter::once(head).chain(rows).collect()
    };
    let mut has_dates = false;
    let rows: Vec<Vec<CellValue>> = match kind {
        kind if kind.has_sizes() => vec![
            vec![text("X-Values"), text("Y-Values"), text("Size")],
            vec![number(0.7), number(2.7), number(10.0)],
            vec![number(1.8), number(3.2), number(4.0)],
            vec![number(2.6), number(0.8), number(8.0)],
        ],
        kind if kind.has_x_values() => vec![
            vec![text("X-Values"), text("Y-Values")],
            vec![number(0.7), number(2.7)],
            vec![number(1.8), number(3.2)],
            vec![number(2.6), number(0.8)],
        ],
        ChartKind::Stock { has_open, has_volume } => {
            has_dates = true;
            let names = ["Volume", "Open", "High", "Low", "Close"];
            let values: [[f64; 5]; 5] = [
                [70.0, 44.0, 55.0, 11.0, 25.0],
                [120.0, 25.0, 57.0, 12.0, 38.0],
                [150.0, 38.0, 57.0, 13.0, 50.0],
                [135.0, 50.0, 58.0, 11.0, 35.0],
                [148.0, 34.0, 58.0, 25.0, 43.0],
            ];
            let is_used = |column: usize| match column {
                0 => has_volume,
                1 => has_open,
                _ => true,
            };
            let names: Vec<&str> =
                names.into_iter().enumerate().filter(|(column, _)| is_used(*column)).map(|(_, name)| name).collect();
            let values: Vec<Vec<f64>> = values
                .iter()
                .map(|row| row.iter().enumerate().filter(|(column, _)| is_used(*column)).map(|(_, value)| *value).collect())
                .collect();
            dated(&names, &values.iter().map(Vec::as_slice).collect::<Vec<_>>())
        }
        kind if matches!(kind.family(), ChartFamily::Area | ChartFamily::Radar) => {
            has_dates = true;
            dated(&NAMES[..2], &[&[32.0, 12.0], &[32.0, 12.0], &[28.0, 12.0], &[12.0, 21.0], &[15.0, 28.0]])
        }
        ChartKind::Treemap | ChartKind::Sunburst => {
            let rows = [
                (["Branch 1", "Stem 1", "Leaf 1"], 22.0),
                (["", "", "Leaf 2"], 12.0),
                (["", "", "Leaf 3"], 18.0),
                (["", "Stem 2", "Leaf 4"], 87.0),
                (["", "", "Leaf 5"], 88.0),
                (["", "Leaf 6", ""], 17.0),
                (["", "Leaf 7", ""], 9.0),
                (["Branch 2", "Stem 3", "Leaf 8"], 25.0),
                (["", "", "Leaf 9"], 23.0),
                (["", "Leaf 10", ""], 24.0),
                (["", "Leaf 11", ""], 89.0),
                (["Branch 3", "Stem 4", "Leaf 12"], 16.0),
                (["", "", "Leaf 13"], 19.0),
                (["", "Stem 5", "Leaf 14"], 86.0),
                (["", "", "Leaf 15"], 23.0),
            ];
            let cell = |name: &str| if name.is_empty() { CellValue::Empty } else { text(name) };
            let head = vec![text("Branch"), text("Stem"), text("Leaf"), text("Size")];
            let rows = rows
                .iter()
                .map(|(names, size)| names.iter().map(|name| cell(name)).chain(std::iter::once(number(*size))).collect());
            std::iter::once(head).chain(rows).collect()
        }
        ChartKind::Histogram => {
            let values = [
                1.0, 3.0, 3.0, 3.0, 4.0, 5.0, 8.0, 8.0, 8.0, 9.0, 11.0, 13.0, 13.0, 14.0, 15.0, 15.0, 17.0, 19.0, 19.0, 19.0,
                20.0, 21.0, 21.0, 22.0, 25.0, 25.0, 25.0, 27.0, 28.0, 28.0, 29.0, 33.0, 36.0, 38.0, 41.0, 46.0, 52.0, 58.0,
            ];
            let rows = values.iter().map(|value| vec![number(*value)]);
            std::iter::once(vec![text("Series 1")]).chain(rows).collect()
        }
        ChartKind::BoxWhisker => {
            let values: [[f64; 3]; 12] = [
                [7.0, 1.0, 9.0],
                [10.0, 4.0, 12.0],
                [12.0, 6.0, 13.0],
                [14.0, 9.0, 18.0],
                [3.0, 8.0, 15.0],
                [5.0, 11.0, 16.0],
                [8.0, 12.0, 21.0],
                [19.0, 17.0, 22.0],
                [6.0, 5.0, 4.0],
                [9.0, 7.0, 10.0],
                [11.0, 8.0, 12.0],
                [24.0, 10.0, 27.0],
            ];
            let head = std::iter::once(CellValue::Empty).chain(NAMES.iter().map(|name| text(name))).collect();
            let rows = values.iter().enumerate().map(|(index, row)| {
                let name = CellValue::text(format!("Category {}", index / 4 + 1));
                std::iter::once(name).chain(row.iter().map(|value| number(*value))).collect()
            });
            std::iter::once(head).chain(rows).collect()
        }
        ChartKind::Pareto | ChartKind::Waterfall | ChartKind::Funnel => {
            let (head, rows): (&str, &[(&str, f64)]) = match kind {
                ChartKind::Pareto => (
                    "Complaints",
                    &[("Too noisy", 27.0), ("Overpriced", 789.0), ("Food is tasteless", 65.0), ("Small portions", 621.0)],
                ),
                ChartKind::Funnel => (
                    "Count",
                    &[
                        ("Prospects", 500.0),
                        ("Qualified", 425.0),
                        ("Needs analysis", 200.0),
                        ("Negotiations", 100.0),
                        ("Closed sales", 90.0),
                    ],
                ),
                _ => (
                    "Series 1",
                    &[
                        ("Category 1", 100.0),
                        ("Category 2", 20.0),
                        ("Category 3", 50.0),
                        ("Category 4", -40.0),
                        ("Category 5", -60.0),
                        ("Category 6", 70.0),
                    ],
                ),
            };
            let rows = rows.iter().map(|(name, value)| vec![text(name), number(*value)]);
            std::iter::once(vec![CellValue::Empty, text(head)]).chain(rows).collect()
        }
        kind if kind.varies_colors() => vec![
            vec![CellValue::Empty, text("Sales")],
            vec![text("1st Qtr"), number(8.2)],
            vec![text("2nd Qtr"), number(3.2)],
            vec![text("3rd Qtr"), number(1.4)],
            vec![text("4th Qtr"), number(1.2)],
        ],
        _ => {
            let head = std::iter::once(CellValue::Empty).chain(NAMES.iter().map(|name| text(name))).collect();
            let rows = VALUES.iter().enumerate().map(|(index, row)| {
                let name = CellValue::text(format!("Category {}", index + 1));
                std::iter::once(name).chain(row.iter().map(|value| number(*value))).collect()
            });
            std::iter::once(head).chain(rows).collect()
        }
    };
    let range = RangeRef::new(CellRef::new(0, 0), CellRef::new(rows.len() as u32 - 1, rows[0].len() as u32 - 1));
    let sheet = match workbook.sheet_at(0).map(|sheet| sheet.id) {
        Some(sheet) => sheet,
        None => match workbook.push_sheet("Sheet1") {
            Ok(sheet) => sheet,
            Err(_) => return (workbook, range),
        },
    };
    if let Some(sheet) = workbook.sheet_mut(sheet) {
        for (row, values) in rows.iter().enumerate() {
            for (column, value) in values.iter().enumerate() {
                let cell = CellRef::new(row as u32, column as u32);
                sheet.cells.set_value(cell, value);
                let style: StyleId = if has_dates && column == 0 && row > 0 { date_style } else { continue };
                sheet.cells.set_style(cell, style);
            }
        }
    }
    (workbook, range)
}
