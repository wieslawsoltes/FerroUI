//! Text files with a line for each row and a separator between its cells (RFC 4180).

use ferroui_spreadsheet_core::input::{parse_input, TypedValue};
use ferroui_spreadsheet_core::{CellRef, CellValue, StyleChange, Workbook, Worksheet, MAX_COLUMNS, MAX_ROWS};
use std::borrow::Cow;
use std::sync::Arc;

/// How the text is divided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsvOptions {
    pub separator: char,
    /// Numbers, dates and so on are read as such. Without it every cell is a text.
    pub convert_values: bool,
    /// The year of dates that are written without one.
    pub this_year: i32,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self { separator: ',', convert_values: true, this_year: 2000 }
    }
}

/// The text of a file: UTF-8 or UTF-16 by its byte order mark, or else Windows-1252 where it is not
/// valid UTF-8.
fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units = bytes.as_chunks::<2>().0.iter().map(|pair| read(*pair));
        char::decode_utf16(units).map(|character| character.unwrap_or('\u{FFFD}')).collect::<String>()
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => Cow::Owned(utf16(rest, u16::from_le_bytes)),
        [0xFE, 0xFF, rest @ ..] => Cow::Owned(utf16(rest, u16::from_be_bytes)),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => Cow::Borrowed(text),
            Err(_) => Cow::Owned(bytes.iter().map(|&byte| from_windows_1252(byte)).collect()),
        },
    }
}

const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“',
    '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

const fn from_windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252[(byte - 0x80) as usize],
        _ => byte as char,
    }
}

/// The separator that divides the first lines into the most cells of equal number.
pub fn detect_separator(bytes: &[u8]) -> char {
    let text = decode(&bytes[..bytes.len().min(16 << 10)]);
    if let Some(separator) = named_separator(&text) {
        return separator.0;
    }
    let score = |separator: char| {
        let mut is_quoted = false;
        let mut counts = vec![0usize];
        for character in text.chars() {
            match character {
                '"' => is_quoted = !is_quoted,
                '\n' if !is_quoted => counts.push(0),
                _ if character == separator && !is_quoted => {
                    if let Some(count) = counts.last_mut() {
                        *count += 1;
                    }
                }
                _ => {}
            }
        }
        // The last line is cut off.
        if counts.len() > 1 {
            counts.pop();
        }
        counts.iter().filter(|count| **count == counts[0]).count() * counts[0].min(64)
    };
    [',', ';', '\t', '|'].into_iter().rev().max_by_key(|separator| score(*separator)).filter(|best| score(*best) > 0).unwrap_or(',')
}

/// The separator of a first line `sep=;`, and how long the line is.
fn named_separator(text: &str) -> Option<(char, usize)> {
    let line = text.split('\n').next()?;
    let mut rest = line.trim_end_matches('\r').strip_prefix("sep=")?.chars();
    let separator = rest.next()?;
    rest.next().is_none().then_some((separator, (line.len() + 1).min(text.len())))
}

/// Reads a text file as a workbook with one worksheet. Rows and columns beyond those of a worksheet
/// are left out.
pub fn read_csv(bytes: &[u8], name: &str, options: CsvOptions) -> Workbook {
    let mut workbook = Workbook::empty();
    let id = workbook.push_sheet(name).or_else(|_| workbook.push_sheet("Sheet1")).unwrap_or(workbook.active_sheet);
    workbook.active_sheet = id;
    let text = decode(bytes);
    let (separator, begin) = named_separator(&text).unwrap_or((options.separator, 0));
    let dates = workbook.dates;
    let styles = Arc::make_mut(&mut workbook.styles);
    let mut formats = rustc_hash::FxHashMap::default();
    let mut values: Vec<(CellRef, CellValue, ferroui_spreadsheet_core::StyleId)> = Vec::new();
    split(&text[begin..], separator, |cell, text| {
        // An apostrophe is part of the text here, and not a sign that what follows is one.
        let TypedValue { value, format } = if options.convert_values && !text.starts_with('\'') {
            parse_input(&text, dates, options.this_year)
        } else {
            TypedValue { value: CellValue::text(text.as_ref()), format: None }
        };
        let style = format.map_or_else(Default::default, |format| {
            *formats.entry(format.to_string()).or_insert_with(|| {
                let change = StyleChange { number_format: Some(format.as_ref().into()), ..Default::default() };
                styles.changed(Default::default(), &change)
            })
        });
        values.push((cell, value, style));
    });
    if let Some(sheet) = workbook.sheet_mut(id) {
        for (cell, value, style) in values {
            sheet.cells.set_value(cell, &value);
            sheet.cells.set_style(cell, style);
        }
    }
    workbook
}

