//! Files and clipboard content in the Rich Text Format.
//!
//! [`read`] takes what Word, LibreOffice, WordPad and older programs write, [`write()`] writes the
//! language of version 1.9 as Word does. All formatting is written at the text, beside the names
//! of the styles, as the format asks for; when it is read, what the styles say is taken out
//! again.

mod codepage;
mod math;
mod options;
mod read;
mod tokens;
mod words;
mod write;

pub(crate) use codepage::{western_byte, western_unit, CodePage};
pub(crate) use read::shape_name;

use crate::Document;
use ferroui_openxml::Result;

/// Reads a file.
///
/// # Errors
///
/// Only data that is no RTF at all is an error. From a damaged file comes what can be read.
pub fn read(data: &[u8]) -> Result<Document> {
    Ok(read_part(data)?.0)
}

/// Reads a file, and says whether its last paragraph ends in it.
pub(crate) fn read_part(data: &[u8]) -> Result<(Document, bool)> {
    read::read(data)
}

/// Writes a file. It has what the format and the word processor know; the comments of later
/// versions, content controls and charts stay behind.
pub fn write(document: &Document) -> Vec<u8> {
    write_part(document, true, true)
}

/// Writes a document. Without `whole` the last paragraph has no end; without `theme` colours and
/// fonts are stated without the names they have in the theme.
pub(crate) fn write_part(document: &Document, whole: bool, theme: bool) -> Vec<u8> {
    write::write(document, write::Options { theme, whole })
}

#[cfg(test)]
mod tests;
