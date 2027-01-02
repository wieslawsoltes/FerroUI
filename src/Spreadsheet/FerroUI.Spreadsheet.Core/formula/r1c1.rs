//! The notation `R1C1`, which names the cells of a formula by how far they are from its own.

use super::expression::{Area, CellPart, Expression};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use std::fmt::Write as _;

/// A row or column of a reference: its place, which can be outside the sheet, and whether it has a
/// fixed number.
type Part = (i64, bool);

/// Reads `R[-1]`, `R2` or `R` at the begin of a text, and gives the rest.
fn part(text: &str, letter: u8, own: u32) -> Option<(Part, &str)> {
    let rest = text.strip_prefix(|first: char| first.to_ascii_uppercase() == letter as char)?;
    if let Some((number, after)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        return Some(((i64::from(own) + i64::from(number.trim().parse::<i32>().ok()?), false), after));
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return Some(((i64::from(own), false), rest));
    }
    Some(((rest[..digits].parse::<i64>().ok()? - 1, true), &rest[digits..]))
}

/// Reads a cell, a row or a column at the begin of a text, and gives the rest.
fn corner(text: &str, cell: CellRef) -> Option<(Option<Part>, Option<Part>, &str)> {
    let (row, rest) = part(text, b'R', cell.row).map_or((None, text), |(row, rest)| (Some(row), rest));
    let (column, rest) = part(rest, b'C', cell.column).map_or((None, rest), |(column, rest)| (Some(column), rest));
    (row.is_some() || column.is_some()).then_some((row, column, rest))
}

/// The cells of `R1C1`, `R[-1]C`, `R2` or `R1C1:R3C3`.
pub fn parse_r1c1(address: &str, cell: CellRef) -> Option<RangeRef> {
    let range = |text: &str| {
        let (row, column, rest) = corner(text.trim(), cell)?;
        let index = |(index, _): Part, limit: u32| u32::try_from(index).ok().filter(|index| *index < limit);
        let (row, column) = match (row, column) {
            (Some(row), Some(column)) => (Some(index(row, MAX_ROWS)?), Some(index(column, MAX_COLUMNS)?)),
            (Some(row), None) => (Some(index(row, MAX_ROWS)?), None),
            (None, column) => (None, Some(index(column?, MAX_COLUMNS)?)),
        };
        rest.is_empty().then(|| match (row, column) {
            (Some(row), Some(column)) => RangeRef::cell(CellRef::new(row, column)),
            (Some(row), None) => RangeRef::rows(row, row),
            (None, column) => RangeRef::columns(column.unwrap_or(0), column.unwrap_or(0)),
        })
    };
    match address.split_once(':') {
        Some((first, last)) => Some(range(first)?.union(&range(last)?)),
        None => range(address),
    }
}

