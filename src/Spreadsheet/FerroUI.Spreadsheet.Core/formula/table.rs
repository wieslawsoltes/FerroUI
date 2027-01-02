//! References to parts of tables: `Sales[Amount]`, `[@Price]`, `Sales[[#Totals],[Amount]]`.

use std::fmt::{self, Write};
use std::sync::Arc;

/// The rows of a table that a reference means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TableRows {
    #[default]
    Data,
    All,
    Headers,
    Totals,
    /// The row of the formula.
    ThisRow,
    HeadersAndData,
    DataAndTotals,
}

/// A reference to cells of a table by the names of its columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableReference {
    /// `None` in a formula inside of the table.
    pub table: Option<Arc<str>>,
    pub rows: TableRows,
    /// The first and the last column; `None` for all.
    pub columns: Option<(Arc<str>, Option<Arc<str>>)>,
}

/// The characters of a column name that an apostrophe comes before.
const ESCAPED: [char; 4] = ['[', ']', '#', '\''];

fn unescape(name: &str) -> Arc<str> {
    let mut text = String::with_capacity(name.len());
    let mut characters = name.chars();
    while let Some(character) = characters.next() {
        text.push(if character == '\'' { characters.next().unwrap_or(character) } else { character });
    }
    text.into()
}

fn write_name(f: &mut dyn Write, name: &str) -> fmt::Result {
    for character in name.chars() {
        if ESCAPED.contains(&character) {
            f.write_char('\'')?;
        }
        f.write_char(character)?;
    }
    Ok(())
}

impl TableReference {
    /// Reads what is between the outer brackets.
    pub(super) fn parse(table: Option<Arc<str>>, text: &str) -> Option<Self> {
        let mut reference = Self { table, rows: TableRows::Data, columns: None };
        let mut rest = text.trim();
        let is_this_row = rest.starts_with('@');
        if is_this_row {
            rest = rest[1..].trim_start();
        }
        let mut keywords = Vec::new();
        if rest.starts_with('[') {
            let mut is_range = false;
            loop {
                let mut is_escaped = false;
                let end = rest.char_indices().skip(1).find(|&(_, character)| {
                    let is_end = character == ']' && !is_escaped;
                    is_escaped = character == '\'' && !is_escaped;
                    is_end
                });
                let (item, after) = (&rest[1..end?.0], rest[end?.0 + 1..].trim_start());
                match (&mut reference.columns, item.strip_prefix('#')) {
                    (None, Some(keyword)) => keywords.push(keyword.to_lowercase()),
                    (None, None) => reference.columns = Some((unescape(item), None)),
                    (Some((_, last @ None)), None) if is_range => *last = Some(unescape(item)),
                    _ => return None,
                }
                is_range = after.starts_with(':');
                if after.is_empty() {
                    break;
                }
                rest = after.strip_prefix([',', ':'])?.trim_start();
                if !rest.starts_with('[') {
                    return None;
                }
            }
        } else if let Some(keyword) = rest.strip_prefix('#') {
            keywords.push(keyword.to_lowercase());
        } else if !rest.is_empty() {
            reference.columns = Some((unescape(rest), None));
        }
        let keywords: Vec<&str> = keywords.iter().map(String::as_str).collect();
        reference.rows = match keywords.as_slice() {
            [] if is_this_row => TableRows::ThisRow,
            _ if is_this_row => return None,
            [] | ["data"] => TableRows::Data,
            ["all"] => TableRows::All,
            ["headers"] => TableRows::Headers,
            ["totals"] => TableRows::Totals,
            ["this row"] => TableRows::ThisRow,
            ["headers", "data"] => TableRows::HeadersAndData,
            ["data", "totals"] => TableRows::DataAndTotals,
            _ => return None,
        };
        Some(reference)
    }

    /// Writes the reference as the formula bar shows it, or as a file has it.
    pub(super) fn write(&self, f: &mut dyn Write, is_file: bool) -> fmt::Result {
        f.write_str(self.table.as_deref().unwrap_or_default())?;
        if !is_file && self.rows == TableRows::ThisRow {
            f.write_str("[@")?;
            match &self.columns {
                Some((name, None)) if name.chars().all(|c| c.is_alphanumeric() || c == '_') => f.write_str(name)?,
                columns => write_columns(f, columns.as_ref())?,
            }
            return f.write_str("]");
        }
        let keywords: &[&str] = match self.rows {
            TableRows::Data => &[],
            TableRows::All => &["[#All]"],
            TableRows::Headers => &["[#Headers]"],
            TableRows::Totals => &["[#Totals]"],
            TableRows::ThisRow => &["[#This Row]"],
            TableRows::HeadersAndData => &["[#Headers]", "[#Data]"],
            TableRows::DataAndTotals => &["[#Data]", "[#Totals]"],
        };
        match (keywords, &self.columns) {
            ([], None) if is_file || self.table.is_none() => f.write_str("[]"),
            ([], None) => Ok(()),
            ([keyword], None) => f.write_str(keyword),
            // Spaces around a name are part of it in brackets of its own only.
            ([], Some((name, None))) if name.trim().len() == name.len() => {
                f.write_str("[")?;
                write_name(f, name)?;
                f.write_str("]")
            }
            (keywords, columns) => {
                write!(f, "[{}", keywords.join(","))?;
                if !keywords.is_empty() && columns.is_some() {
                    f.write_str(",")?;
                }
                write_columns(f, columns.as_ref())?;
                f.write_str("]")
            }
        }
    }
}

fn write_columns(f: &mut dyn Write, columns: Option<&(Arc<str>, Option<Arc<str>>)>) -> fmt::Result {
    let Some((first, last)) = columns else { return Ok(()) };
    f.write_str("[")?;
    write_name(f, first)?;
    f.write_str("]")?;
    if let Some(last) = last {
        f.write_str(":[")?;
        write_name(f, last)?;
        f.write_str("]")?;
    }
    Ok(())
}