/// Calls `visit` with the cells that are not empty.
fn split(text: &str, separator: char, mut visit: impl FnMut(CellRef, Cow<'_, str>)) {
    let (mut row, mut column) = (0u32, 0u32);
    let mut rest = text;
    while !rest.is_empty() {
        let value;
        if let Some(quoted) = rest.strip_prefix('"') {
            let mut content = Cow::Borrowed("");
            let mut inner = quoted;
            loop {
                let Some(end) = inner.find('"') else {
                    content += inner;
                    inner = "";
                    break;
                };
                content += &inner[..end];
                inner = &inner[end + 1..];
                let Some(after) = inner.strip_prefix('"') else { break };
                content += "\"";
                inner = after;
            }
            // What follows the closing quote belongs to the cell, too.
            let end = inner.find([separator, '\n', '\r']).unwrap_or(inner.len());
            content += &inner[..end];
            value = content;
            rest = &inner[end..];
        } else {
            let end = rest.find([separator, '\n', '\r']).unwrap_or(rest.len());
            value = Cow::Borrowed(&rest[..end]);
            rest = &rest[end..];
        }
        if !value.is_empty() && column < MAX_COLUMNS {
            visit(CellRef::new(row, column), value);
        }
        if let Some(next) = rest.strip_prefix(separator) {
            rest = next;
            column += 1;
        } else if !rest.is_empty() {
            rest = rest.strip_prefix("\r\n").unwrap_or_else(|| &rest[1..]);
            (row, column) = (row + 1, 0);
            if row == MAX_ROWS {
                break;
            }
        }
    }
}

/// Writes a worksheet as the texts that its cells show, in UTF-8.
pub fn write_csv(workbook: &Workbook, sheet: &Worksheet, separator: char) -> String {
    let mut text = String::new();
    let Some(used) = sheet.cells.used_range() else { return text };
    let (mut row, mut column) = (0, 0);
    sheet.cells.for_each_by_row(used, |at, cell| {
        while row < at.row {
            text.push_str("\r\n");
            (row, column) = (row + 1, 0);
        }
        while column < at.column {
            text.push(separator);
            column += 1;
        }
        let format = workbook.styles.number_format(cell.style);
        let shown = format.format(&cell.value.to_value(), workbook.dates).text;
        if shown.contains([separator, '"', '\n', '\r']) {
            text.push('"');
            text.push_str(&shown.replace('"', "\"\""));
            text.push('"');
        } else {
            text.push_str(&shown);
        }
    });
    text.push_str("\r\n");
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<(String, CellValue)> {
        let workbook = read_csv(text.as_bytes(), "data", CsvOptions { separator: detect_separator(text.as_bytes()), ..Default::default() });
        let mut cells = Vec::new();
        workbook.active().unwrap().cells.for_each_by_row(ferroui_spreadsheet_core::RangeRef::ALL, |at, cell| {
            cells.push((at.to_string(), cell.value.to_value()));
        });
        cells
    }

    #[test]
    fn quotes_keep_separators_and_line_ends() {
        let cells = read("a,\"b,\"\"c\"\"\nd\",3\r\n,,-1.5\n");
        let expected = [
            ("A1", CellValue::text("a")),
            ("B1", CellValue::text("b,\"c\"\nd")),
            ("C1", CellValue::Number(3.0)),
            ("C2", CellValue::Number(-1.5)),
        ];
        assert_eq!(cells, expected.map(|(cell, value)| (cell.to_owned(), value)));
    }

    #[test]
    fn separators_are_found() {
        for (text, separator) in [("a;b;c\n1,5;2,5;3\n", ';'), ("a\tb\n1\t2\n", '\t'), ("sep=|\na|b", '|'), ("one", ','), ("a,b\nc,d\n", ',')] {
            assert_eq!(detect_separator(text.as_bytes()), separator, "{text:?}");
        }
        assert_eq!(read("sep=|\na|b").len(), 2);
    }

    #[test]
    fn old_files_are_read_in_their_encoding() {
        assert_eq!(decode(b"caf\xE9 \x80"), "café €");
        assert_eq!(decode(b"\xFF\xFEa\0\xE9\0"), "aé");
        assert_eq!(decode("\u{FEFF}é".as_bytes()), "é");
    }

    #[test]
    fn what_is_written_reads_the_same() {
        let text = "name,share\r\n\"x, y\",25%\r\n,2024-03-01\r\n";
        let workbook = read_csv(text.as_bytes(), "data", CsvOptions::default());
        let sheet = workbook.active().unwrap();
        assert_eq!(sheet.cells.value(CellRef::new(1, 1)), CellValue::Number(0.25));
        assert!(write_csv(&workbook, sheet, ',').starts_with("name,share\r\n\"x, y\",25%\r\n,"));
    }
}