/// A formula with references in the notation `R1C1` as one in the notation `A1`, for a cell.
pub fn r1c1_to_a1(text: &str, cell: CellRef) -> String {
    let wrapped =
        |(index, is_absolute): Part, limit: u32| CellPart { index: index.rem_euclid(i64::from(limit)) as u32, is_absolute };
    let (row_of, column_of) = (|part| wrapped(part, MAX_ROWS), |part| wrapped(part, MAX_COLUMNS));
    let is_word = |character: char| character.is_alphanumeric() || matches!(character, '_' | '.' | '\\' | '?');
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if matches!(first, '"' | '\'') {
            // A doubled quote begins another text, which is as good.
            let end = rest[1..].find(first).map_or(rest.len(), |end| end + 2);
            result.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        if first == '[' {
            // What is in the brackets of a table or of another workbook is no reference.
            let mut depth = 0;
            let end = rest.find(|character| {
                depth += i32::from(character == '[') - i32::from(character == ']');
                depth == 0
            });
            let end = end.map_or(rest.len(), |end| end + 1);
            result.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        if !is_word(first) {
            result.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let ends = |rest: &str| !rest.starts_with(|next: char| is_word(next) || matches!(next, '(' | '[' | '!'));
        let Some((row, column, after)) = corner(rest, cell).filter(|own| ends(own.2)) else {
            let end = rest.find(|character| !is_word(character)).unwrap_or(rest.len());
            result.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        };
        rest = after;
        let other = after.strip_prefix(':').and_then(|after| corner(after, cell)).filter(|own| ends(own.2));
        let other = other.filter(|own| own.0.is_some() == row.is_some() && own.1.is_some() == column.is_some());
        if let Some((.., after)) = other {
            rest = after;
        }
        let (last_row, last_column) = other.map_or((row, column), |own| (own.0, own.1));
        let area = match (row, column, last_row, last_column) {
            (Some(row), Some(column), Some(last_row), Some(last_column)) if other.is_some() => {
                Area::Range { first: (row_of(row), column_of(column)), last: (row_of(last_row), column_of(last_column)) }
            }
            (Some(row), Some(column), ..) => Area::Cell { row: row_of(row), column: column_of(column) },
            (Some(row), None, last, _) => Area::Rows(row_of(row), row_of(last.unwrap_or(row))),
            (None, Some(column), _, last) => Area::Columns(column_of(column), column_of(last.unwrap_or(column))),
            (None, None, ..) => continue,
        };
        let _ = write!(result, "{area}");
    }
    result
}

impl Area {
    /// The text of the area in the notation `R1C1`, for a formula in a cell.
    pub fn to_r1c1(&self, cell: CellRef) -> String {
        let part = |letter: char, part: CellPart, own: u32| match i64::from(part.index) - i64::from(own) {
            _ if part.is_absolute => format!("{letter}{}", part.index + 1),
            0 => letter.to_string(),
            far => format!("{letter}[{far}]"),
        };
        let row = |own| part('R', own, cell.row);
        let column = |own| part('C', own, cell.column);
        let two = |first: String, last: String| if first == last { first } else { format!("{first}:{last}") };
        match *self {
            Self::Cell { row: r, column: c } => row(r) + &column(c),
            Self::Range { first, last } => format!("{}{}:{}{}", row(first.0), column(first.1), row(last.0), column(last.1)),
            Self::Rows(first, last) => two(row(first), row(last)),
            Self::Columns(first, last) => two(column(first), column(last)),
        }
    }
}

impl Expression {
    /// The text of the formula in the notation `R1C1`, for the cell it is in.
    pub fn to_r1c1(&self, cell: CellRef) -> String {
        super::expression::R1C1Text(self, cell).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::parse_formula;

    #[test]
    fn notations_say_the_same() {
        let cell: CellRef = "C5".parse().unwrap();
        for (r1c1, a1) in [
            ("=R[-1]C+RC[-2]*R1C1", "=C4+A5*$A$1"),
            ("=SUM(R[-3]C:R[-1]C)", "=SUM(C2:C4)"),
            ("=SUM(C1:C3)+SUM(C)+SUM(R1:R[1])", "=SUM($A:$C)+SUM(C:C)+SUM($1:6)"),
            ("=\"R1C1\"&'R1C1'!RC&Sheet2!R2C[1]", "=\"R1C1\"&'R1C1'!C5&Sheet2!D$2"),
            ("=ROUND(RC2,2)+Table1[R1C1]", "=ROUND($B5,2)+Table1[R1C1]"),
        ] {
            assert_eq!(r1c1_to_a1(r1c1, cell), a1);
            assert_eq!(format!("={}", parse_formula(a1).unwrap().to_r1c1(cell)), r1c1);
        }
        // What is beyond the edge comes back at the other one.
        assert_eq!(r1c1_to_a1("=R[-5]C[-3]", cell), "=XFD1048576");
        assert_eq!(r1c1_to_a1("=Rate+CC1+RC_1", cell), "=Rate+CC1+RC_1");
    }
}
