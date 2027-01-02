//! Flash fill: completes a column from a few examples of what it takes from its row.

use super::{EditError, Entry, Result};
use crate::address::{CellRef, RangeRef};
use crate::value::CellValue;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::SheetId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Letters {
    AsIs,
    Lower,
    Upper,
    Title,
}

/// Which characters of a word are taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Share {
    All,
    First(usize),
    Last(usize),
}

/// A part of the result.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    /// A word of a column, counted from the beginning, or from the end.
    Word { column: usize, kind: Kind, index: usize, from_end: bool, share: Share, letters: Letters },
    /// All of a column.
    Column { column: usize, letters: Letters },
}

/// What a word is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Letters,
    Digits,
    /// Everything between spaces.
    Spaced,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Spaced, Self::Letters, Self::Digits];

    fn words(self, text: &str) -> Vec<&str> {
        let is_in = |character: &char| match self {
            Self::Letters => character.is_alphabetic() || *character == '\'',
            Self::Digits => character.is_ascii_digit(),
            Self::Spaced => !character.is_whitespace(),
        };
        text.split(|character| !is_in(&character)).filter(|word| !word.is_empty()).collect()
    }
}

impl Letters {
    fn apply(self, text: &str) -> String {
        match self {
            Self::AsIs => text.to_owned(),
            Self::Lower => text.to_lowercase(),
            Self::Upper => text.to_uppercase(),
            Self::Title => {
                let mut is_start = true;
                text.chars()
                    .flat_map(|character| {
                        let letters: Vec<char> =
                            if is_start { character.to_uppercase().collect() } else { character.to_lowercase().collect() };
                        is_start = !character.is_alphanumeric();
                        letters
                    })
                    .collect()
            }
        }
    }
}

impl Part {
    fn apply(&self, row: &[String]) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Column { column, letters } => {
                let text = row.get(*column)?.trim();
                (!text.is_empty()).then(|| letters.apply(text))
            }
            Self::Word { column, kind, index, from_end, share, letters } => {
                let words = kind.words(row.get(*column)?);
                let at = if *from_end { words.len().checked_sub(index + 1)? } else { *index };
                let word = words.get(at)?;
                let count = word.chars().count();
                let taken: String = match share {
                    Share::All => (*word).to_owned(),
                    Share::First(length) => word.chars().take(*length).collect(),
                    Share::Last(length) => word.chars().skip(count.saturating_sub(*length)).collect(),
                };
                Some(letters.apply(&taken))
            }
        }
    }

    /// How unlikely the part is to be what was meant.
    fn cost(&self) -> u32 {
        let case = |letters: &Letters| u32::from(*letters != Letters::AsIs) * 2;
        match self {
            Self::Text(text) => {
                // Each word costs, so that one letter of the example is rather taken from the row.
                let words = text.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty());
                6 + 22 * words.count() as u32 + text.chars().count() as u32
            }
            Self::Column { letters, .. } => 8 + case(letters),
            Self::Word { index, from_end, share, letters, kind, .. } => {
                let share = match share {
                    Share::All => 0,
                    Share::First(_) => 3,
                    Share::Last(_) => 4,
                };
                // The first and the last word are more likely than one in the middle.
                10 + *index as u32 * 3 + u32::from(*from_end) + share + case(letters) + u32::from(*kind != Kind::Spaced)
            }
        }
    }
}

