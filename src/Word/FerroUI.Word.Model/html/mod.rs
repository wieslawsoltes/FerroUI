//! Pages and clipboard content in HTML.
//!
//! [`read()`] takes what is found on the web and in mails, and what Word, LibreOffice, Google Docs
//! and others put into files and on the clipboard. [`write()`] writes pages that look the same in
//! browsers, mail programs and word processors: all formatting is at the elements themselves.
//! Word gets its styles and exact numbers beside that. [`to_clipboard`] and [`from_clipboard`]
//! are for the format with a header that Windows wants. [`read_archive`] and [`write_archive`] are
//! for pages that have their pictures in the same file.

mod archive;
mod charset;
mod clipboard;
mod css;
mod data;
mod math;
mod read;
mod symbols;
mod tokens;
mod tree;
mod write;

#[cfg(test)]
mod tests;

pub(crate) use archive::is_archive;
pub use archive::{read_archive, write_archive};
pub use clipboard::{from_clipboard, to_clipboard};
pub(crate) use css::named_color;
use data::decoded;
pub use read::Pictures;
pub use write::{Options, PictureNames};

use crate::Document;
use std::borrow::Cow;

/// Reads a page.
///
/// `pictures` gives the data and the content type of a picture that is not in the page itself;
/// where it gives none, the text that stands for the picture is shown. Nothing is ever read from
/// the network.
pub fn read(text: &str, pictures: Option<Pictures<'_>>) -> Document {
    read::read(text, pictures, false).0
}

/// Reads what was copied out of a page, and says whether its last paragraph ends in it.
pub(crate) fn read_part(text: &str, pictures: Option<Pictures<'_>>) -> (Document, bool) {
    read::read(text, pictures, true)
}

/// Writes a page.
pub fn write(document: &Document, options: &Options<'_>) -> String {
    write::write(document, *options, None)
}

/// Writes a page with copied content, whose last paragraph ends in it or not.
pub(crate) fn write_part(document: &Document, options: &Options<'_>, whole: bool) -> String {
    write::write(document, *options, Some(whole))
}

/// The text of a file, whatever its encoding is.
pub fn text_of_file(data: &[u8]) -> Cow<'_, str> {
    charset::text(data)
}
