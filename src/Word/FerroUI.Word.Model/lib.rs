//! The document model of the word processor: what a Word file says, in a form that can be edited
//! and laid out.
//!
//! - [`Document`] holds the stories (body, headers, footers, notes, comments, text boxes), the
//!   styles, the lists, the settings and the resources.
//! - [`Story`] is a list of shared, immutable [`Block`]s: paragraphs and tables. An edit replaces
//!   blocks, so undo keeps the old ones and a layout recognises the unchanged ones by their
//!   address.
//! - [`Paragraph`] holds its text in UTF-16 with [`Run`]s of formatting over it. Objects, breaks
//!   and field marks are single characters ([`chars`]), so an offset in the text is a place for
//!   the caret.
//! - [`docx`] reads and writes the files. What the model does not know is kept and written back.
//! - [`rtf`] and [`html`] read and write files and the clipboard in these formats.
//! - [`files`] knows the kinds of files, by what is in them and by their names.
//! - [`edit`] changes a document in steps that can be undone.
//! - [`resolve`] computes the formatting that styles, lists and direct properties give together.
//!
//! The crate depends on [`ferroui_openxml`] only and runs without a user interface.

#![forbid(unsafe_code)]

#[macro_use]
mod macros;

mod binding;
mod builtin;
pub mod chars;
pub mod cite;
mod content;
mod data_parts;
mod dates;
mod depict;
mod document;
pub mod docx;
pub mod edit;
pub mod eq;
mod exchange;
pub mod fields;
mod figures;
pub mod files;
mod form;
mod formula;
pub mod html;
pub mod merge;
mod numbering;
pub mod numbers;
mod outline;
mod pattern;
mod position;
pub mod props;
pub mod resolve;
mod resources;
pub mod rtf;
mod settings;
mod sources;
mod styles;
mod theme;

pub use binding::*;
pub use builtin::*;
pub use content::*;
pub use data_parts::DataPart;
pub use dates::*;
pub use depict::Depiction;
pub use document::*;
pub use fields::FieldCode;
pub use form::*;
pub use numbering::*;
pub use pattern::{escape_search, PatternError};
pub use position::*;
pub use props::*;
pub use resources::*;
pub use settings::*;
pub use sources::*;
pub use styles::*;
pub use theme::*;

/// The text of names and identifiers: short ones need no memory of their own.
pub type Str = ferroui_openxml::SmallStr;

#[cfg(test)]
mod tests;