/// The parts that give a piece of the result for the first example.
fn candidates(row: &[String]) -> Vec<(String, Part)> {
    let mut parts = Vec::new();
    let cases = [Letters::AsIs, Letters::Lower, Letters::Upper, Letters::Title];
    let mut add = |part: Part| {
        if let Some(text) = part.apply(row).filter(|text| !text.is_empty()) {
            parts.push((text, part));
        }
    };
    for (column, text) in row.iter().enumerate() {
        if text.trim().is_empty() || text.chars().count() > 200 {
            continue;
        }
        for letters in cases {
            add(Part::Column { column, letters });
        }
        for kind in Kind::ALL {
            let words = kind.words(text);
            for (at, word) in words.iter().enumerate().take(12) {
                let count = word.chars().count();
                let shares = [Share::All, Share::First(1), Share::First(2), Share::First(3), Share::First(4), Share::Last(2), Share::Last(3), Share::Last(4)];
                for share in shares {
                    let is_useful = match share {
                        Share::All => true,
                        Share::First(length) | Share::Last(length) => length < count,
                    };
                    if !is_useful {
                        continue;
                    }
                    for letters in cases {
                        for from_end in [false, true] {
                            let index = if from_end { words.len() - 1 - at } else { at };
                            add(Part::Word { column, kind, index, from_end, share, letters });
                        }
                    }
                }
            }
        }
    }
    parts
}

/// The likeliest parts that give all examples.
fn learn(examples: &[(Vec<String>, String)]) -> Option<Vec<Part>> {
    let (row, goal) = examples.first()?;
    let goal_length = goal.len();
    if goal_length == 0 || goal_length > 255 {
        return None;
    }
    let pieces = candidates(row);
    // The best ways to each place of the result, cheapest first. Several are kept, as the other
    // examples may refuse the cheapest.
    const KEPT: usize = 60;
    let mut ways: Vec<Vec<(u32, Vec<Part>)>> = vec![Vec::new(); goal_length + 1];
    ways[0].push((0, Vec::new()));
    for at in 0..goal_length {
        if ways[at].is_empty() || !goal.is_char_boundary(at) {
            continue;
        }
        ways[at].sort_by_key(|(cost, _)| *cost);
        ways[at].truncate(KEPT);
        let here = ways[at].clone();
        let rest = &goal[at..];
        for (text, part) in pieces.iter().filter(|(text, _)| rest.starts_with(text.as_str())) {
            for (cost, parts) in &here {
                let mut parts = parts.clone();
                parts.push(part.clone());
                ways[at + text.len()].push((cost + part.cost(), parts));
            }
        }
        for end in rest.char_indices().map(|(at, character)| at + character.len_utf8()).take(24) {
            let part = Part::Text(rest[..end].to_owned());
            // Two texts in a row are one.
            for (cost, parts) in here.iter().filter(|(_, parts)| !matches!(parts.last(), Some(Part::Text(_)))) {
                let mut parts = parts.clone();
                parts.push(part.clone());
                ways[at + end].push((cost + part.cost(), parts));
            }
        }
    }
    let mut found = std::mem::take(&mut ways[goal_length]);
    found.sort_by_key(|(cost, _)| *cost);
    found.into_iter().map(|(_, parts)| parts).find(|parts| {
        let has_source = parts.iter().any(|part| !matches!(part, Part::Text(_)));
        has_source && examples.iter().all(|(row, goal)| result(parts, row).as_deref() == Some(goal))
    })
}

fn result(parts: &[Part], row: &[String]) -> Option<String> {
    parts.iter().map(|part| part.apply(row)).collect()
}

