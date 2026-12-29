//! Test infrastructure: hand-built fonts and table data.

mod big_endian_buffer;
mod synthetic_font;

pub use big_endian_buffer::BigEndianBuffer;
#[allow(unused_imports)] // the snapshot type is exported for the font tests built on top
pub use synthetic_font::SyntheticFontMemory;
pub use synthetic_font::SyntheticFont;
