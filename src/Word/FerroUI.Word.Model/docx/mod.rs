//! Reading and writing of Word files.

mod drawing;
mod fragment;
mod package;
mod parts;
mod props_read;
mod props_write;
mod read;
mod write;

pub use drawing::{drawing_content, VmlStyle};
pub use package::{read, read_bytes, write, write_bytes, SaveOptions, Source};

use ferroui_openxml::Ns;

pub(crate) const W: Ns = Ns::W;
