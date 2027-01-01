//! The properties of text, paragraphs, tables and sections, as they are written in a document:
//! every one can be absent, and then the styles and the defaults decide
//! ([`resolve`](crate::resolve)). Values are the integers of the file format, so equal properties
//! compare and hash as equal and one value serves many runs.

mod common;
mod effect;
mod paragraph;
mod run;
mod section;
mod table;

pub use common::*;
pub use paragraph::*;
pub use run::*;
pub use section::*;
pub use table::*;