impl Workbook {
    /// Completes the column of a cell from the cells of it that are filled, each an example of what
    /// is taken from the columns next to it. The result is the range that was filled.
    pub fn flash_fill(&mut self, id: SheetId, cell: CellRef, now: f64) -> Result<RangeRef> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let region = sheet.region_at(cell);
        // The columns to the left of the cell, or those to its right.
        let side = if region.start.column < cell.column {
            RangeRef { end: CellRef::new(region.end.row, cell.column - 1), ..region }
        } else if region.end.column > cell.column {
            RangeRef { start: CellRef::new(region.start.row, cell.column + 1), ..region }
        } else {
            return Err(EditError::NoData);
        };
        let row_of = |row: u32| -> Vec<String> {
            (side.start.column..=side.end.column).map(|column| self.shown_text(id, CellRef::new(row, column))).collect()
        };
        let mut examples = Vec::new();
        let mut open = Vec::new();
        let has_header = self.has_headers(id, side);
        for row in region.start.row + u32::from(has_header)..=region.end.row {
            let at = CellRef::new(row, cell.column);
            let texts = row_of(row);
            if texts.iter().all(|text| text.trim().is_empty()) || sheet.is_filtered_out(row) {
                continue;
            }
            if matches!(sheet.cells.value(at), CellValue::Empty) && sheet.cells.formula(at).is_none() {
                open.push((at, texts));
            } else if examples.len() < 50 {
                examples.push((texts, self.shown_text(id, at)));
            }
        }
        let parts = learn(&examples).or_else(|| {
            // Without a header that was recognized, the first row may be one.
            (examples.len() > 1).then(|| learn(&examples[1..])).flatten()
        });
        let invalid = EditError::Invalid("No pattern was found in the cells next to the selection.");
        let parts = parts.ok_or(invalid.clone())?;
        let column = RangeRef::new(CellRef::new(region.start.row, cell.column), CellRef::new(region.end.row, cell.column));
        self.editable(id, column)?;
        let mut filled: Option<RangeRef> = None;
        for (at, texts) in open {
            let Some(text) = result(&parts, &texts) else { continue };
            let one = RangeRef::cell(at);
            let text = if text.starts_with(['=', '+', '@']) { format!("'{text}") } else { text };
            self.put(id, &[one], at, Entry { text: &text, now })?;
            filled = Some(filled.map_or(one, |filled| filled.union(&one)));
        }
        filled.ok_or(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;

    fn flashed(rows: &[&[&str]], examples: &[&str]) -> Vec<String> {
        let mut document = document(&[]);
        for (row, cells) in rows.iter().enumerate() {
            for (column, text) in cells.iter().enumerate() {
                let at = crate::CellRef::new(row as u32, column as u32).to_string();
                type_in(&mut document, &at, text).unwrap();
            }
        }
        let column = rows[0].len() as u32;
        for (row, text) in examples.iter().enumerate() {
            type_in(&mut document, &crate::CellRef::new(row as u32, column).to_string(), text).unwrap();
        }
        let sheet = document.workbook().active_sheet;
        let at = crate::CellRef::new(examples.len() as u32, column);
        document.edit("", |workbook| workbook.flash_fill(sheet, at, 0.0)).unwrap();
        (examples.len()..rows.len()).map(|row| shown(&document, &crate::CellRef::new(row as u32, column).to_string())).collect()
    }

    #[test]
    fn columns_are_completed_from_an_example() {
        let names: [&[&str]; 3] = [&["Ann Smith"], &["Bob de Groot"], &["Cid Jones"]];
        assert_eq!(flashed(&names, &["Ann"]), ["Bob", "Cid"]);
        assert_eq!(flashed(&names, &["Smith, Ann"]), ["Groot, Bob", "Jones, Cid"]);
        assert_eq!(flashed(&names, &["A.S."]), ["B.G.", "C.J."]);
        let two: [&[&str]; 3] = [&["Ann", "Smith"], &["Bob", "Groot"], &["Cid", "Jones"]];
        assert_eq!(flashed(&two, &["ann.smith@example.org"]), ["bob.groot@example.org", "cid.jones@example.org"]);
        let numbers: [&[&str]; 2] = [&["tel. 555 1234"], &["tel. 777 9876"]];
        assert_eq!(flashed(&numbers, &["(555) 1234"]), ["(777) 9876"]);
    }

    #[test]
    fn without_a_pattern_nothing_is_filled() {
        let mut document = document(&[("A1", "one"), ("A2", "two"), ("B1", "77")]);
        let sheet = document.workbook().active_sheet;
        assert!(document.edit("", |workbook| workbook.flash_fill(sheet, cell("B2"), 0.0)).is_err());
    }
}
