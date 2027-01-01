//! Times reading and writing: `cargo run --release -p ferroui-spreadsheet-xlsx --example time -- file.xlsx`

use ferroui_spreadsheet_core::{CellRef, CellValue};
use ferroui_spreadsheet_xlsx::{read, write, Source};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        let bytes: std::sync::Arc<[u8]> = std::fs::read(&path)?.into();
        for _ in 0..3 {
            let begin = Instant::now();
            let (mut workbook, source) = read(bytes.clone())?;
            let reading = begin.elapsed();
            let begin = Instant::now();
            let same = write(&workbook, &source)?.len();
            let copying = begin.elapsed();
            let active = workbook.active_sheet;
            if let Some(sheet) = workbook.sheet_mut(active) {
                sheet.cells.set_value(CellRef::new(0, 0), &CellValue::Number(1.0));
            }
            let begin = Instant::now();
            let changed = write(&workbook, &source)?.len();
            let writing = begin.elapsed();
            let begin = Instant::now();
            let new = write(&workbook, &Source::default())?.len();
            let all = begin.elapsed();
            println!(
                "{path}: read {reading:?}; write unchanged {copying:?} ({same} bytes), one sheet changed {writing:?} ({changed} bytes), as new {all:?} ({new} bytes)"
            );
        }
    }
    Ok(())
}
