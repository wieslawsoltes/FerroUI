//! Compares pivot tables with what Excel made of them:
//! `cargo run --release -p ferroui-spreadsheet-xlsx --example pivots -- a.xlsx ...`
//!
//! Each table is laid out again from the records of the file. Its rows, its columns and the values of
//! its cells have to be those that the file has.

use ferroui_spreadsheet_core::pivot::{PivotCell, PivotLine};
use ferroui_spreadsheet_core::{CalculationEnvironment, CellRef, CellValue};
use ferroui_spreadsheet_xlsx::read;
use std::time::Instant;

fn main() {
    let (mut failed, mut count) = (0, 0);
    for path in std::env::args().skip(1) {
        match check(&path) {
            Ok((tables, issues)) => {
                count += tables;
                failed += issues.len();
                issues.iter().for_each(|issue| println!("{issue}"));
            }
            Err(error) => {
                failed += 1;
                println!("ERROR {path}: {error}");
            }
        }
    }
    println!("{count} tables, {failed} with differences");
    std::process::exit(i32::from(failed > 0));
}

fn is_same(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(a), CellValue::Number(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
        _ => a == b,
    }
}

fn first_difference(what: &str, file: &[PivotLine], own: &[PivotLine]) -> Option<String> {
    let at = (0..file.len().max(own.len())).find(|at| file.get(*at) != own.get(*at))?;
    Some(format!("{what} {at} of {} / {}: {:?} / {:?}", file.len(), own.len(), file.get(at), own.get(at)))
}

fn check(path: &str) -> Result<(usize, Vec<String>), Box<dyn std::error::Error>> {
    let (workbook, _) = read(std::fs::read(path)?)?;
    let environment = CalculationEnvironment::default();
    let (mut count, mut issues) = (0, Vec::new());
    for sheet in workbook.sheets() {
        for table in sheet.pivots.iter() {
            let Some(cache) = workbook.pivot_cache(table.cache) else { continue };
            if table.is_fixed || !cache.has_records() {
                println!("left out: {} of {path}", table.name);
                continue;
            }
            count += 1;
            let begin = Instant::now();
            let layout = table.layout(cache, &environment, workbook.dates);
            let time = begin.elapsed().as_secs_f64() * 1e3;
            let mut found = Vec::new();
            found.extend(first_difference("row", &table.row_lines, &layout.row_lines));
            found.extend(first_difference("column", &table.column_lines, &layout.column_lines));
            let place = |rows, columns, caption| format!("{rows} rows of headers, {columns} columns of labels, {caption}");
            let file = place(table.header_rows, table.label_columns, table.has_caption_row);
            let own = place(layout.header_rows, layout.label_columns, layout.has_caption_row);
            if file != own {
                found.push(format!("{file} / {own}"));
            }
            let size = (table.range.row_count(), table.range.column_count());
            if size != (layout.row_count, layout.column_count) {
                found.push(format!("the size is {size:?} / {:?}", (layout.row_count, layout.column_count)));
            }
            let mut cells: Vec<&PivotCell> = layout.cells.iter().collect();
            cells.sort_by_key(|cell| (cell.row, cell.column));
            let mut differing = Vec::new();
            for cell in table.range.cells() {
                let at = (cell.row - table.range.start.row, cell.column - table.range.start.column);
                let own = cells.binary_search_by_key(&at, |cell| (cell.row, cell.column)).ok().map(|at| cells[at]);
                let own = own.map_or(CellValue::Empty, |cell| cell.value.clone());
                let file = sheet.cells.value(cell);
                if !is_same(&file, &own) {
                    differing.push(format!("{cell}: {file:?} / {own:?}"));
                }
            }
            if !differing.is_empty() {
                found.push(format!("{} cells: {}", differing.len(), differing[..differing.len().min(4)].join("; ")));
            }
            let name = format!(
                "{} at {} of {path} ({} records, {time:.1} ms)",
                table.name,
                CellRef::to_string(&table.range.start),
                cache.count
            );
            if found.is_empty() {
                println!("same: {name}");
            } else {
                issues.push(format!("DIFFERS: {name}\n    {}", found.join("\n    ")));
            }
        }
    }
    Ok((count, issues))
}
