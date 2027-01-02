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
//! - [`edit`] changes a document in steps that can be undone.
//! - [`resolve`] computes the formatting that styles, lists and direct properties give together.
//!
//! The crate depends on [`ferroui_openxml`] only and runs without a user interface.

#![forbid(unsafe_code)]

#[macro_use]
mod macros;

mod builtin;
pub mod chars;
mod content;
mod dates;
mod document;
pub mod docx;
pub mod edit;
pub mod fields;
mod formula;
mod numbering;
pub mod numbers;
mod pattern;
mod position;
pub mod props;
pub mod resolve;
mod resources;
mod settings;
mod styles;
mod theme;

pub use builtin::*;
pub use content::*;
pub use dates::*;
pub use document::*;
pub use fields::FieldCode;
pub use numbering::*;
pub use pattern::{escape_search, PatternError};
pub use position::*;
pub use props::*;
pub use resources::*;
pub use settings::*;
pub use styles::*;
pub use theme::*;

/// The text of names and identifiers: short ones need no memory of their own.
pub type Str = ferroui_openxml::SmallStr;

#[cfg(test)]
mod tests;
