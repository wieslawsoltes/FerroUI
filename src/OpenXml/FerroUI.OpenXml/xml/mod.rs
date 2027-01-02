//! Reading and writing XML: a pull reader that borrows from the text of a part, an owned element
//! tree for small parts and for markup that is kept as it is, and a streaming writer.

mod element;
mod escape;
mod reader;
mod writer;

pub use element::{Attribute, Element, Node};
pub use escape::{decode, escape_attribute, escape_text, unescape};
pub use reader::{Event, RawAttribute, Reader, Start};
pub use writer::Writer;
