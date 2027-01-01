//! CSS as far as it says how text, paragraphs and tables look.

pub(super) mod color;
pub(super) mod select;
pub(super) mod sheet;
pub(super) mod value;

/// A colour by its name.
pub(crate) fn named_color(name: &str) -> Option<[u8; 3]> {
    color::named(name)
}
