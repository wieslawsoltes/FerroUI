//! Reading and writing of Word files.

mod drawing;
mod fragment;
mod package;
mod parts;
mod props_read;
mod props_write;
mod read;
mod write;

pub(crate) use drawing::{drawing_attribute, DIAGRAM_DRAWING};
pub use drawing::{drawing_content, VmlStyle};
pub use package::{read, read_bytes, write, write_bytes, DocumentKind, SaveOptions, Source};

pub(crate) use package::read_at;
pub(crate) use read::{understands, Interner};

use ferroui_openxml::Ns;

pub(crate) const W: Ns = Ns::W;
